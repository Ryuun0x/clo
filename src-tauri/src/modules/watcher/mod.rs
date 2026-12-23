mod parse;
mod tail;

use std::{
    collections::HashMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, SystemTime},
};

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use super::launcher::Launcher;
use crate::app_core::{Bus, Core, Event, Level};

const MODULE: &str = "watcher";
const SHARING_VIOLATION: i32 = 32;
const LOOK_EVERY: Duration = Duration::from_secs(2);
const LEFT_ROUNDS: u32 = 5;
const RECENT: Duration = Duration::from_secs(24 * 3600);

#[derive(Debug, Clone, Serialize)]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Status {
    InGame {
        place_id: Option<i64>,
        job_id: Option<String>,
    },
    Disconnected {
        reason: String,
    },
}

type Statuses = Arc<Mutex<HashMap<i64, Status>>>;

pub struct Watcher {
    statuses: Statuses,
}

impl Watcher {
    pub fn in_game(&self, user_id: i64) -> bool {
        matches!(
            lock(&self.statuses).get(&user_id),
            Some(Status::InGame { .. })
        )
    }
}

fn lock(statuses: &Statuses) -> MutexGuard<'_, HashMap<i64, Status>> {
    statuses.lock().unwrap_or_else(|p| p.into_inner())
}

pub fn start(app: &AppHandle) -> std::io::Result<()> {
    let bus = app.state::<Core>().bus.clone();
    let statuses = Statuses::default();
    let dir = Path::new(&std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("Roblox")
        .join("logs");
    std::fs::create_dir_all(&dir)?;
    spawn_log_watch(app.clone(), dir, statuses.clone(), bus.clone());
    forget_closed_clients(statuses.clone(), bus);
    app.manage(Watcher { statuses });
    Ok(())
}

fn is_player_log(name: &OsString) -> bool {
    let name = name.to_string_lossy();
    name.contains("_Player_") && name.ends_with(".log")
}

fn recent_player_logs(dir: &Path) -> Vec<OsString> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let now = SystemTime::now();
    entries
        .flatten()
        .filter(|e| {
            e.metadata()
                .and_then(|m| m.created())
                .is_ok_and(|c| now.duration_since(c).unwrap_or_default() < RECENT)
        })
        .map(|e| e.file_name())
        .filter(is_player_log)
        .collect()
}

fn spawn_log_watch(app: AppHandle, dir: PathBuf, statuses: Statuses, bus: Bus) {
    let mut tails = tail::Tails::new(SystemTime::now());
    std::thread::Builder::new()
        .name("log-watch".into())
        .spawn(move || {
            let mut round = 0u32;
            loop {
                for name in recent_player_logs(&dir) {
                    match tails.read(&dir.join(&name)) {
                        Ok(updates) => updates.into_iter().for_each(|u| apply(u, &statuses, &bus)),
                        Err(e)
                            if e.kind() == std::io::ErrorKind::NotFound
                                || e.raw_os_error() == Some(SHARING_VIOLATION) => {}
                        Err(e) => bus.log(
                            MODULE,
                            Level::Warn,
                            format!("{}: {e}", name.to_string_lossy()),
                        ),
                    }
                }
                round = (round + 1) % LEFT_ROUNDS;
                if round == 0 {
                    let ours = app.state::<Launcher>().clients();
                    for user_id in tails.left() {
                        if ours.iter().any(|c| c.user_id == user_id) {
                            continue;
                        }
                        lock(&statuses).remove(&user_id);
                        bus.publish(Event::ClientLeft { user_id });
                    }
                }
                std::thread::sleep(LOOK_EVERY);
            }
        })
        .expect("spawn log-watch thread");
}

fn apply(update: tail::Update, statuses: &Statuses, bus: &Bus) {
    match update {
        tail::Update::Joined {
            user_id,
            place_id,
            job_id,
        } => {
            lock(statuses).insert(
                user_id,
                Status::InGame {
                    place_id,
                    job_id: job_id.clone(),
                },
            );
            bus.publish(Event::ClientJoined {
                user_id,
                place_id,
                job_id,
            });
        }
        tail::Update::SignInLimited { tracker } => bus.publish(Event::SignInLimited { tracker }),
        tail::Update::Disconnected { user_id, reason } => {
            lock(statuses).insert(
                user_id,
                Status::Disconnected {
                    reason: reason.clone(),
                },
            );
            bus.publish(Event::ClientDisconnected { user_id, reason });
        }
    }
}

fn forget_closed_clients(statuses: Statuses, bus: Bus) {
    let mut events = bus.subscribe();
    tauri::async_runtime::spawn(async move {
        use tokio::sync::broadcast::error::RecvError;
        loop {
            match events.recv().await {
                Ok(Event::ClientExited { user_id, .. }) => {
                    lock(&statuses).remove(&user_id);
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            }
        }
    });
}

#[tauri::command]
pub fn watcher_status(watcher: State<'_, Watcher>) -> HashMap<i64, Status> {
    lock(&watcher.statuses).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_recent_player_logs_only() {
        let dir = std::env::temp_dir().join(format!("clover-logs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("0.1_Player_ABC_last.log"), "x\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "x").unwrap();
        assert_eq!(
            recent_player_logs(&dir),
            vec![OsString::from("0.1_Player_ABC_last.log")]
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
