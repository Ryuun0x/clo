pub mod arrange;
pub mod games;
mod link;
pub mod links;
mod player;
mod win;

use std::{
    collections::HashMap,
    os::windows::io::AsRawHandle,
    path::PathBuf,
    process::Command,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tokio::sync::broadcast::error::RecvError;

use crate::app_core::{Bus, Core, Event, Level, RobloxWeb, Secret, WebError, unprotect};
use crate::modules::accounts::{self, Stored, stored_cookies};
use crate::modules::{desktop, performance};

const MODULE: &str = "launcher";
const SETTINGS: &str = "launch";
const STOPPING: &str = "stopping";
const WINDOW_TRIES: u32 = 10;
const WINDOW_GAP: Duration = Duration::from_secs(2);
const MAX_ARGS: usize = 12;
const OPEN: &str = "clients.open";
const MEMORY_WAIT: Duration = Duration::from_secs(5);
const RATE_LIMIT_WAITS: [u64; 3] = [60, 120, 180];
const JOIN_WAIT: Duration = Duration::from_secs(90);
const MISSES_TO_STOP: u32 = 3;
const SIGN_IN_TRIES: u32 = 5;
const STOPPED: &str = "launching was stopped";

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum NameWindows {
    #[default]
    Off,
    Alias,
    DisplayName,
    Username,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct LaunchSettings {
    pub delay_secs: u32,
    pub args: String,
    pub multi_instance: bool,
    pub protect_sign_in: bool,
    pub keep_main_out: bool,
    pub name_windows: NameWindows,
    pub close_grace_secs: u32,
    pub mute: bool,
}

impl Default for LaunchSettings {
    fn default() -> Self {
        Self {
            delay_secs: 15,
            args: String::new(),
            multi_instance: true,
            protect_sign_in: true,
            keep_main_out: true,
            name_windows: NameWindows::Off,
            close_grace_secs: 5,
            mute: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Stopping {
    pub panic_hotkey: Option<String>,
    pub close_all_at_ms: Option<u64>,
    pub shutdown_at_ms: Option<u64>,
}

pub fn launch_settings(core: &Core) -> LaunchSettings {
    core.store.setting(SETTINGS).unwrap_or_default()
}

fn stopping(core: &Core) -> Stopping {
    core.store.setting(STOPPING).unwrap_or_default()
}

fn extra_args(text: &str) -> Result<Vec<String>, String> {
    let words: Vec<String> = text.split_whitespace().map(str::to_owned).collect();
    if words.len() > MAX_ARGS {
        return Err(format!("Up to {MAX_ARGS} launch arguments"));
    }
    if let Some(bad) = words
        .iter()
        .find(|w| w.len() > 100 || w.contains(['"', '\'', '`']) || w.contains("roblox-player:"))
    {
        return Err(format!("{bad} can't be a launch argument"));
    }
    Ok(words)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[tauri::command]
pub fn launch_settings_get(core: State<'_, Core>) -> LaunchSettings {
    launch_settings(&core)
}

#[tauri::command]
pub fn launch_settings_set(
    core: State<'_, Core>,
    launcher: State<'_, Launcher>,
    settings: LaunchSettings,
) -> Result<(), String> {
    if settings.delay_secs > 120 {
        return Err("Launch delay is 0 to 120 seconds".into());
    }
    if settings.close_grace_secs > 60 {
        return Err("Close grace is 0 to 60 seconds".into());
    }
    extra_args(&settings.args)?;
    core.store
        .set_setting(SETTINGS, &settings)
        .map_err(|e| e.to_string())?;
    launcher.set_multi_instance(&core.bus, settings.multi_instance);
    launcher.update_sign_in_lock(&core.bus, settings.protect_sign_in);
    core.bus.publish(Event::SettingsChanged {
        area: SETTINGS.into(),
    });
    Ok(())
}

#[tauri::command]
pub fn stopping_get(core: State<'_, Core>) -> Stopping {
    let mut s = stopping(&core);
    let now = now_ms();
    s.close_all_at_ms = s.close_all_at_ms.filter(|at| *at > now);
    s.shutdown_at_ms = s.shutdown_at_ms.filter(|at| *at > now);
    s
}

#[tauri::command]
pub fn stopping_set(
    core: State<'_, Core>,
    launcher: State<'_, Launcher>,
    stopping: Stopping,
) -> Result<(), String> {
    let hotkey = match stopping.panic_hotkey.as_deref() {
        Some(text) => Some(desktop::parse_hotkey(text)?),
        None => None,
    };
    let now = now_ms();
    if [stopping.close_all_at_ms, stopping.shutdown_at_ms]
        .iter()
        .flatten()
        .any(|at| *at <= now)
    {
        return Err("Pick a time in the future".into());
    }
    let before = self::stopping(&core);
    if before.shutdown_at_ms != stopping.shutdown_at_ms {
        schedule_shutdown(stopping.shutdown_at_ms, now)?;
    }
    core.store
        .set_setting(STOPPING, &stopping)
        .map_err(|e| e.to_string())?;
    desktop::set_panic_hotkey(hotkey);
    launcher.close_generation.fetch_add(1, Ordering::Relaxed);
    if let Some(at) = stopping.close_all_at_ms {
        close_all_later(launcher.app.clone(), at);
    }
    core.bus.publish(Event::SettingsChanged {
        area: STOPPING.into(),
    });
    Ok(())
}

fn schedule_shutdown(at_ms: Option<u64>, now: u64) -> Result<(), String> {
    let _ = Command::new("shutdown.exe").arg("/a").output();
    let Some(at) = at_ms else {
        return Ok(());
    };
    let secs = (at - now) / 1000;
    let out = Command::new("shutdown.exe")
        .args([
            "/s",
            "/t",
            &secs.to_string(),
            "/c",
            "Clo: scheduled shutdown",
        ])
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(format!(
            "Windows refused the shutdown timer: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    Ok(())
}

fn close_all_later(app: AppHandle, at_ms: u64) {
    let generation = app
        .state::<Launcher>()
        .close_generation
        .load(Ordering::Relaxed);
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(at_ms.saturating_sub(now_ms()))).await;
        let launcher = app.state::<Launcher>();
        if launcher.close_generation.load(Ordering::Relaxed) != generation {
            return;
        }
        let core = app.state::<Core>();
        let closed = launcher.stop_everything(&core, true);
        core.bus.log(
            MODULE,
            Level::Info,
            format!("closed {closed} clients at the set time"),
        );
        let mut s = stopping(&core);
        s.close_all_at_ms = None;
        let _ = core.store.set_setting(STOPPING, &s);
    });
}

struct Client {
    account_id: i64,
    user_id: i64,
    name: String,
    display_name: String,
    process: win::Process,
    launched_at: u64,
    asked_to_close: bool,
    joined: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct Saved {
    pid: u32,
    started: u64,
    exe: String,
    account_id: i64,
    user_id: i64,
    name: String,
    display_name: String,
    launched_at: u64,
    target: link::Target,
}

#[derive(Clone)]
pub struct Destination {
    pub ids: Vec<i64>,
    pub place_id: Option<i64>,
    pub vip: Option<String>,
}

type Clients = Arc<Mutex<HashMap<u32, Client>>>;

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Running {
    pub pid: u32,
    pub account_id: i64,
    pub user_id: i64,
    pub launched_at: u64,
    pub joined: bool,
}

pub struct Launcher {
    app: AppHandle,
    job: Arc<win::ClientJob>,
    clients: Clients,
    targets: Mutex<HashMap<i64, (i64, link::Target)>>,
    singleton: Mutex<Option<win::Singleton>>,
    sign_in_lock: Mutex<Option<win::FileLock>>,
    close_generation: AtomicU64,
    waiting: Mutex<Vec<i64>>,
    gate: tokio::sync::Mutex<Pace>,
    shares: Mutex<HashMap<String, (i64, String)>>,
}

fn lock(clients: &Clients) -> MutexGuard<'_, HashMap<u32, Client>> {
    clients.lock().unwrap_or_else(|p| p.into_inner())
}

fn guard<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

const ROBLOX_OPEN: &str = "Roblox was opened outside Clo. Close every Roblox window (and its tray icon), then launch again so more than one can run";

fn shared_sign_in() -> [PathBuf; 2] {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("Roblox")
        .join("LocalStorage");
    ["RobloxCookies.dat", "appStorage.json"].map(|name| dir.join(name))
}

fn lock_sign_in(held: &mut Option<win::FileLock>, bus: &Bus) {
    let mut tries = 0;
    while held.is_none() {
        match win::FileLock::exclusive(&shared_sign_in()) {
            Ok(l) => *held = Some(l),
            Err(_) if tries < 10 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                bus.log(
                    MODULE,
                    Level::Warn,
                    format!("saved Roblox sign-in not locked: {e}"),
                );
                return;
            }
        }
    }
}

pub fn start(app: &AppHandle) -> std::io::Result<()> {
    let core = app.state::<Core>();
    let bus = core.bus.clone();
    let settings = launch_settings(&core);
    let job = Arc::new(win::ClientJob::new()?);
    let clients = Clients::default();
    spawn_exit_watch(job.clone(), clients.clone(), bus.clone());
    let launcher = Launcher {
        app: app.clone(),
        job,
        clients,
        targets: Mutex::default(),
        singleton: Mutex::default(),
        sign_in_lock: Mutex::default(),
        close_generation: AtomicU64::new(0),
        waiting: Mutex::default(),
        gate: tokio::sync::Mutex::default(),
        shares: Mutex::default(),
    };
    launcher.set_multi_instance(&bus, settings.multi_instance);
    app.manage(launcher);

    let stop = stopping(&core);
    if let Some(text) = stop.panic_hotkey.as_deref() {
        desktop::set_panic_hotkey(desktop::parse_hotkey(text).ok());
    }
    if let Some(at) = stop.close_all_at_ms.filter(|at| *at > now_ms()) {
        close_all_later(app.clone(), at);
    }

    let app = app.clone();
    let mut events = bus.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => on_event(&app, event),
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            }
        }
    });
    Ok(())
}

