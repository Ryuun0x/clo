use std::collections::HashMap;

use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use super::MODULE;
use crate::app_core::{Core, Level};
use crate::modules::{
    accounts::{self, repo::Account},
    farms::{self, Farm, Hours},
    launcher::{self, Launcher, links::SavedLink},
    relauncher,
    watcher::{self, Status},
};

const QUIET: [&str; 3] = ["settingsChanged", "clientsQueued", "performanceChanged"];

pub fn list() -> Value {
    let people = json!({
        "type": "array", "items": {"type": "string"}, "minItems": 1,
        "description": "Usernames or aliases. \"group:Name\" is a whole group, \"all\" is every account."
    });
    let tool = |name: &str, about: &str, reads: bool, needs: &[&str], properties: Value| {
        json!({
            "name": name,
            "description": about,
            "inputSchema": {"type": "object", "properties": properties, "required": needs, "additionalProperties": false},
            "annotations": {"readOnlyHint": reads, "destructiveHint": matches!(name, "close"), "openWorldHint": false}
        })
    };
    json!([
        tool(
            "status",
            "Every account with its group, sign-in and what its client is doing, plus farms and the names of saved server links.",
            true,
            &[],
            json!({
                "only_open": {"type": "boolean", "description": "Leave out accounts that are closed."}
            })
        ),
        tool(
            "events",
            "What Clo did lately, newest last: launches, joins, drops, retries, warnings.",
            true,
            &[],
            json!({
                "limit": {"type": "integer", "minimum": 1, "maximum": 200, "description": "Default 40."}
            })
        ),
        tool(
            "launch",
            "Queue accounts to launch, one at a time. Returns at once. Accounts already open are skipped.",
            false,
            &["accounts"],
            json!({
                "accounts": people,
                "place_id": {"type": "integer", "description": "The game. Not needed with a full private server link."},
                "server": {"type": "string", "description": "A saved link's name, a private server link, or @username to follow a player."}
            })
        ),
        tool(
            "close",
            "Close the Roblox clients of these accounts and take them out of the queue. A farm leaves them closed until resume.",
            false,
            &["accounts"],
            json!({"accounts": people})
        ),
        tool(
            "cancel_launches",
            "Empty the launch queue, stop retries and close clients that aren't in the game yet.",
            false,
            &[],
            json!({})
        ),
        tool(
            "resume",
            "Let running farms open these accounts again after they were closed or cancelled.",
            false,
            &["accounts"],
            json!({"accounts": people})
        ),
        tool(
            "set_farm",
            "Make a farm, or change the one with this name. Fields left out stay as they are. A farm that is on keeps its accounts in game; turning it off closes its clients.",
            false,
            &["name"],
            json!({
                "name": {"type": "string"},
                "accounts": people,
                "servers": {"type": "array", "items": {"type": "string"}, "description": "Saved link names, private server links or @username."},
                "place_id": {"type": "integer"},
                "per_server": {"type": "integer", "minimum": 1, "maximum": 100},
                "hours": {"type": "string", "description": "Local time like 22:00-08:00, or \"always\"."},
                "on": {"type": "boolean"}
            })
        ),
        tool(
            "set_account",
            "Set an alias (one account) or move accounts to a group.",
            false,
            &["accounts"],
            json!({
                "accounts": people,
                "alias": {"type": "string", "description": "Empty removes it."},
                "group": {"type": "string"}
            })
        ),
        tool(
            "check_sign_ins",
            "Ask Roblox whether these accounts are still signed in.",
            false,
            &["accounts"],
            json!({"accounts": people})
        ),
    ])
}

