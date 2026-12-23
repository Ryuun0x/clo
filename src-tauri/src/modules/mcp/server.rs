use std::{sync::Arc, time::Duration};

use futures_util::future::BoxFuture;
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};

use super::http::{self, Request};

const VERSIONS: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const READ_TIME: Duration = Duration::from_secs(10);
const AT_ONCE: usize = 16;

pub type Call =
    Arc<dyn Fn(String, Value) -> BoxFuture<'static, Result<Value, String>> + Send + Sync>;

pub struct Served {
    pub key: String,
    pub port: u16,
    pub tools: Value,
    pub call: Call,
}

fn same(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

fn refuse(request: &Request, served: &Served) -> Option<u16> {
    let host = request.header("host").unwrap_or_default();
    let ours = ["127.0.0.1", "localhost"]
        .iter()
        .any(|h| host == format!("{h}:{}", served.port));
    if !ours || request.header("origin").is_some() {
        return Some(403);
    }
    let key = request
        .header("authorization")
        .and_then(|v| v.strip_prefix("Bearer "))
        .unwrap_or_default();
    if !same(key, &served.key) {
        return Some(401);
    }
    if request.path != "/mcp" {
        return Some(404);
    }
    (request.method != "POST").then_some(405)
}

async fn answer(body: &[u8], served: &Served) -> Option<Value> {
    let error = |id: Value, code: i32, message: &str| json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}});
    let Ok(message) = serde_json::from_slice::<Value>(body) else {
        return Some(error(Value::Null, -32700, "not JSON"));
    };
    let id = message.get("id")?.clone();
    let Some(method) = message["method"].as_str() else {
        return Some(error(id, -32600, "no method"));
    };
    let params = &message["params"];
    let result = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = VERSIONS
                .iter()
                .find(|v| **v == asked)
                .unwrap_or(&VERSIONS[1]);
            json!({
                "protocolVersion": version,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "clo", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Clo manages the user's Roblox accounts on this PC. Call status first. Launching is slow: one account at a time, about 15 s apart, so launch returns at once; call status again to follow it."
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools": served.tools}),
        "tools/call" => {
            let name = params["name"].as_str().unwrap_or_default().to_owned();
            let args = match &params["arguments"] {
                Value::Null => json!({}),
                args => args.clone(),
            };
            let (text, failed) = match (served.call)(name, args).await {
                Ok(value) => (value.to_string(), false),
                Err(e) => (e, true),
            };
            json!({"content": [{"type": "text", "text": text}], "isError": failed})
        }
        _ => return Some(error(id, -32601, "unknown method")),
    };
    Some(json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

async fn talk(mut stream: TcpStream, served: Arc<Served>) {
    let read = tokio::time::timeout(READ_TIME, async {
        let mut request = http::read_head(&mut stream).await?;
        if let Some(status) = refuse(&request, &served) {
            return Err(status);
        }
        http::read_body(&mut stream, &mut request).await?;
        Ok(request)
    })
    .await
    .unwrap_or(Err(408));
    let (status, body) = match read {
        Err(status) => (status, String::new()),
        Ok(request) => match answer(&request.body, &served).await {
            Some(reply) => (200, reply.to_string()),
            None => (202, String::new()),
        },
    };
    let _ = http::reply(&mut stream, status, &body).await;
}

pub async fn serve(listener: TcpListener, served: Served) {
    let served = Arc::new(served);
    let slots = Arc::new(tokio::sync::Semaphore::new(AT_ONCE));
    loop {
        let Ok(slot) = slots.clone().acquire_owned().await else {
            return;
        };
        match listener.accept().await {
            Ok((stream, _)) => {
                let served = served.clone();
                tauri::async_runtime::spawn(async move {
                    talk(stream, served).await;
                    drop(slot);
                });
            }
            Err(_) => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    fn served(port: u16) -> Served {
        Served {
            key: "k3y".into(),
            port,
            tools: super::super::tools::list(),
            call: Arc::new(|name, args| {
                Box::pin(async move {
                    if name == "status" {
                        Ok(args)
                    } else {
                        Err(format!("no {name}"))
                    }
                })
            }),
        }
    }

    async fn send(port: u16, head: &str, body: &str) -> (u16, String) {
        let mut s = TcpStream::connect(("127.0.0.1", port)).await.unwrap();
        let text = format!("{head}\r\nContent-Length: {}\r\n\r\n{body}", body.len());
        s.write_all(text.as_bytes()).await.unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).await.unwrap();
        let status = out.split(' ').nth(1).unwrap().parse().unwrap();
        (status, out.split_once("\r\n\r\n").unwrap().1.to_owned())
    }

    #[test]
    fn only_a_local_program_with_the_key_gets_in() {
        tauri::async_runtime::block_on(async {
            let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
            let port = listener.local_addr().unwrap().port();
            let task = tauri::async_runtime::spawn(serve(listener, served(port)));
            let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
            let host = format!("Host: 127.0.0.1:{port}");
            let good = format!("POST /mcp HTTP/1.1\r\n{host}\r\nAuthorization: Bearer k3y");
            assert_eq!(send(port, &good, ping).await.0, 200);
            for (head, status) in [
                (format!("POST /mcp HTTP/1.1\r\n{host}"), 401),
                (
                    format!("POST /mcp HTTP/1.1\r\n{host}\r\nAuthorization: Bearer k3x"),
                    401,
                ),
                (format!("{good}\r\nOrigin: https://evil.test"), 403),
                (good.replace(&host, "Host: evil.test"), 403),
                (good.replace("POST", "GET"), 405),
                (good.replace("/mcp", "/other"), 404),
            ] {
                assert_eq!(send(port, &head, ping).await.0, status, "{head}");
            }
            let note = r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#;
            assert_eq!(send(port, &good, note).await, (202, String::new()));
            let call = r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"nope"}}"#;
            assert!(
                send(port, &good, call)
                    .await
                    .1
                    .contains(r#""isError":true"#)
            );
            assert!(send(port, &good, "{").await.1.contains("-32700"));
            task.abort();
        });
    }

    #[test]
    #[ignore = "serves for 40 s so a real MCP client can be tried"]
    fn serve_for_a_real_client() {
        tauri::async_runtime::block_on(async {
            let port = 47699;
            let listener = TcpListener::bind(("127.0.0.1", port)).await.unwrap();
            let _ =
                tokio::time::timeout(Duration::from_secs(40), serve(listener, served(port))).await;
        });
    }
}
