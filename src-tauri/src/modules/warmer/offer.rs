use serde::Deserialize;

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogItem {
    pub price: Option<i64>,
    pub price_status: Option<String>,
    pub collectible_item_id: Option<String>,
    pub is_off_sale: Option<bool>,
    pub sale_location_type: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketItem {
    pub collectible_item_id: String,
    pub collectible_product_id: Option<String>,
    pub price: Option<i64>,
    pub creator_id: i64,
    pub creator_type: String,
    pub item_target_id: i64,
}

pub fn catalog_free(item: &CatalogItem) -> bool {
    item.price == Some(0)
        && item.price_status.as_deref() == Some("Free")
        && item.is_off_sale != Some(true)
        && item.collectible_item_id.is_some()
        && item
            .sale_location_type
            .as_deref()
            .is_none_or(|place| place.starts_with("Shop"))
}

pub fn market_free(item: &MarketItem) -> bool {
    item.price == Some(0) && item.collectible_product_id.is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog(json: &str) -> CatalogItem {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn only_free_on_sale_collectibles_count() {
        assert!(catalog_free(&catalog(
            r#"{"id":1,"price":0,"priceStatus":"Free","collectibleItemId":"a","saleLocationType":"ShopOnly"}"#
        )));
        for json in [
            r#"{"id":1,"price":5,"priceStatus":"Free","collectibleItemId":"a"}"#,
            r#"{"id":1,"price":0,"priceStatus":"Off Sale","collectibleItemId":"a"}"#,
            r#"{"id":1,"price":0,"priceStatus":"Free","collectibleItemId":"a","isOffSale":true}"#,
            r#"{"id":1,"price":0,"priceStatus":"Free"}"#,
            r#"{"id":1,"price":0,"priceStatus":"Free","collectibleItemId":"a","saleLocationType":"ExperiencesDevApiOnly"}"#,
            r#"{"id":1,"isOffSale":true}"#,
        ] {
            assert!(!catalog_free(&catalog(json)), "{json}");
        }
    }

    #[test]
    fn market_price_must_still_be_zero() {
        let item = |price: i64| MarketItem {
            collectible_item_id: "a".into(),
            collectible_product_id: Some("p".into()),
            price: Some(price),
            creator_id: 1,
            creator_type: "User".into(),
            item_target_id: 9,
        };
        assert!(market_free(&item(0)));
        assert!(!market_free(&item(1)));
    }
}
