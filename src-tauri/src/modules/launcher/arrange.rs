use serde::{Deserialize, Serialize};
use std::sync::{Mutex, MutexGuard};
use tauri::{AppHandle, Manager, State};

use super::Launcher;
use crate::app_core::{Core, Event, Level};
use crate::modules::{
    desktop::{self, tiling},
    performance,
};

pub(super) const KEY: &str = "windows";
const SIZE: std::ops::RangeInclusive<i32> = 50..=4000;
const SETTLE: std::time::Duration = std::time::Duration::from_millis(250);

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Mode {
    Fit,
    #[default]
    Tiles,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Tiling {
    pub mode: Mode,
    pub width: i32,
    pub height: i32,
    pub monitors: Vec<String>,
    pub on_launch: bool,
    pub include_others: bool,
    pub snap_back: bool,
    pub shrink_away: bool,
    pub follow: bool,
    pub gap: i32,
    pub show_names: bool,
    pub tiny_button: bool,
    #[serde(rename = "minimizeInGame")]
    pub minimize: bool,
}

impl Default for Tiling {
    fn default() -> Self {
        Self {
            width: 480,
            height: 270,
            monitors: Vec::new(),
            on_launch: false,
            include_others: false,
            mode: Mode::Tiles,
            snap_back: false,
            shrink_away: true,
            follow: false,
            gap: 6,
            show_names: false,
            tiny_button: false,
            minimize: true,
        }
    }
}

pub fn tiling(core: &Core) -> Tiling {
    core.store.setting(KEY).unwrap_or_default()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsInfo {
    tiling: Tiling,
    monitors: Vec<tiling::Monitor>,
}

#[tauri::command]
pub fn windows_get(core: State<'_, Core>) -> WindowsInfo {
    WindowsInfo {
        tiling: tiling(&core),
        monitors: tiling::monitors(),
    }
}

#[tauri::command]
pub fn windows_set(core: State<'_, Core>, tiling: Tiling) -> Result<(), String> {
    if !SIZE.contains(&tiling.width) || !SIZE.contains(&tiling.height) {
        return Err("Window width and height are 50 to 4000 px".into());
    }
    if !(0..=100).contains(&tiling.gap) {
        return Err("The gap is 0 to 100 px".into());
    }
    core.store
        .set_setting(KEY, &tiling)
        .map_err(|e| e.to_string())?;
    core.bus
        .publish(Event::SettingsChanged { area: KEY.into() });
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Arranged {
    placed: usize,
    left_out: usize,
    width: i32,
    height: i32,
    roalt: bool,
}

#[tauri::command(async)]
pub fn windows_arrange(app: AppHandle) -> Result<Arranged, String> {
    arrange(&app, true)
}

fn picked(settings: &Tiling, m: &tiling::Monitor) -> bool {
    if settings.monitors.is_empty() {
        m.primary
    } else {
        settings.monitors.contains(&m.id)
    }
}

fn managed(app: &AppHandle, settings: &Tiling) -> (Vec<u32>, usize) {
    let mut launched = app.state::<Launcher>().clients();
    launched.sort_by_key(|c| c.launched_at);
    let mut pids: Vec<u32> = launched.iter().map(|c| c.pid).collect();
    let mut others = performance::roblox_pids();
    others.retain(|p| !pids.contains(p));
    if settings.include_others {
        others.sort_unstable();
        pids.extend(others);
        (pids, 0)
    } else {
        let left_out = others.len();
        (pids, left_out)
    }
}

pub fn arrange(app: &AppHandle, restore: bool) -> Result<Arranged, String> {
    let core = app.state::<Core>();
    let settings = tiling(&core);
    let monitors = tiling::monitors();
    let chosen: Vec<tiling::Area> = monitors
        .iter()
        .filter(|m| picked(&settings, m))
        .map(|m| m.work)
        .collect();
    if chosen.is_empty() {
        return Err("None of the picked monitors is connected".into());
    }
    let (pids, left_out) = managed(app, &settings);
    let offset = tiling::workspace_offset(&monitors);
    let gap = settings.gap;
    let spots: Vec<tiling::Area> = if settings.mode == Mode::Fit {
        tiling::fit(&chosen, pids.len())
    } else {
        tiling::layout(
            &chosen,
            settings.width + gap,
            settings.height + gap,
            pids.len(),
        )
    }
    .into_iter()
    .map(|a| tiling::Area {
        width: (a.width - gap).max(1),
        height: (a.height - gap).max(1),
        ..a
    })
    .collect();
    for &pid in pids.iter().filter(|pid| restore || !in_use(**pid)) {
        tiling::reframe(pid);
    }
    let (width, height) = spots
        .first()
        .map_or((settings.width, settings.height), |a| (a.width, a.height));
    let placed = pids
        .iter()
        .zip(spots)
        .filter(|(pid, at)| {
            if restore || !in_use(**pid) {
                return tiling::place(**pid, *at, restore, offset);
            }
            tiling::plan_home(**pid, *at);
            false
        })
        .count();
    core.bus.log(
        "launcher",
        Level::Info,
        format!("arranged {placed} Roblox windows"),
    );
    Ok(Arranged {
        placed,
        left_out,
        width,
        height,
        roalt: crate::modules::performance::is_running("RoALT.exe"),
    })
}

#[tauri::command(async)]
pub fn windows_show(app: AppHandle, show: bool) -> usize {
    let settings = tiling(&app.state::<Core>());
    managed(&app, &settings)
        .0
        .into_iter()
        .filter(|&pid| {
            if show {
                desktop::window::restore(pid)
            } else {
                desktop::window::minimize(pid)
            }
        })
        .count()
}

pub fn on_moved(app: &AppHandle, pid: u32) {
    let core = app.state::<Core>();
    if !in_use(pid) {
        tiling::keep_small(pid);
    }
    let mut settings = tiling(&core);
    if settings.follow
        && managed(app, &settings).0.contains(&pid)
        && let Some(id) = tiling::monitor_of(pid)
        && !tiling::monitors()
            .iter()
            .any(|m| m.id == id && picked(&settings, m))
    {
        settings.monitors = vec![id];
        if core.store.set_setting(KEY, &settings).is_ok() {
            core.bus
                .publish(Event::SettingsChanged { area: KEY.into() });
            let _ = arrange(app, false);
        }
    }
}

pub fn show_tags(app: &AppHandle) {
    show_tags_with(app, &tiling(&app.state::<Core>()));
}

fn show_tags_with(app: &AppHandle, settings: &Tiling) {
    let (names, button) = (settings.show_names, settings.tiny_button);
    if !names && !button {
        desktop::tags::show(desktop::tags::Tags::default());
        return;
    }
    let core = app.state::<Core>();
    let launched = app.state::<Launcher>().clients();
    let accounts = crate::modules::accounts::repo::list(&core.store).unwrap_or_default();
    let name_of = |pid: u32| {
        let user_id = launched.iter().find(|c| c.pid == pid)?.user_id;
        let a = accounts.iter().find(|a| a.user_id == user_id)?;
        Some(if a.alias.is_empty() {
            a.name.clone()
        } else {
            format!("{} ({})", a.name, a.alias)
        })
    };
    let mut pids = managed(app, settings).0;
    pids.sort_unstable();
    desktop::tags::show(desktop::tags::Tags {
        names,
        button,
        tiny: match settings.mode {
            Mode::Tiles => (settings.width, settings.height),
            Mode::Fit => desktop::window::TINY,
        },
        clients: pids.into_iter().map(|pid| (pid, name_of(pid))).collect(),
    });
}

static STAYING: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn staying() -> MutexGuard<'static, Vec<u32>> {
    STAYING.lock().unwrap_or_else(|p| p.into_inner())
}

fn in_use(pid: u32) -> bool {
    desktop::in_hand(pid) || staying().contains(&pid)
}

fn leaves(staying: &mut Vec<u32>, pid: u32, left: u32, chosen: bool, touched: bool) -> Vec<u32> {
    staying.retain(|p| *p != pid && *p != left);
    if chosen {
        staying.push(left);
        std::mem::take(staying)
    } else if touched {
        staying.push(left);
        Vec::new()
    } else {
        vec![left]
    }
}

pub fn on_front(
    app: &AppHandle,
    pid: u32,
    left: u32,
    (clicked, over, touched): (bool, bool, bool),
) {
    let settings = tiling(&app.state::<Core>());
    show_tags_with(app, &settings);
    let ours = managed(app, &settings).0;
    if ours.contains(&pid) {
        tiling::note_home(pid);
    }
    let clients = app.state::<Launcher>().clients();
    let starting = clients.iter().any(|c| c.pid == pid && !c.joined);
    let mut gone = leaves(
        &mut staying(),
        pid,
        left,
        clicked || (over && !starting),
        touched,
    );
    gone.retain(|p| ours.contains(p));
    if gone.is_empty() {
        return;
    }
    let joined: Vec<u32> = clients.iter().filter(|c| c.joined).map(|c| c.pid).collect();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SETTLE).await;
        for left in gone {
            if desktop::foreground_pid() == left || in_use(left) {
                continue;
            }
            tiling::keep_small(left);
            tiling::go_home(left, settings.shrink_away, settings.snap_back);
            if settings.minimize && joined.contains(&left) {
                desktop::window::minimize(left);
            }
        }
    });
}

