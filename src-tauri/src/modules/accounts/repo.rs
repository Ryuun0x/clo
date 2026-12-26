use std::collections::HashMap;

use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;

use super::Overrides;
use crate::app_core::{AuthUser, CookieState, Result, Store};

pub const ACCOUNTS_V1: &str = "CREATE TABLE accounts (
        id INTEGER PRIMARY KEY,
        user_id INTEGER NOT NULL UNIQUE,
        name TEXT NOT NULL,
        display_name TEXT NOT NULL,
        cookie BLOB NOT NULL,
        cookie_state TEXT NOT NULL DEFAULT 'unchecked'
            CHECK (cookie_state IN ('valid', 'invalid', 'banned', 'unchecked')),
        robux INTEGER NOT NULL DEFAULT 0,
        premium INTEGER NOT NULL DEFAULT 0,
        avatar_url TEXT,
        grp TEXT NOT NULL DEFAULT 'Default',
        added_at INTEGER NOT NULL DEFAULT (unixepoch()),
        checked_at INTEGER
    );";

pub const ACCOUNTS_PROXY_V1: &str =
    "ALTER TABLE accounts ADD COLUMN proxy_id INTEGER REFERENCES proxies (id) ON DELETE SET NULL;";

pub const ACCOUNTS_QUALITY_V1: &str =
    "ALTER TABLE accounts ADD COLUMN full_quality INTEGER NOT NULL DEFAULT 0;";

pub const ACCOUNTS_ALIAS_V1: &str =
    "ALTER TABLE accounts ADD COLUMN alias TEXT NOT NULL DEFAULT '';
    ALTER TABLE accounts ADD COLUMN overrides TEXT NOT NULL DEFAULT '{}';";

pub const ACCOUNTS_ORDER_V1: &str =
    "ALTER TABLE accounts ADD COLUMN position INTEGER NOT NULL DEFAULT 0;
    UPDATE accounts SET position =
        (SELECT count(*) FROM accounts b WHERE b.name < accounts.name COLLATE NOCASE);";

pub const ACCOUNTS_EMAIL_V1: &str = "ALTER TABLE accounts ADD COLUMN email_state TEXT;
    ALTER TABLE accounts ADD COLUMN two_step INTEGER;";

const COLUMNS: &str = "id, user_id, name, display_name, avatar_url, cookie_state, robux, premium, grp, proxy_id, full_quality, alias, overrides, email_state, two_step";

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub display_name: String,
    pub avatar_url: Option<String>,
    pub cookie: CookieState,
    pub robux: i64,
    pub premium: bool,
    pub group: String,
    pub proxy_id: Option<i64>,
    pub full_quality: bool,
    pub is_main: bool,
    pub alias: String,
    pub overrides: Overrides,
    pub email: Option<String>,
    pub two_step: Option<bool>,
}

pub struct Stored {
    pub id: i64,
    pub user_id: i64,
    pub name: String,
    pub display_name: String,
    pub blob: Vec<u8>,
    pub proxy_id: Option<i64>,
    pub full_quality: bool,
}

#[derive(Debug, Default)]
pub struct Check {
    pub state: Option<CookieState>,
    pub name: Option<String>,
    pub display_name: Option<String>,
    pub robux: Option<i64>,
    pub premium: Option<bool>,
    pub email: Option<&'static str>,
    pub two_step: Option<bool>,
}

fn account(r: &Row) -> rusqlite::Result<Account> {
    Ok(Account {
        id: r.get(0)?,
        user_id: r.get(1)?,
        name: r.get(2)?,
        display_name: r.get(3)?,
        avatar_url: r.get(4)?,
        cookie: CookieState::parse(&r.get::<_, String>(5)?),
        robux: r.get(6)?,
        premium: r.get(7)?,
        group: r.get(8)?,
        proxy_id: r.get(9)?,
        full_quality: r.get(10)?,
        is_main: false,
        alias: r.get(11)?,
        overrides: serde_json::from_str(&r.get::<_, String>(12)?).unwrap_or_default(),
        email: r.get(13)?,
        two_step: r.get(14)?,
    })
}

pub fn list(store: &Store) -> Result<Vec<Account>> {
    store.with(|c| {
        c.prepare(&format!(
            "SELECT {COLUMNS} FROM accounts ORDER BY position, name COLLATE NOCASE"
        ))?
        .query_map([], account)?
        .collect()
    })
}