fn on_event(app: &AppHandle, event: Event) {
    let launcher = app.state::<Launcher>();
    let core = app.state::<Core>();
    match event {
        Event::ClientJoined {
            user_id, place_id, ..
        } => {
            for client in lock(&launcher.clients)
                .values_mut()
                .filter(|c| c.user_id == user_id)
            {
                client.joined = true;
            }
            if let (Some(place), Some((_, target))) =
                (place_id, guard(&launcher.targets).get_mut(&user_id))
                && *target == link::Target::App
            {
                *target = link::Target::Place(place);
            }
            name_windows(app, user_id);
            arrange::on_joined(app, user_id);
            arrange::show_tags(app);
        }
        Event::ClientLaunched { pid, user_id, .. } => {
            arrange::show_tags(app);
            let own = accounts::overrides::of_user(&core.store, user_id);
            if own.mute.unwrap_or(launch_settings(&core).mute) {
                tauri::async_runtime::spawn(async move {
                    for _ in 0..90 {
                        if desktop::audio::set_mute(pid, true) {
                            break;
                        }
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                });
            }
            launcher.update_sign_in_lock(&core.bus, launch_settings(&core).protect_sign_in);
        }
        Event::WindowMoved { pid } => arrange::on_moved(app, pid),
        Event::WindowMinimized { pid } if arrange::tiling(&core).shrink_away => {
            desktop::tiling::park_home(pid)
        }
        Event::ForegroundChanged {
            pid,
            left,
            clicked,
            over,
            touched,
        } => arrange::on_front(app, pid, left, (clicked, over, touched)),
        Event::ClientExited { .. } => {
            launcher.remember_open(&core);
            arrange::show_tags(app);
            launcher.update_sign_in_lock(&core.bus, launch_settings(&core).protect_sign_in);
        }
        Event::AccountAliased { .. } => {
            for client in launcher.clients() {
                name_windows(app, client.user_id);
            }
            arrange::show_tags(app);
        }
        Event::SettingsChanged { area } if area == arrange::KEY => arrange::show_tags(app),
        Event::PanicPressed => {
            let closed = launcher.stop_everything(&core, false);
            core.bus.log(
                MODULE,
                Level::Warn,
                format!("panic hotkey: closed {closed} clients"),
            );
        }
        _ => {}
    }
}

fn name_windows(app: &AppHandle, user_id: i64) {
    let core = app.state::<Core>();
    let mode = launch_settings(&core).name_windows;
    if mode == NameWindows::Off {
        return;
    }
    let alias = accounts::repo::alias_of_user(&core.store, user_id).unwrap_or_default();
    let launcher = app.state::<Launcher>();
    let named: Vec<(u32, String)> = lock(&launcher.clients)
        .iter()
        .filter(|(_, c)| c.user_id == user_id)
        .map(|(pid, c)| {
            let title = match mode {
                NameWindows::Alias if !alias.is_empty() => format!("{} ({alias})", c.name),
                NameWindows::DisplayName if !c.display_name.is_empty() => c.display_name.clone(),
                _ => c.name.clone(),
            };
            (*pid, format!("Roblox · {title}"))
        })
        .collect();
    tauri::async_runtime::spawn(async move {
        for (pid, title) in named {
            for _ in 0..WINDOW_TRIES {
                if desktop::window::set_title(pid, &title) {
                    break;
                }
                tokio::time::sleep(WINDOW_GAP).await;
            }
        }
    });
}

fn spawn_exit_watch(job: Arc<win::ClientJob>, clients: Clients, bus: Bus) {
    std::thread::Builder::new()
        .name("client-exits".into())
        .spawn(move || {
            loop {
                let (pid, abnormal) = match job.next() {
                    Ok(win::JobMessage::Exited { pid, abnormal }) => (pid, abnormal),
                    Ok(win::JobMessage::MemoryHigh { pid }) => {
                        if let Some(c) = lock(&clients).get(&pid) {
                            bus.publish(Event::ClientMemoryHigh {
                                user_id: c.user_id,
                                pid,
                            });
                        }
                        continue;
                    }
                    Ok(win::JobMessage::Other) => continue,
                    Err(e) => {
                        bus.log(
                            MODULE,
                            Level::Error,
                            format!("client exit watch stopped: {e}"),
                        );
                        return;
                    }
                };
                job.forget(pid);
                let Some(client) = lock(&clients).remove(&pid) else {
                    continue;
                };
                let code = client.process.exit_code();
                bus.publish(Event::ClientExited {
                    account_id: client.account_id,
                    user_id: client.user_id,
                    name: client.name,
                    pid,
                    code,
                    abnormal,
                    asked: client.asked_to_close,
                });
            }
        })
        .expect("spawn client-exits thread");
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchSummary {
    pub launched: usize,
    pub skipped: usize,
    pub stopped: usize,
    pub failed: Vec<String>,
}

#[derive(Default)]
struct Pace {
    last: Option<Instant>,
    slow: Duration,
    limited: Option<Instant>,
}

impl Pace {
    const FIRST: Duration = Duration::from_secs(40);
    const LONGEST: Duration = Duration::from_secs(300);
    const FORGET: Duration = Duration::from_secs(30 * 60);

    fn next(&self, now: Instant, usual: Duration) -> Instant {
        let slow = match self.limited {
            Some(at) if now.duration_since(at) < Self::FORGET => self.slow,
            _ => Duration::ZERO,
        };
        self.last.map_or(now, |last| last + usual.max(slow))
    }

    fn refused(&mut self, now: Instant) -> Duration {
        let recent = self
            .limited
            .is_some_and(|at| now.duration_since(at) < Self::FORGET);
        self.slow = if recent {
            (self.slow * 3 / 2).min(Self::LONGEST)
        } else {
            Self::FIRST
        };
        self.limited = Some(now);
        self.last = Some(now);
        self.slow
    }
}

#[derive(Debug, PartialEq)]
enum Joined {
    Yes,
    Limited,
    Closed,
    No(String),
}

async fn wait_for_join(
    events: &mut tokio::sync::broadcast::Receiver<Event>,
    user: i64,
    tracker: u64,
    wait: Duration,
) -> Joined {
    let seen = async {
        loop {
            match events.recv().await {
                Ok(Event::ClientJoined { user_id, .. }) if user_id == user => return Joined::Yes,
                Ok(Event::SignInLimited { tracker: t }) if t == tracker => return Joined::Limited,
                Ok(Event::ClientDisconnected { user_id, reason }) if user_id == user => {
                    return Joined::No(reason);
                }
                Ok(Event::ClientExited { user_id, asked, .. }) if user_id == user => {
                    return if asked {
                        Joined::Closed
                    } else {
                        Joined::No("closed before it got into the game".into())
                    };
                }
                Err(RecvError::Closed) => return Joined::Closed,
                _ => {}
            }
        }
    };
    tokio::time::timeout(wait, seen)
        .await
        .unwrap_or_else(|_| Joined::No(format!("not in the game after {} s", wait.as_secs())))
}

impl Launcher {
    fn open_elsewhere(&self, user_id: i64) -> bool {
        self.app
            .state::<crate::modules::watcher::Watcher>()
            .in_game(user_id)
    }

    fn running(&self, account_id: i64) -> bool {
        lock(&self.clients)
            .values()
            .any(|c| c.account_id == account_id)
    }

    fn set_multi_instance(&self, bus: &Bus, on: bool) {
        let mut singleton = guard(&self.singleton);
        if !on {
            *singleton = None;
            return;
        }
        if singleton.is_some() {
            return;
        }
        match win::Singleton::claim() {
            Ok(s) => *singleton = Some(s),
            Err(_) => bus.log(MODULE, Level::Warn, ROBLOX_OPEN),
        }
    }

    pub fn multi_instance_held(&self) -> bool {
        guard(&self.singleton).is_some()
    }

    fn update_sign_in_lock(&self, bus: &Bus, protect: bool) {
        let mut held = guard(&self.sign_in_lock);
        if protect && !lock(&self.clients).is_empty() {
            lock_sign_in(&mut held, bus);
        } else {
            *held = None;
        }
    }

    async fn launch_and_see(
        &self,
        core: &Core,
        account: &Stored,
        target: &link::Target,
    ) -> Result<Joined, String> {
        let mut pace = self.gate.lock().await;
        for _ in 0..SIGN_IN_TRIES {
            let usual = Duration::from_secs(launch_settings(core).delay_secs.into());
            let at = pace.next(Instant::now(), usual);
            while Instant::now() < at {
                if !self.is_waiting(account.id) {
                    return Err(STOPPED.into());
                }
                let left = at.saturating_duration_since(Instant::now());
                tokio::time::sleep(left.min(Duration::from_secs(1))).await;
            }
            let mut told = false;
            while crate::modules::performance::short_of_memory() {
                if !self.is_waiting(account.id) {
                    return Err(STOPPED.into());
                }
                if !told {
                    core.bus.log(
                        MODULE,
                        Level::Warn,
                        "Not enough free memory for another client. Close one to go on",
                    );
                    told = true;
                }
                tokio::time::sleep(MEMORY_WAIT).await;
            }
            let mut events = core.bus.subscribe();
            let tracker = self
                .launch_one(core, account, target, &mut pace.last)
                .await?;
            if *target == link::Target::App {
                return Ok(Joined::Yes);
            }
            match wait_for_join(&mut events, account.user_id, tracker, JOIN_WAIT).await {
                Joined::Limited => {
                    self.close_user(account.user_id);
                    let secs = pace.refused(Instant::now()).as_secs();
                    core.bus.log(
                        MODULE,
                        Level::Warn,
                        format!(
                            "{}: Roblox is limiting sign-ins, trying again in {secs} s",
                            account.name
                        ),
                    );
                }
                joined => return Ok(joined),
            }
        }
        Err("Roblox kept limiting sign-ins".into())
    }

    async fn launch_one(
        &self,
        core: &Core,
        account: &Stored,
        target: &link::Target,
        last: &mut Option<Instant>,
    ) -> Result<u64, String> {
        let exe = player::find().ok_or(
            "Roblox player not found. Install Roblox (or Bloxstrap / Fishstrap) and start it once",
        )?;
        let settings = launch_settings(core);
        self.set_multi_instance(&core.bus, settings.multi_instance);
        if settings.multi_instance && !self.multi_instance_held() {
            return Err(ROBLOX_OPEN.into());
        }
        if self.running(account.id) {
            return Err("already running".into());
        }
        let args = extra_args(&settings.args)?;
        let cookie = unprotect(&account.blob).map_err(|e| format!("can't decrypt cookie ({e})"))?;
        let proxy = crate::modules::proxies::proxy_url(&core.store, account.proxy_id)?;
        let web = core.web.via(proxy.as_ref()).map_err(|e| e.to_string())?;
        let mut waits = RATE_LIMIT_WAITS.iter();
        let ticket = loop {
            if !self.is_waiting(account.id) {
                return Err(STOPPED.into());
            }
            match (web.auth_ticket(&cookie).await, waits.next()) {
                (Ok(ticket), _) => break ticket,
                (Err(WebError::RateLimited(_)), Some(secs)) => {
                    core.bus.log(
                        MODULE,
                        Level::Warn,
                        format!("Roblox is rate limiting launches; waiting {secs} s"),
                    );
                    tokio::time::sleep(Duration::from_secs(*secs)).await;
                }
                (Err(e), _) => {
                    if matches!(e, WebError::Unauthorized) {
                        accounts::mark_signed_out(core, account);
                    }
                    *last = Some(Instant::now());
                    return Err(e.to_string());
                }
            }
        };
        *last = Some(Instant::now());
        if !self.is_waiting(account.id) {
            return Err(STOPPED.into());
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        let tracker = now.as_micros() as u64 % 100_000_000_000;
        let uri = link::launch_uri(ticket.expose(), now.as_millis(), tracker, target);
        let full =
            crate::modules::accounts::full_quality_users(&core.store).contains(&account.user_id);
        performance::before_launch(core, &exe, account.id, account.user_id, full);
        let mut held = guard(&self.sign_in_lock);
        if settings.protect_sign_in {
            lock_sign_in(&mut held, &core.bus);
        }
        let child = Command::new(&exe)
            .arg(uri)
            .args(&args)
            .spawn()
            .map_err(|e| {
                if lock(&self.clients).is_empty() {
                    *held = None;
                }
                e.to_string()
            })?;
        let pid = child.id();
        if let Err(e) = self.job.assign(pid, child.as_raw_handle()) {
            core.bus.log(
                MODULE,
                Level::Warn,
                format!("{}: exit tracking off ({e})", account.name),
            );
        }
        guard(&self.targets).insert(account.user_id, (account.id, target.clone()));
        lock(&self.clients).insert(
            pid,
            Client {
                account_id: account.id,
                user_id: account.user_id,
                name: account.name.clone(),
                display_name: account.display_name.clone(),
                process: child.into(),
                launched_at: now_ms(),
                asked_to_close: false,
                joined: false,
            },
        );
        self.remember_open(core);
        core.bus.publish(Event::ClientLaunched {
            account_id: account.id,
            user_id: account.user_id,
            name: account.name.clone(),
            pid,
        });
        Ok(tracker)
    }

    fn remember_open(&self, core: &Core) {
        let targets = guard(&self.targets).clone();
        let open: Vec<Saved> = lock(&self.clients)
            .iter()
            .filter_map(|(pid, c)| {
                Some(Saved {
                    pid: *pid,
                    started: c.process.started()?,
                    exe: c.process.exe_name()?,
                    account_id: c.account_id,
                    user_id: c.user_id,
                    name: c.name.clone(),
                    display_name: c.display_name.clone(),
                    launched_at: c.launched_at,
                    target: targets.get(&c.user_id)?.1.clone(),
                })
            })
            .collect();
        if let Err(e) = core.store.set_setting(OPEN, &open) {
            core.bus
                .log(MODULE, Level::Warn, format!("open clients not saved: {e}"));
        }
    }

    pub fn waiting(&self) -> Vec<i64> {
        guard(&self.waiting).clone()
    }

    fn close_loading(&self, core: &Core) -> usize {
        let loading: Vec<i64> = self
            .clients()
            .iter()
            .filter(|c| !c.joined && !self.in_app(c.user_id))
            .map(|c| c.account_id)
            .collect();
        if loading.is_empty() {
            return 0;
        }
        self.close(core, &loading, false)
    }

    pub fn cancel(&self, core: &Core) -> usize {
        let queued = self.stop_waiting(core, None);
        queued.max(self.close_loading(core))
    }

    pub fn stop_waiting(&self, core: &Core, ids: Option<&[i64]>) -> usize {
        let stopped: Vec<i64> = guard(&self.waiting)
            .extract_if(.., |id| ids.is_none_or(|ids| ids.contains(id)))
            .collect();
        let count = stopped.len();
        if count > 0 {
            core.bus.publish(Event::ClientsStopped {
                account_ids: stopped,
            });
        }
        count
    }

    fn stop_everything(&self, core: &Core, graceful: bool) -> usize {
        self.stop_waiting(core, None);
        let closed = self.close(core, &self.launched_accounts(), graceful);
        core.bus.publish(Event::ClientsStopped {
            account_ids: accounts::repo::list(&core.store)
                .unwrap_or_default()
                .iter()
                .map(|a| a.id)
                .collect(),
        });
        closed
    }

    pub fn has_pid(&self, pid: u32) -> bool {
        lock(&self.clients).contains_key(&pid)
    }

    pub fn clients(&self) -> Vec<Running> {
        lock(&self.clients)
            .iter()
            .map(|(pid, c)| Running {
                pid: *pid,
                account_id: c.account_id,
                user_id: c.user_id,
                launched_at: c.launched_at,
                joined: c.joined,
            })
            .collect()
    }

    fn launched_accounts(&self) -> Vec<i64> {
        guard(&self.targets).values().map(|(id, _)| *id).collect()
    }

    fn account_ids(&self) -> Vec<i64> {
        lock(&self.clients).values().map(|c| c.account_id).collect()
    }

    pub fn cpu_cap(&self, pid: u32, percent: Option<u32>) -> std::io::Result<()> {
        self.job.cpu_cap(pid, percent)
    }

    pub fn in_game(&self, pid: u32) -> bool {
        lock(&self.clients).get(&pid).is_some_and(|c| c.joined)
    }

    pub fn memory_alert(&self, pid: u32, bytes: Option<u64>) -> std::io::Result<()> {
        self.job.memory_alert(pid, bytes)
    }

    pub fn in_app(&self, user_id: i64) -> bool {
        guard(&self.targets)
            .get(&user_id)
            .is_some_and(|(_, t)| *t == link::Target::App)
    }

    pub fn launched_here(&self, user_id: i64) -> bool {
        guard(&self.targets).contains_key(&user_id)
    }

    pub async fn relaunch(&self, core: &Core, user_id: i64) -> Result<(), String> {
        let (account_id, target) = guard(&self.targets)
            .get(&user_id)
            .cloned()
            .ok_or("this account wasn't launched by Clo")?;
        if self.running(account_id) {
            return Err("the old client is still closing".into());
        }
        let account = stored_cookies(&core.store, &[account_id])
            .map_err(|e| e.to_string())?
            .pop()
            .ok_or("the account was removed")?;
        {
            let mut waiting = guard(&self.waiting);
            if waiting.contains(&account_id) {
                return Ok(());
            }
            waiting.push(account_id);
        }
        self.tell_queue(core);
        let result = self.launch_and_see(core, &account, &target).await;
        self.leave_queue(core, account_id);
        match result {
            Err(e) if e != STOPPED => Err(e),
            _ => Ok(()),
        }
    }

    fn is_waiting(&self, account_id: i64) -> bool {
        guard(&self.waiting).contains(&account_id)
    }

    fn tell_queue(&self, core: &Core) {
        let count = guard(&self.waiting).len();
        core.bus.publish(Event::ClientsQueued { count });
    }

    fn leave_queue(&self, core: &Core, account_id: i64) {
        guard(&self.waiting).retain(|id| *id != account_id);
        self.tell_queue(core);
    }

    pub fn lift_cpu_caps(&self) {
        for pid in lock(&self.clients).keys() {
            let _ = self.job.cpu_cap(*pid, None);
        }
    }

    pub fn close_user(&self, user_id: i64) {
        for client in lock(&self.clients)
            .values_mut()
            .filter(|c| c.user_id == user_id)
        {
            client.asked_to_close = true;
            client.process.kill();
        }
    }

    pub fn close(&self, core: &Core, ids: &[i64], graceful: bool) -> usize {
        let grace = launch_settings(core).close_grace_secs;
        self.stop_waiting(core, Some(ids));
        let mut user_ids = Vec::new();
        let mut pids = Vec::new();
        for (pid, c) in lock(&self.clients)
            .iter_mut()
            .filter(|(_, c)| ids.contains(&c.account_id))
        {
            user_ids.push(c.user_id);
            c.asked_to_close = true;
            if graceful && grace > 0 && desktop::window::ask_to_close(*pid) {
                pids.push(*pid);
            } else {
                c.process.kill();
            }
        }
        let closed = user_ids.len();
        for (user_id, (account_id, _)) in guard(&self.targets).iter() {
            if ids.contains(account_id) && !user_ids.contains(user_id) {
                user_ids.push(*user_id);
            }
        }
        core.bus.publish(Event::ClientsClosed { user_ids });
        if !pids.is_empty() {
            let clients = self.clients.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_secs(grace.into())).await;
                for pid in pids {
                    if let Some(c) = lock(&clients).get_mut(&pid) {
                        c.process.kill();
                    }
                }
            });
        }
        closed
    }
}

