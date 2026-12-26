use std::time::Duration;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tokio::{sync::broadcast::error::RecvError, time::Instant};

use super::{accounts::repo, farms, history, launcher::Launcher};
use crate::app_core::{CookieState, Core, Event, Level, protect, unprotect};

const KEY: &str = "alerts";
const GATHER: Duration = Duration::from_secs(10);
const LONGEST: usize = 1900;
const HOOKS: [&str; 2] = [
    "https://discord.com/api/webhooks/",
    "https://discordapp.com/api/webhooks/",
];

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Alerts {
    #[serde(skip_deserializing)]
    pub connected: bool,
    pub gave_up: bool,
    pub signed_out: bool,
    pub drops: bool,
    pub summary_hours: Option<u32>,
}

impl Default for Alerts {
    fn default() -> Self {
        Self {
            connected: false,
            gave_up: true,
            signed_out: true,
            drops: false,
            summary_hours: None,
        }
    }
}

const HOOK: &str = "alerts.webhook";

fn hook(core: &Core) -> Option<Vec<u8>> {
    core.store.setting(HOOK).ok().flatten()
}

fn load(core: &Core) -> Alerts {
    Alerts {
        connected: hook(core).is_some(),
        ..core.store.setting(KEY).unwrap_or_default()
    }
}

fn check_hook(url: &str) -> Result<&str, String> {
    let url = url.trim();
    let rest = HOOKS
        .iter()
        .find_map(|h| url.strip_prefix(h))
        .ok_or("Paste a Discord webhook link (https://discord.com/api/webhooks/...)")?;
    let fine = rest.split_once('/').is_some_and(|(id, token)| {
        !id.is_empty()
            && id.bytes().all(|b| b.is_ascii_digit())
            && !token.is_empty()
            && token
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    });
    fine.then_some(url)
        .ok_or_else(|| "That webhook link isn't complete".into())
}

async fn post(url: &str, text: &str) -> Result<(), String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .map_err(|e| e.without_url().to_string())?;
    let body = serde_json::json!({
        "username": "Clo",
        "content": text,
        "allowed_mentions": { "parse": [] },
    });
    let answer = client
        .post(url)
        .json(&body)
        .send()
        .await
        .map_err(|e| e.without_url().to_string())?;
    if answer.status().is_success() {
        Ok(())
    } else {
        Err(format!("Discord answered {}", answer.status()))
    }
}

async fn send(core: &Core, text: &str) -> Result<(), String> {
    let blob = hook(core).ok_or("No webhook saved")?;
    let url = unprotect(&blob).map_err(|e| e.to_string())?;
    post(url.expose(), text).await
}

#[tauri::command]
pub fn alerts_get(core: State<'_, Core>) -> Alerts {
    load(&core)
}

#[tauri::command]
pub fn alerts_set(core: State<'_, Core>, alerts: Alerts) -> Result<(), String> {
    if alerts.summary_hours.is_some_and(|h| !(1..=24).contains(&h)) {
        return Err("Send a summary every 1 to 24 hours".into());
    }
    core.store
        .set_setting(KEY, &alerts)
        .map_err(|e| e.to_string())?;
    core.bus
        .publish(Event::SettingsChanged { area: KEY.into() });
    Ok(())
}

#[tauri::command]
pub fn alerts_webhook(core: State<'_, Core>, url: Option<String>) -> Result<(), String> {
    let blob = match url.as_deref() {
        Some(url) => Some(protect(check_hook(url)?).map_err(|e| e.to_string())?),
        None => None,
    };
    core.store
        .set_setting(HOOK, &blob)
        .map_err(|e| e.to_string())?;
    core.bus
        .publish(Event::SettingsChanged { area: KEY.into() });
    Ok(())
}

#[tauri::command]
pub async fn alerts_test(core: State<'_, Core>) -> Result<(), String> {
    send(&core, "Clo alerts work.").await
}

fn line(alerts: &Alerts, event: &Event, name: impl Fn(i64) -> String) -> Option<String> {
    match event {
        Event::RelaunchGaveUp {
            user_id,
            attempts,
            reason,
        } if alerts.gave_up => Some(format!(
            "🔴 **{}** gave up after {attempts} tries: {reason}",
            name(*user_id)
        )),
        Event::AccountChecked { user_id, state, .. }
            if alerts.signed_out && matches!(state, CookieState::Invalid | CookieState::Banned) =>
        {
            Some(if *state == CookieState::Banned {
                format!("⛔ **{}** was moderated by Roblox", name(*user_id))
            } else {
                format!("🔑 **{}** needs to sign in again", name(*user_id))
            })
        }
        Event::Logged {
            module,
            level: Level::Warn,
            message,
        } if alerts.gave_up && module == "launcher" && message.starts_with("stopped with") => {
            Some(format!("🟠 Launching {message}"))
        }
        Event::ClientDisconnected { user_id, reason } if alerts.drops => {
            Some(format!("🟡 **{}** dropped: {reason}", name(*user_id)))
        }
        Event::ClientExited {
            user_id,
            asked: false,
            abnormal,
            ..
        } if alerts.drops => Some(format!(
            "🟡 **{}** {}",
            name(*user_id),
            if *abnormal {
                "crashed"
            } else {
                "was closed outside Clo"
            }
        )),
        _ => None,
    }
}

