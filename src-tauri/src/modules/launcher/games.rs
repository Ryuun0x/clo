use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};

use crate::app_core::{Core, Event, RobloxWeb};

const FAVORITES: &str = "games.favorites";
const RECENT: &str = "games.recent";
const KEEP_RECENT: usize = 12;
const MAX_RESULTS: usize = 12;
const MAX_FAVORITES: usize = 50;
const PER_GENRE: usize = 7;
const CHART_SIZE: usize = 100;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Game {
    pub place_id: i64,
    pub universe_id: i64,
    pub name: String,
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub players: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub favorites: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub likes: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    favorites: Vec<Game>,
    recent: Vec<Game>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Search {
    #[serde(default)]
    search_results: Vec<Group>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Group {
    #[serde(default)]
    content_group_type: String,
    #[serde(default)]
    contents: Vec<Hit>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Hit {
    #[serde(default)]
    universe_id: i64,
    #[serde(default)]
    root_place_id: i64,
    #[serde(default)]
    name: String,
    player_count: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Universe {
    universe_id: Option<i64>,
}

#[derive(Deserialize)]
struct List<T> {
    data: Vec<T>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Details {
    id: i64,
    root_place_id: i64,
    name: String,
    playing: Option<i64>,
    favorited_count: Option<i64>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Votes {
    up_votes: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Icon {
    target_id: i64,
    image_url: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Server {
    id: String,
    #[serde(default)]
    max_players: i32,
    #[serde(default)]
    playing: i32,
    fps: Option<f64>,
    ping: Option<i32>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerPage {
    #[serde(default, rename(deserialize = "data"))]
    servers: Vec<Server>,
    next_page_cursor: Option<String>,
}

#[tauri::command]
pub async fn servers_list(
    core: State<'_, Core>,
    place_id: i64,
    cursor: Option<String>,
    most_first: bool,
) -> Result<ServerPage, String> {
    if place_id <= 0 {
        return Err("Pick a game first".into());
    }
    let mut url = format!(
        "https://games.roblox.com/v1/games/{place_id}/servers/0?sortOrder={}&excludeFullGames=true&limit=100",
        if most_first { "Desc" } else { "Asc" }
    );
    if let Some(cursor) = cursor.filter(|c| !c.is_empty()) {
        url.push_str("&cursor=");
        url.push_str(&encode(&cursor));
    }
    core.web.get(&url, None).await.map_err(|e| {
        let e = e.to_string();
        if e.contains("429") {
            "Roblox is limiting server lists right now; try again in a few seconds".into()
        } else {
            format!("Couldn't load servers: {e}")
        }
    })
}

#[derive(Deserialize)]
struct Charts {
    sorts: Vec<Chart>,
}

#[derive(Deserialize)]
struct Chart {
    #[serde(default)]
    games: Vec<Charted>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Charted {
    universe_id: i64,
    root_place_id: i64,
    name: String,
    player_count: Option<i64>,
    #[serde(default)]
    is_sponsored: bool,
    content_maturity: Option<String>,
    #[serde(rename = "genreL1")]
    genre: Option<String>,
}

fn varied(charts: Charts) -> Vec<Game> {
    let mut found: Vec<Charted> = charts
        .sorts
        .into_iter()
        .flat_map(|s| s.games)
        .filter(|g| !g.is_sponsored && g.root_place_id > 0)
        .filter(|g| matches!(g.content_maturity.as_deref(), Some("minimal" | "mild")))
        .collect();
    found.sort_by_key(|g| std::cmp::Reverse(g.player_count));
    let mut games: Vec<Game> = Vec::new();
    for g in found {
        let Some(genre) = g.genre.filter(|s| !s.is_empty()) else {
            continue;
        };
        let same = games
            .iter()
            .filter(|x| x.genre.as_ref() == Some(&genre))
            .count();
        if same < PER_GENRE
            && games.len() < CHART_SIZE
            && games.iter().all(|x| x.universe_id != g.universe_id)
        {
            games.push(Game {
                place_id: g.root_place_id,
                universe_id: g.universe_id,
                name: g.name,
                players: g.player_count,
                genre: Some(genre),
                ..Game::default()
            });
        }
    }
    games
}

pub async fn popular(web: &RobloxWeb) -> Result<Vec<Game>, String> {
    let url = "https://apis.roblox.com/explore-api/v1/get-sorts?sessionId=clo&device=computer&country=all";
    let charts = web.get(url, None).await.map_err(|e| e.to_string())?;
    let mut games = varied(charts);
    add_icons(web, &mut games).await;
    Ok(games)
}

fn encode(text: &str) -> String {
    url::form_urlencoded::byte_serialize(text.as_bytes()).collect()
}

fn ids(games: &[Game]) -> String {
    games
        .iter()
        .map(|g| g.universe_id.to_string())
        .collect::<Vec<_>>()
        .join(",")
}

async fn add_icons(web: &RobloxWeb, games: &mut [Game]) {
    if games.is_empty() {
        return;
    }
    let url = format!(
        "https://thumbnails.roblox.com/v1/games/icons?universeIds={}&size=150x150&format=Webp&isCircular=false",
        ids(games)
    );
    let Ok(icons) = web.get::<List<Icon>>(&url, None).await else {
        return;
    };
    let by_id: HashMap<i64, String> = icons
        .data
        .into_iter()
        .filter_map(|i| Some((i.target_id, i.image_url?)))
        .collect();
    for g in games {
        g.icon = by_id.get(&g.universe_id).cloned();
    }
}

async fn lookup(web: &RobloxWeb, place_id: i64) -> Result<Game, String> {
    let universe = web
        .get::<Universe>(
            &format!("https://apis.roblox.com/universes/v1/places/{place_id}/universe"),
            None,
        )
        .await
        .map_err(|e| e.to_string())?
        .universe_id
        .ok_or("No game has that Place ID")?;
    let details = web
        .get::<List<Details>>(
            &format!("https://games.roblox.com/v1/games?universeIds={universe}"),
            None,
        )
        .await
        .map_err(|e| e.to_string())?
        .data
        .pop()
        .ok_or("No game has that Place ID")?;
    let mut game = [Game {
        place_id,
        universe_id: details.id,
        name: details.name,
        icon: None,
        players: details.playing,
        favorites: details.favorited_count,
        genre: None,
        likes: web
            .get::<List<Votes>>(
                &format!("https://games.roblox.com/v1/games/votes?universeIds={universe}"),
                None,
            )
            .await
            .ok()
            .and_then(|v| v.data.first().map(|v| v.up_votes)),
    }];
    if place_id != details.root_place_id {
        game[0].name = format!("{} (place {place_id})", game[0].name);
    }
    add_icons(web, &mut game).await;
    let [game] = game;
    Ok(game)
}

#[tauri::command]
pub async fn games_search(core: State<'_, Core>, query: String) -> Result<Vec<Game>, String> {
    search(&core.web, &query).await
}

async fn search(web: &RobloxWeb, query: &str) -> Result<Vec<Game>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    if let Ok(place_id) = query.parse::<i64>() {
        return Ok(vec![lookup(web, place_id).await?]);
    }
    let url = format!(
        "https://apis.roblox.com/search-api/omni-search?searchQuery={}&sessionId={}&pageType=all",
        encode(query),
        crate::modules::warmer::guid()
    );
    let found = web
        .get::<Search>(&url, None)
        .await
        .map_err(|e| e.to_string())?;
    let mut games: Vec<Game> = found
        .search_results
        .into_iter()
        .filter(|g| g.content_group_type == "Game")
        .flat_map(|g| g.contents)
        .filter(|h| h.root_place_id > 0)
        .take(MAX_RESULTS)
        .map(|h| Game {
            place_id: h.root_place_id,
            universe_id: h.universe_id,
            name: h.name,
            icon: None,
            players: h.player_count,
            ..Game::default()
        })
        .collect();
    add_icons(web, &mut games).await;
    Ok(games)
}

fn list(core: &Core, key: &str) -> Vec<Game> {
    core.store.setting(key).unwrap_or_default()
}

#[tauri::command]
pub fn games_saved(core: State<'_, Core>) -> Saved {
    Saved {
        favorites: list(&core, FAVORITES),
        recent: list(&core, RECENT),
    }
}

#[tauri::command]
pub fn games_favorite(core: State<'_, Core>, game: Game, on: bool) -> Result<(), String> {
    let mut favorites = list(&core, FAVORITES);
    favorites.retain(|g| g.place_id != game.place_id);
    if on {
        if favorites.len() >= MAX_FAVORITES {
            return Err(format!("Up to {MAX_FAVORITES} favorite games"));
        }
        favorites.push(bare(game));
    }
    core.store
        .set_setting(FAVORITES, &favorites)
        .map_err(|e| e.to_string())?;
    core.bus.publish(Event::SettingsChanged {
        area: "games".into(),
    });
    Ok(())
}

fn bare(game: Game) -> Game {
    Game {
        players: None,
        favorites: None,
        likes: None,
        ..game
    }
}

fn push_recent(mut recent: Vec<Game>, game: Game) -> Vec<Game> {
    recent.retain(|g| g.place_id != game.place_id);
    recent.insert(0, game);
    recent.truncate(KEEP_RECENT);
    recent
}

pub fn remember(app: &AppHandle, place_id: i64) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let core = app.state::<Core>();
        let known = list(&core, FAVORITES)
            .into_iter()
            .chain(list(&core, RECENT))
            .find(|g| g.place_id == place_id);
        let game = match known {
            Some(g) => g,
            None => lookup(&core.web, place_id).await.unwrap_or(Game {
                place_id,
                name: format!("Place {place_id}"),
                ..Game::default()
            }),
        };
        let recent = push_recent(list(&core, RECENT), bare(game));
        if core.store.set_setting(RECENT, &recent).is_ok() {
            core.bus.publish(Event::SettingsChanged {
                area: "games".into(),
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_charts_become_a_mix_without_adverts_or_mature_games() {
        let charts = serde_json::from_str(
            r#"{"sorts":[{"games":[
            {"universeId":1,"rootPlaceId":11,"name":"small","playerCount":5,"contentMaturity":"minimal","genreL1":"RPG"},
            {"universeId":2,"rootPlaceId":12,"name":"big","playerCount":9,"contentMaturity":"mild","genreL1":"Puzzle"},
            {"universeId":3,"rootPlaceId":13,"name":"mature","playerCount":9,"contentMaturity":"moderate","genreL1":"RPG"},
            {"universeId":4,"rootPlaceId":14,"name":"advert","isSponsored":true,"contentMaturity":"mild","genreL1":"RPG"}]},
            {"games":[{"universeId":1,"rootPlaceId":11,"name":"small","playerCount":5,"contentMaturity":"minimal","genreL1":"RPG"}]},
            {}]}"#,
        )
        .unwrap();
        let places: Vec<i64> = varied(charts).iter().map(|g| g.place_id).collect();
        assert_eq!(places, [12, 11]);
    }

    #[test]
    #[ignore = "calls Roblox"]
    fn finds_popular_games_of_many_kinds() {
        let games = tauri::async_runtime::block_on(popular(&RobloxWeb::new().unwrap())).unwrap();
        let kinds: std::collections::HashSet<_> = games.iter().map(|g| g.genre.clone()).collect();
        println!("{} games, {kinds:?}", games.len());
        assert!(kinds.len() >= 8);
        assert!(games.iter().all(|g| g.icon.is_some()));
    }

    #[test]
    fn reads_a_server_page() {
        let page: ServerPage = serde_json::from_str(
            r#"{"previousPageCursor":null,"nextPageCursor":"abc","data":[{"id":"26a9bc41-bbb4-4162-a86b-0e2267534e65","maxPlayers":15,"playing":10,"playerTokens":[],"players":[],"fps":59.8,"ping":151},{"id":"x","maxPlayers":8,"playing":1,"fps":null,"ping":null}]}"#,
        )
        .unwrap();
        assert_eq!(page.servers.len(), 2);
        assert_eq!(page.servers[0].ping, Some(151));
        assert_eq!(page.servers[1].fps, None);
        assert_eq!(page.next_page_cursor.as_deref(), Some("abc"));
        assert!(
            serde_json::to_string(&page)
                .unwrap()
                .contains("\"servers\"")
        );
    }

    fn game(place_id: i64) -> Game {
        Game {
            place_id,
            ..Game::default()
        }
    }

    #[test]
    fn recent_puts_the_newest_first_without_repeats() {
        let mut recent = Vec::new();
        for id in 1..=20 {
            recent = push_recent(recent, game(id));
        }
        recent = push_recent(recent, game(15));
        let ids: Vec<i64> = recent.iter().map(|g| g.place_id).collect();
        assert_eq!(ids.len(), KEEP_RECENT);
        assert_eq!(&ids[..3], &[15, 20, 19]);
        assert_eq!(ids.iter().filter(|id| **id == 15).count(), 1);
    }

    #[test]
    #[ignore = "live: calls Roblox"]
    fn searches_and_looks_up_games() {
        tauri::async_runtime::block_on(async {
            let web = RobloxWeb::new().unwrap();
            let game = lookup(&web, 920587237).await.unwrap();
            assert_eq!(game.universe_id, 383310974);
            assert!(game.icon.is_some() && game.likes.is_some() && game.favorites.is_some());
            assert!(lookup(&web, 1).await.is_err());
            let found = search(&web, "adopt me").await.unwrap();
            assert!(
                found
                    .iter()
                    .any(|g| g.place_id == 920587237 && g.icon.is_some())
            );
            assert_eq!(
                search(&web, "920587237").await.unwrap()[0].universe_id,
                383310974
            );
        });
    }
}