#[tauri::command]
pub async fn launcher_launch(
    core: State<'_, Core>,
    launcher: State<'_, Launcher>,
    ids: Vec<i64>,
    place_id: Option<i64>,
    job_id: Option<String>,
    vip: Option<String>,
) -> Result<LaunchSummary, String> {
    let bus = core.bus.clone();
    launch_all(core, launcher, ids, place_id, job_id, vip)
        .await
        .inspect_err(|e| bus.log(MODULE, Level::Warn, format!("launch: {e}")))
}

pub async fn launch_into(
    app: &AppHandle,
    destinations: Vec<Destination>,
) -> Result<LaunchSummary, String> {
    let core = app.state::<Core>();
    let launcher = app.state::<Launcher>();
    let mut plan = HashMap::new();
    let mut bad_links = Vec::new();
    for d in destinations {
        match resolve_target(&core, &launcher, &d.ids, d.place_id, None, d.vip).await {
            Ok(target) => plan.extend(d.ids.into_iter().map(|id| (id, target.clone()))),
            Err(e) => bad_links.push(e),
        }
    }
    let mut summary = launch_plan(&core, &launcher, plan).await?;
    summary.failed.extend(bad_links);
    Ok(summary)
}

pub fn check_destination(place_id: Option<i64>, vip: Option<&str>) -> Result<(), String> {
    if let Some(name) = vip.and_then(link::player) {
        return name.map(|_| ());
    }
    match vip.and_then(link::share_code) {
        Some(code) => code.map(|_| ()),
        None => link::target(place_id, None, vip).map(|_| ()),
    }
}

