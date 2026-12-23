mod rules;

use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tokio::sync::broadcast::error::RecvError;

use super::{accounts, launcher::Launcher};
use crate::app_core::{Core, Event, Level};

const MODULE: &str = "relauncher";
const SETTINGS: &str = "recovery";
const RESTART_GAP: Duration = Duration::from_secs(5);
const RESTART_MINUTES: std::ops::RangeInclusive<u32> = 10..=1440;
const WINDOW_MINUTES: std::ops::RangeInclusive<u32> = 1..=240;
const CLOSE_AFTER_MINUTES: std::ops::RangeInclusive<u32> = 10..=10080;
const ANTI_AFK_MINUTES: std::ops::RangeInclusive<u32> = 1..=19;
const STUCK: Duration = Duration::from_secs(180);

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Recovery {
    pub auto_rejoin: bool,
    pub rejoin_frozen: bool,
    pub restart_crashed: bool,
    pub max_tries: u32,
    pub give_up_window_min: u32,
    pub restart_every_min: Option<u32>,
    pub rejoin_stuck: bool,
    pub close_after_min: Option<u32>,
    pub anti_afk_min: Option<u32>,
    pub keep_awake: bool,
}

impl Default for Recovery {
    fn default() -> Self {
        Self {
            auto_rejoin: true,
            rejoin_frozen: true,
            restart_crashed: true,
            max_tries: 5,
            give_up_window_min: 30,
            restart_every_min: None,
            rejoin_stuck: false,
            close_after_min: None,
            anti_afk_min: None,
            keep_awake: false,
        }
    }
}

#[derive(Default)]
struct Entry {
    backoff: rules::Backoff,
    pending: Option<(u64, u64)>,
    restart: Option<(u64, u32)>,
    stuck: Option<u64>,
    run: Option<u64>,
    gave_up: bool,
}

#[derive(Default)]
struct Shared {
    recovery: Mutex<Recovery>,
    entries: Mutex<HashMap<i64, Entry>>,
    generation: AtomicU64,
    turn: tokio::sync::Mutex<()>,
}

impl Shared {
    fn entries(&self) -> MutexGuard<'_, HashMap<i64, Entry>> {
        self.entries.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn recovery(&self) -> Recovery {
        *self.recovery.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn next_generation(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::Relaxed)
    }
}

pub struct Relauncher(Arc<Shared>);

impl Relauncher {
    pub fn is_waiting(&self, user_id: i64) -> bool {
        self.0
            .entries()
            .get(&user_id)
            .is_some_and(|e| e.pending.is_some())
    }
}

#[tauri::command]
pub fn launches_cancel(
    core: State<'_, Core>,
    launcher: State<'_, Launcher>,
    relauncher: State<'_, Relauncher>,
) -> usize {
    let retrying: Vec<i64> = {
        let mut entries = relauncher.0.entries();
        entries
            .extract_if(|_, e| e.pending.is_some())
            .map(|(user_id, _)| user_id)
            .collect()
    };
    let count = launcher.cancel(&core);
    let account_ids: Vec<i64> = retrying
        .iter()
        .filter_map(|id| accounts::repo::id_of_user(&core.store, *id).ok().flatten())
        .collect();
    let retries = account_ids.len();
    core.bus.publish(Event::ClientsStopped { account_ids });
    core.bus.log(
        MODULE,
        Level::Info,
        format!("cancelled {count} launches and {retries} retries"),
    );
    count + retries
}

pub fn recovery(core: &Core) -> Recovery {
    core.store.setting(SETTINGS).unwrap_or_default()
}

pub fn restart(app: &AppHandle, user_id: i64, reason: String) {
    if !launched_here(app, user_id) {
        return;
    }
    let shared = app.state::<Relauncher>().0.clone();
    app.state::<Launcher>().close_user(user_id);
    schedule(app, &shared, user_id, reason, Some(RESTART_GAP));
}

fn keep_awake(app: &AppHandle, shared: &Shared) {
    let on = shared.recovery().keep_awake && !app.state::<Launcher>().clients().is_empty();
    crate::modules::desktop::keep_awake(on);
}

pub fn start(app: &AppHandle) {
    let core = app.state::<Core>();
    let shared = Arc::new(Shared::default());
    *shared.recovery.lock().unwrap_or_else(|p| p.into_inner()) =
        core.store.setting(SETTINGS).unwrap_or_default();
    app.manage(Relauncher(shared.clone()));
    let app = app.clone();
    let mut events = core.bus.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => on_event(&app, &shared, event),
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            }
        }
    });
}

