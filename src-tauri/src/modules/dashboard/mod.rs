mod pictures;

use std::collections::HashMap;

use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tokio::sync::broadcast::error::RecvError;

use crate::app_core::{Core, Event, Group, Item, Level, Report, Result, Stat, Store};

pub use pictures::*;

const MODULE: &str = "dashboard";
const SAMPLE_EVERY: i64 = 300;
const HOUR: i64 = 3600;
const DAY: i64 = 86_400;
const PULL_DAYS: i64 = 90;
const HISTORY_DAYS: i64 = 31;
const MOVED_WITHIN: i64 = 600;
const MOST_AT_ONCE: usize = 20;
const RARE: [&str; 4] = ["Mythic", "Limited", "Secret", "Divine"];
const SUMMONS: &str = "Heroes";
const COUNTED: [&str; 2] = ["Gear", "Pets"];

pub const DASHBOARD_V1: &str = "CREATE TABLE game_states (
        user_id INTEGER PRIMARY KEY,
        place_id INTEGER,
        at INTEGER NOT NULL,
        title TEXT NOT NULL,
        stats TEXT NOT NULL,
        groups TEXT NOT NULL
    );
    CREATE TABLE game_samples (
        user_id INTEGER NOT NULL,
        place_id INTEGER,
        key TEXT NOT NULL,
        at INTEGER NOT NULL,
        value REAL NOT NULL
    );
    CREATE INDEX game_samples_user ON game_samples (user_id, key, at);
    CREATE TABLE pulls (
        id INTEGER PRIMARY KEY,
        user_id INTEGER NOT NULL,
        place_id INTEGER,
        at INTEGER NOT NULL,
        name TEXT NOT NULL,
        rarity TEXT,
        color TEXT,
        count INTEGER NOT NULL,
        is_new INTEGER NOT NULL
    );
    CREATE INDEX pulls_user ON pulls (user_id, id);";

pub const DASHBOARD_V2: &str = "ALTER TABLE pulls ADD COLUMN icons TEXT NOT NULL DEFAULT '[]'";