pub fn on_adopted(app: &AppHandle) {
    let clients = app.state::<Launcher>().clients();
    for client in &clients {
        tiling::adopt(client.pid);
    }
    if !tiling(&app.state::<Core>()).minimize {
        return;
    }
    std::thread::spawn(move || {
        for client in clients {
            if desktop::foreground_pid() != client.pid {
                desktop::window::minimize(client.pid);
            }
        }
    });
}

fn minimize(app: &AppHandle, user_id: i64) {
    for client in app.state::<Launcher>().clients() {
        if client.user_id == user_id && !in_use(client.pid) {
            desktop::window::minimize(client.pid);
        }
    }
}

pub fn on_joined(app: &AppHandle, user_id: i64) {
    let settings = tiling(&app.state::<Core>());
    if !settings.on_launch && !settings.minimize {
        return;
    }
    if settings.minimize {
        minimize(app, user_id);
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        if settings.on_launch {
            let _ = arrange(&app, false);
        }
        if settings.minimize {
            minimize(&app, user_id);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_in_use_only_leaves_when_you_click_away() {
        let (game, launching, browser) = (1, 2, 3);
        let mut staying = Vec::new();
        assert!(leaves(&mut staying, launching, game, false, true).is_empty());
        assert_eq!(staying, [game]);
        assert_eq!(
            leaves(&mut staying, game, launching, false, false),
            [launching]
        );
        assert!(staying.is_empty());
        assert_eq!(leaves(&mut staying, browser, game, true, true), [game]);
        leaves(&mut staying, launching, game, false, true);
        assert_eq!(
            leaves(&mut staying, browser, launching, true, false),
            [game, launching]
        );
        assert!(staying.is_empty());
    }

    #[test]
    fn minimizing_is_on_until_it_is_switched_off_here() {
        let old: Tiling =
            serde_json::from_str(r#"{"mode":"tiles","onLaunch":true,"minimize":false}"#).unwrap();
        assert!(old.minimize && old.on_launch);
        let off: Tiling = serde_json::from_str(r#"{"minimizeInGame":false}"#).unwrap();
        assert!(!off.minimize);
    }
}