fn on_event(app: &AppHandle, shared: &Arc<Shared>, event: Event) {
    let recovery = shared.recovery();
    let rejoins = |user_id: i64, usual: bool| {
        crate::modules::accounts::overrides::of_user(&app.state::<Core>().store, user_id)
            .rejoin
            .unwrap_or(usual)
    };
    match event {
        Event::ClientLaunched {
            user_id,
            pid,
            account_id,
            ..
        } => {
            keep_awake(app, shared);
            if let Some(entry) = shared.entries().get_mut(&user_id) {
                entry.pending = None;
            }
            if let Some(minutes) = recovery.restart_every_min {
                restart_later(app, shared, user_id, pid, minutes);
            }
            if recovery.rejoin_stuck {
                watch_stuck(app, shared, user_id, pid);
            }
            if let Some(minutes) = recovery.close_after_min {
                close_after(app, shared, user_id, account_id, minutes);
            }
        }
        Event::ClientJoined { user_id, .. } | Event::HubConnected { user_id, .. } => {
            let mut entries = shared.entries();
            let entry = entries.entry(user_id).or_default();
            entry.stuck = None;
            if matches!(event, Event::ClientJoined { .. }) {
                entry.backoff.joined(Instant::now());
                entry.gave_up = false;
            }
        }
        Event::ClientExited { .. } | Event::SettingsChanged { .. } => {
            keep_awake(app, shared);
            if let Event::ClientExited {
                user_id,
                asked: false,
                abnormal,
                code,
                ..
            } = event
                && rejoins(user_id, recovery.restart_crashed)
                && launched_here(app, user_id)
            {
                let reason = rules::exit_reason(abnormal, code);
                schedule(app, shared, user_id, reason, None);
            }
        }
        Event::ClientDisconnected { user_id, reason }
            if rejoins(user_id, recovery.auto_rejoin) && launched_here(app, user_id) =>
        {
            if !rules::should_rejoin(&reason) {
                app.state::<Core>().bus.log(
                    MODULE,
                    Level::Info,
                    format!("{user_id}: not rejoining ({reason})"),
                );
                return;
            }
            app.state::<Launcher>().close_user(user_id);
            schedule(app, shared, user_id, reason, None);
        }
        Event::ClientStalled {
            user_id,
            silent_secs,
        } if rejoins(user_id, recovery.rejoin_frozen) && launched_here(app, user_id) => {
            app.state::<Launcher>().close_user(user_id);
            let reason = format!("the client froze (no hub heartbeat for {silent_secs} s)");
            schedule(app, shared, user_id, reason, None);
        }
        Event::ClientsClosed { user_ids } => {
            let mut entries = shared.entries();
            for user_id in user_ids {
                entries.remove(&user_id);
            }
        }
        _ => {}
    }
}

fn launched_here(app: &AppHandle, user_id: i64) -> bool {
    app.state::<Launcher>().launched_here(user_id)
}

fn watch_stuck(app: &AppHandle, shared: &Arc<Shared>, user_id: i64, pid: u32) {
    let generation = shared.next_generation();
    shared.entries().entry(user_id).or_default().stuck = Some(generation);
    let app = app.clone();
    let shared = shared.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(STUCK).await;
        let stuck = shared
            .entries()
            .get(&user_id)
            .is_some_and(|e| e.stuck == Some(generation));
        let launcher = app.state::<Launcher>();
        if !stuck || !launcher.has_pid(pid) || launcher.in_app(user_id) {
            return;
        }
        app.state::<Launcher>().close_user(user_id);
        let reason = format!("stuck out of a server for {} min", STUCK.as_secs() / 60);
        schedule(&app, &shared, user_id, reason, None);
    });
}

fn close_after(app: &AppHandle, shared: &Arc<Shared>, user_id: i64, account_id: i64, minutes: u32) {
    let generation = {
        let mut entries = shared.entries();
        let entry = entries.entry(user_id).or_default();
        if entry.run.is_some() {
            return;
        }
        let generation = shared.next_generation();
        entry.run = Some(generation);
        generation
    };
    let app = app.clone();
    let shared = shared.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(u64::from(minutes) * 60)).await;
        let current = shared
            .entries()
            .get(&user_id)
            .is_some_and(|e| e.run == Some(generation));
        if !current {
            return;
        }
        let core = app.state::<Core>();
        app.state::<Launcher>().close(&core, &[account_id], true);
        core.bus.log(
            MODULE,
            Level::Info,
            format!("{user_id}: run finished after {minutes} min, closed"),
        );
    });
}

fn restart_later(app: &AppHandle, shared: &Arc<Shared>, user_id: i64, pid: u32, minutes: u32) {
    let generation = shared.next_generation();
    shared.entries().entry(user_id).or_default().restart = Some((generation, pid));
    let app = app.clone();
    let shared = shared.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(u64::from(minutes) * 60)).await;
        let current = shared
            .entries()
            .get(&user_id)
            .and_then(|e| e.restart)
            .is_some_and(|r| r == (generation, pid));
        if !current || !app.state::<Launcher>().has_pid(pid) {
            return;
        }
        app.state::<Launcher>().close_user(user_id);
        let reason = format!("scheduled restart after {minutes} min");
        schedule(&app, &shared, user_id, reason, Some(RESTART_GAP));
    });
}

