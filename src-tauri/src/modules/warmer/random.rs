use std::time::{Duration, Instant};

use serde::Deserialize;
use tokio::sync::Mutex;

use super::{Api, Asset, Avatar, Data, Kind, Tell, Warmed, avatar_of, offer, patient, roll, warm};
use crate::app_core::{RobloxWeb, WebError};

const FRESH: Duration = Duration::from_secs(60 * 60);
const PAGES: usize = 5;
const KINDS: [&str; 19] = [
    "Shirt",
    "Pants",
    "TShirt",
    "Hat",
    "HairAccessory",
    "FaceAccessory",
    "NeckAccessory",
    "ShoulderAccessory",
    "FrontAccessory",
    "BackAccessory",
    "WaistAccessory",
    "EmoteAnimation",
    "TShirtAccessory",
    "ShirtAccessory",
    "PantsAccessory",
    "JacketAccessory",
    "SweaterAccessory",
    "ShortsAccessory",
    "DressSkirtAccessory",
];

static FREE: Mutex<Option<(Instant, Vec<Asset>)>> = Mutex::const_new(None);

struct Slot {
    kind: &'static str,
    catalog: &'static str,
    always: bool,
}

const fn slot(kind: &'static str, catalog: &'static str, always: bool) -> Slot {
    Slot {
        kind,
        catalog,
        always,
    }
}

const SLOTS: [Slot; 6] = [
    slot("Shirt", "Category=3&Subcategory=56", true),
    slot("Pants", "Category=3&Subcategory=57", true),
    slot("HairAccessory", "Category=18&Subcategory=20", true),
    slot("Hat", "Category=11&Subcategory=54", false),
    slot("FaceAccessory", "Category=11&Subcategory=21", false),
    slot("BackAccessory", "", false),
];

#[derive(Deserialize)]
pub struct Found {
    pub id: i64,
    pub name: String,
    #[serde(flatten)]
    pub offer: offer::CatalogItem,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    asset_id: i64,
    name: String,
    asset_type: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Page {
    data: Vec<Row>,
    next_page_cursor: Option<String>,
}

pub struct Owned {
    items: Vec<Asset>,
    all: bool,
}

impl Owned {
    pub fn has(&self, id: i64) -> bool {
        self.items.iter().any(|a| a.id == id)
    }