pub fn adopt(app: &AppHandle) {
    let core = app.state::<Core>();
    let launcher = app.state::<Launcher>();
    let saved: Vec<Saved> = core.store.setting(OPEN).unwrap_or_default();
    let mut back = 0;
    for s in saved {
        let Some(process) = win::Process::reopen(s.pid, s.started, &s.exe) else {
            continue;
        };
        if let Err(e) = launcher.job.assign(s.pid, process.raw()) {
            core.bus.log(
                MODULE,
                Level::Warn,
                format!("{}: still open, but can't be watched ({e})", s.name),
            );
            continue;
        }
        launcher.job.never_cap(s.pid);
        guard(&launcher.targets).insert(s.user_id, (s.account_id, s.target));
        lock(&launcher.clients).insert(
            s.pid,
            Client {
                account_id: s.account_id,
                user_id: s.user_id,
                name: s.name.clone(),
                display_name: s.display_name,
                process,
                launched_at: s.launched_at,
                asked_to_close: false,
                joined: true,
            },
        );
        core.bus.publish(Event::ClientLaunched {
            account_id: s.account_id,
            user_id: s.user_id,
            name: s.name,
            pid: s.pid,
        });
        back += 1;
    }
    launcher.remember_open(&core);
    if back > 0 {
        arrange::on_adopted(app);
        core.bus.log(
            MODULE,
            Level::Info,
            format!("took back {back} clients that were still open"),
        );
    }
}

