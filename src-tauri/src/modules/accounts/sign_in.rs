use std::sync::{Arc, Mutex};

use tauri::{
    AppHandle, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent, webview::PageLoadEvent,
};
use tokio::sync::oneshot;

use crate::app_core::Secret;

const LABEL: &str = "roblox-sign-in";
const LOGIN: &str = "https://www.roblox.com/login";
const COOKIE: &str = ".ROBLOSECURITY";

pub struct Login {
    pub username: String,
    pub password: Secret,
}

type Reply = Arc<Mutex<Option<oneshot::Sender<Option<Secret>>>>>;

fn reply(slot: &Reply, cookie: Option<Secret>) {
    if let Some(tx) = slot.lock().unwrap_or_else(|p| p.into_inner()).take() {
        let _ = tx.send(cookie);
    }
}

pub fn fill_script(login: &Login) -> String {
    let user = serde_json::to_string(&login.username).unwrap_or_default();
    let pass = serde_json::to_string(login.password.expose()).unwrap_or_default();
    format!(
        r##"(() => {{
  const values = {{ "#login-username": {user}, "#login-password": {pass} }};
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set;
  const fill = () => {{
    const fields = Object.keys(values).map((s) => document.querySelector(s));
    if (fields.some((f) => !f)) return false;
    fields.forEach((f, i) => {{
      setter.call(f, Object.values(values)[i]);
      f.dispatchEvent(new Event("input", {{ bubbles: true }}));
    }});
    return true;
  }};
  if (fill()) return;
  const watch = new MutationObserver(() => fill() && watch.disconnect());
  watch.observe(document.documentElement, {{ childList: true, subtree: true }});
  setTimeout(() => watch.disconnect(), 15000);
}})();"##
    )
}

pub async fn capture(app: &AppHandle, login: Option<Login>) -> Result<Option<Secret>, String> {
    if let Some(open) = app.get_webview_window(LABEL) {
        let _ = open.set_focus();
        return Err("A Roblox sign-in window is already open".into());
    }
    let (tx, rx) = oneshot::channel();
    let slot: Reply = Arc::new(Mutex::new(Some(tx)));
    let fill = login.as_ref().map(fill_script);
    let title = match &login {
        Some(l) => format!("Sign in to Roblox · {}", l.username),
        None => "Sign in to Roblox".to_owned(),
    };
    drop(login);

    let on_load = slot.clone();
    let window = WebviewWindowBuilder::new(
        app,
        LABEL,
        WebviewUrl::External(LOGIN.parse().map_err(|_| "bad url")?),
    )
    .title(title)
    .inner_size(480.0, 720.0)
    .incognito(true)
    .on_page_load(move |window, payload| {
        if payload.event() != PageLoadEvent::Finished {
            return;
        }
        if payload.url().path().starts_with("/login") {
            if let Some(script) = &fill {
                let _ = window.eval(script);
            }
            return;
        }
        let slot = on_load.clone();
        std::thread::spawn(move || {
            let Ok(url) = "https://www.roblox.com/".parse() else {
                return;
            };
            let found = window
                .cookies_for_url(url)
                .unwrap_or_default()
                .into_iter()
                .find(|c| c.name() == COOKIE && !c.value().is_empty())
                .map(|c| Secret::new(c.value().to_owned()));
            if found.is_some() {
                reply(&slot, found);
            }
        });
    })
    .build()
    .map_err(|e| e.to_string())?;

    let on_close = slot.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            reply(&on_close, None);
        }
    });

    let cookie = rx.await.unwrap_or(None);
    let _ = window.destroy();
    Ok(cookie)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_script_escapes_the_values() {
        let script = fill_script(&Login {
            username: "bob".into(),
            password: Secret::new(r#"p"; alert(1); //"#.into()),
        });
        assert!(script.contains(r##""#login-password": "p\"; alert(1); //""##));
        assert!(script.contains(r##""#login-username": "bob""##));
    }
}
