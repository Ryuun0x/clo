use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::State;

use super::email::{EmailResult, Outcome, done, explain, note, session};
use super::{CmdResult, lost, mark_lost, repo::Stored, text};
use crate::app_core::{Core, Event, RobloxWeb, Secret, WebError};

const USERS: &str = "https://friends.roblox.com/v1/users";
const SETTLE: Duration = Duration::from_secs(1);

#[derive(Debug, Clone, Copy, PartialEq)]
enum Tie {
    None,
    Friends,
    Sent,
    Received,
}

#[derive(Debug, Deserialize)]
struct Status {
    id: i64,
    status: Value,
}

impl Status {
    fn tie(&self) -> Tie {
        match (self.status.as_i64(), self.status.as_str()) {
            (Some(1), _) | (_, Some("Friends")) => Tie::Friends,
            (Some(2), _) | (_, Some("RequestSent")) => Tie::Sent,
            (Some(3), _) | (_, Some("RequestReceived")) => Tie::Received,
            _ => Tie::None,
        }
    }
}

async fn ties(
    web: &RobloxWeb,
    cookie: &Secret,
    user_id: i64,
    others: &[i64],
) -> Result<Vec<Status>, WebError> {
    #[derive(Deserialize)]
    struct Page {
        data: Vec<Status>,
    }
    let ids: Vec<String> = others.iter().map(i64::to_string).collect();
    let url = format!(
        "{USERS}/{user_id}/friends/statuses?userIds={}",
        ids.join(",")
    );
    Ok(web.get::<Page>(&url, Some(cookie)).await?.data)
}

async fn act(web: &RobloxWeb, cookie: &Secret, other: i64, what: &str) -> Result<(), WebError> {
    let url = format!("{USERS}/{other}/{what}");
    let answer: Value = web.post(&url, Some(cookie), &json!({})).await?;
    if answer["isCaptchaRequired"] == true {
        return Err(WebError::Said("Challenge is required".into()));
    }
    if answer["success"] == false {
        return Err(WebError::Said("the request did not go through".into()));
    }
    Ok(())
}

async fn lost_account(
    core: &Core,
    web: &RobloxWeb,
    cookie: &Secret,
    account: &Stored,
) -> Option<EmailResult> {
    let error = web.authenticated(cookie).await.err()?;
    mark_lost(core, account, lost(&error)?);
    Some(done(Outcome::Out, error.to_string()))
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FriendResult {
    #[serde(flatten)]
    result: EmailResult,
    who: i64,
}

#[tauri::command]
pub async fn accounts_friends(
    core: State<'_, Core>,
    id: i64,
    others: Vec<i64>,
) -> CmdResult<Vec<i64>> {
    let (stored, web, cookie) = session(&core, id).await?;
    let mut friends = Vec::new();
    for some in others.chunks(50) {
        let found = match ties(&web, &cookie, stored.user_id, some).await {
            Ok(found) => found,
            Err(e @ WebError::RateLimited(_)) => return Err(text(e)),
            Err(e) => {
                return Err(lost_account(&core, &web, &cookie, &stored)
                    .await
                    .map_or_else(|| text(e), |out| out.text));
            }
        };
        friends.extend(
            found
                .iter()
                .filter(|s| s.tie() == Tie::Friends)
                .map(|s| s.id),
        );
    }
    Ok(friends)
}

#[tauri::command]
pub async fn accounts_befriend(
    core: State<'_, Core>,
    from: i64,
    to: i64,
) -> CmdResult<FriendResult> {
    let unusable = |who| {
        move |e: String| FriendResult {
            result: done(Outcome::Out, e),
            who,
        }
    };
    let (a, web_a, cookie_a) = match session(&core, from).await.map_err(unusable(from)) {
        Ok(found) => found,
        Err(out) => return Ok(out),
    };
    let (b, web_b, cookie_b) = match session(&core, to).await.map_err(unusable(to)) {
        Ok(found) => found,
        Err(out) => return Ok(out),
    };
    if a.user_id == b.user_id {
        return Err("Pick two different accounts".into());
    }
    let mine = |e| (&a, e);
    let theirs = |e| (&b, e);
    let steps = async {
        let tie = ties(&web_a, &cookie_a, a.user_id, &[b.user_id])
            .await
            .map_err(mine)?
            .first()
            .map_or(Tie::None, Status::tie);
        match tie {
            Tie::Friends => {}
            Tie::Received => act(&web_a, &cookie_a, b.user_id, "accept-friend-request")
                .await
                .map_err(mine)?,
            Tie::Sent => act(&web_b, &cookie_b, a.user_id, "accept-friend-request")
                .await
                .map_err(theirs)?,
            Tie::None => {
                act(&web_a, &cookie_a, b.user_id, "request-friendship")
                    .await
                    .map_err(mine)?;
                core.bus.publish(Event::FriendRequested { from, to });
                tokio::time::sleep(SETTLE).await;
                act(&web_b, &cookie_b, a.user_id, "accept-friend-request")
                    .await
                    .map_err(theirs)?;
            }
        }
        Ok(())
    };
    let (who, result) = match steps.await {
        Ok(()) => (
            &a,
            done(Outcome::Friends, format!("now friends with {}", b.name)),
        ),
        Err((who, e)) => (who, explain(&e)),
    };
    let (who, result) = if result.outcome == Outcome::Failed {
        if let Some(out) = lost_account(&core, &web_a, &cookie_a, &a).await {
            (&a, out)
        } else if let Some(out) = lost_account(&core, &web_b, &cookie_b, &b).await {
            (&b, out)
        } else {
            (who, result)
        }
    } else {
        (who, result)
    };
    note(&core, &who.name, &result);
    Ok(FriendResult {
        who: who.id,
        result,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friend_states_are_read_as_numbers_or_words() {
        let tie = |status: Value| Status { id: 1, status }.tie();
        assert_eq!(tie(json!(0)), Tie::None);
        assert_eq!(tie(json!(1)), Tie::Friends);
        assert_eq!(tie(json!(2)), Tie::Sent);
        assert_eq!(tie(json!(3)), Tie::Received);
        assert_eq!(tie(json!("RequestReceived")), Tie::Received);
        assert_eq!(tie(json!("NotFriends")), Tie::None);
    }
}
