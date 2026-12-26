mod events;
mod report;
mod roblox_web;
mod secrets;
mod store;

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::broadcast::error::RecvError;

pub use events::{Bus, CookieState, Event, Level};
pub use report::{Group, Item, Report, Stat};
pub use roblox_web::{AuthUser, Presence, RobloxWeb, WebError};
#[cfg(test)]
pub use secrets::protect_with;
pub use secrets::{Secret, protect, unprotect, unprotect_with};
pub use store::{EVENT_LOG_V1, SETTINGS_V1, Store};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("database: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("database is from a newer Clo (schema {found}, this build knows {known})")]
    NewerSchema { found: i64, known: i64 },
    #[error("encryption: {0}")]
    Dpapi(std::io::Error),
    #[error("decrypted value is not text")]
    NotUtf8,
    #[error("json: {0}")]
    Json(#[from] serde_json::Error),
    #[error("file: {0}")]
    Io(#[from] std::io::Error),
    #[error("app: {0}")]
    Tauri(#[from] tauri::Error),
    #[error("{0}")]
    Web(#[from] WebError),
}

pub type Result<T> = std::result::Result<T, Error>;

pub struct Core {
    pub bus: Bus,
    pub store: Arc<Store>,
    pub web: RobloxWeb,
}

pub fn start(app: &AppHandle, migrations: &[&str]) -> Result<()> {
    let dir = app.path().app_data_dir()?;
    std::fs::create_dir_all(&dir)?;
    let store = Arc::new(Store::open(&dir.join("clover.db"), migrations)?);
    let bus = Bus::default();
    let web = RobloxWeb::new()?;
    spawn_event_log(&bus, store.clone())?;
    spawn_ui_forward(&bus, app.clone());
    app.manage(Core { bus, store, web });
    Ok(())
}

fn spawn_event_log(bus: &Bus, store: Arc<Store>) -> Result<()> {
    let mut rx = bus.subscribe();
    std::thread::Builder::new()
        .name("event-log".into())
        .spawn(move || {
            loop {
                match rx.blocking_recv() {
                    Ok(event) if !event.kept() => {}
                    Ok(event) => {
                        if let Err(e) = store.append_event(&event) {
                            eprintln!("event-log: {e}");
                        }
                    }
                    Err(RecvError::Lagged(n)) => eprintln!("event-log: skipped {n} events"),
                    Err(RecvError::Closed) => break,
                }
            }
        })?;
    Ok(())
}

fn spawn_ui_forward(bus: &Bus, app: AppHandle) {
    let mut rx = bus.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(Event::ForegroundChanged { .. }) => {}
                Ok(event) => {
                    if let Err(e) = app.emit("core://event", &event) {
                        eprintln!("ui-forward: {e}");
                    }
                }
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => break,
            }
        }
    });
}
