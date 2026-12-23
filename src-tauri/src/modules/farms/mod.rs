mod rules;

use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, MutexGuard},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::Serialize;
use tauri::{AppHandle, Manager, State as Managed};
use tokio::sync::broadcast::error::RecvError;

use rules::State;
pub use rules::{Farm, Hours};

use super::accounts::repo;
use super::launcher::{self, Destination, Launcher};
use super::relauncher::{self, Relauncher};
use super::watcher::Watcher;
use crate::app_core::{CookieState, Core, Event, Level};

const KEY: &str = "farms";
const STATE: &str = "farmState";
const LOOK_EVERY: Duration = Duration::from_secs(60);
const SETTLE: Duration = Duration::from_secs(15);
const RETRY_MS: u64 = 5 * 60_000;
const MAX_SERVERS: usize = 50;

#[derive(Default)]
struct Now {
    paused: HashSet<i64>,
    hold: HashMap<i64, u64>,
    active: HashMap<u64, Vec<i64>>,
    busy: bool,
}

#[derive(Default)]
pub struct Farms(Mutex<Now>);

impl Farms {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    farms: Vec<Farm>,
    active: Vec<u64>,
    paused: Vec<i64>,
    hold: HashMap<i64, u64>,
}

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub fn load(core: &Core) -> Vec<Farm> {
    core.store.setting(KEY).unwrap_or_default()
}

pub fn active(core: &Core) -> Vec<Farm> {
    let minute = super::desktop::minute_of_day();
    load(core)
        .into_iter()
        .filter(|f| f.active(minute))
        .collect()
}

fn changed(core: &Core, area: &str) {
    core.bus
        .publish(Event::SettingsChanged { area: area.into() });
}

#[tauri::command]
pub fn farms_get(core: Managed<'_, Core>, farms: Managed<'_, Farms>) -> Status {
    let now = farms.now();
    let at = now_ms();
    Status {
        active: active(&core).iter().map(|f| f.id).collect(),
        farms: load(&core),
        paused: now.paused.iter().copied().collect(),
        hold: now
            .hold
            .iter()
            .filter(|(_, until)| **until > at)
            .map(|(id, until)| (*id, *until))
            .collect(),
    }
}

fn check(farm: &Farm) -> Result<(), String> {
    let name = farm.name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err("Give the farm a name of 1 to 40 characters".into());
    }
    if farm.accounts.is_empty() {
        return Err(format!("{name}: pick at least one account"));
    }
    if farm.servers.len() > MAX_SERVERS {
        return Err(format!("{name}: up to {MAX_SERVERS} servers"));
    }
    if farm.per_server.is_some_and(|n| !(1..=100).contains(&n)) {
        return Err(format!("{name}: 1 to 100 accounts per server"));
    }
    if farm
        .hours
        .is_some_and(|h| h.from >= rules::DAY || h.to >= rules::DAY || h.from == h.to)
    {
        return Err(format!("{name}: pick two different times"));
    }
    if farm.servers.is_empty() {
        if farm.place_id.is_none() {
            return Err(format!("{name}: add a private server link or a Place ID"));
        }
        return launcher::check_destination(farm.place_id, None)
            .map_err(|e| format!("{name}: {e}"));
    }
    farm.servers.iter().enumerate().try_for_each(|(i, s)| {
        launcher::check_destination(farm.place_id, Some(s))
            .map_err(|e| format!("{name}, server {}: {e}", i + 1))
    })
}

#[tauri::command]
pub fn farms_set(
    core: Managed<'_, Core>,
    farms: Managed<'_, Farms>,
    list: Vec<Farm>,
) -> Result<(), String> {
    list.iter().try_for_each(check)?;
    let was_on: HashSet<u64> = load(&core).iter().filter(|f| f.on).map(|f| f.id).collect();
    core.store
        .set_setting(KEY, &list)
        .map_err(|e| e.to_string())?;
    let started: Vec<i64> = list
        .iter()
        .filter(|f| f.on && !was_on.contains(&f.id))
        .flat_map(|f| f.accounts.clone())
        .collect();
    resume(&farms, &started);
    changed(&core, KEY);
    Ok(())
}

fn resume(farms: &Farms, ids: &[i64]) {
    let mut now = farms.now();
    for id in ids {
        now.paused.remove(id);
        now.hold.remove(id);
    }
}

#[tauri::command]
pub fn farms_resume(core: Managed<'_, Core>, farms: Managed<'_, Farms>, ids: Vec<i64>) {
    resume(&farms, &ids);
    changed(&core, STATE);
}

