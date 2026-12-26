mod gifts;
mod memory;
mod offer;
pub mod play;
mod random;

use std::{
    collections::{HashMap, HashSet},
    future::Future,
    hash::{BuildHasher, RandomState},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tauri::State;

use crate::app_core::{Core, Event, RobloxWeb, Secret, WebError, unprotect};
use crate::modules::{
    accounts::{lost, mark_lost, stored_cookies},
    farms::now_ms,
    proxies::proxy_url,
};

use memory::{Memory, Run, Source};

const GAP: Duration = Duration::from_secs(2);
const BUY_GAP: Duration = Duration::from_millis(1500);
const LONGEST_WAIT: u64 = 600;
static BUSY: AtomicBool = AtomicBool::new(false);
static STOP: AtomicBool = AtomicBool::new(false);

enum Say<'a> {
    Step(&'static str),
    Item(&'static str, &'a Asset),
    Wait(u64),
}

type Tell<'a> = &'a (dyn Fn(Say<'_>) + Sync);

async fn patient<T, F, Fut>(tell: Tell<'_>, call: F) -> Result<T, WebError>
where
    F: Fn() -> Fut,
    Fut: Future<Output = Result<T, WebError>>,
{
    let mut waited = 0;
    loop {
        let secs = match call().await {
            Err(WebError::RateLimited(secs)) if waited < LONGEST_WAIT => secs,
            other => return other,
        };
        tell(Say::Wait(secs));
        for _ in 0..secs {
            if STOP.load(Ordering::SeqCst) {
                return Err(WebError::RateLimited(secs));
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        waited += secs;
        tell(Say::Wait(0));
    }
}

struct Api<'a> {
    web: RobloxWeb,
    cookie: Secret,
    user_id: i64,
    tell: Tell<'a>,
}

impl Api<'_> {
    async fn get<T: DeserializeOwned>(&self, url: &str) -> Result<T, WebError> {
        patient(self.tell, || self.web.get(url, Some(&self.cookie))).await
    }

    async fn post<T: DeserializeOwned>(&self, url: &str, body: &Value) -> Result<T, WebError> {
        patient(self.tell, || self.web.post(url, Some(&self.cookie), body)).await
    }
}

struct Turn;

impl Turn {
    fn take() -> Result<Self, String> {
        if BUSY.swap(true, Ordering::SeqCst) {
            return Err("Already dressing. Wait for it or stop it first".into());
        }
        STOP.store(false, Ordering::SeqCst);
        Ok(Self)
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Avatar {
    scales: Value,
    player_avatar_type: String,
    body_color3s: Value,
    assets: Vec<Asset>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Asset {
    id: i64,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    meta: Option<Value>,
    #[serde(rename = "assetType", default, skip_serializing)]
    kind: Kind,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct Kind {
    name: String,
}

#[derive(Deserialize)]
struct User {
    id: i64,
    name: String,
}

#[derive(Deserialize)]
struct Data<T> {
    data: Vec<T>,
}

#[derive(Serialize)]
pub struct Item {
    id: i64,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Look {
    user_id: i64,
    name: String,
    avatar_type: String,
    items: Vec<Item>,
}

#[derive(Debug, Default)]
pub struct Warmed {
    worn: usize,
    got_free: usize,
    gifts: usize,
}

fn text(e: impl std::fmt::Display) -> String {
    e.to_string()
}

async fn resolve(web: &RobloxWeb, source: &str) -> Result<User, String> {
    let source = source.trim();
    if let Ok(id) = source.parse::<i64>() {
        return web
            .get(&format!("https://users.roblox.com/v1/users/{id}"), None)
            .await
            .map_err(|_| format!("No Roblox user with id {id}"));
    }
    let found: Data<User> = web
        .post(
            "https://users.roblox.com/v1/usernames/users",
            None,
            &json!({ "usernames": [source], "excludeBannedUsers": true }),
        )
        .await
        .map_err(text)?;
    found
        .data
        .into_iter()
        .next()
        .ok_or_else(|| format!("No Roblox user named {source}"))
}

async fn avatar_of(web: &RobloxWeb, user_id: i64) -> Result<Avatar, WebError> {
    web.get(
        &format!("https://avatar.roblox.com/v2/avatar/users/{user_id}/avatar"),
        None,
    )
    .await
}

async fn avatar(web: &RobloxWeb, user_id: i64) -> Result<Avatar, String> {
    avatar_of(web, user_id).await.map_err(text)
}

#[tauri::command]
pub async fn warmer_look(core: State<'_, Core>, source: String) -> Result<Look, String> {
    let user = resolve(&core.web, &source).await?;
    let look = avatar(&core.web, user.id).await?;
    Ok(Look {
        user_id: user.id,
        name: user.name,
        avatar_type: look.player_avatar_type,
        items: look
            .assets
            .into_iter()
            .map(|a| Item {
                id: a.id,
                name: a.name,
            })
            .collect(),
    })
}

#[tauri::command]
pub async fn warmer_apply(
    core: State<'_, Core>,
    source: Option<Source>,
    ids: Vec<i64>,
    get_free: bool,
    claim_gifts: bool,
) -> Result<(), String> {
    let run = Run {
        started: now_ms(),
        source,
        get_free,
        claim_gifts,
        ids,
        done: Vec::new(),
    };
    dress_all(&core, Some(run)).await
}

#[tauri::command]
pub async fn warmer_continue(core: State<'_, Core>) -> Result<(), String> {
    dress_all(&core, None).await
}

#[tauri::command]
pub fn warmer_forget(core: State<'_, Core>) -> Result<(), String> {
    let _turn = Turn::take()?;
    memory::change(&core, |m| m.run = None)
}

#[derive(Serialize)]
pub struct Status {
    running: bool,
    #[serde(flatten)]
    memory: Memory,
}

#[tauri::command]
pub fn warmer_status(core: State<'_, Core>) -> Status {
    Status {
        running: BUSY.load(Ordering::SeqCst),
        memory: memory::read(&core),
    }
}

async fn dress_all(core: &Core, new: Option<Run>) -> Result<(), String> {
    let turn = Turn::take()?;
    let result = async {
        if new.is_some() {
            memory::change(core, |m| m.run = new)?;
        } else {
            memory::changed(core);
        }
        let run = memory::read(core).run.ok_or("Nothing to continue")?;
        dress_left(core, &run).await
    }
    .await;
    drop(turn);
    memory::changed(core);
    result
}

async fn dress_left(core: &Core, run: &Run) -> Result<(), String> {
    let teller = |id: i64| {
        move |say: Say<'_>| {
            let (step, item, wait) = match say {
                Say::Step(step) => (step, None, None),
                Say::Item(step, item) => (step, Some(item), None),
                Say::Wait(secs) => ("wait", None, Some(secs)),
            };
            core.bus.publish(Event::AccountWarming {
                id,
                step,
                item_id: item.map(|a| a.id),
                item: item.map(|a| a.name.clone()),
                wait,
            });
        }
    };
    let queue = stored_cookies(&core.store, &run.left()).map_err(text)?;
    let Some(first) = queue.first() else {
        return Ok(());
    };
    let tell = teller(first.id);
    let copied = match &run.source {
        Some(source) => Some(
            patient(&tell, || avatar_of(&core.web, source.user_id))
                .await
                .map_err(text)?,
        ),
        None => None,
    };
    let free = if copied.is_none() && run.get_free {
        random::free_items(&core.web, &tell).await.map_err(text)?
    } else {
        Vec::new()
    };
    let gifts = if run.claim_gifts {
        gifts::official(&core.web, &tell).await.map_err(text)?
    } else {
        Vec::new()
    };
    for (i, account) in queue.into_iter().enumerate() {
        if i > 0 {
            tokio::time::sleep(GAP).await;
        }
        if STOP.load(Ordering::SeqCst) {
            break;
        }
        let id = account.id;
        let tell = teller(id);
        tell(Say::Step("items"));
        let mut warmed = Warmed::default();
        let outcome = async {
            let proxy = proxy_url(&core.store, account.proxy_id).map_err(WebError::Said)?;
            let api = Api {
                web: core.web.via(proxy.as_ref())?,
                cookie: unprotect(&account.blob).map_err(|e| WebError::Said(text(e)))?,
                user_id: account.user_id,
                tell: &tell,
            };
            let owned = random::owned_items(&api).await?;
            if !memory::read(core).dressed_in_this_run(account.user_id) {
                warmed = match &copied {
                    Some(look) => warm(&api, look, &[], &owned, run.get_free).await?,
                    None => random::dress(&api, &owned, &free).await?,
                };
                memory::change(core, |m| {
                    m.dressed.insert(account.user_id, now_ms());
                })
                .map_err(WebError::Said)?;
            }
            if !gifts.is_empty() {
                tell(Say::Step("gifts"));
                let new: Vec<Asset> = gifts.iter().filter(|g| !owned.has(g.id)).cloned().collect();
                warmed.gifts = claim(&api, &new, "gift").await?.len();
            }
            Ok::<(), WebError>(())
        }
        .await;
        let limited = matches!(outcome, Err(WebError::RateLimited(_)));
        if limited && STOP.load(Ordering::SeqCst) {
            break;
        }
        let gone = outcome.as_ref().err().and_then(lost);
        let finished = outcome.is_ok() || gone.is_some();
        if let Some(state) = gone {
            mark_lost(core, &account, state);
        }
        let dressed = warmed.worn > 0;
        core.bus.publish(Event::AccountWarmed {
            id,
            worn: warmed.worn,
            got_free: warmed.got_free,
            gifts: warmed.gifts,
            error: outcome.err().map(|e| {
                if dressed {
                    format!("Dressed, but the gifts failed. {e}")
                } else {
                    text(e)
                }
            }),
        });
        if finished {
            memory::change(core, |m| m.finish(id))?;
        }
        if limited {
            return Err(
                "Roblox kept limiting requests for 10 minutes, so Clo stopped. Press Continue later"
                    .into(),
            );
        }
    }
    Ok(())
}

#[tauri::command]
pub fn warmer_stop() {
    STOP.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub async fn warmer_pictures(
    core: State<'_, Core>,
    ids: Vec<i64>,
) -> Result<HashMap<i64, Option<String>>, String> {
    core.web.pictures(&ids, false).await.map_err(text)
}

#[tauri::command]
pub async fn warmer_figure(core: State<'_, Core>, user_id: i64) -> Result<Option<String>, String> {
    core.web.figure(user_id).await.map_err(text)
}

async fn warm(
    api: &Api<'_>,
    look: &Avatar,
    keep: &[Asset],
    owned: &random::Owned,
    get_free: bool,
) -> Result<Warmed, WebError> {
    let mut wear = keep.to_vec();
    let mut missing = Vec::new();
    for asset in &look.assets {
        let has = match owned.knows(asset) {
            Some(has) => has,
            None => {
                let url = format!(
                    "https://inventory.roblox.com/v1/users/{}/items/Asset/{}/is-owned",
                    api.user_id, asset.id
                );
                api.get::<bool>(&url).await?
            }
        };
        if has {
            (api.tell)(Say::Item("owned", asset));
            wear.push(asset.clone());
        } else {
            (api.tell)(Say::Item("missing", asset));
            missing.push(asset.clone());
        }
    }

    let mut got_free = 0;
    if get_free {
        for id in claim(api, &missing, "free").await? {
            if let Some(i) = missing.iter().position(|a| a.id == id) {
                wear.push(missing.remove(i));
                got_free += 1;
            }
        }
    }

    (api.tell)(Say::Step("body"));
    api.post::<Value>(
        "https://avatar.roblox.com/v1/avatar/set-player-avatar-type",
        &json!({ "playerAvatarType": look.player_avatar_type }),
    )
    .await?;
    api.post::<Value>(
        "https://avatar.roblox.com/v1/avatar/set-scales",
        &look.scales,
    )
    .await?;
    api.post::<Value>(
        "https://avatar.roblox.com/v2/avatar/set-body-colors",
        &look.body_color3s,
    )
    .await?;
    (api.tell)(Say::Step("wear"));
    let worn: Value = api
        .post(
            "https://avatar.roblox.com/v2/avatar/set-wearing-assets",
            &json!({ "assets": wear }),
        )
        .await?;
    let refused = worn["invalidAssetIds"].as_array().map_or(0, Vec::len);

    Ok(Warmed {
        worn: wear.len().saturating_sub(refused),
        got_free,
        gifts: 0,
    })
}

async fn claim(api: &Api<'_>, wanted: &[Asset], kind: &'static str) -> Result<Vec<i64>, WebError> {
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    let items: Vec<Value> = wanted
        .iter()
        .map(|a| json!({ "itemType": "Asset", "id": a.id }))
        .collect();
    let catalog: Data<offer::CatalogItem> = api
        .post(
            "https://catalog.roblox.com/v1/catalog/items/details",
            &json!({ "items": items }),
        )
        .await?;
    let collectibles: HashSet<String> = catalog
        .data
        .into_iter()
        .filter(offer::catalog_free)
        .filter_map(|item| item.collectible_item_id)
        .collect();
    if collectibles.is_empty() {
        return Ok(Vec::new());
    }
    let market: Vec<offer::MarketItem> = api
        .post(
            "https://apis.roblox.com/marketplace-items/v1/items/details",
            &json!({ "itemIds": collectibles }),
        )
        .await?;

    let mut got = Vec::new();
    for item in market.iter().filter(|m| offer::market_free(m)) {
        if STOP.load(Ordering::SeqCst) {
            break;
        }
        let body = json!({
            "collectibleItemId": item.collectible_item_id,
            "collectibleProductId": item.collectible_product_id,
            "expectedCost": 0,
            "expectedCurrency": 1,
            "expectedPurchaserId": api.user_id.to_string(),
            "expectedPurchaserType": "User",
            "expectedSellerId": item.creator_id,
            "expectedSellerType": item.creator_type,
            "idempotencyKey": guid(),
        });
        let url = format!(
            "https://apis.roblox.com/marketplace-sales/v1/item/{}/purchase-item",
            item.collectible_item_id
        );
        match api.post::<Value>(&url, &body).await {
            Ok(result) if result["purchased"].as_bool() == Some(true) => {
                got.push(item.item_target_id);
                if let Some(asset) = wanted.iter().find(|a| a.id == item.item_target_id) {
                    (api.tell)(Say::Item(kind, asset));
                }
            }
            Ok(_) | Err(WebError::Said(_) | WebError::Status(_)) => {}
            Err(e) => return Err(e),
        }
        tokio::time::sleep(BUY_GAP).await;
    }
    Ok(got)
}

pub fn roll(sides: usize) -> usize {
    (RandomState::new().hash_one(0u8) % sides.max(1) as u64) as usize
}

pub fn guid() -> String {
    let a = RandomState::new().hash_one(0u8);
    let b = RandomState::new().hash_one(1u8);
    let hex = format!("{a:016x}{b:016x}");
    format!(
        "{}-{}-4{}-a{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[13..16],
        &hex[17..20],
        &hex[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::async_runtime::block_on;

    #[test]
    fn a_rate_limit_is_waited_out_and_then_asked_again() {
        let asked = std::cell::Cell::new(0);
        let waits = std::sync::Mutex::new(Vec::new());
        let tell = |say: Say<'_>| {
            if let Say::Wait(secs) = say {
                waits.lock().unwrap().push(secs);
            }
        };
        let answer = block_on(patient(&tell, || {
            asked.set(asked.get() + 1);
            let first = asked.get() == 1;
            async move {
                if first {
                    Err(WebError::RateLimited(1))
                } else {
                    Ok(7)
                }
            }
        }));
        assert_eq!(answer.unwrap(), 7);
        assert_eq!(asked.get(), 2);
        assert_eq!(*waits.lock().unwrap(), [1, 0]);
    }

    #[test]
    fn guid_has_the_right_shape() {
        let g = guid();
        let parts: Vec<_> = g.split('-').map(str::len).collect();
        assert_eq!(parts, [8, 4, 4, 4, 12]);
        assert_ne!(g, guid());
    }

    #[test]
    #[ignore = "calls Roblox"]
    fn reads_a_public_look_by_id_and_name() {
        let web = RobloxWeb::new().unwrap();
        let by_id = block_on(resolve(&web, "1")).unwrap();
        assert_eq!(by_id.name, "Roblox");
        let by_name = block_on(resolve(&web, "Roblox")).unwrap();
        assert_eq!(by_name.id, 1);
        let look = block_on(avatar(&web, 1)).unwrap();
        assert!(!look.assets.is_empty());
        assert!(look.body_color3s["headColor3"].is_string());
    }
}
