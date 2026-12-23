use rusqlite::params;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use tokio::sync::broadcast::error::RecvError;

use crate::app_core::{Core, Event, Level, Result, Store};

const MODULE: &str = "history";
const KEEP_DAYS: i64 = 90;
const SHOWN: i64 = 200;

pub const HISTORY_V1: &str = "CREATE TABLE sessions (
        id INTEGER PRIMARY KEY,
        user_id INTEGER NOT NULL,
        place_id INTEGER,
        joined_at INTEGER NOT NULL DEFAULT (unixepoch()),
        left_at INTEGER,
        ended TEXT
    );
    CREATE INDEX sessions_user ON sessions (user_id, joined_at);
    CREATE TEMP TABLE seen AS
        SELECT id, at, kind, json_extract(body, '$.userId') AS user_id,
            json_extract(body, '$.placeId') AS place_id,
            json_extract(body, '$.reason') AS reason
        FROM event_log WHERE kind IN ('clientJoined', 'clientDisconnected', 'clientExited');
    INSERT INTO sessions (user_id, place_id, joined_at, left_at, ended)
        SELECT user_id, place_id, at, iif(next_kind = 'clientJoined', at, coalesce(next_at, at)),
            CASE next_kind WHEN 'clientDisconnected' THEN next_reason
                WHEN 'clientExited' THEN 'Closed' ELSE 'End not recorded' END
        FROM (SELECT *, lead(at) OVER w AS next_at, lead(kind) OVER w AS next_kind,
                lead(reason) OVER w AS next_reason
            FROM seen WINDOW w AS (PARTITION BY user_id ORDER BY id))
        WHERE kind = 'clientJoined';
    DROP TABLE seen;";

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Session {
    id: i64,
    place_id: Option<i64>,
    joined_at: i64,
    left_at: Option<i64>,
    ended: Option<String>,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LastOnline {
    user_id: i64,
    at: i64,
    online: bool,
}

fn joined(store: &Store, user_id: i64, place_id: Option<i64>) -> Result<()> {
    store.with(|c| {
        let same = c
            .prepare(
                "SELECT 1 FROM sessions WHERE user_id = ?1 AND left_at IS NULL AND place_id IS ?2",
            )?
            .exists(params![user_id, place_id])?;
        if same {
            return Ok(());
        }
        c.execute(
            "UPDATE sessions SET left_at = unixepoch(), ended = 'Went to another game'
             WHERE user_id = ?1 AND left_at IS NULL",
            [user_id],
        )?;
        c.execute(
            "INSERT INTO sessions (user_id, place_id)
             SELECT ?1, ?2 WHERE EXISTS (SELECT 1 FROM accounts WHERE user_id = ?1)",
            params![user_id, place_id],
        )?;
        Ok(())
    })
}

fn left(store: &Store, user_id: i64, why: &str) -> Result<()> {
    store.with(|c| {
        c.execute(
            "UPDATE sessions SET left_at = unixepoch(), ended = ?2
             WHERE user_id = ?1 AND left_at IS NULL",
            params![user_id, why],
        )?;
        Ok(())
    })
}

fn tidy(store: &Store) -> Result<()> {
    store.with(|c| {
        c.execute(
            "UPDATE sessions SET ended = 'Clo was closed',
                left_at = max(joined_at, coalesce((SELECT max(at) FROM event_log), joined_at))
             WHERE left_at IS NULL",
            [],
        )?;
        c.execute(
            "DELETE FROM sessions WHERE joined_at < unixepoch() - ?1 * 86400
                OR user_id NOT IN (SELECT user_id FROM accounts)",
            [KEEP_DAYS],
        )?;
        Ok(())
    })
}

fn last(store: &Store) -> Result<Vec<LastOnline>> {
    store.with(|c| {
        c.prepare(
            "SELECT user_id, max(coalesce(left_at, unixepoch())), max(left_at IS NULL)
             FROM sessions GROUP BY user_id",
        )?
        .query_map([], |r| {
            Ok(LastOnline {
                user_id: r.get(0)?,
                at: r.get(1)?,
                online: r.get(2)?,
            })
        })?
        .collect()
    })
}

fn sessions(store: &Store, user_id: i64) -> Result<Vec<Session>> {
    store.with(|c| {
        c.prepare(
            "SELECT id, place_id, joined_at, left_at, ended FROM sessions
             WHERE user_id = ?1 ORDER BY joined_at DESC, id DESC LIMIT ?2",
        )?
        .query_map([user_id, SHOWN], |r| {
            Ok(Session {
                id: r.get(0)?,
                place_id: r.get(1)?,
                joined_at: r.get(2)?,
                left_at: r.get(3)?,
                ended: r.get(4)?,
            })
        })?
        .collect()
    })
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Health {
    pub user_id: i64,
    pub in_game_secs: i64,
    pub drops: i64,
}

#[derive(Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Drop {
    id: i64,
    user_id: i64,
    at: i64,
    reason: String,
}

const OUTSIDE: &str = "Closed outside Clo";
const NOT_A_DROP: &str = "('Closed', 'Clo was closed', 'Went to another game', 'End not recorded')";

pub fn health(store: &Store, hours: u32) -> Result<Vec<Health>> {
    store.with(|c| {
        c.prepare(&format!(
            "SELECT user_id,
                sum(coalesce(left_at, unixepoch()) - max(joined_at, unixepoch() - ?1)),
                count(*) FILTER (WHERE ended NOT IN {NOT_A_DROP})
             FROM sessions WHERE coalesce(left_at, unixepoch()) > unixepoch() - ?1
             GROUP BY user_id"
        ))?
        .query_map([i64::from(hours) * 3600], |r| {
            Ok(Health {
                user_id: r.get(0)?,
                in_game_secs: r.get(1)?,
                drops: r.get(2)?,
            })
        })?
        .collect()
    })
}

fn drops(store: &Store) -> Result<Vec<Drop>> {
    store.with(|c| {
        c.prepare(&format!(
            "SELECT id, user_id, left_at, ended FROM sessions
             WHERE left_at IS NOT NULL AND ended NOT IN {NOT_A_DROP}
             ORDER BY left_at DESC, id DESC LIMIT 200"
        ))?
        .query_map([], |r| {
            Ok(Drop {
                id: r.get(0)?,
                user_id: r.get(1)?,
                at: r.get(2)?,
                reason: r.get(3)?,
            })
        })?
        .collect()
    })
}

#[tauri::command(async)]
pub fn history_health(
    core: State<'_, Core>,
    hours: u32,
) -> std::result::Result<Vec<Health>, String> {
    health(&core.store, hours).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn history_drops(core: State<'_, Core>) -> std::result::Result<Vec<Drop>, String> {
    drops(&core.store).map_err(|e| e.to_string())
}

fn record(store: &Store, event: Event) -> Result<()> {
    match event {
        Event::ClientJoined {
            user_id, place_id, ..
        } => joined(store, user_id, place_id),
        Event::ClientDisconnected { user_id, reason } => left(store, user_id, &reason),
        Event::ClientExited {
            user_id,
            abnormal,
            asked,
            ..
        } => {
            let why = match (asked, abnormal) {
                (true, _) => "Closed",
                (false, true) => "Crashed",
                (false, false) => OUTSIDE,
            };
            left(store, user_id, why)
        }
        Event::ClientLeft { user_id } => left(store, user_id, "Closed"),
        _ => Ok(()),
    }
}

pub fn start(app: &AppHandle) -> Result<()> {
    let core = app.state::<Core>();
    tidy(&core.store)?;
    let (store, bus) = (core.store.clone(), core.bus.clone());
    let mut events = bus.subscribe();
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => {
                    if let Err(e) = record(&store, event) {
                        bus.log(MODULE, Level::Warn, format!("session not saved: {e}"));
                    }
                }
                Err(RecvError::Lagged(_)) => {}
                Err(RecvError::Closed) => return,
            }
        }
    });
    Ok(())
}

