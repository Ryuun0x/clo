use std::{sync::Mutex, time::Duration};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tokio::sync::broadcast::error::RecvError;

use crate::app_core::{Core, Event, Level};
use crate::modules::{
    desktop::{
        self,
        mirror::{self, Mirror},
    },
    launcher::{Launcher, Running},
};

const MODULE: &str = "sync";
const KEY: &str = "sync";
const PAUSE_MS: std::ops::RangeInclusive<u32> = 20..=500;

static SWITCH: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub main: Option<i64>,
    pub followers: Vec<i64>,
    pub hotkey: String,
    pub pause_ms: u32,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            main: None,
            followers: Vec::new(),
            hotkey: "F8".into(),
            pause_ms: 50,
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    settings: Settings,
    on: bool,
    hotkey_taken: bool,
}

fn load(core: &Core) -> Settings {
    core.store.setting(KEY).unwrap_or_default()
}

fn changed(core: &Core) {
    core.bus
        .publish(Event::SettingsChanged { area: KEY.into() });
}

fn targets(settings: &Settings, open: &[Running]) -> Result<Mirror, &'static str> {
    let find = |id: i64| open.iter().find(|c| c.account_id == id);
    let main = settings
        .main
        .and_then(find)
        .ok_or("Open the main account first")?
        .pid;
    let followers: Vec<u32> = settings
        .followers
        .iter()
        .filter_map(|id| find(*id))
        .filter(|c| c.joined && c.pid != main)
        .map(|c| c.pid)
        .collect();
    if followers.is_empty() {
        return Err("None of the accounts that follow are in a game");
    }
    let n = followers.len();
    Ok(Mirror {
        main,
        sign: format!(
            "Sync is on for {n} window{}. {} stops it",
            if n == 1 { "" } else { "s" },
            settings.hotkey
        ),
        followers,
        pause: Duration::from_millis(settings.pause_ms.into()),
    })
}

fn claim_hotkey(settings: &Settings) {
    let used = settings.main.is_some() && !settings.followers.is_empty();
    let hotkey = used
        .then(|| desktop::parse_hotkey(&settings.hotkey).ok())
        .flatten();
    desktop::set_sync_hotkey(hotkey);
}

fn switch(app: &AppHandle, on: bool) -> Result<(), String> {
    let _turn = SWITCH.lock().unwrap_or_else(|p| p.into_inner());
    let core = app.state::<Core>();
    if on {
        let open = app.state::<Launcher>().clients();
        mirror::set(Some(targets(&load(&core), &open)?));
    } else {
        mirror::set(None);
    }
    changed(&core);
    Ok(())
}

fn refresh(app: &AppHandle) {
    if mirror::is_on()
        && let Err(why) = switch(app, true)
    {
        let _ = switch(app, false);
        app.state::<Core>()
            .bus
            .log(MODULE, Level::Info, format!("Sync turned off. {why}"));
    }
}

#[tauri::command]
pub async fn sync_get(core: State<'_, Core>) -> Result<Status, String> {
    Ok(Status {
        settings: load(&core),
        on: mirror::is_on(),
        hotkey_taken: desktop::sync_hotkey_taken(),
    })
}

#[tauri::command]
pub async fn sync_set(app: AppHandle, mut settings: Settings) -> Result<(), String> {
    desktop::parse_hotkey(&settings.hotkey)?;
    settings.pause_ms = settings.pause_ms.clamp(*PAUSE_MS.start(), *PAUSE_MS.end());
    settings.followers.retain(|id| Some(*id) != settings.main);
    let core = app.state::<Core>();
    core.store
        .set_setting(KEY, &settings)
        .map_err(|e| e.to_string())?;
    claim_hotkey(&settings);
    refresh(&app);
    changed(&core);
    Ok(())
}

#[tauri::command]
pub async fn sync_switch(app: AppHandle, on: bool) -> Result<(), String> {
    switch(&app, on)
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    let mut events = app.state::<Core>().bus.subscribe();
    claim_hotkey(&load(&app.state::<Core>()));
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(Event::SyncPressed) => {
                    if let Err(why) = switch(&app, !mirror::is_on()) {
                        app.state::<Core>().bus.log(
                            MODULE,
                            Level::Warn,
                            format!("Sync stayed off. {why}"),
                        );
                    }
                }
                Ok(
                    Event::ClientExited { .. }
                    | Event::ClientJoined { .. }
                    | Event::ClientLeft { .. }
                    | Event::ClientDisconnected { .. },
                )
                | Err(RecvError::Lagged(_)) => refresh(&app),
                Ok(_) => {}
                Err(RecvError::Closed) => return,
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn client(account_id: i64, joined: bool) -> Running {
        Running {
            pid: account_id as u32 * 10,
            account_id,
            user_id: account_id,
            launched_at: 0,
            joined,
        }
    }

    #[test]
    fn only_picked_accounts_in_a_game_follow_and_never_the_main_one() {
        let open = [
            client(1, true),
            client(2, true),
            client(3, false),
            client(4, true),
        ];
        let mut settings = Settings {
            main: Some(1),
            followers: vec![1, 2, 3, 9],
            ..Settings::default()
        };
        let mirror = targets(&settings, &open).unwrap();
        assert_eq!((mirror.main, mirror.followers), (10, vec![20]));
        settings.followers = vec![3];
        assert!(targets(&settings, &open).is_err());
        settings.followers = vec![2];
        settings.main = Some(9);
        assert!(targets(&settings, &open).is_err());
    }
}
