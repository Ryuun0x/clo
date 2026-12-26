use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use serde::Serialize;
use tauri::{AppHandle, Manager, State};

use crate::app_core::{Core, RobloxWeb};

const DOWNLOADED: &str = "Downloaded";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Picture {
    path: PathBuf,
    whole: bool,
}

struct Icon<'a> {
    asset: &'a str,
    spot: Option<&'a str>,
    sheet: bool,
}

fn parse(icon: &str) -> Option<Icon<'_>> {
    let mut parts = icon.split('/');
    let asset = parts.next()?;
    asset.parse::<i64>().ok()?;
    let spot = parts.next();
    let sheet = parts.next().is_some();
    Some(Icon { asset, spot, sheet })
}

fn index(folder: &Path, depth: u8, found: &mut HashMap<String, PathBuf>) {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            if depth > 0 {
                index(&path, depth - 1, found);
            }
            continue;
        }
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.rsplit_once('('))
            .and_then(|(_, id)| id.strip_suffix(')'));
        if let Some(id) = id {
            found.insert(id.to_owned(), path.clone());
        }
    }
}

fn saved(icon: &Icon, files: &HashMap<String, PathBuf>) -> Option<Picture> {
    let Some(spot) = icon.spot else {
        return files.get(icon.asset).map(|path| Picture {
            path: path.clone(),
            whole: true,
        });
    };
    let cut = format!("{}_{}", icon.asset, spot.replace(',', "_"));
    if let Some(path) = files.get(&cut) {
        return Some(Picture {
            path: path.clone(),
            whole: true,
        });
    }
    let sheet = files.get(icon.asset).filter(|_| icon.sheet)?;
    Some(Picture {
        path: sheet.clone(),
        whole: false,
    })
}

async fn download(
    web: &RobloxWeb,
    folder: &Path,
    ids: &HashSet<i64>,
    large: bool,
) -> Result<HashSet<i64>, String> {
    if ids.is_empty() {
        return Ok(HashSet::new());
    }
    let ids: Vec<i64> = ids.iter().copied().collect();
    let answer = web.pictures(&ids, large).await.map_err(|e| e.to_string())?;
    let mut settled = HashSet::new();
    std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    for (id, url) in answer {
        if let Some(url) = url {
            let Ok(bytes) = web.bytes(&url).await else {
                continue;
            };
            std::fs::write(folder.join(format!("Picture ({id}).webp")), bytes)
                .map_err(|e| e.to_string())?;
        }
        settled.insert(id);
    }
    Ok(settled)
}

async fn find(
    web: &RobloxWeb,
    root: &Path,
    wanted: &[String],
) -> Result<HashMap<String, Option<Picture>>, String> {
    let icons: Vec<(&String, Icon)> = wanted
        .iter()
        .filter_map(|text| Some((text, parse(text)?)))
        .collect();
    let mut files = HashMap::new();
    index(root, 2, &mut files);

    let (mut small, mut large) = (HashSet::new(), HashSet::new());
    for (_, icon) in &icons {
        if saved(icon, &files).is_some() {
            continue;
        }
        let id = icon.asset.parse().unwrap_or_default();
        match (icon.spot, icon.sheet) {
            (None, _) => small.insert(id),
            (Some(_), true) => large.insert(id),
            (Some(_), false) => false,
        };
    }
    let folder = root.join(DOWNLOADED);
    let mut settled = download(web, &folder, &small, false).await?;
    settled.extend(download(web, &folder, &large, true).await?);
    if !settled.is_empty() {
        index(&folder, 0, &mut files);
    }
    Ok(icons
        .into_iter()
        .filter_map(|(text, icon)| {
            let picture = saved(&icon, &files);
            let id = icon.asset.parse().unwrap_or_default();
            let known =
                picture.is_some() || settled.contains(&id) || (icon.spot.is_some() && !icon.sheet);
            known.then(|| (text.clone(), picture))
        })
        .collect())
}

#[tauri::command]
pub async fn dashboard_pictures(
    app: AppHandle,
    core: State<'_, Core>,
    icons: Vec<String>,
) -> Result<HashMap<String, Option<Picture>>, String> {
    let documents = app.path().document_dir().map_err(|e| e.to_string())?;
    find(&core.web, &documents.join("Clo").join("Pictures"), &icons).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(names: &[&str]) -> (PathBuf, HashMap<String, PathBuf>) {
        let root = std::env::temp_dir().join(format!(
            "clo-pictures-{}-{}",
            std::process::id(),
            names.len()
        ));
        for name in names {
            let path = root.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"x").unwrap();
        }
        let mut found = HashMap::new();
        index(&root, 2, &mut found);
        (root, found)
    }

    #[test]
    fn saved_pictures_are_found_by_the_id_in_their_name() {
        let (root, files) = files(&[
            "Game/Heroes/Hero (awakened) (12).webp",
            "Game/Icons/Gem (34_0_120_96_96).webp",
            "Downloaded/Picture (56).webp",
            "Game/notes.txt",
        ]);
        let look = |text: &str| saved(&parse(text).unwrap(), &files).map(|p| p.whole);
        assert_eq!(files.len(), 3);
        assert_eq!(look("12"), Some(true));
        assert_eq!(look("34/0,120,96,96/582,314"), Some(true));
        assert_eq!(look("34/1,1,1,1/582,314"), None);
        assert_eq!(look("56/1,1,1,1/582,314"), Some(false));
        assert_eq!(look("56/1,1,1,1"), None);
        assert!(parse("../../secret").is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    #[ignore = "calls Roblox"]
    fn a_missing_picture_is_downloaded_once() {
        let (root, _) = files(&["Game/a (1).webp"]);
        let web = RobloxWeb::new().unwrap();
        let wanted = ["80649547941822".to_owned(), "77671041616570".to_owned()];
        let found = tauri::async_runtime::block_on(find(&web, &root, &wanted)).unwrap();
        let path = found["80649547941822"].clone().unwrap().path;
        assert!(std::fs::metadata(path).unwrap().len() > 500);
        assert_eq!(found["77671041616570"], None);
        std::fs::remove_dir_all(root).unwrap();
    }
}