pub fn describe(r: &LaunchSummary) -> String {
    let mut parts = vec![format!("Launched {}", r.launched)];
    if r.stopped > 0 {
        parts.push(format!("{} stopped", r.stopped));
    }
    if r.skipped > 0 {
        parts.push(format!("{} already running", r.skipped));
    }
    if !r.failed.is_empty() {
        parts.push(format!(
            "{} failed: {}",
            r.failed.len(),
            r.failed.join("; ")
        ));
    }
    parts.join(", ")
}

async fn resolve_target(
    core: &Core,
    launcher: &Launcher,
    ids: &[i64],
    place_id: Option<i64>,
    job_id: Option<&str>,
    vip: Option<String>,
) -> Result<link::Target, String> {
    if let Some(name) = vip.as_deref().and_then(link::player) {
        return follow(core, ids, name?).await;
    }
    let (place_id, vip) = match vip.as_deref().and_then(link::share_code) {
        Some(code) => {
            let code = code?;
            let known = guard(&launcher.shares).get(&code).cloned();
            let (place, link_code) = match known {
                Some(found) => found,
                None => {
                    let found = resolve_share(core, ids, &code).await?;
                    guard(&launcher.shares).insert(code, found.clone());
                    found
                }
            };
            (Some(place), Some(link_code))
        }
        None => (place_id, vip),
    };
    link::target(place_id, job_id, vip.as_deref())
}