    pub fn knows(&self, asset: &Asset) -> Option<bool> {
        if self.has(asset.id) {
            return Some(true);
        }
        (self.all && KINDS.contains(&asset.kind.name.as_str())).then_some(false)
    }
}

pub fn item(id: i64, name: String, kind: &str) -> Asset {
    Asset {
        id,
        name,
        meta: None,
        kind: Kind { name: kind.into() },
    }
}

pub async fn free_items(web: &RobloxWeb, tell: Tell<'_>) -> Result<Vec<Asset>, WebError> {
    let mut kept = FREE.lock().await;
    if let Some((at, items)) = &*kept
        && at.elapsed() < FRESH
    {
        return Ok(items.clone());
    }
    let mut items = Vec::new();
    for slot in SLOTS.iter().filter(|s| !s.catalog.is_empty()) {
        let url = format!(
            "https://catalog.roblox.com/v1/search/items/details?{}&MinPrice=0&MaxPrice=0&salesTypeFilter=1&CreatorTargetId=1&CreatorType=User&Limit=30",
            slot.catalog
        );
        let page: Data<Found> = patient(tell, || web.get(&url, None)).await?;
        items.extend(
            page.data
                .into_iter()
                .filter(|f| offer::catalog_free(&f.offer))
                .map(|f| item(f.id, f.name, slot.kind)),
        );
    }
    *kept = Some((Instant::now(), items.clone()));
    Ok(items)
}

pub async fn owned_items(api: &Api<'_>) -> Result<Owned, WebError> {
    let mut items = Vec::new();
    let mut cursor = String::new();
    for _ in 0..PAGES {
        let url = format!(
            "https://inventory.roblox.com/v2/users/{}/inventory?assetTypes={}&limit=100&sortOrder=Desc&cursor={cursor}",
            api.user_id,
            KINDS.join(",")
        );
        let page: Page = api.get(&url).await?;
        items.extend(
            page.data
                .into_iter()
                .map(|o| item(o.asset_id, o.name, &o.asset_type)),
        );
        match page.next_page_cursor {
            Some(next) if !next.is_empty() => cursor = next,
            _ => return Ok(Owned { items, all: true }),
        }
    }
    Ok(Owned { items, all: false })
}

fn outfit(
    worn: &[Asset],
    choices: &[Asset],
    mut roll: impl FnMut(usize) -> usize,
) -> (Vec<Asset>, Vec<Asset>) {
    let mut keep: Vec<Asset> = worn
        .iter()
        .filter(|a| SLOTS.iter().all(|s| s.kind != a.kind.name))
        .cloned()
        .collect();
    let mut picks = Vec::new();
    for slot in &SLOTS {
        let some: Vec<&Asset> = choices
            .iter()
            .filter(|a| a.kind.name == slot.kind)
            .collect();
        if some.is_empty() {
            keep.extend(worn.iter().filter(|a| a.kind.name == slot.kind).cloned());
        } else if slot.always || roll(2) == 0 {
            picks.push(some[roll(some.len())].clone());
        }
    }
    (keep, picks)
}

pub async fn dress(api: &Api<'_>, owned: &Owned, free: &[Asset]) -> Result<Warmed, WebError> {
    let now = patient(api.tell, || avatar_of(&api.web, api.user_id)).await?;
    let mut choices = owned.items.clone();
    choices.extend(free.iter().filter(|f| !owned.has(f.id)).cloned());
    let (keep, picks) = outfit(&now.assets, &choices, roll);
    let look = Avatar {
        assets: picks,
        ..now
    };
    warm(api, &look, &keep, owned, !free.is_empty()).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outfit_has_one_of_each_and_keeps_the_rest() {
        let worn = [
            item(1, "old shirt".into(), "Shirt"),
            item(2, "head".into(), "DynamicHead"),
            item(3, "old hair".into(), "HairAccessory"),
        ];
        let choices = [
            item(10, "a".into(), "Shirt"),
            item(11, "b".into(), "Shirt"),
            item(12, "c".into(), "Pants"),
            item(13, "d".into(), "Hat"),
        ];
        let ids = |list: &[Asset]| list.iter().map(|a| a.id).collect::<Vec<_>>();
        let (keep, picks) = outfit(&worn, &choices, |n| n - 1);
        assert_eq!(ids(&keep), [2, 3]);
        assert_eq!(ids(&picks), [11, 12]);
        let (_, picks) = outfit(&worn, &choices, |_| 0);
        assert_eq!(ids(&picks), [10, 12, 13]);
    }

    #[test]
    fn the_wardrobe_only_says_no_when_it_was_read_to_the_end() {
        let shirt = item(1, "a".into(), "Shirt");
        let head = item(2, "b".into(), "DynamicHead");
        let owned = |ids: &[i64], all| Owned {
            items: ids.iter().map(|i| item(*i, "x".into(), "Shirt")).collect(),
            all,
        };
        assert_eq!(owned(&[1], false).knows(&shirt), Some(true));
        assert_eq!(owned(&[], true).knows(&shirt), Some(false));
        assert_eq!(owned(&[], false).knows(&shirt), None);
        assert_eq!(owned(&[], true).knows(&head), None);
    }

    #[test]
    #[ignore = "calls Roblox"]
    fn finds_free_items_for_every_slot() {
        let web = RobloxWeb::new().unwrap();
        let items = tauri::async_runtime::block_on(free_items(&web, &|_| {})).unwrap();
        for slot in SLOTS.iter().filter(|s| !s.catalog.is_empty()) {
            let n = items.iter().filter(|i| i.kind.name == slot.kind).count();
            println!("{}: {n}", slot.kind);
            assert!(n > 0, "{}", slot.kind);
        }
    }
}