#[tauri::command(async)]
pub fn history_last(core: State<'_, Core>) -> std::result::Result<Vec<LastOnline>, String> {
    last(&core.store).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn history_sessions(
    core: State<'_, Core>,
    user_id: i64,
) -> std::result::Result<Vec<Session>, String> {
    sessions(&core.store, user_id).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_core::EVENT_LOG_V1;

    fn store() -> Store {
        let s = Store::memory(&[
            EVENT_LOG_V1,
            "CREATE TABLE accounts (id INTEGER PRIMARY KEY, user_id INTEGER);
             INSERT INTO accounts (user_id) VALUES (1), (2);",
            HISTORY_V1,
        ])
        .unwrap();
        s.with(|c| {
            c.execute(
                "INSERT INTO event_log (at, kind, body) VALUES (5000000000, 'x', '')",
                [],
            )
        })
        .unwrap();
        s
    }

    #[test]
    fn a_stay_is_one_session_until_the_game_changes_or_it_ends() {
        let s = store();
        joined(&s, 1, Some(42)).unwrap();
        joined(&s, 1, Some(42)).unwrap();
        assert_eq!(sessions(&s, 1).unwrap().len(), 1);
        assert!(last(&s).unwrap()[0].online);
        joined(&s, 1, Some(43)).unwrap();
        left(&s, 1, "Kicked").unwrap();
        left(&s, 1, "Closed").unwrap();
        let all = sessions(&s, 1).unwrap();
        let ends: Vec<_> = all.iter().map(|x| x.ended.as_deref()).collect();
        assert_eq!(ends, [Some("Kicked"), Some("Went to another game")]);
        assert!(!last(&s).unwrap()[0].online);
    }

    #[test]
    fn health_counts_time_in_game_and_real_drops_only() {
        let s = store();
        s.with(|c| {
            c.execute_batch(
                "INSERT INTO sessions (user_id, joined_at, left_at, ended) VALUES
                    (1, unixepoch() - 7200, unixepoch() - 3000, 'Kicked'),
                    (1, unixepoch() - 2000, unixepoch() - 1000, 'Closed'),
                    (1, unixepoch() - 500, NULL, NULL),
                    (2, unixepoch() - 9000, unixepoch() - 8000, 'Crashed');",
            )
        })
        .unwrap();
        let h = health(&s, 1).unwrap();
        assert_eq!(h.len(), 1);
        assert_eq!((h[0].user_id, h[0].drops), (1, 1));
        assert!((2099..=2103).contains(&h[0].in_game_secs), "{h:?}");
        let users: Vec<i64> = drops(&s).unwrap().iter().map(|d| d.user_id).collect();
        assert_eq!(users, [1, 2]);
    }

    #[test]
    fn earlier_sessions_are_filled_in_from_the_event_log() {
        let s = Store::memory(&[
            EVENT_LOG_V1,
            r#"INSERT INTO event_log (at, kind, body) VALUES
                (100, 'clientJoined', '{"userId":1,"placeId":42}'),
                (150, 'clientJoined', '{"userId":2,"placeId":null}'),
                (200, 'clientDisconnected', '{"userId":1,"reason":"Kicked"}'),
                (201, 'clientExited', '{"userId":1}');"#,
            HISTORY_V1,
        ])
        .unwrap();
        let one = sessions(&s, 1).unwrap();
        assert_eq!(one.len(), 1);
        assert_eq!((one[0].place_id, one[0].joined_at), (Some(42), 100));
        assert_eq!(one[0].left_at, Some(200));
        assert_eq!(one[0].ended.as_deref(), Some("Kicked"));
        let unknown = &sessions(&s, 2).unwrap()[0];
        assert_eq!(unknown.left_at, Some(150));
        assert_eq!(unknown.ended.as_deref(), Some("End not recorded"));
    }

    #[test]
    fn unknown_accounts_are_not_kept_and_open_sessions_end_at_the_last_event() {
        let s = store();
        joined(&s, 99, Some(42)).unwrap();
        assert!(last(&s).unwrap().is_empty());
        joined(&s, 2, None).unwrap();
        joined(&s, 2, None).unwrap();
        tidy(&s).unwrap();
        let all = sessions(&s, 2).unwrap();
        assert_eq!((all.len(), all[0].left_at), (1, Some(5_000_000_000)));
        s.with(|c| c.execute("DELETE FROM accounts", [])).unwrap();
        tidy(&s).unwrap();
        assert!(sessions(&s, 2).unwrap().is_empty());
    }
}
