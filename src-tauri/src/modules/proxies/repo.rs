use rusqlite::{OptionalExtension, params};
use serde::Serialize;

use crate::app_core::{Result, Store};

pub const PROXIES_V1: &str = "CREATE TABLE proxies (
        id INTEGER PRIMARY KEY,
        label TEXT NOT NULL UNIQUE,
        url BLOB NOT NULL,
        state TEXT NOT NULL DEFAULT 'unchecked' CHECK (state IN ('unchecked', 'ok', 'failed')),
        latency_ms INTEGER,
        error TEXT,
        checked_at INTEGER,
        added_at INTEGER NOT NULL DEFAULT (unixepoch())
    );";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Proxy {
    pub id: i64,
    pub label: String,
    pub state: String,
    pub latency_ms: Option<i64>,
    pub error: Option<String>,
}

pub fn list(store: &Store) -> Result<Vec<Proxy>> {
    store.with(|c| {
        c.prepare("SELECT id, label, state, latency_ms, error FROM proxies ORDER BY id")?
            .query_map([], |r| {
                Ok(Proxy {
                    id: r.get(0)?,
                    label: r.get(1)?,
                    state: r.get(2)?,
                    latency_ms: r.get(3)?,
                    error: r.get(4)?,
                })
            })?
            .collect()
    })
}

pub fn add(store: &Store, label: &str, blob: &[u8]) -> Result<bool> {
    store.with(|c| {
        Ok(c.execute(
            "INSERT OR IGNORE INTO proxies (label, url) VALUES (?1, ?2)",
            params![label, blob],
        )? == 1)
    })
}

pub fn blobs(store: &Store, ids: Option<&[i64]>) -> Result<Vec<(i64, Vec<u8>)>> {
    let all: Vec<(i64, Vec<u8>)> = store.with(|c| {
        c.prepare("SELECT id, url FROM proxies")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    })?;
    Ok(match ids {
        Some(ids) => all.into_iter().filter(|(id, _)| ids.contains(id)).collect(),
        None => all,
    })
}

pub fn blob(store: &Store, id: i64) -> Result<Option<Vec<u8>>> {
    store.with(|c| {
        c.query_row("SELECT url FROM proxies WHERE id = ?1", [id], |r| r.get(0))
            .optional()
    })
}

pub fn record(store: &Store, id: i64, result: &std::result::Result<i64, String>) -> Result<()> {
    let (state, latency, error) = match result {
        Ok(ms) => ("ok", Some(*ms), None),
        Err(e) => ("failed", None, Some(e.as_str())),
    };
    store.with(|c| {
        c.execute(
            "UPDATE proxies SET state = ?2, latency_ms = ?3, error = ?4, checked_at = unixepoch()
             WHERE id = ?1",
            params![id, state, latency, error],
        )?;
        Ok(())
    })
}

pub fn remove(store: &Store, ids: &[i64]) -> Result<usize> {
    store.with(|c| {
        let tx = c.unchecked_transaction()?;
        let mut removed = 0;
        for id in ids {
            removed += tx.execute("DELETE FROM proxies WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(removed)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_skips_duplicates_record_and_remove() {
        let s = Store::memory(&[PROXIES_V1]).unwrap();
        assert!(add(&s, "http://a:1", b"x").unwrap());
        assert!(!add(&s, "http://a:1", b"y").unwrap());
        assert!(add(&s, "http://b:2", b"z").unwrap());
        let ids: Vec<i64> = list(&s).unwrap().iter().map(|p| p.id).collect();

        record(&s, ids[0], &Ok(120)).unwrap();
        record(&s, ids[1], &Err("timed out".into())).unwrap();
        let l = list(&s).unwrap();
        assert_eq!((l[0].state.as_str(), l[0].latency_ms), ("ok", Some(120)));
        assert_eq!(
            (l[1].state.as_str(), l[1].error.as_deref()),
            ("failed", Some("timed out"))
        );
        assert_eq!(blob(&s, ids[0]).unwrap().as_deref(), Some(&b"x"[..]));
        assert_eq!(blobs(&s, Some(&ids[1..])).unwrap().len(), 1);

        assert_eq!(remove(&s, &ids).unwrap(), 2);
        assert!(list(&s).unwrap().is_empty());
    }
}
