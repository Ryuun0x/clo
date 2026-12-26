mod agreements;
mod browse;
mod cookie;
mod email;
mod friends;
pub mod overrides;
mod presence;
mod ram;
pub mod repo;
mod sign_in;

pub use agreements::*;
pub use email::*;
pub use friends::*;
pub use overrides::Overrides;
pub use presence::*;
pub use repo::{
    ACCOUNTS_ALIAS_V1, ACCOUNTS_EMAIL_V1, ACCOUNTS_ORDER_V1, ACCOUNTS_PROXY_V1,
    ACCOUNTS_QUALITY_V1, ACCOUNTS_V1, Account, Stored,
};

const MAIN: &str = "main";
const SECURITY: &str = "security";
const WATCH_EVERY: std::time::Duration = std::time::Duration::from_secs(6 * 3600);
const WATCH_GAP: std::time::Duration = std::time::Duration::from_secs(20);

pub fn main_account(store: &crate::app_core::Store) -> Option<i64> {
    store.setting::<Option<i64>>(MAIN).ok().flatten()
}

pub fn main_user(store: &crate::app_core::Store) -> Option<i64> {
    let id = main_account(store)?;
    repo::cookies(store, Some(&[id]))
        .ok()?
        .pop()
        .map(|s| s.user_id)
}

pub fn limited_users(store: &crate::app_core::Store) -> std::collections::HashSet<i64> {
    let mut users = repo::users_by_quality(store, false).unwrap_or_default();
    if let Some(main) = main_user(store) {
        users.remove(&main);
    }
    users
}

pub fn full_quality_users(store: &crate::app_core::Store) -> std::collections::HashSet<i64> {
    let mut users = repo::full_quality_users(store).unwrap_or_default();
    users.extend(main_user(store));
    users
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Security {
    pub clear_clipboard_secs: u32,
    pub watch_sign_ins: bool,
}

impl Default for Security {
    fn default() -> Self {
        Self {
            clear_clipboard_secs: 30,
            watch_sign_ins: false,
        }
    }
}

fn security(core: &Core) -> Security {
    core.store.setting(SECURITY).unwrap_or_default()
}

#[tauri::command]
pub fn security_get(core: State<'_, Core>) -> Security {
    security(&core)
}

#[tauri::command]
pub fn security_set(core: State<'_, Core>, security: Security) -> CmdResult<()> {
    if !(5..=600).contains(&security.clear_clipboard_secs) {
        return Err("Clear the clipboard after 5 to 600 seconds".into());
    }
    core.store.set_setting(SECURITY, &security).map_err(text)?;
    core.bus.publish(Event::SettingsChanged {
        area: SECURITY.into(),
    });
    Ok(())
}

#[tauri::command]
pub fn accounts_set_main(core: State<'_, Core>, id: Option<i64>) -> CmdResult<()> {
    core.store.set_setting(MAIN, &id).map_err(text)?;
    core.bus.publish(Event::AccountsQualitySet {
        count: usize::from(id.is_some()),
    });
    Ok(())
}

#[tauri::command]
pub async fn accounts_browse(app: AppHandle, core: State<'_, Core>, id: i64) -> CmdResult<()> {
    let stored = repo::cookies(&core.store, Some(&[id]))
        .map_err(text)?
        .pop()
        .ok_or("That account was removed")?;
    if stored.proxy_id.is_some() {
        return Err(
            "This account uses a proxy, and the browser would skip it. Pick No proxy for it first."
                .into(),
        );
    }
    let cookie = unprotect(&stored.blob).map_err(text)?;
    browse::open(&app, id, &stored.name, &cookie)?;
    core.bus.log(
        MODULE,
        Level::Info,
        format!("opened Roblox in a browser as {}", stored.name),
    );
    Ok(())
}

#[tauri::command]
pub async fn accounts_copy_cookies(core: State<'_, Core>, ids: Vec<i64>) -> CmdResult<u32> {
    let mut picked = Vec::new();
    for stored in repo::cookies(&core.store, Some(&ids)).map_err(text)? {
        let cookie = unprotect(&stored.blob).map_err(|e| format!("{}: {e}", stored.name))?;
        picked.push((stored.name, cookie));
    }
    if picked.is_empty() {
        return Err("Those accounts were removed".into());
    }
    let count = picked.len();
    let list = cookie::list(&picked);
    drop(picked);
    let sequence = crate::modules::desktop::set_text(list.expose()).map_err(text)?;
    drop(list);
    core.bus.log(
        MODULE,
        Level::Info,
        format!("copied the sign-ins of {count} accounts"),
    );
    let secs = security(&core).clear_clipboard_secs;
    tokio::time::sleep(std::time::Duration::from_secs(secs.into())).await;
    crate::modules::desktop::clear_if_unchanged(sequence).map_err(text)?;
    Ok(secs)
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(WATCH_EVERY).await;
            let core = app.state::<Core>();
            if !security(&core).watch_sign_ins {
                continue;
            }
            let ids: Vec<i64> = repo::cookies(&core.store, None)
                .unwrap_or_default()
                .iter()
                .map(|s| s.id)
                .collect();
            for id in ids {
                let _ = check_accounts(&core, Some(&[id])).await;
                tokio::time::sleep(WATCH_GAP).await;
            }
        }
    });
}

