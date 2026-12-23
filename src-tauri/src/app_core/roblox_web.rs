use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use reqwest::{
    Client, Proxy, StatusCode,
    header::{CONTENT_TYPE, COOKIE, HeaderValue, ORIGIN, REFERER},
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use super::Secret;

const HEADSHOT_BATCH: usize = 100;
const AUTH: &str = "https://auth.roblox.com";
const WWW: &str = "https://www.roblox.com";

#[derive(Debug, thiserror::Error)]
pub enum WebError {
    #[error("Roblox rejected the cookie (expired or logged out)")]
    Unauthorized,
    #[error("Roblox is rate limiting requests, try again in a minute")]
    RateLimited,
    #[error("Roblox answered {0}")]
    Status(StatusCode),
    #[error("cookie contains characters that can't be sent")]
    BadCookie,
    #[error("the proxy address is invalid")]
    BadProxy,
    #[error("Roblox: {0}")]
    Said(String),
    #[error("Roblox did not return a launch ticket")]
    NoTicket,
    #[error("network: {0}")]
    Http(#[from] reqwest::Error),
}

fn cookie_header(cookie: &Secret) -> Result<HeaderValue, WebError> {
    let mut value = HeaderValue::from_str(&format!(".ROBLOSECURITY={}", cookie.expose()))
        .map_err(|_| WebError::BadCookie)?;
    value.set_sensitive(true);
    Ok(value)
}

fn status_error(status: StatusCode) -> WebError {
    match status {
        StatusCode::UNAUTHORIZED => WebError::Unauthorized,
        StatusCode::TOO_MANY_REQUESTS => WebError::RateLimited,
        s => WebError::Status(s),
    }
}

async fn read<T: DeserializeOwned>(resp: reqwest::Response) -> Result<T, WebError> {
    #[derive(Deserialize)]
    struct Errors {
        errors: Vec<Message>,
    }
    #[derive(Deserialize)]
    struct Message {
        message: String,
    }
    let status = resp.status();
    if status.is_success() {
        return Ok(resp.json().await?);
    }
    if matches!(
        status,
        StatusCode::UNAUTHORIZED | StatusCode::TOO_MANY_REQUESTS
    ) {
        return Err(status_error(status));
    }
    match resp
        .json::<Errors>()
        .await
        .ok()
        .and_then(|e| e.errors.into_iter().next())
    {
        Some(m) if !m.message.is_empty() => Err(WebError::Said(m.message)),
        _ => Err(status_error(status)),
    }
}

#[derive(Debug, Deserialize)]
pub struct AuthUser {
    pub id: i64,
    pub name: String,
    #[serde(rename = "displayName")]
    pub display_name: String,
}

#[derive(Clone)]
pub struct RobloxWeb {
    http: Client,
}

impl RobloxWeb {
    fn builder() -> reqwest::ClientBuilder {
        Client::builder()
            .user_agent(concat!("Clo/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(15))
    }

    pub fn new() -> Result<Self, WebError> {
        Ok(Self {
            http: Self::builder().build()?,
        })
    }

    pub fn via(&self, proxy: Option<&Secret>) -> Result<Self, WebError> {
        let Some(proxy) = proxy else {
            return Ok(self.clone());
        };
        let proxy = Proxy::all(proxy.expose()).map_err(|_| WebError::BadProxy)?;
        Ok(Self {
            http: Self::builder().proxy(proxy).build()?,
        })
    }

    pub async fn ping(&self) -> Result<Duration, WebError> {
        #[derive(Deserialize)]
        struct User {
            #[allow(dead_code)]
            id: i64,
        }
        let start = Instant::now();
        let _: User = self
            .get("https://users.roblox.com/v1/users/1", None)
            .await?;
        Ok(start.elapsed())
    }

    pub async fn get<T: DeserializeOwned>(
        &self,
        url: &str,
        cookie: Option<&Secret>,
    ) -> Result<T, WebError> {
        let mut req = self.http.get(url);
        if let Some(cookie) = cookie {
            req = req.header(COOKIE, cookie_header(cookie)?);
        }
        read(req.send().await?).await
    }

    pub async fn post<T: DeserializeOwned, B: Serialize>(
        &self,
        url: &str,
        cookie: Option<&Secret>,
        body: &B,
    ) -> Result<T, WebError> {
        let mut csrf: Option<HeaderValue> = None;
        loop {
            let mut req = self
                .http
                .post(url)
                .header(REFERER, "https://www.roblox.com/")
                .json(body);
            if let Some(cookie) = cookie {
                req = req.header(COOKIE, cookie_header(cookie)?);
            }
            if let Some(token) = &csrf {
                req = req.header("x-csrf-token", token.clone());
            }
            let resp = req.send().await?;
            if resp.status() == StatusCode::FORBIDDEN && csrf.is_none() {
                csrf = resp.headers().get("x-csrf-token").cloned();
                if csrf.is_some() {
                    continue;
                }
            }
            return read(resp).await;
        }
    }

    pub async fn auth_ticket(&self, cookie: &Secret) -> Result<Secret, WebError> {
        self.ticket_from(AUTH, cookie).await
    }

    async fn client_assertion(&self, auth: &str, cookie: &Secret) -> Result<String, WebError> {
        #[derive(Deserialize)]
        struct Assertion {
            #[serde(rename = "clientAssertion")]
            value: String,
        }
        let resp = self
            .http
            .get(format!("{auth}/v1/client-assertion/"))
            .header(COOKIE, cookie_header(cookie)?)
            .header(REFERER, "https://www.roblox.com/")
            .header(ORIGIN, WWW)
            .send()
            .await?;
        Ok(read::<Assertion>(resp).await?.value)
    }

    async fn ticket_from(&self, auth: &str, cookie: &Secret) -> Result<Secret, WebError> {
        let body = match self.client_assertion(auth, cookie).await {
            Ok(a) => serde_json::json!({ "clientAssertion": a }),
            Err(WebError::Unauthorized) => return Err(WebError::Unauthorized),
            Err(_) => serde_json::json!({}),
        }
        .to_string();
        let mut csrf: Option<HeaderValue> = None;
        loop {
            let mut req = self
                .http
                .post(format!("{auth}/v1/authentication-ticket/"))
                .header(COOKIE, cookie_header(cookie)?)
                .header(REFERER, "https://www.roblox.com/")
                .header(ORIGIN, WWW)
                .header("RBXAuthenticationNegotiation", "1")
                .header(CONTENT_TYPE, "application/json")
                .body(body.clone());
            if let Some(token) = &csrf {
                req = req.header("x-csrf-token", token.clone());
            }
            let resp = req.send().await?;
            let status = resp.status();
            if status == StatusCode::FORBIDDEN && csrf.is_none() {
                csrf = resp.headers().get("x-csrf-token").cloned();
                if csrf.is_some() {
                    continue;
                }
            }
            if !status.is_success() {
                return Err(status_error(status));
            }
            return resp
                .headers()
                .get("rbx-authentication-ticket")
                .and_then(|v| v.to_str().ok())
                .map(|t| Secret::new(t.to_owned()))
                .ok_or(WebError::NoTicket);
        }
    }

    pub async fn authenticated(&self, cookie: &Secret) -> Result<AuthUser, WebError> {
        self.get(
            "https://users.roblox.com/v1/users/authenticated",
            Some(cookie),
        )
        .await
    }

    pub async fn robux(&self, cookie: &Secret, user_id: i64) -> Result<i64, WebError> {
        #[derive(Deserialize)]
        struct Currency {
            robux: i64,
        }
        let url = format!("https://economy.roblox.com/v1/users/{user_id}/currency");
        Ok(self.get::<Currency>(&url, Some(cookie)).await?.robux)
    }

    pub async fn premium(&self, cookie: &Secret, user_id: i64) -> Result<bool, WebError> {
        let url =
            format!("https://premiumfeatures.roblox.com/v1/users/{user_id}/validate-membership");
        self.get(&url, Some(cookie)).await
    }

    pub async fn user_id(&self, name: &str) -> Result<i64, WebError> {
        #[derive(Deserialize)]
        struct Found {
            data: Vec<User>,
        }
        #[derive(Deserialize)]
        struct User {
            id: i64,
        }
        let body = serde_json::json!({ "usernames": [name], "excludeBannedUsers": true });
        let url = "https://users.roblox.com/v1/usernames/users";
        let found: Found = self.post(url, None, &body).await?;
        found
            .data
            .first()
            .map(|u| u.id)
            .ok_or_else(|| WebError::Said(format!("there is no player named {name}")))
    }

    pub async fn server_of(
        &self,
        cookie: &Secret,
        user_id: i64,
    ) -> Result<Option<(i64, String)>, WebError> {
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Page {
            user_presences: Vec<Presence>,
        }
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Presence {
            place_id: Option<i64>,
            game_id: Option<String>,
        }
        let body = serde_json::json!({ "userIds": [user_id] });
        let url = "https://presence.roblox.com/v1/presence/users";
        let page: Page = self.post(url, Some(cookie), &body).await?;
        Ok(page
            .user_presences
            .into_iter()
            .next()
            .and_then(|p| Some((p.place_id?, p.game_id?))))
    }

    pub async fn headshots(&self, user_ids: &[i64]) -> Result<HashMap<i64, String>, WebError> {
        #[derive(Deserialize)]
        struct Thumb {
            #[serde(rename = "targetId")]
            target_id: i64,
            #[serde(rename = "imageUrl")]
            image_url: Option<String>,
        }
        #[derive(Deserialize)]
        struct Page {
            data: Vec<Thumb>,
        }

        let mut out = HashMap::new();
        for chunk in user_ids.chunks(HEADSHOT_BATCH) {
            let ids: Vec<String> = chunk.iter().map(i64::to_string).collect();
            let url = format!(
                "https://thumbnails.roblox.com/v1/users/avatar-headshot?userIds={}&size=48x48&format=Png&isCircular=false",
                ids.join(",")
            );
            let page: Page = self.get(&url, None).await?;
            out.extend(
                page.data
                    .into_iter()
                    .filter_map(|t| t.image_url.map(|u| (t.target_id, u))),
            );
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tauri::async_runtime::block_on;

    #[test]
    #[ignore = "calls Roblox"]
    fn a_player_is_found_by_name() {
        let web = RobloxWeb::new().unwrap();
        assert_eq!(block_on(web.user_id("Roblox")).unwrap(), 1);
        assert!(block_on(web.user_id("a")).is_err());
    }

    #[test]
    #[ignore = "calls Roblox"]
    fn a_made_up_cookie_is_rejected() {
        let web = RobloxWeb::new().unwrap();
        let fake = Secret::new("_|WARNING:-DO-NOT-SHARE-THIS.--clovermanager-test".into());
        assert!(matches!(
            block_on(web.authenticated(&fake)),
            Err(WebError::Unauthorized)
        ));
    }

    #[test]
    #[ignore = "calls Roblox"]
    fn a_made_up_cookie_gets_no_ticket() {
        let web = RobloxWeb::new().unwrap();
        let fake = Secret::new("_|WARNING:-DO-NOT-SHARE-THIS.--clovermanager-test".into());
        assert!(matches!(
            block_on(web.auth_ticket(&fake)),
            Err(WebError::Unauthorized)
        ));
    }

    #[test]
    fn the_ticket_request_carries_the_client_assertion() {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let replies = [
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 25\r\nconnection: close\r\n\r\n{\"clientAssertion\":\"A.b\"}",
                "HTTP/1.1 403 Forbidden\r\nx-csrf-token: TOK\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
                "HTTP/1.1 200 OK\r\nrbx-authentication-ticket: T1\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
            ];
            replies.map(|reply| {
                let (mut stream, _) = listener.accept().unwrap();
                let mut seen = Vec::new();
                let mut buf = [0; 4096];
                loop {
                    let n = stream.read(&mut buf).unwrap();
                    seen.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&seen);
                    let done = text
                        .split_once("\r\n\r\n")
                        .is_some_and(|(_, body)| text.starts_with("GET") || body.ends_with('}'));
                    if n == 0 || done {
                        break;
                    }
                }
                stream.write_all(reply.as_bytes()).unwrap();
                String::from_utf8(seen).unwrap()
            })
        });
        let web = RobloxWeb::new().unwrap();
        let ticket = block_on(web.ticket_from(&base, &Secret::new("C".into()))).unwrap();
        assert_eq!(ticket.expose(), "T1");
        let [first, _, last] = server.join().unwrap();
        assert!(first.starts_with("GET /v1/client-assertion/ "));
        assert!(last.starts_with("POST /v1/authentication-ticket/ "));
        assert!(last.contains("x-csrf-token: TOK"));
        assert!(last.ends_with(r#"{"clientAssertion":"A.b"}"#));
    }

    #[test]
    fn requests_go_through_the_proxy_with_its_login() {
        use std::io::{BufRead, BufReader};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let seen = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut head = Vec::new();
            for line in BufReader::new(stream).lines() {
                let line = line.unwrap();
                if line.is_empty() {
                    break;
                }
                head.push(line);
            }
            head
        });
        let proxy = Secret::new(format!("http://bob:secret@127.0.0.1:{port}"));
        let web = RobloxWeb::new().unwrap().via(Some(&proxy)).unwrap();
        assert!(block_on(web.ping()).is_err());
        let head = seen.join().unwrap();
        assert_eq!(head[0], "CONNECT users.roblox.com:443 HTTP/1.1");
        assert!(
            head.iter()
                .any(|h| h.eq_ignore_ascii_case("proxy-authorization: Basic Ym9iOnNlY3JldA=="))
        );
    }

    #[test]
    #[ignore = "calls Roblox"]
    fn ping_works_direct_and_a_dead_proxy_fails() {
        let web = RobloxWeb::new().unwrap();
        assert!(block_on(web.ping()).is_ok());
        let dead = Secret::new("http://127.0.0.1:9".into());
        assert!(block_on(web.via(Some(&dead)).unwrap().ping()).is_err());
        let bad = Secret::new("not a url".into());
        assert!(matches!(web.via(Some(&bad)), Err(WebError::BadProxy)));
    }

    #[test]
    #[ignore = "calls Roblox"]
    fn post_gets_a_csrf_token_and_reads_errors() {
        let web = RobloxWeb::new().unwrap();
        let found: serde_json::Value = block_on(web.post(
            "https://catalog.roblox.com/v1/catalog/items/details",
            None,
            &serde_json::json!({ "items": [{ "itemType": "Asset", "id": 607702162 }] }),
        ))
        .unwrap();
        assert_eq!(found["data"][0]["priceStatus"], "Free");
        let refused = block_on(web.post::<serde_json::Value, _>(
            "https://avatar.roblox.com/v2/avatar/set-wearing-assets",
            None,
            &serde_json::json!({ "assets": [] }),
        ));
        assert!(refused.is_err());
    }

    #[test]
    #[ignore = "calls Roblox"]
    fn headshots_need_no_cookie() {
        let web = RobloxWeb::new().unwrap();
        let urls = block_on(web.headshots(&[1])).unwrap();
        assert!(urls[&1].starts_with("https://"));
    }
}