pub const DASHBOARD_V3: &str = "ALTER TABLE pulls ADD COLUMN source TEXT NOT NULL DEFAULT 'Heroes';
    CREATE TABLE game_hours (
        user_id INTEGER NOT NULL,
        place_id INTEGER NOT NULL,
        key TEXT NOT NULL,
        hour INTEGER NOT NULL,
        gained REAL NOT NULL,
        PRIMARY KEY (user_id, place_id, key, hour)
    ) WITHOUT ROWID;
    INSERT INTO game_hours
    SELECT user_id, place_id, key, hour, sum(gained) FROM (
        SELECT user_id, place_id, key, at / 3600 * 3600 AS hour,
            value - lag(value) OVER (PARTITION BY user_id, place_id, key ORDER BY at) AS gained
        FROM game_samples WHERE place_id IS NOT NULL
    ) WHERE gained > 0 GROUP BY 1, 2, 3, 4;";

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Earned {
    per_hour: Option<f64>,
    day: f64,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameState {
    user_id: i64,
    place_id: Option<i64>,
    at: i64,
    title: String,
    stats: Vec<Stat>,
    earned: HashMap<String, Earned>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Owner {
    user_id: i64,
    count: f64,
    note: Option<String>,
    equipped: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Held {
    name: String,
    rarity: Option<String>,
    color: Option<String>,
    icons: Vec<String>,
    owners: Vec<Owner>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeldGroup {
    name: String,
    items: Vec<Held>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Gain {
    key: String,
    hour: i64,
    value: f64,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Pull {
    id: i64,
    user_id: i64,
    at: i64,
    name: String,
    rarity: Option<String>,
    color: Option<String>,
    count: i64,
    is_new: bool,
    icons: Vec<String>,
    source: String,
}

#[derive(Debug, Clone, PartialEq)]
struct Lost {
    name: String,
    rarity: String,
    user_id: i64,
    at: i64,
}

type Counts = HashMap<(String, String, String), (f64, Item)>;

fn rare_counts(groups: &[Group]) -> Counts {
    let mut counts = Counts::new();
    for group in groups.iter().filter(|g| COUNTED.contains(&&*g.name)) {
        for item in &group.items {
            let Some(rarity) = item.rarity.as_deref().filter(|r| RARE.contains(r)) else {
                continue;
            };
            let key = (group.name.clone(), item.name.clone(), rarity.to_owned());
            counts.entry(key).or_insert_with(|| (0.0, item.clone())).0 += item.count;
        }
    }
    counts
}

fn save_finds(
    tx: &rusqlite::Transaction,
    lost: &mut Vec<Lost>,
    (user_id, place_id): (i64, Option<i64>),
    (before, after): (&[Group], &[Group]),
    now: i64,
) -> rusqlite::Result<()> {
    lost.retain(|l| now - l.at <= MOVED_WITHIN);
    let filled =
        |groups: &[Group], name: &str| groups.iter().any(|g| g.name == name && !g.items.is_empty());
    let known: Vec<&str> = COUNTED
        .into_iter()
        .filter(|name| filled(before, name) && filled(after, name))
        .collect();
    let (mut old, new) = (rare_counts(before), rare_counts(after));
    for (key, (count, item)) in new {
        let had = old.remove(&key).map_or(0.0, |(n, _)| n);
        old.insert(key, (had - count, item));
    }
    for ((group, name, rarity), (less, item)) in old {
        if !known.contains(&&*group) {
            continue;
        }
        let times = (less.abs() as usize).min(MOST_AT_ONCE);
        for _ in 0..times {
            if less > 0.0 {
                let undone = tx.execute(
                    "DELETE FROM pulls WHERE id = (SELECT id FROM pulls
                     WHERE name = ?1 AND rarity = ?2 AND source = ?3 AND user_id <> ?4 AND at >= ?5
                     ORDER BY id DESC LIMIT 1)",
                    params![name, rarity, group, user_id, now - MOVED_WITHIN],
                )?;
                if undone == 0 {
                    lost.push(Lost {
                        name: name.clone(),
                        rarity: rarity.clone(),
                        user_id,
                        at: now,
                    });
                }
            } else if let Some(i) = lost
                .iter()
                .position(|l| l.name == name && l.rarity == rarity && l.user_id != user_id)
            {
                lost.remove(i);
            } else {
                tx.execute(
                    "INSERT INTO pulls (user_id, place_id, at, name, rarity, color, count, is_new, icons, source)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, 1, 0, ?7, ?8)",
                    params![
                        user_id,
                        place_id,
                        now,
                        name,
                        rarity,
                        item.color,
                        serde_json::to_string(&item.icons).unwrap_or_default(),
                        group
                    ],
                )?;
            }
        }
    }
    Ok(())
}

fn save(
    store: &Store,
    lost: &mut Vec<Lost>,
    user_id: i64,
    place_id: Option<i64>,
    report: &Report,
    now: i64,
) -> Result<()> {
    let stats = serde_json::to_string(&report.stats)?;
    let groups = report
        .groups
        .as_ref()
        .map(serde_json::to_string)
        .transpose()?;
    let icons = report
        .pulls
        .iter()
        .map(|p| serde_json::to_string(&p.icons))
        .collect::<std::result::Result<Vec<_>, _>>()?;
    store.with(|c| {
        let known = c
            .prepare_cached("SELECT 1 FROM accounts WHERE user_id = ?1")?
            .exists([user_id])?;
        if !known {
            return Ok(());
        }
        let tx = c.unchecked_transaction()?;
        if let Some(after) = &report.groups {
            let before: Option<String> = tx
                .query_row(
                    "SELECT groups FROM game_states WHERE user_id = ?1 AND place_id IS ?2",
                    params![user_id, place_id],
                    |r| r.get(0),
                )
                .optional()?;
            let before: Vec<Group> = before
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default();
            save_finds(&tx, lost, (user_id, place_id), (&before, after), now)?;
        }
        tx.execute(
            "INSERT INTO game_states (user_id, place_id, at, title, stats, groups)
             VALUES (?1, ?2, ?3, ?4, ?5, coalesce(?6, '[]'))
             ON CONFLICT (user_id) DO UPDATE SET
                groups = coalesce(?6, iif(place_id IS excluded.place_id, groups, '[]')),
                place_id = excluded.place_id, at = excluded.at,
                title = excluded.title, stats = excluded.stats",
            params![user_id, place_id, now, report.title, stats, groups],
        )?;
        let last: Option<i64> = tx.query_row(
            "SELECT max(at) FROM game_samples WHERE user_id = ?1 AND place_id IS ?2",
            params![user_id, place_id],
            |r| r.get(0),
        )?;
        if last.is_none_or(|at| now - at >= SAMPLE_EVERY) {
            for stat in report.stats.iter().filter(|s| s.earns) {
                tx.execute(
                    "INSERT INTO game_hours (user_id, place_id, key, hour, gained)
                     SELECT ?1, ?2, ?3, ?4, ?5 - value FROM (
                        SELECT value FROM game_samples
                        WHERE user_id = ?1 AND place_id = ?2 AND key = ?3 ORDER BY at DESC LIMIT 1
                     ) WHERE ?5 > value
                     ON CONFLICT DO UPDATE SET gained = gained + excluded.gained",
                    params![user_id, place_id, stat.key, now / HOUR * HOUR, stat.value],
                )?;
                tx.execute(
                    "INSERT INTO game_samples (user_id, place_id, key, at, value)
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![user_id, place_id, stat.key, now, stat.value],
                )?;
            }
        }
        for (pull, icons) in report.pulls.iter().zip(&icons) {
            tx.execute(
                "INSERT INTO pulls (user_id, place_id, at, name, rarity, color, count, is_new, icons, source)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    user_id,
                    place_id,
                    now,
                    pull.name,
                    pull.rarity,
                    pull.color,
                    pull.count as i64,
                    pull.note.is_some(),
                    icons,
                    SUMMONS
                ],
            )?;
        }
        tx.commit()
    })
}

fn earned(samples: &[(i64, f64)], now: i64) -> Earned {
    let gain = |since: i64| {
        samples
            .windows(2)
            .filter(|w| w[0].0 >= since)
            .map(|w| (w[1].1 - w[0].1).max(0.0))
            .sum::<f64>()
    };
    let since = now - HOUR;
    let recent: Vec<i64> = samples
        .iter()
        .map(|s| s.0)
        .filter(|at| *at >= since)
        .collect();
    let span = match recent[..] {
        [first, .., last] => last - first,
        _ => 0,
    };
    Earned {
        per_hour: (span >= SAMPLE_EVERY).then(|| gain(since) * HOUR as f64 / span as f64),
        day: gain(now - DAY),
    }
}

fn overview(store: &Store, now: i64) -> Result<Vec<GameState>> {
    let (rows, samples) = store.with(|c| {
        let rows = c
            .prepare(
                "SELECT user_id, place_id, at, title, stats FROM game_states
                 WHERE user_id IN (SELECT user_id FROM accounts)",
            )?
            .query_map([], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, Option<i64>>(1)?,
                    r.get::<_, i64>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut samples: HashMap<(i64, String), Vec<(i64, f64)>> = HashMap::new();
        let mut query = c.prepare(
            "SELECT s.user_id, s.key, s.at, s.value FROM game_samples s
             JOIN game_states g ON g.user_id = s.user_id AND g.place_id IS s.place_id
             WHERE s.at >= ?1 ORDER BY s.at",
        )?;
        let mut found = query.query([now - DAY])?;
        while let Some(r) = found.next()? {
            samples
                .entry((r.get(0)?, r.get(1)?))
                .or_default()
                .push((r.get(2)?, r.get(3)?));
        }
        Ok((rows, samples))
    })?;
    rows.into_iter()
        .map(|(user_id, place_id, at, title, stats)| {
            let stats: Vec<Stat> = serde_json::from_str(&stats)?;
            let earned = stats
                .iter()
                .filter(|s| s.earns)
                .map(|s| {
                    let mut seen = samples
                        .get(&(user_id, s.key.clone()))
                        .cloned()
                        .unwrap_or_default();
                    if seen.last().is_some_and(|last| last.0 < at) {
                        seen.push((at, s.value));
                    }
                    (s.key.clone(), earned(&seen, now))
                })
                .collect();
            Ok(GameState {
                user_id,
                place_id,
                at,
                title,
                stats,
                earned,
            })
        })
        .collect()
}

fn groups(store: &Store, user_id: i64) -> Result<Vec<Group>> {
    let text: Option<String> = store.with(|c| {
        c.query_row(
            "SELECT groups FROM game_states WHERE user_id = ?1",
            [user_id],
            |r| r.get(0),
        )
        .optional()
    })?;
    Ok(text.map_or(Ok(Vec::new()), |t| serde_json::from_str(&t))?)
}

fn inventory(store: &Store, title: &str) -> Result<Vec<HeldGroup>> {
    let users = store.with(|c| {
        c.prepare(
            "SELECT user_id, groups FROM game_states
             WHERE title = ?1 AND user_id IN (SELECT user_id FROM accounts)",
        )?
        .query_map([title], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()
    })?;
    let mut all: Vec<HeldGroup> = Vec::new();
    let mut spots: HashMap<(String, String, Option<String>), usize> = HashMap::new();
    for (user_id, body) in users {
        for group in serde_json::from_str::<Vec<Group>>(&body)? {
            let at = all
                .iter()
                .position(|g| g.name == group.name)
                .unwrap_or_else(|| {
                    all.push(HeldGroup {
                        name: group.name.clone(),
                        items: Vec::new(),
                    });
                    all.len() - 1
                });
            let items = &mut all[at].items;
            for item in group.items {
                let key = (group.name.clone(), item.name.clone(), item.rarity.clone());
                let spot = *spots.entry(key).or_insert_with(|| {
                    items.push(Held {
                        name: item.name,
                        rarity: item.rarity,
                        color: item.color,
                        icons: item.icons,
                        owners: Vec::new(),
                    });
                    items.len() - 1
                });
                let owners = &mut items[spot].owners;
                match owners.iter_mut().find(|o| {
                    o.user_id == user_id && o.note == item.note && o.equipped == item.equipped
                }) {
                    Some(owner) => owner.count += item.count,
                    None => owners.push(Owner {
                        user_id,
                        count: item.count,
                        note: item.note,
                        equipped: item.equipped,
                    }),
                }
            }
        }
    }
    Ok(all)
}

fn gains(store: &Store, title: &str, user_id: Option<i64>, now: i64) -> Result<Vec<Gain>> {
    let rare = serde_json::to_string(&RARE)?;
    store.with(|c| {
        c.prepare(
            "WITH places AS (SELECT DISTINCT place_id FROM game_states WHERE title = ?1),
                users AS (SELECT user_id FROM accounts WHERE ?2 IS NULL OR user_id = ?2)
             SELECT key, hour, sum(gained) FROM game_hours
             WHERE hour >= ?3 AND place_id IN places AND user_id IN users GROUP BY key, hour
             UNION ALL
             SELECT 'finds', at / 3600 * 3600, sum(count) FROM pulls
             WHERE at >= ?3 AND place_id IN places AND user_id IN users
                AND rarity IN (SELECT value FROM json_each(?4)) GROUP BY 2",
        )?
        .query_map(
            params![title, user_id, now - HISTORY_DAYS * DAY, rare],
            |r| {
                Ok(Gain {
                    key: r.get(0)?,
                    hour: r.get(1)?,
                    value: r.get(2)?,
                })
            },
        )?
        .collect()
    })
}

fn pulls(store: &Store, user_id: Option<i64>, rarities: &[String]) -> Result<Vec<Pull>> {
    let wanted = serde_json::to_string(rarities)?;
    store.with(|c| {
        c.prepare(
            "SELECT id, user_id, at, name, rarity, color, count, is_new, icons, source FROM pulls
             WHERE (?1 IS NULL OR user_id = ?1) AND (?2 = '[]' OR rarity IN (SELECT value FROM json_each(?2)))
                AND user_id IN (SELECT user_id FROM accounts)
             ORDER BY id DESC LIMIT 200",
        )?
        .query_map(params![user_id, wanted], |r| {
            Ok(Pull {
                id: r.get(0)?,
                user_id: r.get(1)?,
                at: r.get(2)?,
                name: r.get(3)?,
                rarity: r.get(4)?,
                color: r.get(5)?,
                count: r.get(6)?,
                is_new: r.get(7)?,
                icons: serde_json::from_str(&r.get::<_, String>(8)?).unwrap_or_default(),
                source: r.get(9)?,
            })
        })?
        .collect()
    })
}

fn tidy(store: &Store, now: i64) -> Result<()> {
    store.with(|c| {
        c.execute("DELETE FROM game_samples WHERE at < ?1", [now - DAY])?;
        c.execute("DELETE FROM pulls WHERE at < ?1", [now - PULL_DAYS * DAY])?;
        c.execute(
            "DELETE FROM game_hours WHERE hour < ?1",
            [now - PULL_DAYS * DAY],
        )?;
        Ok(())
    })
}

fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

pub fn start(app: &AppHandle) -> Result<()> {
    let core = app.state::<Core>();
    tidy(&core.store, now())?;
    let (store, bus) = (core.store.clone(), core.bus.clone());
    let mut events = bus.subscribe();
    std::thread::Builder::new()
        .name(MODULE.into())
        .spawn(move || {
            let mut tidied = now();
            let mut lost = Vec::new();
            loop {
                match events.blocking_recv() {
                    Ok(Event::AccountReported {
                        user_id,
                        place_id,
                        report,
                    }) => {
                        let at = now();
                        let mut saved = save(&store, &mut lost, user_id, place_id, &report, at);
                        if at - tidied > DAY {
                            tidied = at;
                            saved = saved.and_then(|()| tidy(&store, at));
                        }
                        if let Err(e) = saved {
                            bus.log(MODULE, Level::Warn, format!("report not saved: {e}"));
                        }
                    }
                    Ok(_) | Err(RecvError::Lagged(_)) => {}
                    Err(RecvError::Closed) => return,
                }
            }
        })?;
    Ok(())
}

#[tauri::command(async)]
pub fn dashboard_overview(core: State<'_, Core>) -> std::result::Result<Vec<GameState>, String> {
    overview(&core.store, now()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn dashboard_account(
    core: State<'_, Core>,
    user_id: i64,
) -> std::result::Result<Vec<Group>, String> {
    groups(&core.store, user_id).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn dashboard_inventory(
    core: State<'_, Core>,
    title: String,
) -> std::result::Result<Vec<HeldGroup>, String> {
    inventory(&core.store, &title).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn dashboard_gains(
    core: State<'_, Core>,
    title: String,
    user_id: Option<i64>,
) -> std::result::Result<Vec<Gain>, String> {
    gains(&core.store, &title, user_id, now()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn dashboard_pulls(
    core: State<'_, Core>,
    user_id: Option<i64>,
    rarities: Vec<String>,
) -> std::result::Result<Vec<Pull>, String> {
    pulls(&core.store, user_id, &rarities).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 1_800_000_000;

    fn store() -> Store {
        Store::memory(&[
            "CREATE TABLE accounts (id INTEGER PRIMARY KEY, user_id INTEGER);
             INSERT INTO accounts (user_id) VALUES (1), (2);",
            DASHBOARD_V1,
            DASHBOARD_V2,
            DASHBOARD_V3,
        ])
        .unwrap()
    }

    fn report(gems: f64, cannons: Option<u32>) -> Report {
        serde_json::from_value(serde_json::json!({
            "title": "Game",
            "stats": [
                {"key": "gems", "label": "Gems", "value": gems, "earns": true},
                {"key": "level", "label": "Level", "value": 5}
            ],
            "groups": cannons.map(|n| serde_json::json!([
                {"name": "Gear", "items": [{"name": "Arm Cannon", "count": n, "note": "+10, grade A"}]}
            ])),
        }))
        .unwrap()
    }

    #[test]
    fn a_report_without_items_keeps_the_last_ones_until_the_game_changes() {
        let s = store();
        save(&s, &mut Vec::new(), 1, Some(42), &report(5.0, Some(4)), T).unwrap();
        save(&s, &mut Vec::new(), 1, Some(42), &report(9.0, None), T + 30).unwrap();
        assert_eq!(groups(&s, 1).unwrap()[0].items[0].count, 4.0);
        let seen = overview(&s, T + 30).unwrap();
        assert_eq!((seen[0].at, seen[0].stats[0].value), (T + 30, 9.0));
        save(&s, &mut Vec::new(), 1, Some(43), &report(9.0, None), T + 60).unwrap();
        assert!(groups(&s, 1).unwrap().is_empty());
        save(&s, &mut Vec::new(), 99, Some(42), &report(5.0, Some(4)), T).unwrap();
        assert_eq!(overview(&s, T).unwrap().len(), 1);
        assert!(groups(&s, 99).unwrap().is_empty());
    }

    #[test]
    fn spending_does_not_count_against_what_was_earned() {
        let s = store();
        for (minute, gems) in [(0, 1000.0), (10, 1500.0), (20, 200.0), (30, 700.0)] {
            save(
                &s,
                &mut Vec::new(),
                1,
                Some(42),
                &report(gems, None),
                T + minute * 60,
            )
            .unwrap();
        }
        let e = overview(&s, T + 1800).unwrap()[0].earned["gems"];
        assert_eq!(e.day, 1000.0);
        assert_eq!(e.per_hour, Some(2000.0));
        assert_eq!(earned(&[(T, 5.0)], T).per_hour, None);
    }

    #[test]
    fn the_inventory_adds_up_every_account() {
        let s = store();
        for (user, n) in [(1, 2), (2, 7)] {
            save(
                &s,
                &mut Vec::new(),
                user,
                Some(42),
                &report(5.0, Some(n)),
                T,
            )
            .unwrap();
        }
        let all = inventory(&s, "Game").unwrap();
        assert_eq!((all.len(), all[0].items.len()), (1, 1));
        let owners = &all[0].items[0].owners;
        assert_eq!(owners.iter().map(|o| o.count).sum::<f64>(), 9.0);
        assert_eq!(owners[0].note.as_deref(), Some("+10, grade A"));
        assert!(inventory(&s, "Other").unwrap().is_empty());
    }

    #[test]
    fn hours_add_up_what_was_earned() {
        let s = store();
        let start = T / HOUR * HOUR;
        for (minute, gems) in [(0, 100.0), (10, 150.0), (20, 20.0), (70, 60.0)] {
            save(
                &s,
                &mut Vec::new(),
                1,
                Some(42),
                &report(gems, None),
                start + minute * 60,
            )
            .unwrap();
        }
        let seen: Vec<(i64, f64)> = gains(&s, "Game", None, start + HOUR)
            .unwrap()
            .into_iter()
            .map(|g| (g.hour - start, g.value))
            .collect();
        assert_eq!(seen, [(0, 50.0), (HOUR, 40.0)]);
        assert!(gains(&s, "Game", Some(2), start).unwrap().is_empty());
    }

    #[test]
    fn rare_finds_are_kept_but_trades_between_accounts_are_not() {
        let s = store();
        let bag = |staffs: u32| {
            let mut r = report(5.0, None);
            r.groups = Some(vec![Group {
                name: "Gear".into(),
                items: [("Staff", "Secret", staffs), ("Stick", "Common", 9)]
                    .into_iter()
                    .filter(|(_, _, n)| *n > 0)
                    .map(|(name, rarity, n)| Item {
                        name: name.into(),
                        rarity: Some(rarity.into()),
                        count: f64::from(n),
                        ..Item::default()
                    })
                    .collect(),
            }]);
            r
        };
        let mut lost = Vec::new();
        let mut put = |user, staffs, at| {
            save(&s, &mut lost, user, Some(42), &bag(staffs), T + at).unwrap();
            pulls(&s, None, &[]).unwrap().len()
        };
        assert_eq!(put(1, 1, 0), 0);
        assert_eq!(put(2, 0, 0), 0);
        assert_eq!(put(1, 2, 60), 1);
        assert_eq!(put(1, 1, 700), 1);
        assert_eq!(put(2, 1, 730), 1);
        assert_eq!(put(1, 2, 2000), 2);
        assert_eq!(put(2, 0, 2030), 1);
        assert_eq!(put(1, 3, 3000), 2);
        let found = pulls(&s, Some(1), &["Secret".into()]).unwrap();
        assert_eq!((found.len(), found[0].source.as_str()), (2, "Gear"));
        let counted = gains(&s, "Game", None, T + 3000).unwrap();
        let finds = counted.iter().filter(|g| g.key == "finds");
        assert_eq!(finds.map(|g| g.value).sum::<f64>(), 2.0);
    }

    #[test]
    fn pulls_are_kept_newest_first() {
        let s = store();
        let mut r = report(5.0, None);
        for (name, rarity, note) in [("A", "Mythic", None), ("B", "Secret", Some("New"))] {
            r.pulls = vec![Item {
                name: name.into(),
                count: 1.0,
                rarity: Some(rarity.into()),
                note: note.map(str::to_owned),
                icons: vec!["42".into()],
                ..Item::default()
            }];
            save(&s, &mut Vec::new(), 1, Some(42), &r, T).unwrap();
        }
        let all = pulls(&s, None, &[]).unwrap();
        assert_eq!((all[0].name.as_str(), all[0].is_new), ("B", true));
        assert_eq!(all[0].icons, ["42"]);
        assert_eq!(pulls(&s, Some(1), &["Mythic".into()]).unwrap().len(), 1);
        assert!(pulls(&s, Some(2), &[]).unwrap().is_empty());
    }
}
