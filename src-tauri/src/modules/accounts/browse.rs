use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindowBuilder, webview::Cookie};

use crate::app_core::Secret;

const HOME: &str = "https://www.roblox.com/home";

fn sign_in_cookie(value: &str) -> Cookie<'_> {
    Cookie::build((".ROBLOSECURITY", value))
        .domain("..roblox.com")
        .path("/")
        .secure(true)
        .http_only(true)
        .build()
}

pub fn open(app: &AppHandle, id: i64, name: &str, cookie: &Secret) -> Result<(), String> {
    let label = format!("roblox-browser-{id}");
    if let Some(open) = app.get_webview_window(&label) {
        let _ = open.unminimize();
        return open.set_focus().map_err(|e| e.to_string());
    }
    let folder = app
        .path()
        .app_local_data_dir()
        .map_err(|e| e.to_string())?
        .join("browser")
        .join(id.to_string());
    let blank: Url = "about:blank".parse().map_err(|_| "bad url")?;
    let home: Url = HOME.parse().map_err(|_| "bad url")?;
    let window = WebviewWindowBuilder::new(app, &label, WebviewUrl::External(blank))
        .title(format!("Roblox · {name}"))
        .inner_size(1100.0, 760.0)
        .data_directory(folder)
        .incognito(true)
        .build()
        .map_err(|e| e.to_string())?;
    let ready = window
        .set_cookie(sign_in_cookie(cookie.expose()))
        .and_then(|()| window.navigate(home));
    if let Err(e) = ready {
        let _ = window.destroy();
        return Err(e.to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cookie_only_goes_to_roblox_over_https() {
        let cookie = sign_in_cookie("x");
        assert_eq!(cookie.domain(), Some(".roblox.com"));
        assert_eq!(
            (cookie.secure(), cookie.http_only()),
            (Some(true), Some(true))
        );
    }
}