async fn launch_all(
    core: State<'_, Core>,
    launcher: State<'_, Launcher>,
    ids: Vec<i64>,
    place_id: Option<i64>,
    job_id: Option<String>,
    vip: Option<String>,
) -> Result<LaunchSummary, String> {
    let target = resolve_target(&core, &launcher, &ids, place_id, job_id.as_deref(), vip).await?;
    let plan = ids.iter().map(|&id| (id, target.clone())).collect();
    launch_plan(&core, &launcher, plan).await
}

#[tauri::command]
pub async fn launcher_launch_servers(
    core: State<'_, Core>,
    launcher: State<'_, Launcher>,
    place_id: i64,
    plan: Vec<(i64, String)>,
) -> Result<LaunchSummary, String> {
    let plan = plan
        .into_iter()
        .map(|(id, job)| link::target(Some(place_id), Some(&job), None).map(|t| (id, t)))
        .collect::<Result<HashMap<_, _>, _>>()?;
    launch_plan(&core, &launcher, plan)
        .await
        .inspect_err(|e| core.bus.log(MODULE, Level::Warn, format!("launch: {e}")))
}

async fn launch_plan(
    core: &Core,
    launcher: &Launcher,
    plan: HashMap<i64, link::Target>,
) -> Result<LaunchSummary, String> {
    player::find().ok_or(
        "Roblox player not found. Install Roblox (or Bloxstrap / Fishstrap) and start it once",
    )?;
    let settings = launch_settings(core);
    extra_args(&settings.args)?;
    let mut summary = LaunchSummary::default();
    let ids: Vec<i64> = plan.keys().copied().collect();
    let accounts = stored_cookies(&core.store, &ids).map_err(|e| e.to_string())?;
    let mut mine = Vec::new();
    {
        let mut waiting = guard(&launcher.waiting);
        for a in &accounts {
            if !waiting.contains(&a.id) {
                waiting.push(a.id);
                mine.push(a.id);
            }
        }
    }
    launcher.tell_queue(core);
    let mut place = None;
    let mut misses = 0;
    for account in accounts {
        let Some(target) = plan.get(&account.id).filter(|_| mine.contains(&account.id)) else {
            summary.skipped += 1;
            continue;
        };
        if misses >= MISSES_TO_STOP {
            let left = {
                let mut waiting = guard(&launcher.waiting);
                let before = waiting.len();
                waiting.retain(|id| !mine.contains(id));
                before - waiting.len()
            };
            let text = format!(
                "stopped with {left} left: {misses} accounts in a row didn't get into the game"
            );
            core.bus.log(MODULE, Level::Warn, text.clone());
            summary.failed.push(text);
            break;
        }
        if !guard(&launcher.waiting).contains(&account.id) {
            summary.stopped += 1;
            continue;
        }
        if launcher.running(account.id) || launcher.open_elsewhere(account.user_id) {
            guard(&launcher.waiting).retain(|id| *id != account.id);
            summary.skipped += 1;
            continue;
        }
        let name = account.name.clone();
        let account_id = account.id;
        let result = launcher.launch_and_see(core, &account, target).await;
        launcher.leave_queue(core, account_id);
        match result {
            Ok(joined) => {
                match joined {
                    Joined::Yes => {
                        misses = 0;
                        summary.launched += 1;
                    }
                    Joined::Closed | Joined::Limited => summary.stopped += 1,
                    Joined::No(why) => {
                        misses += 1;
                        core.bus.log(MODULE, Level::Warn, format!("{name}: {why}"));
                        summary.failed.push(format!("{name}: {why}"));
                    }
                }
                place = place.or(target.place());
            }
            Err(e) if e == STOPPED => summary.stopped += 1,
            Err(e) => {
                if e != WebError::Unauthorized.to_string() {
                    misses += 1;
                }
                core.bus.log(MODULE, Level::Warn, format!("{name}: {e}"));
                summary.failed.push(format!("{name}: {e}"));
            }
        }
    }
    if let Some(place) = place {
        games::remember(&launcher.app, place);
    }
    Ok(summary)
}

