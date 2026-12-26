use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::State;

use super::email::session;
use super::{CmdResult, MODULE, text};
use crate::app_core::{Core, Level, RobloxWeb, Secret, WebError};

const WAITING: &str = "https://apis.roblox.com/user-agreements/v1/agreements-resolution/web";
const ACCEPT: &str = "https://apis.roblox.com/user-agreements/v1/acceptances";

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(rename_all(serialize = "camelCase", deserialize = "camelCase"))]
pub struct Agreement {
    id: String,
    agreement_type: String,
    display_url: String,
    #[serde(default)]
    agreement_body_text: String,
}

fn body(ids: &[String]) -> Value {
    let list: Vec<Value> = ids.iter().map(|id| json!({ "agreementId": id })).collect();
    json!({ "acceptances": list })
}

fn both(shown: &[String], waiting: &[Agreement]) -> Vec<String> {
    shown
        .iter()
        .filter(|id| waiting.iter().any(|a| a.id == **id))
        .cloned()
        .collect()
}

async fn waiting(web: &RobloxWeb, cookie: &Secret) -> Result<Vec<Agreement>, WebError> {
    web.get(WAITING, Some(cookie)).await
}

#[tauri::command]
pub async fn accounts_agreements(core: State<'_, Core>, id: i64) -> CmdResult<Vec<Agreement>> {
    let (_, web, cookie) = session(&core, id).await?;
    waiting(&web, &cookie).await.map_err(text)
}

#[tauri::command]
pub async fn accounts_agree(core: State<'_, Core>, id: i64, shown: Vec<String>) -> CmdResult<()> {
    let (stored, web, cookie) = session(&core, id).await?;
    let ids = both(&shown, &waiting(&web, &cookie).await.map_err(text)?);
    if ids.is_empty() {
        return Ok(());
    }
    let sent = web
        .post::<Value, _>(ACCEPT, Some(&cookie), &body(&ids))
        .await;
    let left = both(&ids, &waiting(&web, &cookie).await.map_err(text)?);
    if !left.is_empty() {
        return Err(match sent {
            Err(e) => text(e),
            Ok(_) => "Roblox still asks for it".into(),
        });
    }
    core.bus.log(
        MODULE,
        Level::Info,
        format!(
            "{}: you agreed to {} Roblox agreements",
            stored.name,
            ids.len()
        ),
    );
    Ok(())
}

#[tauri::command(async)]
pub fn agreement_open(url: String) -> CmdResult<()> {
    crate::modules::desktop::open_roblox_page(&url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_agreements_that_were_shown_are_accepted() {
        let waiting: Vec<Agreement> = serde_json::from_str(
            r#"[{"displayUrl":"https://en.help.roblox.com/a","agreementBodyText":"New terms","id":"a","agreementType":"TermsOfService","clientType":"Web","regulationType":"Global"},
                {"displayUrl":"https://en.help.roblox.com/b","id":"b","agreementType":"PrivacyPolicy"}]"#,
        )
        .unwrap();
        let ids = both(&["a".into(), "gone".into()], &waiting);
        assert_eq!(ids, ["a"]);
        assert_eq!(body(&ids), json!({"acceptances":[{"agreementId":"a"}]}));
        assert_eq!(
            serde_json::to_value(&waiting[0]).unwrap()["displayUrl"],
            "https://en.help.roblox.com/a"
        );
    }
}
