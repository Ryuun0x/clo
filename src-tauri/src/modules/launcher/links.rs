use serde::{Deserialize, Serialize};
use tauri::State;

use crate::app_core::{Core, Event};

const KEY: &str = "links";
const MOST: usize = 50;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SavedLink {
    pub name: String,
    pub link: String,
    pub place_id: Option<i64>,
}

fn add(list: &mut Vec<SavedLink>, new: SavedLink) -> Result<(), String> {
    let new = SavedLink {
        name: new.name.trim().to_owned(),
        link: new.link.trim().to_owned(),
        ..new
    };
    if new.name.is_empty() || new.name.chars().count() > 40 {
        return Err("Give the link a name of 1 to 40 characters".into());
    }
    if new.link.is_empty() {
        return Err("Paste a private server link first".into());
    }
    super::check_destination(new.place_id, Some(&new.link))?;
    match list.iter().position(|l| l.link == new.link) {
        Some(i) => list[i] = new,
        None if list.len() >= MOST => return Err(format!("You can save up to {MOST} links")),
        None => list.push(new),
    }
    Ok(())
}

fn change(
    core: &Core,
    edit: impl FnOnce(&mut Vec<SavedLink>) -> Result<(), String>,
) -> Result<(), String> {
    let mut list = links(core)?;
    edit(&mut list)?;
    core.store
        .set_setting(KEY, &list)
        .map_err(|e| e.to_string())?;
    core.bus
        .publish(Event::SettingsChanged { area: KEY.into() });
    Ok(())
}

fn links(core: &Core) -> Result<Vec<SavedLink>, String> {
    core.store.setting(KEY).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn links_get(core: State<'_, Core>) -> Result<Vec<SavedLink>, String> {
    links(&core)
}

#[tauri::command]
pub fn links_save(core: State<'_, Core>, link: SavedLink) -> Result<(), String> {
    change(&core, |list| add(list, link))
}

#[tauri::command]
pub fn links_remove(core: State<'_, Core>, link: String) -> Result<(), String> {
    change(&core, |list| {
        list.retain(|l| l.link != link);
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved(name: &str, link: &str) -> SavedLink {
        SavedLink {
            name: name.into(),
            link: link.into(),
            place_id: None,
        }
    }

    #[test]
    fn a_link_is_kept_once_and_bad_ones_are_refused() {
        let url = "https://www.roblox.com/share?code=abc&type=Server";
        let mut list = Vec::new();
        add(&mut list, saved("Boss 1", &format!(" {url} "))).unwrap();
        add(&mut list, saved("Boss A", url)).unwrap();
        assert_eq!(list, vec![saved("Boss A", url)]);
        assert!(add(&mut list, saved(" ", url)).is_err());
        assert!(add(&mut list, saved("x", " ")).is_err());
        assert!(add(&mut list, saved("x", "not a link!")).is_err());
        assert_eq!(list.len(), 1);
    }
}