fn ask_as(core: &Core, ids: &[i64]) -> Result<(RobloxWeb, Secret), String> {
    let account = stored_cookies(&core.store, ids)
        .map_err(|e| e.to_string())?
        .into_iter()
        .next()
        .ok_or("Select an account first")?;
    let cookie = unprotect(&account.blob).map_err(|e| format!("can't decrypt cookie ({e})"))?;
    let proxy = crate::modules::proxies::proxy_url(&core.store, account.proxy_id)?;
    let web = core.web.via(proxy.as_ref()).map_err(|e| e.to_string())?;
    Ok((web, cookie))
}

async fn follow(core: &Core, ids: &[i64], name: &str) -> Result<link::Target, String> {
    let (web, cookie) = ask_as(core, ids)?;
    let user_id = web.user_id(name).await.map_err(|e| e.to_string())?;
    let server = web.server_of(&cookie, user_id).await;
    match server.map_err(|e| e.to_string())? {
        Some((place, job)) => link::target(Some(place), Some(&job), None),
        None => Err(format!(
            "@{name} isn't in a game, or doesn't let your accounts join"
        )),
    }
}

async fn resolve_share(core: &Core, ids: &[i64], code: &str) -> Result<(i64, String), String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Resolved {
        private_server_invite_data: Option<Invite>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Invite {
        place_id: Option<i64>,
        link_code: Option<String>,
        status: Option<String>,
    }
    let (web, cookie) = ask_as(core, ids)?;
    let resolved: Resolved = web
        .post(
            "https://apis.roblox.com/sharelinks/v1/resolve-link",
            Some(&cookie),
            &serde_json::json!({ "linkId": code, "linkType": "Server" }),
        )
        .await
        .map_err(|e| format!("Roblox couldn't read that share link: {e}"))?;
    let invite = resolved
        .private_server_invite_data
        .ok_or("Roblox returned no server for that share link")?;
    match (invite.place_id, invite.link_code) {
        (Some(place), Some(link_code)) if place > 0 && !link_code.is_empty() => {
            Ok((place, link_code))
        }
        _ => Err(format!(
            "That share link can't be joined ({})",
            invite.status.unwrap_or_else(|| "no server".into())
        )),
    }
}

#[tauri::command]
pub fn launcher_waiting(launcher: State<'_, Launcher>) -> Vec<i64> {
    launcher.waiting()
}

#[tauri::command]
pub fn launcher_running(launcher: State<'_, Launcher>) -> Vec<i64> {
    launcher.account_ids()
}

#[tauri::command(async)]
pub fn launcher_mute(launcher: State<'_, Launcher>, ids: Vec<i64>, mute: bool) -> usize {
    launcher
        .clients()
        .iter()
        .filter(|c| ids.contains(&c.account_id))
        .filter(|c| desktop::audio::set_mute(c.pid, mute))
        .count()
}

