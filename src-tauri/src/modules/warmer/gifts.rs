use std::time::{Duration, Instant};

use serde::Deserialize;
use tokio::sync::Mutex;

use super::{Asset, Data, Tell, offer, patient, random::Found, random::item};
use crate::app_core::{RobloxWeb, WebError};

const FRESH: Duration = Duration::from_secs(60 * 60);
const HAIR: i64 = 41;
const SHELVES: [&str; 2] = ["Category=11", "Category=12"];

static GIFTS: Mutex<Option<(Instant, Vec<Asset>)>> = Mutex::const_new(None);

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Gift {
    asset_type: Option<i64>,
    #[serde(flatten)]
    found: Found,
}

fn pick(shelf: Vec<Gift>) -> impl Iterator<Item = Asset> {
    shelf
        .into_iter()
        .filter(|g| g.asset_type.is_some_and(|kind| kind != HAIR))
        .filter(|g| offer::catalog_free(&g.found.offer))
        .map(|g| item(g.found.id, g.found.name, "Gift"))
}

pub async fn official(web: &RobloxWeb, tell: Tell<'_>) -> Result<Vec<Asset>, WebError> {
    let mut kept = GIFTS.lock().await;
    if let Some((at, items)) = &*kept
        && at.elapsed() < FRESH
    {
        return Ok(items.clone());
    }
    let mut items = Vec::new();
    for shelf in SHELVES {
        let url = format!(
            "https://catalog.roblox.com/v1/search/items/details?{shelf}&SortType=3&MinPrice=0&MaxPrice=0&salesTypeFilter=1&CreatorTargetId=1&CreatorType=User&Limit=30"
        );
        let page: Data<Gift> = patient(tell, || web.get(&url, None)).await?;
        items.extend(pick(page.data));
    }
    *kept = Some((Instant::now(), items.clone()));
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prizes_from_games_bundles_and_hair_are_not_gifts() {
        let shelf = serde_json::from_str(
            r#"[
            {"id":1,"name":"fedora","assetType":8,"price":0,"priceStatus":"Free","collectibleItemId":"a","saleLocationType":"ShopAndAllExperiences"},
            {"id":2,"name":"prize","assetType":8,"price":0,"priceStatus":"Free","collectibleItemId":"b","saleLocationType":"ExperiencesDevApiOnly"},
            {"id":3,"name":"bundle","price":0,"priceStatus":"Free","collectibleItemId":"c","saleLocationType":"ShopAndAllExperiences"},
            {"id":4,"name":"hair","assetType":41,"price":0,"priceStatus":"Free","collectibleItemId":"d","saleLocationType":"ShopAndAllExperiences"},
            {"id":5,"name":"paid","assetType":8,"price":5,"collectibleItemId":"e","saleLocationType":"ShopAndAllExperiences"}
        ]"#,
        )
        .unwrap();
        assert_eq!(pick(shelf).map(|a| a.id).collect::<Vec<_>>(), [1]);
    }

    #[test]
    #[ignore = "calls Roblox"]
    fn finds_gifts() {
        let web = RobloxWeb::new().unwrap();
        let gifts = tauri::async_runtime::block_on(official(&web, &|_| {})).unwrap();
        println!("{} gifts", gifts.len());
        assert!(!gifts.is_empty());
    }
}