pub fn stored_cookies(
    store: &crate::app_core::Store,
    ids: &[i64],
) -> crate::app_core::Result<Vec<Stored>> {
    repo::cookies(store, Some(ids))
}

use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::app_core::{CookieState, Core, Event, Level, Secret, WebError, protect, unprotect};
use crate::modules::proxies::proxy_url;

const MODULE: &str = "accounts";
const GROUP_MAX: usize = 24;
const CHECK_CONCURRENCY: usize = 4;
const ALIAS_MAX: usize = 32;
const DEFAULT_GROUP: &str = "Default";

#[derive(Debug, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CheckSummary {
    pub valid: usize,
    pub invalid: usize,
    pub failed: usize,
}

type CmdResult<T> = Result<T, String>;

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

#[tauri::command]
pub async fn accounts_list(core: State<'_, Core>) -> CmdResult<Vec<Account>> {
    let main = main_account(&core.store);
    let mut list = repo::list(&core.store).map_err(text)?;
    for account in &mut list {
        account.is_main = Some(account.id) == main;
    }
    Ok(list)
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportSummary {
    pub added: usize,
    pub failed: Vec<String>,
}

#[tauri::command]
pub async fn accounts_add(
    core: State<'_, Core>,
    cookie: String,
    group: Option<String>,
) -> CmdResult<String> {
    add_cookie(core.inner(), Secret::new(cookie), group).await
}

#[tauri::command]
pub async fn accounts_sign_in(
    app: AppHandle,
    core: State<'_, Core>,
    username: Option<String>,
    password: Option<String>,
    group: Option<String>,
) -> CmdResult<Option<String>> {
    let login = match (username, password) {
        (Some(username), Some(password)) => Some(sign_in::Login {
            username,
            password: Secret::new(password),
        }),
        _ => None,
    };
    match sign_in::capture(&app, login).await? {
        Some(cookie) => add_cookie(core.inner(), cookie, group).await.map(Some),
        None => Ok(None),
    }
}

#[tauri::command]
pub async fn accounts_import_ram(core: State<'_, Core>, data: Vec<u8>) -> CmdResult<ImportSummary> {
    let accounts = ram::read(&data)?;
    drop(data);
    let mut summary = ImportSummary::default();
    for a in accounts {
        match add_cookie(core.inner(), a.cookie, a.group).await {
            Ok(_) => summary.added += 1,
            Err(e) => summary.failed.push(format!("{}: {e}", a.username)),
        }
    }
    Ok(summary)
}

async fn add_cookie(core: &Core, pasted: Secret, group: Option<String>) -> CmdResult<String> {
    let cookie = Secret::new(cookie::normalize(pasted.expose()).map_err(text)?);
    drop(pasted);

    let user = core.web.authenticated(&cookie).await.map_err(text)?;
    let blob = protect(cookie.expose()).map_err(text)?;
    let group = group
        .map(|g| g.trim().to_owned())
        .filter(|g| !g.is_empty())
        .unwrap_or_else(|| DEFAULT_GROUP.to_owned());
    let (id, is_new) = repo::save(&core.store, &user, &blob, &group).map_err(text)?;
    core.bus.publish(Event::AccountSaved {
        user_id: user.id,
        name: user.name.clone(),
        is_new,
    });
    check_accounts(core, Some(&[id])).await.map_err(text)?;
    Ok(user.name)
}

pub fn lost(error: &WebError) -> Option<CookieState> {
    match error {
        WebError::Unauthorized => Some(CookieState::Invalid),
        WebError::Moderated => Some(CookieState::Banned),
        _ => None,
    }
}

pub fn mark_signed_out(core: &Core, account: &Stored) {
    mark_lost(core, account, CookieState::Invalid);
}

pub fn mark_lost(core: &Core, account: &Stored, state: CookieState) {
    let check = repo::Check {
        state: Some(state),
        ..repo::Check::default()
    };
    if repo::record_check(&core.store, account.id, &check).is_ok() {
        core.bus.publish(Event::AccountChecked {
            user_id: account.user_id,
            name: account.name.clone(),
            state,
        });
    }
}

#[tauri::command]
pub async fn accounts_remove(core: State<'_, Core>, ids: Vec<i64>) -> CmdResult<usize> {
    let count = repo::remove(&core.store, &ids).map_err(text)?;
    core.bus.publish(Event::AccountsRemoved { count });
    Ok(count)
}

#[tauri::command]
pub fn accounts_set_proxy(
    core: State<'_, Core>,
    ids: Vec<i64>,
    proxy_id: Option<i64>,
) -> CmdResult<usize> {
    let count = repo::set_proxy(&core.store, &ids, proxy_id).map_err(text)?;
    core.bus.publish(Event::AccountsProxySet { count });
    Ok(count)
}

#[tauri::command]
pub fn accounts_set_full_quality(
    core: State<'_, Core>,
    ids: Vec<i64>,
    on: bool,
) -> CmdResult<usize> {
    let count = repo::set_full_quality(&core.store, &ids, on).map_err(text)?;
    core.bus.publish(Event::AccountsQualitySet { count });
    Ok(count)
}

#[tauri::command]
pub fn accounts_reorder(core: State<'_, Core>, ids: Vec<i64>) -> CmdResult<()> {
    let count = repo::reorder(&core.store, &ids).map_err(text)?;
    core.bus.publish(Event::AccountsArranged { count });
    Ok(())
}

#[tauri::command]
pub fn accounts_set_group(core: State<'_, Core>, ids: Vec<i64>, group: String) -> CmdResult<usize> {
    let group = group.trim();
    if group.is_empty()
        || group.chars().count() > GROUP_MAX
        || group.chars().any(char::is_control)
        || group.eq_ignore_ascii_case("all")
    {
        return Err(format!(
            "A group name is 1 to {GROUP_MAX} characters, and not All"
        ));
    }
    let count = repo::set_group(&core.store, &ids, group).map_err(text)?;
    core.bus.publish(Event::AccountsArranged { count });
    Ok(count)
}

#[tauri::command]
pub fn accounts_set_alias(core: State<'_, Core>, id: i64, alias: String) -> CmdResult<()> {
    let alias = alias.trim();
    if alias.chars().count() > ALIAS_MAX || alias.chars().any(char::is_control) {
        return Err(format!("An alias is up to {ALIAS_MAX} characters"));
    }
    repo::set_alias(&core.store, id, alias).map_err(text)?;
    core.bus.publish(Event::AccountAliased { id });
    Ok(())
}

#[tauri::command]
pub fn accounts_set_overrides(
    core: State<'_, Core>,
    ids: Vec<i64>,
    overrides: Overrides,
) -> CmdResult<usize> {
    overrides.validate()?;
    let count = repo::set_overrides(&core.store, &ids, &overrides).map_err(text)?;
    core.bus.publish(Event::AccountsQualitySet { count });
    Ok(count)
}

#[tauri::command]
pub async fn accounts_refresh(
    core: State<'_, Core>,
    ids: Option<Vec<i64>>,
) -> CmdResult<CheckSummary> {
    check_accounts(core.inner(), ids.as_deref())
        .await
        .map_err(text)
}

pub async fn check_accounts(
    core: &Core,
    ids: Option<&[i64]>,
) -> crate::app_core::Result<CheckSummary> {
    let stored = repo::cookies(&core.store, ids)?;
    let results: Vec<(repo::Stored, Result<repo::Check, String>)> = stream::iter(stored)
        .map(|s| async move {
            let result = check_one(core, &s).await;
            (s, result)
        })
        .buffer_unordered(CHECK_CONCURRENCY)
        .collect()
        .await;

    let mut summary = CheckSummary::default();
    let mut valid_users = Vec::new();
    let mut events = Vec::new();
    for (s, result) in results {
        match result {
            Ok(check) => {
                repo::record_check(&core.store, s.id, &check)?;
                let state = check.state.unwrap_or(CookieState::Unchecked);
                if state == CookieState::Valid {
                    summary.valid += 1;
                    valid_users.push(s.user_id);
                } else {
                    summary.invalid += 1;
                }
                events.push(Event::AccountChecked {
                    user_id: s.user_id,
                    name: check.name.unwrap_or(s.name),
                    state,
                });
            }
            Err(e) => {
                summary.failed += 1;
                core.bus.log(
                    MODULE,
                    Level::Warn,
                    format!("{} ({}): {e}", s.name, s.user_id),
                );
            }
        }
    }

    if !valid_users.is_empty() {
        match core.web.headshots(&valid_users).await {
            Ok(urls) => repo::set_avatars(&core.store, &urls)?,
            Err(e) => core.bus.log(MODULE, Level::Warn, format!("avatars: {e}")),
        }
    }
    for event in events {
        core.bus.publish(event);
    }
    Ok(summary)
}

async fn check_one(core: &Core, s: &repo::Stored) -> Result<repo::Check, String> {
    let bus = &core.bus;
    let proxy = proxy_url(&core.store, s.proxy_id)?;
    let web = &core.web.via(proxy.as_ref()).map_err(text)?;
    let cookie = unprotect(&s.blob)
        .map_err(|e| format!("the saved cookie can't be decrypted on this Windows login ({e})"))?;
    let user = match web.authenticated(&cookie).await {
        Ok(user) => user,
        Err(e) => {
            return match lost(&e) {
                Some(state) => Ok(repo::Check {
                    state: Some(state),
                    ..repo::Check::default()
                }),
                None => Err(e.to_string()),
            };
        }
    };

    let (robux, premium, (email, two_step)) = futures_util::join!(
        web.robux(&cookie, user.id),
        web.premium(&cookie, user.id),
        email::safety(web, &cookie, user.id)
    );
    let robux = robux
        .inspect_err(|e| bus.log(MODULE, Level::Warn, format!("{}: Robux: {e}", user.name)))
        .ok();
    let premium = premium
        .inspect_err(|e| bus.log(MODULE, Level::Warn, format!("{}: Premium: {e}", user.name)))
        .ok();

    Ok(repo::Check {
        state: Some(CookieState::Valid),
        name: Some(user.name),
        display_name: Some(user.display_name),
        robux,
        premium,
        email,
        two_step,
    })
}
