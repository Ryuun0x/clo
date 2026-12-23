mod offer;

use std::{
    hash::{BuildHasher, RandomState},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::State;

use crate::app_core::{Core, Event, RobloxWeb, Secret, WebError, unprotect};
use crate::modules::{accounts::stored_cookies, proxies::proxy_url};

const GAP: Duration = Duration::from_secs(2);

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
#[serde(rename_all = "camelCase")]
pub struct Look {
    user_id: i64,
    name: String,
    avatar_type: String,
    items: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Warmed {
    name: String,
    ok: bool,
    worn: usize,
    got_free: usize,
    skipped: Vec<String>,
    error: Option<String>,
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

async fn avatar(web: &RobloxWeb, user_id: i64) -> Result<Avatar, String> {
    web.get(
        &format!("https://avatar.roblox.com/v2/avatar/users/{user_id}/avatar"),
        None,
    )
    .await
    .map_err(text)
}

#[tauri::command]
pub async fn warmer_look(core: State<'_, Core>, source: String) -> Result<Look, String> {
    let user = resolve(&core.web, &source).await?;
    let look = avatar(&core.web, user.id).await?;
    Ok(Look {
        user_id: user.id,
        name: user.name,
        avatar_type: look.player_avatar_type,
        items: look.assets.into_iter().map(|a| a.name).collect(),
    })
}

#[tauri::command]
pub async fn warmer_apply(
    core: State<'_, Core>,
    source_user_id: i64,
    ids: Vec<i64>,
    get_free: bool,
) -> Result<Vec<Warmed>, String> {
    let look = avatar(&core.web, source_user_id).await?;
    let mut results = Vec::new();
    for (i, account) in stored_cookies(&core.store, &ids)
        .map_err(text)?
        .into_iter()
        .enumerate()
    {
        if i > 0 {
            tokio::time::sleep(GAP).await;
        }
        let outcome = async {
            let cookie = unprotect(&account.blob).map_err(text)?;
            let proxy = proxy_url(&core.store, account.proxy_id)?;
            let web = core.web.via(proxy.as_ref()).map_err(text)?;
            warm(&web, &cookie, account.user_id, &look, get_free)
                .await
                .map_err(text)
        }
        .await;
        let warmed = match outcome {
            Ok(mut w) => {
                w.name = account.name.clone();
                w
            }
            Err(error) => Warmed {
                name: account.name.clone(),
                error: Some(error),
                ..Warmed::default()
            },
        };
        core.bus.publish(Event::AccountWarmed {
            user_id: account.user_id,
            name: account.name,
            ok: warmed.ok,
        });
        results.push(warmed);
    }
    Ok(results)
}

async fn warm(
    web: &RobloxWeb,
    cookie: &Secret,
    user_id: i64,
    look: &Avatar,
    get_free: bool,
) -> Result<Warmed, WebError> {
    let mut wear = Vec::new();
    let mut missing = Vec::new();
    for asset in &look.assets {
        let url = format!(
            "https://inventory.roblox.com/v1/users/{user_id}/items/Asset/{}/is-owned",
            asset.id
        );
        if web.get::<bool>(&url, Some(cookie)).await? {
            wear.push(asset.clone());
        } else {
            missing.push(asset.clone());
        }
    }

    let mut got_free = 0;
    if get_free && !missing.is_empty() {
        for id in get_free_items(web, cookie, user_id, &missing).await? {
            if let Some(i) = missing.iter().position(|a| a.id == id) {
                wear.push(missing.remove(i));
                got_free += 1;
            }
        }
    }

    web.post::<Value, _>(
        "https://avatar.roblox.com/v1/avatar/set-player-avatar-type",
        Some(cookie),
        &json!({ "playerAvatarType": look.player_avatar_type }),
    )
    .await?;
    web.post::<Value, _>(
        "https://avatar.roblox.com/v1/avatar/set-scales",
        Some(cookie),
        &look.scales,
    )
    .await?;
    web.post::<Value, _>(
        "https://avatar.roblox.com/v2/avatar/set-body-colors",
        Some(cookie),
        &look.body_color3s,
    )
    .await?;
    let worn: Value = web
        .post(
            "https://avatar.roblox.com/v2/avatar/set-wearing-assets",
            Some(cookie),
            &json!({ "assets": wear }),
        )
        .await?;
    let refused = worn["invalidAssetIds"].as_array().map_or(0, Vec::len);

    Ok(Warmed {
        ok: true,
        worn: wear.len() - refused,
        got_free,
        skipped: missing.into_iter().map(|a| a.name).collect(),
        ..Warmed::default()
    })
}

async fn get_free_items(
    web: &RobloxWeb,
    cookie: &Secret,
    user_id: i64,
    missing: &[Asset],
) -> Result<Vec<i64>, WebError> {
    let items: Vec<Value> = missing
        .iter()
        .map(|a| json!({ "itemType": "Asset", "id": a.id }))
        .collect();
    let catalog: Data<offer::CatalogItem> = web
        .post(
            "https://catalog.roblox.com/v1/catalog/items/details",
            Some(cookie),
            &json!({ "items": items }),
        )
        .await?;
    let collectibles: Vec<String> = catalog
        .data
        .iter()
        .filter(|item| offer::catalog_free(item))
        .filter_map(|item| item.collectible_item_id.clone())
        .collect();
    if collectibles.is_empty() {
        return Ok(Vec::new());
    }
    let market: Vec<offer::MarketItem> = web
        .post(
            "https://apis.roblox.com/marketplace-items/v1/items/details",
            Some(cookie),
            &json!({ "itemIds": collectibles }),
        )
        .await?;

    let mut got = Vec::new();
    for item in market.iter().filter(|m| offer::market_free(m)) {
        let body = json!({
            "collectibleItemId": item.collectible_item_id,
            "collectibleProductId": item.collectible_product_id,
            "expectedCost": 0,
            "expectedCurrency": 1,
            "expectedPurchaserId": user_id.to_string(),
            "expectedPurchaserType": "User",
            "expectedSellerId": item.creator_id,
            "expectedSellerType": item.creator_type,
            "idempotencyKey": guid(),
        });
        let url = format!(
            "https://apis.roblox.com/marketplace-sales/v1/item/{}/purchase-item",
            item.collectible_item_id
        );
        let result: Value = web.post(&url, Some(cookie), &body).await?;
        if result["purchased"].as_bool() == Some(true) {
            got.push(item.item_target_id);
        }
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
    Ok(got)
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
