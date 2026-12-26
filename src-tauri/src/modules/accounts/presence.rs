use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use futures_util::{StreamExt, stream};
use serde::Serialize;
use tauri::State;

use super::{CmdResult, MODULE, repo, text};
use crate::{
    app_core::{CookieState, Core, Level, Presence, WebError, unprotect},
    modules::proxies::proxy_url,
};

const SEEN: &str = "seenOnline";
const BATCH: usize = 50;
const ASKERS: usize = 3;
const ASK_AGAIN: Duration = Duration::from_secs(600);

struct Asked {
    at: Instant,
    hidden: bool,
}

static ASKED: Mutex<Option<HashMap<i64, Asked>>> = Mutex::new(None);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Seen {
    user_id: i64,
    at: i64,
    online: bool,
    in_game: bool,
    job_id: Option<String>,
}

fn due(asked: Option<&Asked>, now: Instant) -> bool {
    asked.is_none_or(|a| a.hidden || now.duration_since(a.at) >= ASK_AGAIN)
}

async fn ask(core: &Core, by: &repo::Stored, about: &[i64]) -> Result<Vec<Presence>, WebError> {
    let said = |e: String| WebError::Said(e);
    let proxy = proxy_url(&core.store, by.proxy_id).map_err(said)?;
    let cookie = unprotect(&by.blob).map_err(|e| said(e.to_string()))?;
    core.web
        .via(proxy.as_ref())?
        .presences(&cookie, about)
        .await
}

async fn ask_any(
    core: &Core,
    signed_in: &[repo::Stored],
    about: &[i64],
) -> Result<Vec<Presence>, WebError> {
    let mut last = WebError::Unauthorized;
    for by in signed_in.iter().take(ASKERS) {
        match ask(core, by, about).await {
            Err(e @ WebError::RateLimited(_)) => return Err(e),
            Err(e) => last = e,
            found => return found,
        }
    }
    Err(last)
}

#[tauri::command]
pub async fn accounts_presence(core: State<'_, Core>, skip: Vec<i64>) -> CmdResult<Vec<Seen>> {
    let core = core.inner();
    let valid: Vec<i64> = repo::list(&core.store)
        .map_err(text)?
        .into_iter()
        .filter(|a| a.cookie == CookieState::Valid)
        .map(|a| a.id)
        .collect();
    let mut everyone = repo::cookies(&core.store, None).map_err(text)?;
    everyone.retain(|s| !skip.contains(&s.user_id));
    let signed_in = repo::cookies(&core.store, Some(&valid)).map_err(text)?;
    if everyone.is_empty() || signed_in.is_empty() {
        return Ok(Vec::new());
    }

    let mut found: HashMap<i64, Presence> = HashMap::new();
    let ids: Vec<i64> = everyone.iter().map(|s| s.user_id).collect();
    for about in ids.chunks(BATCH) {
        let page = ask_any(core, &signed_in, about).await.map_err(|e| {
            core.bus
                .log(MODULE, Level::Warn, format!("who is online: {e}"));
            e.to_string()
        })?;
        found.extend(page.into_iter().map(|p| (p.user_id, p)));
    }

    let now = Instant::now();
    let alone: Vec<repo::Stored> = {
        let mut asked = ASKED.lock().unwrap_or_else(|p| p.into_inner());
        let asked = asked.get_or_insert_default();
        everyone
            .into_iter()
            .filter(|s| valid.contains(&s.id))
            .filter(|s| found.get(&s.user_id).is_none_or(|p| !p.complete()))
            .filter(|s| due(asked.get(&s.user_id), now))
            .collect()
    };
    let own: Vec<(i64, Option<Presence>)> = stream::iter(alone)
        .map(|s| async move {
            let answer = ask(core, &s, &[s.user_id]).await.ok();
            (s.user_id, answer.and_then(|p| p.into_iter().next()))
        })
        .buffer_unordered(ASKERS)
        .collect()
        .await;
    {
        let mut asked = ASKED.lock().unwrap_or_else(|p| p.into_inner());
        let asked = asked.get_or_insert_default();
        for (user_id, answer) in own {
            let hidden = match &answer {
                Some(p) => p.online(),
                None => asked.get(&user_id).is_some_and(|a| a.hidden),
            };
            asked.insert(user_id, Asked { at: now, hidden });
            if let Some(p) = answer {
                found.insert(user_id, p);
            }
        }
    }

    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let mut seen: HashMap<i64, i64> = core.store.setting(SEEN).unwrap_or_default();
    let before = seen.len();
    seen.retain(|id, _| ids.contains(id) || skip.contains(id));
    let mut changed = seen.len() != before;
    for p in found.values().filter(|p| p.online()) {
        seen.insert(p.user_id, unix);
        changed = true;
    }
    if changed {
        core.store.set_setting(SEEN, &seen).map_err(text)?;
    }
    Ok(seen
        .into_iter()
        .map(|(user_id, at)| {
            let p = found.get(&user_id);
            Seen {
                user_id,
                at,
                online: p.is_some_and(Presence::online),
                in_game: p.is_some_and(Presence::in_game),
                job_id: p.and_then(|p| p.job_id.clone()),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_game_without_its_server_is_not_complete() {
        let read = |json: &str| serde_json::from_str::<Presence>(json).unwrap();
        assert!(!read(r#"{"userId":1,"userPresenceType":0}"#).complete());
        assert!(read(r#"{"userId":1,"userPresenceType":1,"gameId":null}"#).complete());
        let hidden = read(r#"{"userId":1,"userPresenceType":2,"placeId":null,"gameId":null}"#);
        assert!(hidden.online() && !hidden.complete());
        assert!(read(r#"{"userId":1,"userPresenceType":2,"gameId":"a"}"#).complete());
    }

    #[test]
    fn an_offline_account_is_asked_itself_now_and_then_a_hidden_one_every_time() {
        let start = Instant::now();
        let asked = |hidden| Asked { at: start, hidden };
        assert!(due(None, start));
        assert!(!due(Some(&asked(false)), start + Duration::from_secs(120)));
        assert!(due(Some(&asked(false)), start + ASK_AGAIN));
        assert!(due(Some(&asked(true)), start + Duration::from_secs(120)));
    }
}