fn message(lines: &[String]) -> String {
    let mut text = String::new();
    for (i, line) in lines.iter().enumerate() {
        if text.len() + line.len() > LONGEST {
            text.push_str(&format!("...and {} more", lines.len() - i));
            break;
        }
        text.push_str(line);
        text.push('\n');
    }
    text
}

fn summary(app: &AppHandle) -> Option<String> {
    let core = app.state::<Core>();
    let open: Vec<i64> = app
        .state::<Launcher>()
        .clients()
        .iter()
        .map(|c| c.account_id)
        .collect();
    let users = repo::list(&core.store).ok()?;
    let health = history::health(&core.store, 24).ok()?;
    let lines: Vec<String> = farms::active(&core)
        .iter()
        .map(|f| {
            let up = f.accounts.iter().filter(|id| open.contains(id)).count();
            let drops: i64 = users
                .iter()
                .filter(|a| f.accounts.contains(&a.id))
                .filter_map(|a| health.iter().find(|h| h.user_id == a.user_id))
                .map(|h| h.drops)
                .sum();
            format!(
                "🌿 **{}**: {up} of {} open, {drops} drops in 24 h",
                f.name,
                f.accounts.len()
            )
        })
        .collect();
    (!lines.is_empty()).then(|| message(&lines))
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    let mut events = app.state::<Core>().bus.subscribe();
    tauri::async_runtime::spawn(async move {
        let far = || Instant::now() + Duration::from_secs(86_400);
        let core = app.state::<Core>();
        let mut alerts = load(&core);
        let next_summary = |a: &Alerts| match a.summary_hours.filter(|_| a.connected) {
            Some(h) => Instant::now() + Duration::from_secs(u64::from(h) * 3600),
            None => far(),
        };
        let mut lines: Vec<String> = Vec::new();
        let mut flush = far();
        let mut report = next_summary(&alerts);
        loop {
            let text = tokio::select! {
                () = tokio::time::sleep_until(flush) => {
                    flush = far();
                    let text = message(&lines);
                    lines.clear();
                    (!text.is_empty()).then_some(text)
                }
                () = tokio::time::sleep_until(report) => {
                    report = next_summary(&alerts);
                    alerts.summary_hours.and_then(|_| summary(&app))
                }
                event = events.recv() => {
                    match event {
                        Ok(Event::SettingsChanged { area }) if area == KEY => {
                            alerts = load(&core);
                            report = next_summary(&alerts);
                        }
                        Ok(event) if alerts.connected => {
                            let name = |user_id| {
                                repo::label_of_user(&core.store, user_id)
                                    .unwrap_or_else(|_| user_id.to_string())
                            };
                            if let Some(line) = line(&alerts, &event, name) {
                                if lines.is_empty() {
                                    flush = Instant::now() + GATHER;
                                }
                                lines.push(line);
                            }
                        }
                        Err(RecvError::Closed) => return,
                        _ => {}
                    }
                    None
                }
            };
            if let Some(text) = text.filter(|_| alerts.connected)
                && let Err(e) = send(&core, &text).await
            {
                core.bus
                    .log(KEY, Level::Warn, format!("Discord alert not sent: {e}"));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    #[test]
    fn only_discord_webhooks_are_accepted() {
        assert!(check_hook(" https://discord.com/api/webhooks/12/ab-C_1 ").is_ok());
        for bad in [
            "https://discord.com.evil.test/api/webhooks/12/ab",
            "http://discord.com/api/webhooks/12/ab",
            "https://discord.com/api/webhooks/12",
            "https://discord.com/api/webhooks/12/ab/../x",
        ] {
            assert!(check_hook(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_chosen_events_are_sent() {
        let mut a = Alerts::default();
        let dropped = Event::ClientDisconnected {
            user_id: 7,
            reason: "Kicked".into(),
        };
        let name = |id: i64| format!("alt{id}");
        assert_eq!(line(&a, &dropped, name), None);
        a.drops = true;
        assert!(line(&a, &dropped, name).unwrap().contains("alt7"));
        let long: Vec<String> = (0..100).map(|n| format!("{n}{}", "x".repeat(60))).collect();
        let text = message(&long);
        assert!(text.len() < 2000 && text.contains("more"));
    }

    #[test]
    fn a_message_is_posted_as_json_without_mentions() {
        tauri::async_runtime::block_on(async {
            let server = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let url = format!("http://{}/hook", server.local_addr().unwrap());
            let seen = tauri::async_runtime::spawn(async move {
                let (mut s, _) = server.accept().await.unwrap();
                let mut got = String::new();
                let mut buf = [0u8; 4096];
                while !got.contains("@everyone") {
                    let n = s.read(&mut buf).await.unwrap();
                    got.push_str(&String::from_utf8_lossy(&buf[..n]));
                }
                s.write_all(b"HTTP/1.1 204 No Content\r\ncontent-length: 0\r\n\r\n")
                    .await
                    .unwrap();
                got
            });
            post(&url, "hi @everyone").await.unwrap();
            assert!(seen.await.unwrap().contains(r#""parse":[]"#));
            let gone = post(&url, "x").await.unwrap_err();
            assert!(!gone.contains("hook"), "{gone}");
        });
    }
}