pub fn save(store: &Store, user: &AuthUser, cookie: &[u8], group: &str) -> Result<(i64, bool)> {
    store.with(|c| {
        let existing: Option<i64> = c
            .query_row(
                "SELECT id FROM accounts WHERE user_id = ?1",
                [user.id],
                |r| r.get(0),
            )
            .optional()?;
        match existing {
            Some(id) => {
                c.execute(
                    "UPDATE accounts SET name = ?2, display_name = ?3, cookie = ?4, cookie_state = 'valid'
                     WHERE id = ?1",
                    params![id, user.name, user.display_name, cookie],
                )?;
                Ok((id, false))
            }
            None => {
                c.execute(
                    "INSERT INTO accounts (user_id, name, display_name, cookie, cookie_state, grp, position)
                     VALUES (?1, ?2, ?3, ?4, 'valid', ?5,
                         (SELECT coalesce(max(position), -1) + 1 FROM accounts))",
                    params![user.id, user.name, user.display_name, cookie, group],
                )?;
                Ok((c.last_insert_rowid(), true))
            }
        }
    })
}

pub fn cookies(store: &Store, ids: Option<&[i64]>) -> Result<Vec<Stored>> {
    let all: Vec<Stored> = store.with(|c| {
        c.prepare(
            "SELECT id, user_id, name, cookie, proxy_id, full_quality, display_name FROM accounts
             ORDER BY position, name COLLATE NOCASE",
        )?
        .query_map([], |r| {
            Ok(Stored {
                id: r.get(0)?,
                user_id: r.get(1)?,
                name: r.get(2)?,
                blob: r.get(3)?,
                proxy_id: r.get(4)?,
                full_quality: r.get(5)?,
                display_name: r.get(6)?,
            })
        })?
        .collect()
    })?;
    Ok(match ids {
        Some(ids) => all.into_iter().filter(|s| ids.contains(&s.id)).collect(),
        None => all,
    })
}

pub fn record_check(store: &Store, id: i64, check: &Check) -> Result<()> {
    store.with(|c| {
        c.execute(
            "UPDATE accounts SET
                cookie_state = coalesce(?2, cookie_state),
                name = coalesce(?3, name),
                display_name = coalesce(?4, display_name),
                robux = coalesce(?5, robux),
                premium = coalesce(?6, premium),
                email_state = coalesce(?7, email_state),
                two_step = coalesce(?8, two_step),
                checked_at = unixepoch()
             WHERE id = ?1",
            params![
                id,
                check.state.map(|s| s.as_str()),
                check.name,
                check.display_name,
                check.robux,
                check.premium,
                check.email,
                check.two_step
            ],
        )?;
        Ok(())
    })
}

pub fn set_avatars(store: &Store, urls: &HashMap<i64, String>) -> Result<()> {
    store.with(|c| {
        let tx = c.unchecked_transaction()?;
        for (user_id, url) in urls {
            tx.execute(
                "UPDATE accounts SET avatar_url = ?2 WHERE user_id = ?1",
                params![user_id, url],
            )?;
        }
        tx.commit()
    })
}