#[tauri::command(async)]
pub fn launcher_muted(launcher: State<'_, Launcher>) -> Vec<i64> {
    launcher
        .clients()
        .iter()
        .filter(|c| desktop::audio::muted(c.pid) == Some(true))
        .map(|c| c.account_id)
        .collect()
}

#[tauri::command(async)]
pub fn launcher_close(
    core: State<'_, Core>,
    launcher: State<'_, Launcher>,
    ids: Vec<i64>,
) -> usize {
    launcher.close(&core, &ids, true)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LaunchStatus {
    multi_instance: bool,
    clients: usize,
    player: Option<String>,
}

#[tauri::command]
pub fn launcher_status(launcher: State<'_, Launcher>) -> LaunchStatus {
    LaunchStatus {
        multi_instance: launcher.multi_instance_held(),
        clients: lock(&launcher.clients).len(),
        player: player::find().and_then(|p| {
            p.parent()
                .and_then(|d| d.file_name())
                .map(|n| n.to_string_lossy().into_owned())
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_arguments_are_plain_words() {
        assert_eq!(
            extra_args("  --a  b:c "),
            Ok(vec!["--a".to_owned(), "b:c".to_owned()])
        );
        assert!(extra_args("\"x").is_err());
        assert!(extra_args("roblox-player:1+x").is_err());
        assert!(extra_args(&"a ".repeat(13)).is_err());
        assert_eq!(extra_args(""), Ok(vec![]));
    }

    #[test]
    fn a_running_client_is_found_again_only_if_it_is_the_same_one() {
        let child = Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let first = win::Process::from(child);
        let started = first.started().unwrap();
        assert_eq!(first.exe_name().unwrap().to_lowercase(), "ping.exe");
        let old_job = win::ClientJob::new().unwrap();
        old_job.assign(pid, first.raw()).unwrap();
        drop(old_job);
        assert!(win::Process::reopen(pid, started + 1, "ping.exe").is_none());
        assert!(win::Process::reopen(pid, started, "RobloxPlayerBeta.exe").is_none());
        let again = win::Process::reopen(pid, started, "PING.EXE").unwrap();
        let job = win::ClientJob::new().unwrap();
        job.assign(pid, again.raw()).unwrap();
        job.cpu_cap(pid, Some(20)).unwrap();
        again.kill();
        while !matches!(job.next().unwrap(), win::JobMessage::Exited { pid: p, .. } if p == pid) {}
        assert_eq!(first.exit_code(), Some(1));
        assert!(win::Process::reopen(pid, started, "ping.exe").is_none());
    }

    #[test]
    fn launches_slow_down_after_a_refused_sign_in_and_recover() {
        let (now, usual) = (Instant::now(), Duration::from_secs(15));
        let mut pace = Pace::default();
        assert_eq!(pace.next(now, usual), now);
        pace.last = Some(now);
        assert_eq!(pace.next(now, usual), now + usual);
        assert_eq!(pace.refused(now).as_secs(), 40);
        assert_eq!(pace.next(now, usual).duration_since(now).as_secs(), 40);
        assert_eq!(pace.refused(now).as_secs(), 60);
        for _ in 0..9 {
            pace.refused(now);
        }
        assert_eq!(pace.slow, Pace::LONGEST);
        let later = now + Pace::FORGET;
        pace.last = Some(later);
        assert_eq!(pace.next(later, usual), later + usual);
    }

    #[test]
    fn a_launch_counts_only_once_the_account_is_in_the_game() {
        let see = |sent: Vec<Event>| {
            tauri::async_runtime::block_on(async {
                let bus = Bus::default();
                let mut events = bus.subscribe();
                sent.into_iter().for_each(|e| bus.publish(e));
                wait_for_join(&mut events, 1, 77, Duration::from_millis(50)).await
            })
        };
        let joined = |user_id| Event::ClientJoined {
            user_id,
            place_id: None,
            job_id: None,
        };
        let exited = |asked| Event::ClientExited {
            account_id: 1,
            user_id: 1,
            name: String::new(),
            pid: 1,
            code: None,
            abnormal: false,
            asked,
        };
        assert_eq!(see(vec![joined(2), joined(1)]), Joined::Yes);
        assert_eq!(see(vec![exited(true)]), Joined::Closed);
        assert!(matches!(see(vec![exited(false)]), Joined::No(_)));
        assert!(matches!(see(vec![joined(2)]), Joined::No(_)));
        let limited = |tracker| Event::SignInLimited { tracker };
        assert_eq!(see(vec![limited(5), limited(77)]), Joined::Limited);
        assert_eq!(see(vec![limited(5), joined(1)]), Joined::Yes);
    }

    #[test]
    fn only_a_close_from_clo_counts_as_asked() {
        let job = Arc::new(win::ClientJob::new().unwrap());
        let clients = Clients::default();
        let bus = Bus::default();
        let mut events = bus.subscribe();
        for user_id in [1, 2] {
            let child = Command::new("ping")
                .args(["-n", "30", "127.0.0.1"])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            let pid = child.id();
            job.assign(pid, child.as_raw_handle()).unwrap();
            lock(&clients).insert(
                pid,
                Client {
                    account_id: user_id,
                    user_id,
                    name: String::new(),
                    display_name: String::new(),
                    process: child.into(),
                    launched_at: 0,
                    asked_to_close: user_id == 2,
                    joined: false,
                },
            );
        }
        spawn_exit_watch(job, clients.clone(), bus);
        for client in lock(&clients).values() {
            client.process.kill();
        }
        let mut seen = HashMap::new();
        while seen.len() < 2 {
            if let Event::ClientExited {
                user_id,
                asked,
                abnormal,
                ..
            } = events.blocking_recv().unwrap()
            {
                seen.insert(user_id, (asked, abnormal));
            }
        }
        assert_eq!(
            seen,
            HashMap::from([(1, (false, false)), (2, (true, false))])
        );
    }
}
