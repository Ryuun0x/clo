mod parse;
mod repo;

pub use repo::PROXIES_V1;

use futures_util::{StreamExt, stream};
use serde::Serialize;
use tauri::State;

use crate::app_core::{Core, Event, Secret, Store, protect, unprotect};

const TEST_CONCURRENCY: usize = 8;

pub fn proxy_url(store: &Store, id: Option<i64>) -> Result<Option<Secret>, String> {
    let Some(id) = id else {
        return Ok(None);
    };
    let blob = repo::blob(store, id)
        .map_err(|e| e.to_string())?
        .ok_or("the account's proxy was removed")?;
    unprotect(&blob)
        .map(Some)
        .map_err(|e| format!("the proxy can't be decrypted on this Windows login ({e})"))
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AddSummary {
    added: usize,
    duplicates: usize,
    invalid: Vec<String>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestSummary {
    ok: usize,
    failed: usize,
}

#[tauri::command]
pub fn proxies_list(core: State<'_, Core>) -> Result<Vec<repo::Proxy>, String> {
    repo::list(&core.store).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn proxies_add(core: State<'_, Core>, text: String) -> Result<AddSummary, String> {
    let text = Secret::new(text);
    let mut summary = AddSummary::default();
    for (n, line) in text.expose().lines().enumerate() {
        match parse::parse_line(line) {
            Ok(None) => {}
            Ok(Some(p)) => {
                let blob = protect(&p.url).map_err(|e| e.to_string())?;
                if repo::add(&core.store, &p.label, &blob).map_err(|e| e.to_string())? {
                    summary.added += 1;
                } else {
                    summary.duplicates += 1;
                }
            }
            Err(e) => summary.invalid.push(format!("line {}: {e}", n + 1)),
        }
    }
    core.bus.publish(Event::ProxiesChanged {
        count: summary.added,
    });
    Ok(summary)
}

#[tauri::command]
pub fn proxies_remove(core: State<'_, Core>, ids: Vec<i64>) -> Result<usize, String> {
    let count = repo::remove(&core.store, &ids).map_err(|e| e.to_string())?;
    core.bus.publish(Event::ProxiesChanged { count });
    Ok(count)
}

#[tauri::command]
pub async fn proxies_test(
    core: State<'_, Core>,
    ids: Option<Vec<i64>>,
) -> Result<TestSummary, String> {
    let core = core.inner();
    let proxies = repo::blobs(&core.store, ids.as_deref()).map_err(|e| e.to_string())?;
    let results: Vec<(i64, Result<i64, String>)> = stream::iter(proxies)
        .map(|(id, blob)| async move {
            let result = async {
                let url = unprotect(&blob).map_err(|e| e.to_string())?;
                let web = core.web.via(Some(&url)).map_err(|e| e.to_string())?;
                let took = web.ping().await.map_err(|e| e.to_string())?;
                Ok(took.as_millis() as i64)
            }
            .await;
            (id, result)
        })
        .buffer_unordered(TEST_CONCURRENCY)
        .collect()
        .await;

    let mut summary = TestSummary::default();
    for (id, result) in results {
        repo::record(&core.store, id, &result).map_err(|e| e.to_string())?;
        if result.is_ok() {
            summary.ok += 1;
        } else {
            summary.failed += 1;
        }
        core.bus.publish(Event::ProxyChecked {
            id,
            ok: result.is_ok(),
        });
    }
    Ok(summary)
}