fn look(app: &AppHandle) {
    let core = app.state::<Core>();
    let farms = app.state::<Farms>();
    let launcher = app.state::<Launcher>();
    let watcher = app.state::<Watcher>();
    let relauncher = app.state::<Relauncher>();
    let accounts: HashMap<i64, repo::Account> = match repo::list(&core.store) {
        Ok(list) => list.into_iter().map(|a| (a.id, a)).collect(),
        Err(e) => {
            core.bus.log(KEY, Level::Error, e.to_string());
            return;
        }
    };
    let active = active(&core);
    let wanted: HashSet<i64> = active.iter().flat_map(|f| f.accounts.clone()).collect();
    let ended = {
        let running: HashMap<u64, Vec<i64>> =
            active.iter().map(|f| (f.id, f.accounts.clone())).collect();
        let mut before = std::mem::replace(&mut farms.now().active, running);
        before.retain(|id, _| active.iter().all(|f| f.id != *id));
        before
    };
    if !ended.is_empty() {
        let close: Vec<i64> = ended
            .into_values()
            .flatten()
            .filter(|id| !wanted.contains(id))
            .collect();
        launcher.close(&core, &close, true);
        changed(&core, STATE);
    }

    let at = now_ms();
    let open: HashMap<i64, (u64, bool)> = launcher
        .clients()
        .iter()
        .map(|c| {
            (
                c.account_id,
                (at.saturating_sub(c.launched_at) / 1000, c.joined),
            )
        })
        .collect();
    let waiting = launcher.waiting();
    let mut seen = HashSet::new();
    let mut destinations = Vec::new();
    for farm in &active {
        for (server, ids) in farm.seats() {
            let joins = server.is_some() || farm.place_id.is_some();
            let mut need = Vec::new();
            for id in ids {
                let Some(a) = accounts.get(&id).filter(|_| seen.insert(id)) else {
                    continue;
                };
                let is_open = open.contains_key(&id) || watcher.in_game(a.user_id);
                let (open_for, joined) = open.get(&id).copied().unwrap_or((0, true));
                match rules::state(is_open, joined, open_for, joins) {
                    State::Fine => {}
                    State::NeverJoined => {
                        core.bus.log(
                            KEY,
                            Level::Warn,
                            format!("{}: open but never got into the game, closed", a.name),
                        );
                        farms.now().hold.insert(id, at + RETRY_MS);
                        launcher.close_user(a.user_id);
                    }
                    State::Missing => {
                        let now = farms.now();
                        let signed_out =
                            matches!(a.cookie, CookieState::Invalid | CookieState::Banned);
                        if !signed_out
                            && !now.paused.contains(&id)
                            && now.hold.get(&id).is_none_or(|until| *until <= at)
                            && !waiting.contains(&id)
                            && !relauncher.is_waiting(a.user_id)
                        {
                            need.push(id);
                        }
                    }
                }
            }
            if !need.is_empty() {
                destinations.push(Destination {
                    ids: need,
                    place_id: farm.place_id,
                    vip: server,
                });
            }
        }
    }
    if destinations.is_empty() || std::mem::replace(&mut farms.now().busy, true) {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let asked: Vec<i64> = destinations.iter().flat_map(|d| d.ids.clone()).collect();
        let result = launcher::launch_into(&app, destinations).await;
        let core = app.state::<Core>();
        match &result {
            Ok(r) => core.bus.log(KEY, Level::Info, launcher::describe(r)),
            Err(e) => core.bus.log(KEY, Level::Warn, e.clone()),
        }
        let open: HashSet<i64> = app
            .state::<Launcher>()
            .clients()
            .iter()
            .map(|c| c.account_id)
            .collect();
        let farms = app.state::<Farms>();
        {
            let mut now = farms.now();
            now.busy = false;
            let retry = now_ms() + RETRY_MS;
            for id in asked.into_iter().filter(|id| !open.contains(id)) {
                now.hold.insert(id, retry);
            }
        }
        changed(&core, STATE);
    });
}

fn note(app: &AppHandle, event: &Event) -> bool {
    let core = app.state::<Core>();
    let farms = app.state::<Farms>();
    let id_of = |user_id: i64| repo::id_of_user(&core.store, user_id).ok().flatten();
    match event {
        Event::SettingsChanged { area } => return area == KEY || area == STATE,
        Event::ClientsClosed { user_ids } => {
            let wanted: HashSet<i64> = active(&core).into_iter().flat_map(|f| f.accounts).collect();
            let ids: Vec<i64> = user_ids.iter().filter_map(|u| id_of(*u)).collect();
            farms
                .now()
                .paused
                .extend(ids.into_iter().filter(|id| wanted.contains(id)));
        }
        Event::ClientsStopped { account_ids } => {
            let wanted: HashSet<i64> = active(&core).into_iter().flat_map(|f| f.accounts).collect();
            farms
                .now()
                .paused
                .extend(account_ids.iter().filter(|id| wanted.contains(id)));
        }
        Event::RelaunchGaveUp { user_id, .. } => {
            let minutes = relauncher::recovery(&core).give_up_window_min;
            if let Some(id) = id_of(*user_id) {
                let until = now_ms() + u64::from(minutes) * 60_000;
                farms.now().hold.insert(id, until);
            }
        }
        Event::ClientLaunched { account_id, .. } => {
            let mut now = farms.now();
            now.paused.remove(account_id);
            now.hold.remove(account_id);
        }
        _ => return false,
    }
    changed(&core, STATE);
    false
}

pub fn start(app: &AppHandle) {
    app.manage(Farms::default());
    let app = app.clone();
    let mut events = app.state::<Core>().bus.subscribe();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SETTLE).await;
        look(&app);
        let mut next = tokio::time::Instant::now() + LOOK_EVERY;
        loop {
            tokio::select! {
                () = tokio::time::sleep_until(next) => {
                    next = tokio::time::Instant::now() + LOOK_EVERY;
                    look(&app);
                }
                event = events.recv() => match event {
                    Ok(event) => if note(&app, &event) {
                        look(&app);
                    },
                    Err(RecvError::Closed) => return,
                    Err(RecvError::Lagged(_)) => {}
                },
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn farm() -> Farm {
        Farm {
            name: "Golem".into(),
            accounts: vec![1],
            place_id: Some(42),
            ..Farm::default()
        }
    }

    #[test]
    fn bad_farms_are_refused() {
        assert!(check(&farm()).is_ok());
        for change in [
            (|f| f.name = " ".into()) as fn(&mut Farm),
            |f| f.accounts.clear(),
            |f| f.per_server = Some(0),
            |f| f.hours = Some(rules::Hours { from: 5, to: 5 }),
            |f| f.servers = vec!["not a link!".into()],
            |f| {
                f.place_id = None;
                f.servers = vec!["abc123".into()];
            },
        ] {
            let mut f = farm();
            change(&mut f);
            assert!(check(&f).is_err(), "{f:?}");
        }
    }
}
