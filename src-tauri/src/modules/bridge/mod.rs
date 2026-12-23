mod protocol;
mod server;

pub use protocol::HubSettings;

use std::time::Duration;

use tauri::{AppHandle, Manager, State};
use tokio::sync::{broadcast::error::RecvError, watch};

use crate::app_core::{Core, Event, Level};
use crate::modules::performance;

const MODULE: &str = "bridge";
pub const PORT: u16 = 47621;
const STALL: Duration = Duration::from_secs(60);

pub struct Bridge {
    hubs: server::Hubs,
}

pub fn start(app: &AppHandle) {
    let core = app.state::<Core>();
    let bus = core.bus.clone();
    let (changed_tx, changed) = watch::channel(0u64);
    let hubs = server::Hubs::default();
    app.manage(Bridge { hubs: hubs.clone() });

    let settings_app = app.clone();
    let shared = server::Shared {
        bus: bus.clone(),
        hubs,
        changed,
        stall: STALL,
        settings_for: std::sync::Arc::new(move |user_id, place_id| {
            performance::hub_settings(&settings_app.state::<Core>(), user_id, place_id)
        }),
    };
    tauri::async_runtime::spawn(async move {
        match tokio::net::TcpListener::bind(("127.0.0.1", PORT)).await {
            Ok(listener) => server::serve(listener, shared).await,
            Err(e) => bus.log(
                MODULE,
                Level::Error,
                format!("hub bridge can't listen on 127.0.0.1:{PORT}: {e}"),
            ),
        }
    });

    let mut events = app.state::<Core>().bus.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(
                    Event::PerformanceChanged
                    | Event::AccountsQualitySet { .. }
                    | Event::SettingsChanged { .. },
                ) => {
                    changed_tx.send_modify(|n| *n += 1);
                }
                Ok(_) | Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            }
        }
    });
}

#[tauri::command]
pub fn bridge_status(bridge: State<'_, Bridge>) -> Vec<server::Hub> {
    server::lock(&bridge.hubs).values().cloned().collect()
}