fn pick(accounts: &[Account], wanted: &[String]) -> Result<Vec<i64>, String> {
    let mut ids = Vec::new();
    let mut unknown = Vec::new();
    for want in wanted.iter().map(|w| w.trim()) {
        let found: Vec<i64> = if want.eq_ignore_ascii_case("all") {
            accounts.iter().map(|a| a.id).collect()
        } else if let Some(group) = want.strip_prefix("group:") {
            accounts
                .iter()
                .filter(|a| a.group.eq_ignore_ascii_case(group.trim()))
                .map(|a| a.id)
                .collect()
        } else {
            accounts
                .iter()
                .find(|a| a.name.eq_ignore_ascii_case(want))
                .or_else(|| {
                    accounts
                        .iter()
                        .find(|a| !a.alias.is_empty() && a.alias.eq_ignore_ascii_case(want))
                })
                .map(|a| a.id)
                .into_iter()
                .collect()
        };
        if found.is_empty() {
            unknown.push(want.to_owned());
        }
        for id in found {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
    }
    if !unknown.is_empty() {
        return Err(format!("Not in Clo: {}", unknown.join(", ")));
    }
    if ids.is_empty() {
        return Err("Name at least one account".into());
    }
    Ok(ids)
}

fn hours(text: &str) -> Result<Option<Hours>, String> {
    if text.trim().eq_ignore_ascii_case("always") {
        return Ok(None);
    }
    let minute = |part: &str| {
        let (h, m) = part.trim().split_once(':')?;
        let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);
        (h < 24 && m < 60).then_some(h * 60 + m)
    };
    text.split_once('-')
        .and_then(|(from, to)| {
            Some(Hours {
                from: minute(from)?,
                to: minute(to)?,
            })
        })
        .map(Some)
        .ok_or_else(|| "Hours look like 22:00-08:00, or always".into())
}

fn server(links: &[SavedLink], text: &str) -> (String, Option<i64>) {
    links
        .iter()
        .find(|l| l.name.eq_ignore_ascii_case(text.trim()))
        .map_or_else(
            || (text.trim().to_owned(), None),
            |l| (l.link.clone(), l.place_id),
        )
}

