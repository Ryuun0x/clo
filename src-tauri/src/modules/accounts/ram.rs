use serde::Deserialize;

use crate::app_core::{Secret, unprotect_with};

const ENTROPY: &[u8] = b"ROBLOX ACCOUNT MANAGER | :) | BROUGHT TO YOU BUY ic3w0lf";
const LOCKED: &[u8] = b"Roblox Account Manager created by ic3w0lf22 @ github.com .......";

#[derive(Deserialize)]
struct Entry {
    #[serde(rename = "SecurityToken", default)]
    token: String,
    #[serde(rename = "Username", default)]
    username: String,
    #[serde(rename = "Group", default)]
    group: Option<String>,
}

#[derive(Debug)]
pub struct RamAccount {
    pub username: String,
    pub cookie: Secret,
    pub group: Option<String>,
}

pub fn read(data: &[u8]) -> Result<Vec<RamAccount>, &'static str> {
    if data.starts_with(LOCKED) {
        return Err(
            "This file is locked with a RAM password. Remove the password in Roblox Account Manager, then import again",
        );
    }
    let decrypted = unprotect_with(data, ENTROPY).ok();
    let json = match &decrypted {
        Some(text) => text.expose(),
        None => std::str::from_utf8(data)
            .map(|s| s.trim_start_matches('\u{feff}'))
            .map_err(|_| "This isn't an AccountData.json or a RoALT cookie export, or it was saved on another PC")?,
    };
    let lines: Vec<RamAccount> = json
        .lines()
        .filter_map(|line| {
            let (username, cookie) = line.trim().split_once(":_|WARNING:")?;
            Some(RamAccount {
                username: username.trim().to_owned(),
                cookie: Secret::new(format!("_|WARNING:{cookie}")),
                group: None,
            })
        })
        .collect();
    if !lines.is_empty() {
        return Ok(lines);
    }
    let entries: Vec<Entry> = serde_json::from_str(json).map_err(
        |_| "This isn't an AccountData.json or a RoALT cookie export, or it was saved on another PC",
    )?;
    Ok(entries
        .into_iter()
        .filter(|e| !e.token.is_empty())
        .map(|e| RamAccount {
            username: e.username,
            cookie: Secret::new(e.token),
            group: e.group,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_core::protect_with;

    const FILE: &str = r#"[{"SecurityToken":"_|WARNING:-fake-1","Username":"alt1","UserID":1,"Group":"Farm","Password":"x"},
        {"SecurityToken":"","Username":"empty"},
        {"SecurityToken":"_|WARNING:-fake-2","Username":"alt2","UserID":2}]"#;

    fn names(list: &[RamAccount]) -> Vec<(&str, &str, Option<&str>)> {
        list.iter()
            .map(|a| (a.username.as_str(), a.cookie.expose(), a.group.as_deref()))
            .collect()
    }

    #[test]
    fn reads_the_encrypted_and_the_plain_file() {
        let want = vec![
            ("alt1", "_|WARNING:-fake-1", Some("Farm")),
            ("alt2", "_|WARNING:-fake-2", None),
        ];
        let blob = protect_with(FILE, ENTROPY).unwrap();
        assert_eq!(names(&read(&blob).unwrap()), want);
        assert_eq!(names(&read(FILE.as_bytes()).unwrap()), want);
    }

    #[test]
    fn reads_a_roalt_cookie_export() {
        let file = "\u{feff}alt1:_|WARNING:-a:b.--1\r\n\r\nalt2:_|WARNING:-fake-2\n";
        assert_eq!(
            names(&read(file.as_bytes()).unwrap()),
            vec![
                ("alt1", "_|WARNING:-a:b.--1", None),
                ("alt2", "_|WARNING:-fake-2", None),
            ]
        );
    }

    #[test]
    fn refuses_locked_and_foreign_files() {
        let mut locked = LOCKED.to_vec();
        locked.extend_from_slice(&[1, 2, 3]);
        assert!(read(&locked).unwrap_err().contains("RAM password"));
        assert!(read(b"\x01\x02not json").is_err());
        let wrong_key = protect_with(FILE, b"other").unwrap();
        assert!(read(&wrong_key).is_err());
    }
}