fn schedule(
    app: &AppHandle,
    shared: &Arc<Shared>,
    user_id: i64,
    reason: String,
    fixed: Option<Duration>,
) {
    let core = app.state::<Core>();
    let recovery = shared.recovery();
    let max_tries = recovery.max_tries;
    let window = Duration::from_secs(u64::from(recovery.give_up_window_min) * 60);
    let mut entries = shared.entries();
    let entry = entries.entry(user_id).or_default();
    if entry.pending.is_some() {
        return;
    }
    let delay = match fixed {
        Some(delay) => delay,
        None => match entry.backoff.failed(Instant::now(), max_tries, window) {
            Some(delay) => delay,
            None => {
                entry.gave_up = true;
                core.bus.publish(Event::RelaunchGaveUp {
                    user_id,
                    attempts: entry.backoff.attempts(),
                    reason,
                });
                return;
            }
        },
    };
    let generation = shared.next_generation();
    let at_ms = (SystemTime::now() + delay)
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    entry.pending = Some((generation, at_ms));
    core.bus.publish(Event::RelaunchScheduled {
        user_id,
        attempt: entry.backoff.attempts(),
        at_ms,
        reason,
    });
    drop(entries);

    let app = app.clone();
    let shared = shared.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(delay).await;
        let _turn = shared.turn.lock().await;
        {
            let mut entries = shared.entries();
            let Some(entry) = entries.get_mut(&user_id) else {
                return;
            };
            if entry.pending.map(|(g, _)| g) != Some(generation) {
                return;
            }
            entry.pending = None;
        }
        let core = app.state::<Core>();
        if let Err(e) = app.state::<Launcher>().relaunch(&core, user_id).await {
            core.bus.log(
                MODULE,
                Level::Warn,
                format!("{user_id}: rejoin failed: {e}"),
            );
            schedule(&app, &shared, user_id, e, None);
        }
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UserStatus {
    attempt: u32,
    at_ms: Option<u64>,
    gave_up: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    recovery: Recovery,
    users: HashMap<i64, UserStatus>,
}

#[tauri::command]
pub fn relauncher_status(relauncher: State<'_, Relauncher>) -> Status {
    let shared = &relauncher.0;
    let users = shared
        .entries()
        .iter()
        .filter(|(_, e)| e.pending.is_some() || e.gave_up)
        .map(|(id, e)| {
            (
                *id,
                UserStatus {
                    attempt: e.backoff.attempts(),
                    at_ms: e.pending.map(|(_, at)| at),
                    gave_up: e.gave_up,
                },
            )
        })
        .collect();
    Status {
        recovery: shared.recovery(),
        users,
    }
}

#[tauri::command]
pub fn recovery_set(
    core: State<'_, Core>,
    relauncher: State<'_, Relauncher>,
    recovery: Recovery,
) -> Result<(), String> {
    if !rules::MAX_TRIES.contains(&recovery.max_tries) {
        return Err("Give up after 1 to 20 tries".into());
    }
    if !WINDOW_MINUTES.contains(&recovery.give_up_window_min) {
        return Err("Count tries over 1 to 240 minutes".into());
    }
    if recovery
        .close_after_min
        .is_some_and(|m| !CLOSE_AFTER_MINUTES.contains(&m))
    {
        return Err("Close clients after 10 minutes to 7 days".into());
    }
    if recovery
        .anti_afk_min
        .is_some_and(|m| !ANTI_AFK_MINUTES.contains(&m))
    {
        return Err(
            "Roblox disconnects after 20 idle minutes, so press a key every 1 to 19".into(),
        );
    }
    if recovery
        .restart_every_min
        .is_some_and(|m| !RESTART_MINUTES.contains(&m))
    {
        return Err("Restart clients every 10 minutes to 24 hours".into());
    }
    core.store
        .set_setting(SETTINGS, &recovery)
        .map_err(|e| e.to_string())?;
    let shared = &relauncher.0;
    let before = std::mem::replace(
        &mut *shared.recovery.lock().unwrap_or_else(|p| p.into_inner()),
        recovery,
    );
    if before.auto_rejoin && !recovery.auto_rejoin {
        let cancelled = shared
            .entries()
            .values_mut()
            .filter_map(|e| e.pending.take())
            .count();
        core.bus.log(
            MODULE,
            Level::Info,
            format!("auto rejoin off; {cancelled} pending rejoins cancelled"),
        );
    }
    for entry in shared.entries().values_mut() {
        if recovery.restart_every_min.is_none() {
            entry.restart = None;
        }
        if recovery.close_after_min.is_none() {
            entry.run = None;
        }
        if !recovery.rejoin_stuck {
            entry.stuck = None;
        }
    }
    core.bus.publish(Event::SettingsChanged {
        area: SETTINGS.into(),
    });
    Ok(())
}