fn read<T: DeserializeOwned>(args: Value) -> Result<T, String> {
    serde_json::from_value(args).map_err(|e| format!("Bad arguments: {e}"))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct People {
    accounts: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Launch {
    accounts: Vec<String>,
    place_id: Option<i64>,
    server: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetFarm {
    name: String,
    accounts: Option<Vec<String>>,
    servers: Option<Vec<String>>,
    place_id: Option<i64>,
    per_server: Option<u32>,
    hours: Option<String>,
    on: Option<bool>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SetAccount {
    accounts: Vec<String>,
    alias: Option<String>,
    group: Option<String>,
}

fn change_farm(
    list: &mut Vec<Farm>,
    new_id: u64,
    accounts: &[Account],
    links: &[SavedLink],
    set: SetFarm,
) -> Result<(), String> {
    let name = set.name.trim();
    let at = list
        .iter()
        .position(|f| f.name.trim().eq_ignore_ascii_case(name));
    let mut farm = at.map_or_else(
        || Farm {
            id: new_id,
            name: name.to_owned(),
            ..Farm::default()
        },
        |i| list[i].clone(),
    );
    if let Some(wanted) = &set.accounts {
        farm.accounts = pick(accounts, wanted)?;
    }
    if let Some(servers) = &set.servers {
        let found: Vec<_> = servers.iter().map(|s| server(links, s)).collect();
        if set.place_id.is_none() && farm.place_id.is_none() {
            farm.place_id = found.iter().find_map(|(_, place)| *place);
        }
        farm.servers = found.into_iter().map(|(link, _)| link).collect();
    }
    farm.place_id = set.place_id.or(farm.place_id);
    farm.per_server = set.per_server.or(farm.per_server);
    if let Some(text) = &set.hours {
        farm.hours = hours(text)?;
    }
    farm.on = set.on.unwrap_or(farm.on);
    match at {
        Some(i) => list[i] = farm,
        None => list.push(farm),
    }
    Ok(())
}

fn status(app: &AppHandle, only_open: bool) -> Result<Value, String> {
    let core = app.state::<Core>();
    let launcher = app.state::<Launcher>();
    let accounts = repo_list(&core)?;
    let seen = watcher::watcher_status(app.state());
    let waiting = launcher.waiting();
    let open: HashMap<i64, bool> = launcher
        .clients()
        .iter()
        .map(|c| (c.account_id, c.joined))
        .collect();
    let recovery = json!(relauncher::relauncher_status(app.state()));
    let farming = json!(farms::farms_get(app.state(), app.state()));
    let has = |list: &Value, id: Value| list.as_array().is_some_and(|l| l.contains(&id));
    let state = |a: &Account| -> Value {
        let retry = &recovery["users"][a.user_id.to_string()];
        match (open.get(&a.id), seen.get(&a.user_id)) {
            (Some(_), Some(Status::Disconnected { reason })) => {
                json!(format!("disconnected: {reason}"))
            }
            (Some(true), _) => json!("in game"),
            (Some(false), Some(Status::InGame { .. })) => json!("in game"),
            (Some(false), _) => json!("loading"),
            (None, _) if waiting.contains(&a.id) => json!("in line to launch"),
            (None, _) if retry["atMs"].is_u64() => json!("waiting to retry"),
            (None, _) if retry["gaveUp"] == true => json!("gave up"),
            (None, Some(Status::InGame { .. })) => json!("in game, opened outside Clo"),
            _ if has(&farming["paused"], json!(a.id)) => json!("closed, paused in its farm"),
            _ => json!("closed"),
        }
    };
    let rows: Vec<Value> = accounts
        .iter()
        .map(|a| {
            json!({
                "name": a.name, "alias": a.alias, "group": a.group,
                "signIn": a.cookie, "state": state(a)
            })
        })
        .filter(|r| !only_open || !r["state"].as_str().is_some_and(|s| s.starts_with("closed")))
        .collect();
    let names: HashMap<i64, &str> = accounts.iter().map(|a| (a.id, a.name.as_str())).collect();
    let farm_rows: Vec<Value> = farms::load(&core)
        .iter()
        .map(|f| {
            json!({
                "name": f.name, "on": f.on, "runningNow": has(&farming["active"], json!(f.id)),
                "placeId": f.place_id, "servers": f.servers.len(), "perServer": f.per_server,
                "hours": f.hours,
                "accounts": f.accounts.iter().filter_map(|id| names.get(id)).collect::<Vec<_>>()
            })
        })
        .collect();
    let links: Vec<String> = launcher::links::links_get(app.state())?
        .into_iter()
        .map(|l| l.name)
        .collect();
    Ok(json!({
        "accounts": rows, "waitingToLaunch": waiting.len(), "farms": farm_rows,
        "savedServers": links
    }))
}

fn repo_list(core: &Core) -> Result<Vec<Account>, String> {
    accounts::repo::list(&core.store).map_err(|e| e.to_string())
}

fn launch(app: &AppHandle, ids: Vec<i64>, set: Launch) -> Result<Value, String> {
    let links = launcher::links::links_get(app.state())?;
    let (vip, saved_place) = set
        .server
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .map(|s| server(&links, s))
        .map_or((None, None), |(link, place)| (Some(link), place));
    let place_id = set.place_id.or(saved_place);
    if vip.is_none() && place_id.is_none() {
        return Err("Say where: a place_id or a server".into());
    }
    launcher::check_destination(place_id, vip.as_deref())?;
    let count = ids.len();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let to = launcher::Destination { ids, place_id, vip };
        let failed = match launcher::launch_into(&app, vec![to]).await {
            Ok(done) if done.launched + done.skipped + done.stopped == 0 => done.failed.join("; "),
            Ok(_) => return,
            Err(e) => e,
        };
        app.state::<Core>()
            .bus
            .log(MODULE, Level::Warn, format!("launch: {failed}"));
    });
    Ok(json!({"queued": count, "next": "Call status to follow them."}))
}

pub async fn call(app: &AppHandle, name: &str, args: Value) -> Result<Value, String> {
    let core = app.state::<Core>();
    let known = repo_list(&core)?;
    let people = |args: Value| read::<People>(args).and_then(|p| pick(&known, &p.accounts));
    let note = |text: String| core.bus.log(MODULE, Level::Info, text);
    match name {
        "status" => status(app, args["only_open"] == true),
        "events" => {
            let limit = args["limit"].as_u64().unwrap_or(40).clamp(1, 200) as u32;
            let rows = core
                .store
                .recent_events(limit, &QUIET)
                .map_err(|e| e.to_string())?;
            Ok(json!(
                rows.into_iter()
                    .map(|(secs, body)| json!({"secondsAgo": secs, "event": body}))
                    .collect::<Vec<_>>()
            ))
        }
        "launch" => {
            let set: Launch = read(args)?;
            let ids = pick(&known, &set.accounts)?;
            note(format!("Claude queued {} accounts", ids.len()));
            launch(app, ids, set)
        }
        "close" => {
            let ids = people(args)?;
            let closed = app.state::<Launcher>().close(&core, &ids, true);
            note(format!("Claude closed {closed} clients"));
            Ok(json!({"closed": closed}))
        }
        "cancel_launches" => {
            let count = relauncher::launches_cancel(app.state(), app.state(), app.state());
            Ok(json!({"cancelled": count}))
        }
        "resume" => {
            let ids = people(args)?;
            let count = ids.len();
            farms::farms_resume(app.state(), app.state(), ids);
            Ok(json!({"resumed": count}))
        }
        "set_farm" => {
            let set: SetFarm = read(args)?;
            let name = set.name.trim().to_owned();
            let links = launcher::links::links_get(app.state())?;
            let mut list = farms::load(&core);
            change_farm(&mut list, farms::now_ms(), &known, &links, set)?;
            farms::farms_set(app.state(), app.state(), list)?;
            note(format!("Claude changed the farm {name}"));
            Ok(json!({"saved": name}))
        }
        "set_account" => {
            let set: SetAccount = read(args)?;
            let ids = pick(&known, &set.accounts)?;
            if set.alias.is_none() && set.group.is_none() {
                return Err("Give an alias or a group".into());
            }
            if set.alias.is_some() && ids.len() != 1 {
                return Err("An alias is for one account".into());
            }
            let count = ids.len();
            if let Some(alias) = set.alias {
                accounts::accounts_set_alias(app.state(), ids[0], alias)?;
            }
            if let Some(group) = set.group {
                accounts::accounts_set_group(app.state(), ids, group)?;
            }
            Ok(json!({"changed": count}))
        }
        "check_sign_ins" => {
            let ids = people(args)?;
            accounts::accounts_refresh(app.state(), Some(ids))
                .await
                .map(|s| json!(s))
        }
        _ => Err(format!("No tool called {name}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(id: i64, name: &str, alias: &str, group: &str) -> Account {
        Account {
            id,
            user_id: id,
            name: name.into(),
            display_name: name.into(),
            avatar_url: None,
            cookie: crate::app_core::CookieState::Valid,
            robux: 0,
            premium: false,
            group: group.into(),
            proxy_id: None,
            full_quality: false,
            is_main: false,
            alias: alias.into(),
            overrides: Default::default(),
            email: None,
            two_step: None,
        }
    }

    fn some() -> Vec<Account> {
        vec![
            account(1, "alt_one", "Tank", "Boss"),
            account(2, "alt_two", "", "Boss"),
            account(3, "tank", "", "Main"),
        ]
    }

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn accounts_are_found_by_name_alias_group_or_all() {
        let all = some();
        assert_eq!(pick(&all, &words(&["ALT_TWO"])), Ok(vec![2]));
        assert_eq!(pick(&all, &words(&["Tank"])), Ok(vec![3]));
        assert_eq!(
            pick(&all, &words(&["group:boss", "alt_one"])),
            Ok(vec![1, 2])
        );
        assert_eq!(pick(&all, &words(&["all"])).unwrap().len(), 3);
        assert!(
            pick(&all, &words(&["alt_one", "ghost"]))
                .unwrap_err()
                .contains("ghost")
        );
        assert!(pick(&all, &[]).is_err());
        assert!(pick(&all, &words(&[""])).is_err());
    }

    #[test]
    fn a_farm_is_made_then_only_the_given_fields_change() {
        let links: Vec<SavedLink> =
            serde_json::from_value(json!([{"name": "Boss 1", "link": "@boss", "placeId": 7}]))
                .unwrap();
        let mut list = Vec::new();
        let set = |v: Value| read::<SetFarm>(v).unwrap();
        let first = set(
            json!({"name": "Golem", "accounts": ["group:Boss"], "servers": ["boss 1"], "hours": "22:00-08:30"}),
        );
        change_farm(&mut list, 9, &some(), &links, first).unwrap();
        change_farm(
            &mut list,
            10,
            &some(),
            &links,
            set(json!({"name": "golem", "on": true})),
        )
        .unwrap();
        assert_eq!(list.len(), 1);
        let farm = &list[0];
        assert!(farm.on && farm.id == 9 && farm.accounts == [1, 2]);
        assert_eq!(
            (farm.servers.clone(), farm.place_id),
            (words(&["@boss"]), Some(7))
        );
        assert_eq!(
            farm.hours,
            Some(Hours {
                from: 1320,
                to: 510
            })
        );
        assert!(hours("25:00-01:00").is_err() && hours("always").unwrap().is_none());
        assert!(read::<SetFarm>(json!({"name": "x", "delete": true})).is_err());
    }

    #[test]
    fn no_tool_gives_out_secrets_or_removes_accounts() {
        let names: Vec<String> = list()
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(names.len(), 9);
        assert!(
            !names
                .iter()
                .any(|n| n.contains("cookie") || n.contains("remove"))
        );
    }
}