pub fn set_proxy(store: &Store, ids: &[i64], proxy_id: Option<i64>) -> Result<usize> {
    store.with(|c| {
        let tx = c.unchecked_transaction()?;
        let mut changed = 0;
        for id in ids {
            changed += tx.execute(
                "UPDATE accounts SET proxy_id = ?2 WHERE id = ?1",
                params![id, proxy_id],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    })
}

pub fn set_full_quality(store: &Store, ids: &[i64], on: bool) -> Result<usize> {
    store.with(|c| {
        let tx = c.unchecked_transaction()?;
        let mut changed = 0;
        for id in ids {
            changed += tx.execute(
                "UPDATE accounts SET full_quality = ?2 WHERE id = ?1",
                params![id, on],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    })
}

pub fn reorder(store: &Store, ids: &[i64]) -> Result<usize> {
    store.with(|c| {
        let tx = c.unchecked_transaction()?;
        let mut changed = 0;
        for (position, id) in ids.iter().enumerate() {
            changed += tx.execute(
                "UPDATE accounts SET position = ?2 WHERE id = ?1",
                params![id, position as i64],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    })
}

pub fn set_group(store: &Store, ids: &[i64], group: &str) -> Result<usize> {
    store.with(|c| {
        let tx = c.unchecked_transaction()?;
        let mut changed = 0;
        for id in ids {
            changed += tx.execute(
                "UPDATE accounts SET grp = ?2 WHERE id = ?1",
                params![id, group],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    })
}

pub fn set_alias(store: &Store, id: i64, alias: &str) -> Result<usize> {
    store.with(|c| {
        c.execute(
            "UPDATE accounts SET alias = ?2 WHERE id = ?1",
            params![id, alias],
        )
    })
}

pub fn alias_of_user(store: &Store, user_id: i64) -> Result<String> {
    store.with(|c| {
        c.query_row(
            "SELECT alias FROM accounts WHERE user_id = ?1",
            [user_id],
            |r| r.get(0),
        )
        .optional()
        .map(Option::unwrap_or_default)
    })
}

pub fn set_overrides(store: &Store, ids: &[i64], overrides: &Overrides) -> Result<usize> {
    let json = serde_json::to_string(overrides)?;
    store.with(|c| {
        let tx = c.unchecked_transaction()?;
        let mut changed = 0;
        for id in ids {
            changed += tx.execute(
                "UPDATE accounts SET overrides = ?2 WHERE id = ?1",
                params![id, json],
            )?;
        }
        tx.commit()?;
        Ok(changed)
    })
}

pub fn overrides_of_user(store: &Store, user_id: i64) -> Result<Overrides> {
    let json: Option<String> = store.with(|c| {
        c.query_row(
            "SELECT overrides FROM accounts WHERE user_id = ?1",
            [user_id],
            |r| r.get(0),
        )
        .optional()
    })?;
    Ok(match json {
        Some(json) => serde_json::from_str(&json)?,
        None => Overrides::default(),
    })
}

pub fn full_quality_users(store: &Store) -> Result<std::collections::HashSet<i64>> {
    users_by_quality(store, true)
}

pub fn users_by_quality(store: &Store, full: bool) -> Result<std::collections::HashSet<i64>> {
    store.with(|c| {
        c.prepare("SELECT user_id FROM accounts WHERE full_quality = ?1")?
            .query_map([full], |r| r.get(0))?
            .collect()
    })
}

pub fn id_of_user(store: &Store, user_id: i64) -> Result<Option<i64>> {
    store.with(|c| {
        c.query_row(
            "SELECT id FROM accounts WHERE user_id = ?1",
            [user_id],
            |r| r.get(0),
        )
        .optional()
    })
}

pub fn label_of_user(store: &Store, user_id: i64) -> Result<String> {
    store.with(|c| {
        c.query_row(
            "SELECT iif(alias = '', name, name || ' (' || alias || ')') FROM accounts WHERE user_id = ?1",
            [user_id],
            |r| r.get(0),
        )
    })
}

pub fn remove(store: &Store, ids: &[i64]) -> Result<usize> {
    store.with(|c| {
        let tx = c.unchecked_transaction()?;
        let mut removed = 0;
        for id in ids {
            removed += tx.execute("DELETE FROM accounts WHERE id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(removed)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_core::EVENT_LOG_V1;
    use crate::modules::proxies::PROXIES_V1;

    fn store() -> Store {
        Store::memory(&[
            EVENT_LOG_V1,
            ACCOUNTS_V1,
            PROXIES_V1,
            ACCOUNTS_PROXY_V1,
            ACCOUNTS_QUALITY_V1,
            ACCOUNTS_ALIAS_V1,
            ACCOUNTS_ORDER_V1,
            ACCOUNTS_EMAIL_V1,
        ])
        .unwrap()
    }

    #[test]
    fn alias_and_overrides_belong_to_one_account() {
        let s = store();
        let (a, _) = save(&s, &user(1, "old"), b"old", "Farm").unwrap();
        save(&s, &user(2, "new"), b"new", "Farm").unwrap();
        let own = Overrides {
            fps_cap: Some(60),
            ..Overrides::default()
        };
        set_alias(&s, a, "Tank").unwrap();
        assert_eq!(set_overrides(&s, &[a, 999], &own).unwrap(), 1);
        assert_eq!(overrides_of_user(&s, 1).unwrap(), own);
        assert_eq!(overrides_of_user(&s, 2).unwrap(), Overrides::default());
        assert_eq!(label_of_user(&s, 1).unwrap(), "old (Tank)");
        assert_eq!(label_of_user(&s, 2).unwrap(), "new");
        assert_eq!(id_of_user(&s, 1).unwrap(), Some(a));
        assert_eq!(id_of_user(&s, 9).unwrap(), None);
    }

    #[test]
    fn order_and_groups_are_kept_and_new_accounts_go_last() {
        let s = store();
        let add = |id, name| save(&s, &user(id, name), b"c", "Default").unwrap().0;
        let (a, b) = (add(1, "zed"), add(2, "amy"));
        assert_eq!(reorder(&s, &[b, a]).unwrap(), 2);
        let c = add(3, "bob");
        assert_eq!(set_group(&s, &[a, c], "Golem").unwrap(), 2);
        let all = list(&s).unwrap();
        assert_eq!(
            all.iter()
                .map(|x| (x.id, x.group.as_str()))
                .collect::<Vec<_>>(),
            [(b, "Default"), (a, "Golem"), (c, "Golem")]
        );
        let launch: Vec<i64> = cookies(&s, Some(&[c, a]))
            .unwrap()
            .iter()
            .map(|x| x.id)
            .collect();
        assert_eq!(launch, [a, c]);
    }

    #[test]
    fn the_first_order_is_by_name() {
        let s = Store::memory(&[EVENT_LOG_V1, ACCOUNTS_V1]).unwrap();
        s.with(|c| {
            for (id, name) in [(1, "Zed"), (2, "amy"), (3, "Bob")] {
                c.execute(
                    "INSERT INTO accounts (user_id, name, display_name, cookie) VALUES (?1, ?2, '', x'00')",
                    params![id, name],
                )?;
            }
            c.execute_batch(ACCOUNTS_ORDER_V1)?;
            let names: Vec<String> = c
                .prepare("SELECT name FROM accounts ORDER BY position")?
                .query_map([], |r| r.get(0))?
                .collect::<std::result::Result<_, _>>()?;
            assert_eq!(names, ["amy", "Bob", "Zed"]);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn full_quality_is_an_account_attribute() {
        let s = store();
        let (a, _) = save(&s, &user(1, "a"), b"x", "Default").unwrap();
        save(&s, &user(2, "b"), b"y", "Default").unwrap();
        assert!(full_quality_users(&s).unwrap().is_empty());
        assert_eq!(set_full_quality(&s, &[a], true).unwrap(), 1);
        assert_eq!(full_quality_users(&s).unwrap(), [1].into());
        assert!(cookies(&s, Some(&[a])).unwrap()[0].full_quality);
        assert!(list(&s).unwrap().iter().any(|x| x.full_quality));
    }

    #[test]
    fn proxy_is_set_and_cleared_when_the_proxy_is_deleted() {
        let s = store();
        let (a, _) = save(&s, &user(1, "a"), b"x", "Default").unwrap();
        s.with(|c| {
            c.execute(
                "INSERT INTO proxies (id, label, url) VALUES (7, 'p', x'00')",
                [],
            )
        })
        .unwrap();
        assert_eq!(set_proxy(&s, &[a, 999], Some(7)).unwrap(), 1);
        assert_eq!(list(&s).unwrap()[0].proxy_id, Some(7));
        assert_eq!(cookies(&s, None).unwrap()[0].proxy_id, Some(7));
        s.with(|c| c.execute("DELETE FROM proxies WHERE id = 7", []))
            .unwrap();
        assert_eq!(list(&s).unwrap()[0].proxy_id, None);
    }

    fn user(id: i64, name: &str) -> AuthUser {
        AuthUser {
            id,
            name: name.into(),
            display_name: format!("{name} display"),
        }
    }

    #[test]
    fn save_adds_then_updates_the_same_user() {
        let s = store();
        let (id, is_new) = save(&s, &user(10, "alpha"), b"blob1", "Farm").unwrap();
        assert!(is_new);
        let (again, is_new) = save(&s, &user(10, "alpha2"), b"blob2", "Other").unwrap();
        assert_eq!((again, is_new), (id, false));

        let list = list(&s).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].name, "alpha2");
        assert_eq!(list[0].group, "Farm");
        assert_eq!(list[0].cookie, CookieState::Valid);
        assert_eq!(cookies(&s, None).unwrap()[0].blob, b"blob2");
    }

    #[test]
    fn record_check_only_changes_what_it_knows() {
        let s = store();
        let (id, _) = save(&s, &user(1, "alpha"), b"x", "Default").unwrap();
        record_check(
            &s,
            id,
            &Check {
                robux: Some(487),
                premium: Some(true),
                email: Some("verified"),
                two_step: Some(true),
                ..Check::default()
            },
        )
        .unwrap();
        record_check(
            &s,
            id,
            &Check {
                state: Some(CookieState::Invalid),
                ..Check::default()
            },
        )
        .unwrap();
        let a = &list(&s).unwrap()[0];
        assert_eq!(a.cookie, CookieState::Invalid);
        assert_eq!((a.robux, a.premium, a.name.as_str()), (487, true, "alpha"));
        assert_eq!(
            (a.email.as_deref(), a.two_step),
            (Some("verified"), Some(true))
        );
    }

    #[test]
    fn avatars_cookies_filter_and_remove() {
        let s = store();
        let (a, _) = save(&s, &user(1, "a"), b"x", "Default").unwrap();
        let (b, _) = save(&s, &user(2, "b"), b"y", "Default").unwrap();
        set_avatars(&s, &HashMap::from([(2, "https://img/b.png".to_string())])).unwrap();
        assert_eq!(
            list(&s).unwrap()[1].avatar_url.as_deref(),
            Some("https://img/b.png")
        );
        assert_eq!(cookies(&s, Some(&[b])).unwrap()[0].user_id, 2);
        assert_eq!(remove(&s, &[a, b, 999]).unwrap(), 2);
        assert!(list(&s).unwrap().is_empty());
    }
}
