mod anti_afk;
mod fflags;
mod game_settings;
mod governor;
mod process;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tokio::{
    sync::broadcast::error::RecvError,
    time::{Instant, sleep_until},
};

use crate::app_core::{Core, Event, Level};
use crate::modules::accounts::overrides::{self, NO_LIMIT, Overrides};
use crate::modules::{accounts, bridge::HubSettings, desktop, launcher::Launcher, relauncher};

const MODULE: &str = "performance";
const KEY: &str = "performance";
pub(crate) const FPS_CAPS: [u32; 8] = [5, 10, 15, 20, 30, 60, 144, 240];
pub(crate) const CPU_LIMITS: [u32; 4] = [50, 25, 10, 5];
const MSAA: [u32; 4] = [0, 1, 2, 4];
const MEMORY_MB: std::ops::RangeInclusive<u32> = 500..=16000;
const PC_MEMORY: std::ops::RangeInclusive<u32> = 50..=98;
const LAUNCH_NEEDS: u64 = 6 << 30;
const PC_MEMORY_EVERY: Duration = Duration::from_secs(15);
const PC_MEMORY_PAUSE: Duration = Duration::from_secs(60);
const TRIM_LOOK: Duration = Duration::from_secs(10);
const FARM_ANTI_AFK: u32 = 9;
const WINDOW_TRIES: u32 = 10;
const WINDOW_GAP: Duration = Duration::from_secs(2);
const MB: u64 = 1024 * 1024;

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Priority {
    #[default]
    Normal,
    BelowNormal,
    Idle,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Preset {
    #[default]
    Custom,
    Balanced,
    Farm,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RenderMode {
    #[default]
    Default,
    D3d11,
    Vulkan,
    OpenGl,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Lighter {
    pub enabled: bool,
    pub msaa: Option<u32>,
    pub texture: Option<u32>,
    pub render_mode: RenderMode,
    pub gray_sky: bool,
    pub no_grass: bool,
    pub lowest_render: bool,
    pub pause_lighting: bool,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum TunerMode {
    #[default]
    Off,
    Watch,
    Auto,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Aim {
    Strict,
    #[default]
    Balanced,
    Relaxed,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Tuner {
    pub mode: TunerMode,
    pub aim: Aim,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Adaptive {
    pub enabled: bool,
    pub cpu_limit: Option<u32>,
    pub efficiency: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct GameRule {
    pub place_id: i64,
    pub name: String,
    pub fps_cap: Option<u32>,
    pub hide_3d: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Perf {
    pub preset: Preset,
    pub farm: bool,
    pub fps_cap: Option<u32>,
    pub lowest_graphics: bool,
    pub priority: Priority,
    pub efficiency: bool,
    pub hide_3d: bool,
    pub give_way: bool,
    pub smart_trim: bool,
    pub lighter: Lighter,
    pub custom_flags: String,
    pub start_tiny: bool,
    pub tuner: Tuner,
    pub adaptive: Adaptive,
    pub fair_cpu_cap: bool,
    pub load_shield: bool,
    pub spread_cores: bool,
    pub throttle_mb: Option<u32>,
    pub restart_mb: Option<u32>,
    pub pc_memory_pct: Option<u32>,
    pub frame_timing: bool,
    pub game_rules: Vec<GameRule>,
}

fn validate(perf: &Perf) -> Result<(), String> {
    let fps_ok = |fps: &Option<u32>| fps.is_none_or(|f| FPS_CAPS.contains(&f));
    if !fps_ok(&perf.fps_cap) || !perf.game_rules.iter().all(|r| fps_ok(&r.fps_cap)) {
        return Err("Pick one of the FPS caps shown".into());
    }
    if perf
        .adaptive
        .cpu_limit
        .is_some_and(|c| !CPU_LIMITS.contains(&c))
    {
        return Err("Pick one of the CPU limits shown".into());
    }
    if perf.lighter.msaa.is_some_and(|m| !MSAA.contains(&m))
        || perf.lighter.texture.is_some_and(|t| t > 3)
    {
        return Err("Pick one of the anti-aliasing and texture options shown".into());
    }
    if [perf.throttle_mb, perf.restart_mb]
        .iter()
        .flatten()
        .any(|mb| !MEMORY_MB.contains(mb))
    {
        return Err("Memory limits are 500 to 16000 MB".into());
    }
    if perf.pc_memory_pct.is_some_and(|p| !PC_MEMORY.contains(&p)) {
        return Err("PC memory limit is 50 to 98%".into());
    }
    if perf.game_rules.iter().any(|r| r.place_id <= 0) {
        return Err("Each game rule needs a Place ID".into());
    }
    fflags::parse(&perf.custom_flags)?;
    Ok(())
}

fn tuned(mut perf: Perf) -> Perf {
    let preset = if perf.farm { Preset::Farm } else { perf.preset };
    let (fps, cpu, texture) = match preset {
        Preset::Custom => return perf,
        Preset::Balanced => (30, 50, 1),
        Preset::Farm => (10, 25, 0),
    };
    let at_most = |own: Option<u32>, limit: u32| Some(own.map_or(limit, |v| v.min(limit)));
    perf.fps_cap = at_most(perf.fps_cap, fps);
    perf.lowest_graphics = true;
    perf.give_way = true;
    perf.smart_trim = true;
    if perf.priority == Priority::Normal {
        perf.priority = Priority::BelowNormal;
    }
    perf.adaptive.enabled = true;
    perf.adaptive.efficiency = true;
    perf.adaptive.cpu_limit = at_most(perf.adaptive.cpu_limit, cpu);
    perf.lighter.enabled = true;
    perf.lighter.texture = at_most(perf.lighter.texture, texture);
    if preset == Preset::Farm {
        perf.hide_3d = true;
        perf.start_tiny = true;
        perf.fair_cpu_cap = true;
        perf.lighter.no_grass = true;
        perf.lighter.msaa = Some(1);
        perf.lighter.lowest_render = true;
    }
    perf
}

fn with_overrides(mut perf: Perf, own: &Overrides) -> Perf {
    if let Some(fps) = own.fps_cap {
        perf.fps_cap = (fps != NO_LIMIT).then_some(fps);
    }
    perf.lowest_graphics = own.lowest_graphics.unwrap_or(perf.lowest_graphics);
    perf.hide_3d = own.hide_3d.unwrap_or(perf.hide_3d);
    perf.start_tiny = own.start_tiny.unwrap_or(perf.start_tiny);
    perf
}

fn load(core: &Core) -> Perf {
    tuned(saved(core))
}

fn saved(core: &Core) -> Perf {
    core.store.setting(KEY).unwrap_or_else(|e| {
        core.bus.log(
            MODULE,
            Level::Warn,
            format!("settings unreadable, using defaults: {e}"),
        );
        Perf::default()
    })
}

fn account_flags_key(id: i64) -> String {
    format!("fflags.account.{id}")
}

fn account_flags(core: &Core, id: i64) -> String {
    core.store
        .setting::<String>(&account_flags_key(id))
        .unwrap_or_default()
}

fn is_farm(perf: &Perf) -> bool {
    perf.farm || perf.preset == Preset::Farm
}

fn anti_afk(own: Option<u32>, farm: bool) -> Option<u32> {
    if farm {
        Some(own.map_or(FARM_ANTI_AFK, |m| m.min(FARM_ANTI_AFK)))
    } else {
        own
    }
}

fn anti_afk_min(core: &Core) -> Option<u32> {
    anti_afk(
        relauncher::recovery(core).anti_afk_min,
        is_farm(&saved(core)),
    )
}

pub fn hub_settings(core: &Core, user_id: Option<i64>, place_id: Option<i64>) -> HubSettings {
    let perf = load(core);
    let measure = perf.frame_timing || perf.tuner.mode != TunerMode::Off;
    let anti_afk_min = anti_afk_min(core);
    if !user_id.is_some_and(|u| accounts::limited_users(&core.store).contains(&u)) {
        return HubSettings {
            render3d: true,
            fps_cap: None,
            anti_afk_min,
            measure,
        };
    }
    let own = user_id.map_or_else(Overrides::default, |u| overrides::of_user(&core.store, u));
    let rule = place_id.and_then(|p| perf.game_rules.iter().find(|r| r.place_id == p));
    HubSettings {
        render3d: !own
            .hide_3d
            .unwrap_or(rule.map_or(perf.hide_3d, |r| r.hide_3d)),
        fps_cap: match own.fps_cap {
            Some(fps) => (fps != NO_LIMIT).then_some(fps),
            None => rule.and_then(|r| r.fps_cap).or(perf.fps_cap),
        },
        anti_afk_min,
        measure,
    }
}

fn roblox_dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("Roblox")
}

fn has_own_flags(exe: &Path) -> bool {
    exe.components().any(|c| {
        ["Fishstrap", "Bloxstrap"]
            .iter()
            .any(|app| c.as_os_str().eq_ignore_ascii_case(app))
    })
}

pub fn before_launch(core: &Core, exe: &Path, account_id: i64, user_id: i64, full_quality: bool) {
    let perf = with_overrides(load(core), &overrides::of_user(&core.store, user_id));
    let written = if full_quality {
        game_settings::write_original(&roblox_dir())
    } else {
        game_settings::write(&roblox_dir(), &perf)
    };
    if let Err(e) = written {
        core.bus.log(
            MODULE,
            Level::Warn,
            format!("Roblox settings not written: {e}"),
        );
    }
    let mut flags = if full_quality {
        fflags::Flags::new()
    } else {
        let mut f = if has_own_flags(exe) {
            fflags::Flags::new()
        } else {
            fflags::lighter(&perf.lighter)
        };
        f.extend(fflags::parse(&perf.custom_flags).unwrap_or_default());
        f
    };
    flags.extend(fflags::parse(&account_flags(core, account_id)).unwrap_or_default());
    let Some(dir) = exe.parent().map(|d| d.join("ClientSettings")) else {
        return;
    };
    if let Err(e) = fflags::write(&dir, &flags) {
        core.bus
            .log(MODULE, Level::Warn, format!("FFlags not written: {e}"));
    }
}

fn put_settings_back(core: &Core) {
    if let Err(e) = game_settings::put_back(&roblox_dir()) {
        core.bus.log(
            MODULE,
            Level::Warn,
            format!("Roblox settings not put back: {e}"),
        );
    }
}

#[tauri::command]
pub fn performance_get(core: State<'_, Core>) -> Perf {
    saved(&core)
}

#[tauri::command]
pub fn performance_set(
    core: State<'_, Core>,
    launcher: State<'_, Launcher>,
    perf: Perf,
) -> Result<usize, String> {
    validate(&perf)?;
    core.store
        .set_setting(KEY, &perf)
        .map_err(|e| e.to_string())?;
    core.bus.publish(Event::PerformanceChanged);
    Ok(launcher.clients().len())
}

#[tauri::command]
pub fn fflags_account_get(core: State<'_, Core>, id: i64) -> String {
    account_flags(&core, id)
}

#[tauri::command]
pub fn fflags_account_set(core: State<'_, Core>, id: i64, text: String) -> Result<usize, String> {
    let count = fflags::parse(&text)?.len();
    core.store
        .set_setting(&account_flags_key(id), &text)
        .map_err(|e| e.to_string())?;
    Ok(count)
}

#[tauri::command]
pub fn tuner_forget(core: State<'_, Core>) {
    core.bus.publish(Event::SettingsChanged {
        area: "tunerForget".into(),
    });
}

struct Tracked {
    user_id: i64,
    protected: bool,
    own: Overrides,
    loading: bool,
    throttled: bool,
    trimmer: governor::Trimmer,
}

#[derive(Default)]
struct Governor {
    order: Vec<u32>,
    clients: HashMap<u32, Tracked>,
    applied: HashMap<u32, governor::Plan>,
    tuner: governor::Tuner,
    last_close: Option<Instant>,
    behind_logged: Option<Instant>,
    trims: u32,
    reported: Option<Instant>,
}

impl Governor {
    fn replan(&mut self, app: &AppHandle, perf: &Perf) {
        let clients: Vec<governor::Client> = self
            .order
            .iter()
            .filter_map(|pid| {
                self.clients.get(pid).map(|t| governor::Client {
                    pid: *pid,
                    protected: t.protected,
                    loading: t.loading,
                    throttled: t.throttled,
                    priority: t.own.priority,
                    cpu_limit: t.own.cpu_limit,
                })
            })
            .collect();
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get() as u32);
        let plans = governor::plan(
            perf,
            &clients,
            desktop::foreground_pid(),
            self.tuner.squeeze,
            cores,
        );
        let launcher = app.state::<Launcher>();
        let core = app.state::<Core>();
        for (pid, plan) in plans {
            let before = self.applied.get(&pid).copied();
            let was = before.unwrap_or_default();
            let mut ok = true;
            if before.is_none()
                || was.priority != plan.priority
                || was.efficiency != plan.efficiency
            {
                ok &= process::tune(pid, plan.priority, plan.efficiency).is_ok();
            }
            if was.cpu_cap != plan.cpu_cap {
                ok &= launcher.cpu_cap(pid, plan.cpu_cap).is_ok();
            }
            if was.give_way != plan.give_way {
                ok &= process::give_way(pid, plan.give_way).is_ok();
            }
            if was.affinity != plan.affinity {
                ok &= process::set_affinity(pid, plan.affinity.unwrap_or_else(process::all_cores))
                    .is_ok();
            }
            if !ok && before.is_none() {
                core.bus
                    .log(MODULE, Level::Warn, format!("client {pid} not fully tuned"));
            }
            self.applied.insert(pid, plan);
        }
    }

    fn arm_memory(&self, app: &AppHandle, perf: &Perf, pid: u32) {
        let Some(t) = self.clients.get(&pid) else {
            return;
        };
        let limit = if t.protected {
            None
        } else if t.throttled {
            perf.restart_mb
        } else {
            [perf.throttle_mb, perf.restart_mb]
                .into_iter()
                .flatten()
                .min()
        };
        let _ = app
            .state::<Launcher>()
            .memory_alert(pid, limit.map(|mb| u64::from(mb) * MB));
    }

    fn trim_next(&mut self, core: &Core) {
        let front = desktop::foreground_pid();
        let now = Instant::now();
        let mut trimming = true;
        let mut reserved = Vec::new();
        for (pid, t) in &mut self.clients {
            let Some(memory) = process::memory_of(*pid) else {
                continue;
            };
            reserved.push(memory.reserved);
            if t.protected || t.loading || *pid == front {
                t.trimmer.pause();
                continue;
            }
            if trimming && t.trimmer.due(now, memory.own_ram) {
                trimming = false;
                if process::trim(*pid).is_ok() {
                    t.trimmer.trimmed(now);
                    self.trims += 1;
                } else {
                    t.trimmer.failed(now);
                }
            }
        }
        if self.reported.get_or_insert(now).elapsed() < governor::TRIM_EVERY {
            return;
        }
        self.reported = Some(now);
        core.bus.log(
            MODULE,
            Level::Info,
            format!(
                "Memory: {} clients reserve {} MB, the largest {} MB; {} trims in 15 min",
                reserved.len(),
                reserved.iter().sum::<u64>(),
                reserved.iter().max().unwrap_or(&0),
                std::mem::take(&mut self.trims),
            ),
        );
    }

    fn check_pc_memory(&mut self, app: &AppHandle, perf: &Perf) {
        let Some(limit) = perf.pc_memory_pct else {
            return;
        };
        if self
            .last_close
            .is_some_and(|at| at.elapsed() < PC_MEMORY_PAUSE)
            || process::memory_load().is_none_or(|load| load < limit)
        {
            return;
        }
        let launcher = app.state::<Launcher>();
        let newest = launcher
            .clients()
            .into_iter()
            .filter(|r| self.clients.get(&r.pid).is_some_and(|t| !t.protected))
            .max_by_key(|r| r.launched_at);
        if let Some(newest) = newest {
            let core = app.state::<Core>();
            launcher.close(&core, &[newest.account_id], true);
            self.last_close = Some(Instant::now());
            core.bus.log(
                MODULE,
                Level::Warn,
                format!("PC memory over {limit}%: closed the newest alt"),
            );
        }
    }
}

pub fn is_running(exe: &str) -> bool {
    !process::pids_named(exe).is_empty()
}

pub fn short_of_memory() -> bool {
    process::free_memory().is_some_and(|free| free < LAUNCH_NEEDS)
}

pub fn roblox_pids() -> Vec<u32> {
    process::pids_named("RobloxPlayerBeta.exe")
}

fn shape_window(perf: &Perf, pids: Vec<u32>, tiled: bool) {
    let tiny = perf.start_tiny && !tiled;
    if !tiny {
        return;
    }
    tauri::async_runtime::spawn(async move {
        for pid in pids {
            for _ in 0..WINDOW_TRIES {
                if desktop::window::has_window(pid) {
                    desktop::tiling::shrink_to(pid, desktop::window::TINY);
                    break;
                }
                tokio::time::sleep(WINDOW_GAP).await;
            }
        }
    });
}

pub fn start(app: &AppHandle) {
    anti_afk::start(app.clone());
    let app = app.clone();
    let mut events = app.state::<Core>().bus.subscribe();
    tauri::async_runtime::spawn(async move {
        let mut gov = Governor::default();
        let mut perf = load(&app.state::<Core>());
        if roblox_pids().is_empty() {
            put_settings_back(&app.state::<Core>());
        }
        let mut pc_check = Instant::now() + PC_MEMORY_EVERY;
        let mut trim_look = Instant::now() + TRIM_LOOK;
        loop {
            let core = app.state::<Core>();
            let watching_pc = perf.pc_memory_pct.is_some() && !gov.clients.is_empty();
            let trimming = perf.smart_trim && !gov.clients.is_empty();
            tokio::select! {
                event = events.recv() => match event {
                    Ok(Event::ClientLaunched { user_id, pid, .. }) => {
                        let protected = accounts::full_quality_users(&core.store).contains(&user_id);
                        gov.order.push(pid);
                        gov.clients.insert(pid, Tracked { user_id, protected, own: overrides::of_user(&core.store, user_id), loading: !app.state::<Launcher>().in_game(pid), throttled: false, trimmer: governor::Trimmer::default() });
                        gov.arm_memory(&app, &perf, pid);
                        gov.replan(&app, &perf);
                    }
                    Ok(Event::ClientJoined { user_id, .. } | Event::HubConnected { user_id, .. }) => {
                        let mut joined = Vec::new();
                        let mut own = Overrides::default();
                        for (pid, t) in gov.clients.iter_mut().filter(|(_, t)| t.user_id == user_id && t.loading) {
                            t.loading = false;
                            own = t.own;
                            if !t.protected {
                                joined.push(*pid);
                            }
                        }
                        if !joined.is_empty() {
                            shape_window(
                                &with_overrides(perf.clone(), &own),
                                joined,
                                crate::modules::launcher::arrange::tiling(&core).on_launch,
                            );
                            gov.replan(&app, &perf);
                        }
                    }
                    Ok(Event::ClientExited { pid, .. }) => {
                        gov.order.retain(|p| *p != pid);
                        gov.clients.remove(&pid);
                        gov.applied.remove(&pid);
                        if gov.clients.is_empty() {
                            put_settings_back(&core);
                        }
                        gov.replan(&app, &perf);
                    }
                    Ok(Event::ForegroundChanged { .. }) if perf.adaptive.enabled || perf.give_way => gov.replan(&app, &perf),
                    Ok(Event::PerformanceChanged | Event::AccountsQualitySet { .. }) => {
                        perf = load(&core);
                        let full = accounts::full_quality_users(&core.store);
                        let pids: Vec<u32> = gov.clients.keys().copied().collect();
                        for pid in pids {
                            if let Some(t) = gov.clients.get_mut(&pid) {
                                t.protected = full.contains(&t.user_id);
                                t.own = overrides::of_user(&core.store, t.user_id);
                            }
                            gov.arm_memory(&app, &perf, pid);
                        }
                        gov.replan(&app, &perf);
                    }
                    Ok(Event::SettingsChanged { area }) if area == "tunerForget" => {
                        gov.tuner.forget();
                        gov.replan(&app, &perf);
                    }
                    Ok(Event::ClientMemoryHigh { user_id, pid }) => {
                        let Some(t) = gov.clients.get_mut(&pid) else { continue };
                        let throttle_first = perf.throttle_mb.is_some_and(|th| perf.restart_mb.is_none_or(|r| th < r));
                        if throttle_first && !t.throttled {
                            t.throttled = true;
                            core.bus.log(MODULE, Level::Warn, format!("{user_id}: over {} MB, throttled", perf.throttle_mb.unwrap_or_default()));
                            gov.arm_memory(&app, &perf, pid);
                            gov.replan(&app, &perf);
                        } else if let Some(mb) = perf.restart_mb {
                            relauncher::restart(&app, user_id, format!("memory over {mb} MB"));
                        }
                    }
                    Ok(Event::ClientFrames { user_id, fps, .. }) => {
                        if accounts::main_user(&core.store) != Some(user_id) {
                            continue;
                        }
                        match gov.tuner.observe(perf.tuner.mode, perf.tuner.aim, fps) {
                            governor::Verdict::Steady => {}
                            governor::Verdict::Behind { fps, usual } => {
                                if gov.behind_logged.is_none_or(|at| at.elapsed() > Duration::from_secs(120)) {
                                    gov.behind_logged = Some(Instant::now());
                                    core.bus.log(MODULE, Level::Info, format!("Tuner: MAIN at {fps:.0} FPS, usually {usual:.0}; Auto would hold back the alts"));
                                }
                            }
                            governor::Verdict::Squeezed(pct) | governor::Verdict::Relaxed(pct) => {
                                core.bus.log(MODULE, Level::Info, format!("Tuner: alts at {pct}% of their CPU share"));
                                gov.replan(&app, &perf);
                            }
                        }
                    }
                    Err(RecvError::Closed) => return,
                    _ => {}
                },
                () = sleep_until(trim_look), if trimming => {
                    trim_look = Instant::now() + TRIM_LOOK;
                    gov.trim_next(&core);
                }
                () = sleep_until(pc_check), if watching_pc => {
                    pc_check = Instant::now() + PC_MEMORY_EVERY;
                    gov.check_pc_memory(&app, &perf);
                }
            }
            if !watching_pc {
                pc_check = Instant::now() + PC_MEMORY_EVERY;
            }
            if !trimming {
                trim_look = Instant::now() + TRIM_LOOK;
            }
        }
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pid: u32,
    account_id: i64,
    user_id: i64,
    launched_at: u64,
    memory_mb: Option<u64>,
    cpu: Option<f32>,
}

static CPU_SEEN: std::sync::Mutex<Option<HashMap<u32, (u64, std::time::Instant)>>> =
    std::sync::Mutex::new(None);

#[tauri::command(async)]
pub fn clients_usage(launcher: State<'_, Launcher>) -> Vec<Usage> {
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
    let mut seen = CPU_SEEN.lock().unwrap_or_else(|p| p.into_inner());
    let seen = seen.get_or_insert_with(HashMap::new);
    let clients = launcher.clients();
    seen.retain(|pid, _| clients.iter().any(|c| c.pid == *pid));
    clients
        .into_iter()
        .map(|c| {
            let now = std::time::Instant::now();
            let cpu = process::cpu_time_100ns(c.pid).and_then(|time| {
                let before = seen.insert(c.pid, (time, now))?;
                let wall = now.duration_since(before.1).as_secs_f32();
                (wall > 0.5)
                    .then(|| time.saturating_sub(before.0) as f32 / 100_000.0 / wall / cores)
            });
            Usage {
                pid: c.pid,
                account_id: c.account_id,
                user_id: c.user_id,
                launched_at: c.launched_at,
                memory_mb: process::working_set_mb(c.pid),
                cpu,
            }
        })
        .collect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PerfStatus {
    memory_load: Option<u32>,
    cores: usize,
}

#[tauri::command]
pub fn performance_status() -> PerfStatus {
    PerfStatus {
        memory_load: process::memory_load(),
        cores: std::thread::available_parallelism().map_or(1, |n| n.get()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_can_go_its_own_way_after_the_preset() {
        let farm = tuned(Perf {
            preset: Preset::Farm,
            ..Perf::default()
        });
        assert_eq!(with_overrides(farm.clone(), &Overrides::default()), farm);
        let own = with_overrides(
            farm,
            &Overrides {
                fps_cap: Some(NO_LIMIT),
                hide_3d: Some(false),
                start_tiny: Some(false),
                ..Overrides::default()
            },
        );
        assert_eq!(own.fps_cap, None);
        assert!(!own.hide_3d && !own.start_tiny && own.lowest_graphics);
    }

    #[test]
    fn farm_keeps_clients_awake_unless_the_user_wants_it_sooner() {
        assert_eq!(anti_afk(None, false), None);
        assert_eq!(anti_afk(Some(15), false), Some(15));
        assert_eq!(anti_afk(None, true), Some(FARM_ANTI_AFK));
        assert_eq!(anti_afk(Some(15), true), Some(FARM_ANTI_AFK));
        assert_eq!(anti_afk(Some(5), true), Some(5));
    }

    #[test]
    fn presets_override_and_keep_lower_values() {
        let mut perf = Perf::default();
        assert_eq!(tuned(perf.clone()), perf);
        perf.preset = Preset::Balanced;
        let balanced = tuned(perf.clone());
        assert_eq!(balanced.fps_cap, Some(30));
        assert!(!balanced.hide_3d && balanced.smart_trim && balanced.give_way);
        assert!(validate(&balanced).is_ok());
        perf.preset = Preset::Farm;
        perf.fps_cap = Some(5);
        perf.priority = Priority::Idle;
        let farm = tuned(perf.clone());
        assert_eq!(farm.fps_cap, Some(5));
        assert_eq!(farm.priority, Priority::Idle);
        assert_eq!(farm.adaptive.cpu_limit, Some(25));
        assert!(farm.hide_3d && farm.fair_cpu_cap && farm.lighter.texture == Some(0));
        assert!(farm.smart_trim);
        assert!(validate(&farm).is_ok());
        let old = Perf {
            farm: true,
            ..Perf::default()
        };
        assert_eq!(tuned(old).fps_cap, Some(10));
    }
}
