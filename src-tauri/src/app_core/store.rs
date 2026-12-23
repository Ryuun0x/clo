use std::{path::Path, sync::Mutex};

use rusqlite::{Connection, OptionalExtension};
use serde::{Serialize, de::DeserializeOwned};

use super::{Error, Event, Result};

pub const EVENT_LOG_V1: &str = "CREATE TABLE event_log (
        id INTEGER PRIMARY KEY,
        at INTEGER NOT NULL DEFAULT (unixepoch()),
        kind TEXT NOT NULL,
        body TEXT NOT NULL
    );";

pub const SETTINGS_V1: &str = "CREATE TABLE settings (
        key TEXT PRIMARY KEY,
        value TEXT NOT NULL
    );";

const EVENT_LOG_CAP: i64 = 10_000;

pub struct Store {
    conn: Mutex<Connection>,
}

impl Store {
    pub fn open(path: &Path, migrations: &[&str]) -> Result<Self> {
        Self::init(Connection::open(path)?, migrations)
    }

    #[cfg(test)]
    pub fn memory(migrations: &[&str]) -> Result<Self> {
        Self::init(Connection::open_in_memory()?, migrations)
    }

    fn init(mut conn: Connection, migrations: &[&str]) -> Result<Self> {
        conn.pragma_update_and_check(None, "journal_mode", "WAL", |_| Ok(()))?;
        conn.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut conn, migrations)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn with<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T> {
        let conn = self.conn.lock().unwrap_or_else(|p| p.into_inner());
        Ok(f(&conn)?)
    }

    pub fn append_event(&self, event: &Event) -> Result<()> {
        let body = serde_json::to_string(event)?;
        self.with(|c| {
            c.execute(
                "INSERT INTO event_log (kind, body) VALUES (?1, ?2)",
                (event.kind(), body),
            )?;
            c.execute(
                "DELETE FROM event_log WHERE id <= last_insert_rowid() - ?1",
                [EVENT_LOG_CAP],
            )?;
            Ok(())
        })
    }

    pub fn recent_events(
        &self,
        limit: u32,
        skip: &[&str],
    ) -> Result<Vec<(i64, serde_json::Value)>> {
        let skip = serde_json::to_string(skip)?;
        let mut rows = self.with(|c| {
            c.prepare(
                "SELECT unixepoch() - at, body FROM event_log
                 WHERE kind NOT IN (SELECT value FROM json_each(?1))
                 ORDER BY id DESC LIMIT ?2",
            )?
            .query_map((skip, limit), |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()
        })?;
        rows.reverse();
        rows.into_iter()
            .map(|(secs, body)| Ok((secs, serde_json::from_str(&body)?)))
            .collect()
    }

    pub fn setting<T: DeserializeOwned + Default>(&self, key: &str) -> Result<T> {
        let json: Option<String> = self.with(|c| {
            c.query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()
        })?;
        Ok(match json {
            Some(json) => serde_json::from_str(&json)?,
            None => T::default(),
        })
    }

    pub fn set_setting<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let json = serde_json::to_string(value)?;
        self.with(|c| {
            c.execute(
                "INSERT INTO settings (key, value) VALUES (?1, ?2)
                 ON CONFLICT (key) DO UPDATE SET value = excluded.value",
                (key, json),
            )
        })?;
        Ok(())
    }
}

fn migrate(conn: &mut Connection, migrations: &[&str]) -> Result<()> {
    let current: i64 = conn.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let known = migrations.len() as i64;
    if current > known {
        return Err(Error::NewerSchema {
            found: current,
            known,
        });
    }
    for (i, sql) in migrations.iter().enumerate().skip(current as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", i as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_core::Level;

    const MIGRATIONS: &[&str] = &[EVENT_LOG_V1, SETTINGS_V1];

    #[test]
    fn settings_default_then_round_trip() {
        let store = Store::memory(MIGRATIONS).unwrap();
        assert_eq!(store.setting::<Vec<i32>>("k").unwrap(), Vec::<i32>::new());
        store.set_setting("k", &vec![1, 2]).unwrap();
        store.set_setting("k", &vec![3]).unwrap();
        assert_eq!(store.setting::<Vec<i32>>("k").unwrap(), vec![3]);
    }

    fn version(store: &Store) -> i64 {
        store
            .with(|c| c.pragma_query_value(None, "user_version", |r| r.get(0)))
            .unwrap()
    }

    fn count(store: &Store) -> i64 {
        store
            .with(|c| c.query_row("SELECT count(*) FROM event_log", [], |r| r.get(0)))
            .unwrap()
    }

    fn logged(n: usize) -> Event {
        Event::Logged {
            module: "test".into(),
            level: Level::Info,
            message: n.to_string(),
        }
    }

    #[test]
    fn migrations_run_once() {
        let store = Store::memory(MIGRATIONS).unwrap();
        assert_eq!(version(&store), 2);
        let mut conn = store.conn.into_inner().unwrap();
        migrate(&mut conn, MIGRATIONS).unwrap();
        let again = Store {
            conn: Mutex::new(conn),
        };
        assert_eq!(version(&again), 2);
    }

    #[test]
    fn later_migrations_run_on_an_existing_database() {
        let store = Store::memory(&[EVENT_LOG_V1]).unwrap();
        let mut conn = store.conn.into_inner().unwrap();
        migrate(
            &mut conn,
            &[EVENT_LOG_V1, "CREATE TABLE extra (id INTEGER);"],
        )
        .unwrap();
        let store = Store {
            conn: Mutex::new(conn),
        };
        assert_eq!(version(&store), 2);
        store
            .with(|c| c.execute("INSERT INTO extra (id) VALUES (1)", []))
            .unwrap();
    }

    #[test]
    fn refuses_a_database_from_a_newer_version() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        assert!(matches!(
            migrate(&mut conn, MIGRATIONS),
            Err(Error::NewerSchema { found: 99, .. })
        ));
    }

    #[test]
    fn event_log_stores_events_as_json() {
        let store = Store::memory(MIGRATIONS).unwrap();
        store.append_event(&logged(7)).unwrap();
        let (kind, body): (String, String) = store
            .with(|c| {
                c.query_row("SELECT kind, body FROM event_log", [], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
            })
            .unwrap();
        assert_eq!(kind, "logged");
        assert!(body.contains(r#""message":"7""#));
    }

    #[test]
    fn event_log_keeps_only_the_newest_rows() {
        let store = Store::memory(MIGRATIONS).unwrap();
        for n in 0..(EVENT_LOG_CAP as usize + 25) {
            store.append_event(&logged(n)).unwrap();
        }
        assert_eq!(count(&store), EVENT_LOG_CAP);
        let oldest: String = store
            .with(|c| {
                c.query_row("SELECT body FROM event_log ORDER BY id LIMIT 1", [], |r| {
                    r.get(0)
                })
            })
            .unwrap();
        assert!(oldest.contains(r#""message":"25""#));
    }
}
