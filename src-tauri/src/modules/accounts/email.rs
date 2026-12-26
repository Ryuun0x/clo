use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::State;

use super::{CmdResult, MODULE, repo, text};
use crate::app_core::{Core, Event, Level, RobloxWeb, Secret, WebError, unprotect};
use crate::modules::proxies::proxy_url;

const EMAIL: &str = "https://accountsettings.roblox.com/v1/email";
const VERIFY: &str = "https://accountsettings.roblox.com/v1/email/verify";

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Current {
    email_address: Option<String>,
    verified: bool,
    can_bypass_password_for_email_update: bool,
}

impl Current {
    fn state(&self) -> &'static str {
        match &self.email_address {
            _ if self.verified => "verified",
            Some(address) if !address.is_empty() => "unverified",
            _ => "none",
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Safety {
    address: Option<String>,
    email: &'static str,
    two_step: Option<bool>,
    needs_password: bool,
}

#[derive(Debug, Deserialize)]
struct TwoStep {
    methods: Vec<Method>,
}

#[derive(Debug, Deserialize)]
struct Method {
    enabled: bool,
}

impl TwoStep {
    fn on(&self) -> bool {
        self.methods.iter().any(|m| m.enabled)
    }
}

fn two_step_url(user_id: i64, rest: &str) -> String {
    format!("https://twostepverification.roblox.com/v1/users/{user_id}/configuration{rest}")
}

async fn two_step(web: &RobloxWeb, cookie: &Secret, user_id: i64) -> Option<bool> {
    web.get::<TwoStep>(&two_step_url(user_id, ""), Some(cookie))
        .await
        .ok()
        .map(|t| t.on())
}

pub(super) async fn safety(
    web: &RobloxWeb,
    cookie: &Secret,
    user_id: i64,
) -> (Option<&'static str>, Option<bool>) {
    let (email, two_step) = futures_util::join!(
        web.get::<Current>(EMAIL, Some(cookie)),
        two_step(web, cookie, user_id)
    );
    (email.ok().map(|e| e.state()), two_step)
}

fn remember(core: &Core, id: i64, email: Option<&'static str>, two_step: Option<bool>) {
    let check = repo::Check {
        email,
        two_step,
        ..repo::Check::default()
    };
    if repo::record_check(&core.store, id, &check).is_ok() {
        core.bus.publish(Event::AccountSecured { id });
    }
}

#[derive(Debug, Clone, Copy, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    Sent,
    Verified,
    On,
    Friends,
    WrongPassword,
    NeedsCheck,
    Out,
    Stop,
    Failed,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmailResult {
    pub(super) outcome: Outcome,
    pub(super) text: String,
}

pub(super) fn done(outcome: Outcome, text: impl Into<String>) -> EmailResult {
    EmailResult {
        outcome,
        text: text.into(),
    }
}

fn looks_like_email(address: &str) -> bool {
    let Some((name, host)) = address.split_once('@') else {
        return false;
    };
    !name.is_empty()
        && host.contains('.')
        && !host.starts_with('.')
        && !host.ends_with('.')
        && !host.contains('@')
        && address.len() <= 254
        && !address.chars().any(|c| c.is_whitespace() || c.is_control())
}

pub(super) fn explain(error: &WebError) -> EmailResult {
    if matches!(error, WebError::RateLimited(_)) {
        return done(
            Outcome::Stop,
            "Roblox says too many tries. Wait a while, then go on",
        );
    }
    let said = error.to_string();
    let lower = said.to_lowercase();
    if lower.contains("challenge") {
        done(
            Outcome::NeedsCheck,
            "Roblox wants you to do this one yourself",
        )
    } else if lower.contains("password") {
        done(Outcome::WrongPassword, "Wrong password")
    } else if lower.contains("too many accounts") {
        done(Outcome::Stop, "This email is on too many accounts already")
    } else {
        done(Outcome::Failed, said)
    }
}

pub(super) async fn session(core: &Core, id: i64) -> CmdResult<(repo::Stored, RobloxWeb, Secret)> {
    let stored = repo::cookies(&core.store, Some(&[id]))
        .map_err(text)?
        .pop()
        .ok_or("That account was removed")?;
    let proxy = proxy_url(&core.store, stored.proxy_id)?;
    let web = core.web.via(proxy.as_ref()).map_err(text)?;
    let cookie = unprotect(&stored.blob).map_err(text)?;
    Ok((stored, web, cookie))
}

#[tauri::command]
pub async fn accounts_email(core: State<'_, Core>, id: i64) -> CmdResult<Safety> {
    let (stored, web, cookie) = session(&core, id).await?;
    let current: Current = web.get(EMAIL, Some(&cookie)).await.map_err(text)?;
    let two_step = two_step(&web, &cookie, stored.user_id).await;
    let email = current.state();
    remember(&core, id, Some(email), two_step);
    Ok(Safety {
        email,
        two_step,
        needs_password: !current.can_bypass_password_for_email_update,
        address: current.email_address.filter(|a| !a.is_empty()),
    })
}

#[tauri::command]
pub async fn accounts_two_step(
    core: State<'_, Core>,
    id: i64,
    password: String,
) -> CmdResult<EmailResult> {
    let password = Secret::new(password);
    let (stored, web, cookie) = session(&core, id).await?;
    let current: Current = match web.get(EMAIL, Some(&cookie)).await {
        Ok(current) => current,
        Err(e) => return Ok(explain(&e)),
    };
    if !current.verified {
        return Ok(done(Outcome::Failed, "Verify its email first"));
    }
    if two_step(&web, &cookie, stored.user_id).await == Some(true) {
        remember(&core, id, None, Some(true));
        return Ok(done(Outcome::On, "2-step was already on"));
    }
    if password.expose().is_empty() {
        return Ok(done(Outcome::WrongPassword, "Needs its password"));
    }
    let url = two_step_url(stored.user_id, "/email/enable");
    let body = json!({ "password": password.expose() });
    let result = match web.post::<Value, _>(&url, Some(&cookie), &body).await {
        Ok(_) => {
            remember(&core, id, None, Some(true));
            done(Outcome::On, "2-step is on")
        }
        Err(e) => explain(&e),
    };
    note(&core, &stored.name, &result);
    Ok(result)
}

pub(super) fn note(core: &Core, name: &str, result: &EmailResult) {
    let good = matches!(
        result.outcome,
        Outcome::Sent | Outcome::Verified | Outcome::On | Outcome::Friends
    );
    let level = if good { Level::Info } else { Level::Warn };
    core.bus
        .log(MODULE, level, format!("{name}: {}", result.text));
}

#[tauri::command]
pub async fn accounts_add_email(
    core: State<'_, Core>,
    id: i64,
    email: String,
    password: String,
) -> CmdResult<EmailResult> {
    let password = Secret::new(password);
    let email = email.trim();
    if !looks_like_email(email) {
        return Err("That doesn't look like an email address".into());
    }
    let (stored, web, cookie) = session(&core, id).await?;
    let current: Current = match web.get(EMAIL, Some(&cookie)).await {
        Ok(current) => current,
        Err(e) => return Ok(explain(&e)),
    };
    if current.verified {
        return Ok(done(Outcome::Verified, "Already has a verified email"));
    }
    if password.expose().is_empty() && !current.can_bypass_password_for_email_update {
        return Ok(done(Outcome::WrongPassword, "Needs its password"));
    }
    let body = json!({
        "emailAddress": email,
        "password": password.expose(),
        "skipVerificationEmail": false,
        "isAdsAccount": false,
    });
    let mut answer = web.post::<Value, _>(EMAIL, Some(&cookie), &body).await;
    if matches!(&answer, Err(WebError::Said(m)) if m.contains("already the current")) {
        let again = json!({ "freeItem": false, "isAdsAccount": false });
        answer = web.post::<Value, _>(VERIFY, Some(&cookie), &again).await;
    }
    let result = match answer {
        Ok(_) => done(Outcome::Sent, "Email added, check your inbox"),
        Err(e) => explain(&e),
    };
    if result.outcome == Outcome::Sent {
        remember(&core, id, Some("unverified"), None);
    }
    note(&core, &stored.name, &result);
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_looking_addresses_pass() {
        for good in ["me@example.com", "me+alt@mail.example.org"] {
            assert!(looks_like_email(good), "{good}");
        }
        for bad in [
            "",
            "me",
            "me@",
            "@example.com",
            "me@example",
            "me@.com",
            "a b@example.com",
            "a@b@c.com",
        ] {
            assert!(!looks_like_email(bad), "{bad}");
        }
    }

    #[test]
    fn answers_from_roblox_are_told_apart() {
        let said = |m: &str| explain(&WebError::Said(m.into())).outcome;
        assert_eq!(said("Password is incorrect."), Outcome::WrongPassword);
        assert_eq!(
            said("Challenge is required to authorize the request"),
            Outcome::NeedsCheck
        );
        assert_eq!(
            said("There are too many accounts associated with this email address."),
            Outcome::Stop
        );
        assert_eq!(said("Invalid email address."), Outcome::Failed);
        assert_eq!(explain(&WebError::RateLimited(60)).outcome, Outcome::Stop);
    }

    #[test]
    fn email_and_two_step_states_are_read() {
        let state = |json: &str| serde_json::from_str::<Current>(json).unwrap().state();
        assert_eq!(state(r#"{"emailAddress":null,"verified":false}"#), "none");
        assert_eq!(state(r#"{"emailAddress":"","verified":false}"#), "none");
        assert_eq!(
            state(r#"{"emailAddress":"a***@b.c","verified":false}"#),
            "unverified"
        );
        assert_eq!(
            state(r#"{"emailAddress":"a***@b.c","verified":true}"#),
            "verified"
        );
        let on = |json: &str| serde_json::from_str::<TwoStep>(json).unwrap().on();
        assert!(on(
            r#"{"primaryMediaType":0,"methods":[{"mediaType":0,"enabled":true}]}"#
        ));
        assert!(!on(r#"{"methods":[{"mediaType":0,"enabled":false}]}"#));
    }
}
