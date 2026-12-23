use futures_util::{StreamExt, stream};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::State;

use crate::app_core::{CookieState, Core, RobloxWeb, Secret, unprotect};
use crate::modules::{accounts, proxies::proxy_url};

const CONCURRENCY: usize = 4;
const RAP_PAGES: usize = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Module {
    Profile,
    Economy,
    Social,
    Inventory,
    Security,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    id: i64,
    user_id: i64,
    name: String,
    display_name: String,
    avatar_url: Option<String>,
    state: Option<CookieState>,
    robux: Option<i64>,
    premium: Option<bool>,
    created: Option<String>,
    spent: Option<i64>,
    friends: Option<i64>,
    followers: Option<i64>,
    rap: Option<i64>,
    limiteds: Option<i64>,
    email_verified: Option<bool>,
    error: Option<String>,
}

#[derive(Deserialize)]
struct Count {
    count: i64,
}

async fn rap(web: &RobloxWeb, cookie: &Secret, user_id: i64) -> Option<(i64, i64)> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Item {
        recent_average_price: Option<i64>,
    }
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Page {
        next_page_cursor: Option<String>,
        data: Vec<Item>,
    }
    let (mut total, mut count, mut cursor) = (0, 0, String::new());
    for _ in 0..RAP_PAGES {
        let url = format!(
            "https://inventory.roblox.com/v1/users/{user_id}/assets/collectibles?limit=100&sortOrder=Asc&cursor={cursor}"
        );
        let page: Page = web.get(&url, Some(cookie)).await.ok()?;
        count += page.data.len() as i64;
        total += page
            .data
            .iter()
            .filter_map(|i| i.recent_average_price)
            .sum::<i64>();
        match page.next_page_cursor {
            Some(next) if !next.is_empty() => cursor = next,
            _ => break,
        }
    }
    Some((total, count))
}

async fn extras(web: &RobloxWeb, cookie: &Secret, r: &mut Report, modules: &[Module]) {
    let id = r.user_id;
    let on = |m| modules.contains(&m);
    if on(Module::Profile) {
        let user: Option<Value> = web
            .get(&format!("https://users.roblox.com/v1/users/{id}"), None)
            .await
            .ok();
        r.created = user.and_then(|u| u["created"].as_str().map(str::to_owned));
    }
    if on(Module::Economy) {
        let totals: Option<Value> = web
            .get(
                &format!("https://economy.roblox.com/v2/users/{id}/transaction-totals?timeFrame=Year&transactionType=summary"),
                Some(cookie),
            )
            .await
            .ok();
        r.spent = totals
            .and_then(|t| t["purchasesTotal"].as_i64())
            .map(i64::abs);
    }
    if on(Module::Social) {
        let friends: Option<Count> = web
            .get(
                &format!("https://friends.roblox.com/v1/users/{id}/friends/count"),
                None,
            )
            .await
            .ok();
        let followers: Option<Count> = web
            .get(
                &format!("https://friends.roblox.com/v1/users/{id}/followers/count"),
                None,
            )
            .await
            .ok();
        r.friends = friends.map(|c| c.count);
        r.followers = followers.map(|c| c.count);
    }
    if on(Module::Inventory)
        && let Some((total, count)) = rap(web, cookie, id).await
    {
        r.rap = Some(total);
        r.limiteds = Some(count);
    }
    if on(Module::Security) {
        let email: Option<Value> = web
            .get("https://accountsettings.roblox.com/v1/email", Some(cookie))
            .await
            .ok();
        r.email_verified = email.and_then(|e| e["verified"].as_bool());
    }
}

async fn check(
    core: &Core,
    a: accounts::Account,
    s: Option<accounts::Stored>,
    modules: &[Module],
) -> Report {
    let mut r = Report {
        id: a.id,
        user_id: a.user_id,
        name: a.name,
        display_name: a.display_name,
        avatar_url: a.avatar_url,
        state: Some(a.cookie),
        robux: Some(a.robux),
        premium: Some(a.premium),
        ..Report::default()
    };
    if r.state != Some(CookieState::Valid) {
        return r;
    }
    let Some(s) = s else { return r };
    let web = proxy_url(&core.store, s.proxy_id)
        .and_then(|p| core.web.via(p.as_ref()).map_err(|e| e.to_string()));
    let cookie = unprotect(&s.blob).map_err(|e| format!("can't decrypt the cookie ({e})"));
    match (web, cookie) {
        (Ok(web), Ok(cookie)) => extras(&web, &cookie, &mut r, modules).await,
        (Err(e), _) | (_, Err(e)) => r.error = Some(e),
    }
    r
}

#[tauri::command]
pub async fn checker_run(
    core: State<'_, Core>,
    modules: Vec<Module>,
) -> Result<Vec<Report>, String> {
    let core = core.inner();
    accounts::check_accounts(core, None)
        .await
        .map_err(|e| e.to_string())?;
    let list = accounts::repo::list(&core.store).map_err(|e| e.to_string())?;
    let mut stored = accounts::repo::cookies(&core.store, None).map_err(|e| e.to_string())?;
    let jobs: Vec<_> = list
        .into_iter()
        .map(|a| {
            let s = stored
                .iter()
                .position(|s| s.id == a.id)
                .map(|i| stored.swap_remove(i));
            (a, s)
        })
        .collect();
    let modules = &modules;
    let mut reports: Vec<Report> = stream::iter(jobs)
        .map(|(a, s)| check(core, a, s, modules))
        .buffer_unordered(CONCURRENCY)
        .collect()
        .await;
    reports.sort_by_key(|r| r.id);
    Ok(reports)
}
