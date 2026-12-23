mod http;
mod server;
mod tools;

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State, async_runtime::JoinHandle};
use tokio::{net::TcpListener, sync::Mutex};
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
};

use crate::app_core::{Core, Event, Level, protect, unprotect};
use crate::modules::desktop;

const MODULE: &str = "claude";
const SETTING: &str = "mcp";
const PORT: u16 = 47622;
const COPIED: std::time::Duration = std::time::Duration::from_secs(120);

#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    on: bool,
    key: Vec<u8>,
}

#[derive(Default)]
pub struct Mcp(Mutex<Option<JoinHandle<()>>>);

fn saved(core: &Core) -> Saved {
    core.store.setting(SETTING).unwrap_or_default()
}

fn save(core: &Core, value: &Saved) -> Result<(), String> {
    core.store
        .set_setting(SETTING, value)
        .map_err(|e| e.to_string())
}

fn new_key() -> Result<String, String> {
    let mut bytes = [0u8; 32];
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            bytes.len() as u32,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };
    if status != 0 {
        return Err(format!("Windows gave no random key ({status:#x})"));
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}

async fn apply(app: &AppHandle) -> Result<(), String> {
    let core = app.state::<Core>();
    let mcp = app.state::<Mcp>();
    let mut task = mcp.0.lock().await;
    if let Some(old) = task.take() {
        old.abort();
        let _ = old.await;
    }
    let now = saved(&core);
    if !now.on {
        return Ok(());
    }
    let key = unprotect(&now.key).map_err(|e| e.to_string())?;
    let listener = TcpListener::bind(("127.0.0.1", PORT))
        .await
        .map_err(|e| format!("Can't listen on port {PORT}: {e}"))?;
    let caller = app.clone();
    let served = server::Served {
        key: key.expose().to_owned(),
        port: PORT,
        tools: tools::list(),
        call: Arc::new(move |name, args| {
            let app = caller.clone();
            Box::pin(async move { tools::call(&app, &name, args).await })
        }),
    };
    *task = Some(tauri::async_runtime::spawn(server::serve(listener, served)));
    Ok(())
}

pub fn start(app: &AppHandle) {
    app.manage(Mcp::default());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(e) = apply(&app).await {
            app.state::<Core>().bus.log(MODULE, Level::Error, e);
        }
    });
}

#[tauri::command]
pub fn mcp_get(core: State<'_, Core>) -> bool {
    saved(&core).on
}

#[tauri::command]
pub async fn mcp_set(app: AppHandle, on: bool) -> Result<(), String> {
    let core = app.state::<Core>();
    let mut value = saved(&core);
    if on && value.key.is_empty() {
        value.key = protect(&new_key()?).map_err(|e| e.to_string())?;
    }
    value.on = on;
    save(&core, &value)?;
    let done = apply(&app).await;
    if done.is_err() {
        value.on = false;
        save(&core, &value)?;
    }
    core.bus.publish(Event::SettingsChanged {
        area: SETTING.into(),
    });
    done
}

#[tauri::command]
pub async fn mcp_new_key(app: AppHandle) -> Result<(), String> {
    let core = app.state::<Core>();
    let mut value = saved(&core);
    value.key = protect(&new_key()?).map_err(|e| e.to_string())?;
    save(&core, &value)?;
    apply(&app).await
}

#[tauri::command]
pub fn mcp_copy(core: State<'_, Core>) -> Result<(), String> {
    let key = unprotect(&saved(&core).key).map_err(|e| e.to_string())?;
    let command = format!(
        "claude mcp add --transport http --scope user clo http://127.0.0.1:{PORT}/mcp --header \"Authorization: Bearer {}\"",
        key.expose()
    );
    let sequence = desktop::set_text(&command).map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(COPIED).await;
        let _ = desktop::clear_if_unchanged(sequence);
    });
    Ok(())
}
