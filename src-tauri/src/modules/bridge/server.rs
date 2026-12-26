use std::{
    collections::HashMap,
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use tokio::{
    net::{TcpListener, TcpStream},
    sync::watch,
    time::{Instant, sleep_until},
};
use tokio_tungstenite::{
    accept_hdr_async,
    tungstenite::{
        Message,
        handshake::server::{ErrorResponse, Request, Response},
        http::StatusCode,
    },
};

use super::protocol::{HubSettings, In, Out};
use crate::app_core::{Bus, Event};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hub {
    pub user_id: i64,
    pub place_id: Option<i64>,
    pub hub: Option<String>,
    pub stalled: bool,
    pub fps: Option<f32>,
    pub low: Option<f32>,
    pub since_ms: u64,
    pub beats: u64,
}

pub type Hubs = Arc<Mutex<HashMap<u64, Hub>>>;
pub type SettingsFor = Arc<dyn Fn(Option<i64>, Option<i64>) -> HubSettings + Send + Sync>;

pub fn lock(hubs: &Hubs) -> MutexGuard<'_, HashMap<u64, Hub>> {
    hubs.lock().unwrap_or_else(|p| p.into_inner())
}

#[derive(Clone)]
pub struct Shared {
    pub bus: Bus,
    pub hubs: Hubs,
    pub changed: watch::Receiver<u64>,
    pub stall: Duration,
    pub settings_for: SettingsFor,
}

const FIRST_BEAT: u32 = 5;
const LONGEST: usize = 512 * 1024;

static NEXT: AtomicU64 = AtomicU64::new(1);

pub async fn serve(listener: TcpListener, shared: Shared) {
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            continue;
        };
        let shared = shared.clone();
        tokio::spawn(async move {
            let _ = handle(stream, shared).await;
        });
    }
}

fn refuse_browsers(req: &Request, resp: Response) -> Result<Response, ErrorResponse> {
    let text = |name: &str| {
        req.headers()
            .get(name)
            .map(|v| v.to_str().unwrap_or_default())
    };
    let host = text("host").unwrap_or_default();
    if text("origin").is_some_and(|origin| origin.strip_prefix("ws://") != Some(host)) {
        let mut refused = ErrorResponse::new(Some("browsers may not connect".into()));
        *refused.status_mut() = StatusCode::FORBIDDEN;
        return Err(refused);
    }
    Ok(resp)
}

fn apply(settings: HubSettings) -> Message {
    Message::text(serde_json::to_string(&Out::Apply(settings)).unwrap_or_default())
}

async fn handle(
    stream: TcpStream,
    mut shared: Shared,
) -> Result<(), tokio_tungstenite::tungstenite::Error> {
    let ws = accept_hdr_async(stream, refuse_browsers).await?;
    let (mut tx, mut rx) = ws.split();
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    shared.changed.borrow_and_update();
    let mut sent = (shared.settings_for)(None, None);
    tx.send(apply(sent)).await?;

    let mut user: Option<i64> = None;
    let mut place: Option<i64> = None;
    let mut patience = shared.stall * FIRST_BEAT;
    let mut deadline = Instant::now() + patience;
    let mut stalled = false;
    loop {
        tokio::select! {
            msg = rx.next() => {
                let text = match msg {
                    Some(Ok(Message::Text(text))) => text,
                    Some(Ok(Message::Close(_))) | Some(Err(_)) | None => break,
                    Some(Ok(_)) => continue,
                };
                if text.len() > LONGEST {
                    break;
                }
                let said = serde_json::from_str::<In>(&text);
                if matches!(said, Ok(In::Beat { .. })) {
                    patience = shared.stall;
                }
                deadline = Instant::now() + patience;
                if stalled {
                    stalled = false;
                    if let Some(hub) = lock(&shared.hubs).get_mut(&id) {
                        hub.stalled = false;
                    }
                    if let Some(user_id) = user {
                        shared.bus.publish(Event::HubResumed { user_id });
                    }
                }
                match said {
                    Ok(In::Hello { user_id, place_id, hub, .. }) => {
                        user = Some(user_id);
                        place = place_id;
                        let mine = (shared.settings_for)(user, place);
                        if mine != sent {
                            sent = mine;
                            tx.send(apply(mine)).await?;
                        }
                        lock(&shared.hubs).insert(id, Hub {
                            user_id,
                            place_id,
                            hub: hub.clone(),
                            stalled: false,
                            fps: None,
                            low: None,
                            since_ms: std::time::SystemTime::now()
                                .duration_since(std::time::UNIX_EPOCH)
                                .map_or(0, |d| d.as_millis() as u64),
                            beats: 0,
                        });
                        shared.bus.publish(Event::HubConnected { user_id, place_id, hub });
                    }
                    Ok(In::Beat { fps: Some(fps), low }) => {
                        let low = low.unwrap_or(fps);
                        if let Some(hub) = lock(&shared.hubs).get_mut(&id) {
                            hub.fps = Some(fps);
                            hub.low = Some(low);
                            hub.beats += 1;
                        }
                        if let Some(user_id) = user {
                            shared.bus.publish(Event::ClientFrames { user_id, fps, low });
                        }
                    }
                    Ok(In::Beat { .. }) => {
                        if let Some(hub) = lock(&shared.hubs).get_mut(&id) {
                            hub.beats += 1;
                        }
                    }
                    Ok(In::Report(report)) => {
                        if let Some(user_id) = user {
                            shared.bus.publish(Event::AccountReported {
                                user_id,
                                place_id: place,
                                report: Arc::new(report),
                            });
                        }
                    }
                    Err(_) => {}
                }
            }
            () = sleep_until(deadline), if !stalled => {
                stalled = true;
                if let Some(hub) = lock(&shared.hubs).get_mut(&id) {
                    hub.stalled = true;
                }
                if let Some(user_id) = user {
                    shared.bus.publish(Event::ClientStalled {
                        user_id,
                        silent_secs: patience.as_secs(),
                    });
                }
            }
            Ok(()) = shared.changed.changed() => {
                shared.changed.borrow_and_update();
                let next = (shared.settings_for)(user, place);
                if next != sent {
                    sent = next;
                    tx.send(apply(next)).await?;
                }
            }
        }
    }

    lock(&shared.hubs).remove(&id);
    if let Some(user_id) = user {
        shared.bus.publish(Event::HubLost { user_id });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;
    use tauri::async_runtime::block_on;
    use tokio_tungstenite::{client_async, tungstenite::client::IntoClientRequest};

    async fn next_event(events: &mut tokio::sync::broadcast::Receiver<Event>) -> Event {
        loop {
            let event = tokio::time::timeout(Duration::from_secs(5), events.recv())
                .await
                .expect("no event in time")
                .unwrap();
            if !matches!(event, Event::ClientFrames { .. }) {
                return event;
            }
        }
    }

    const LOW: &str =
        r#"{"type":"apply","render3d":false,"fpsCap":10,"antiAfkMin":null,"measure":false}"#;
    const FULL: &str =
        r#"{"type":"apply","render3d":true,"fpsCap":null,"antiAfkMin":null,"measure":false}"#;

    #[test]
    fn a_client_that_never_beats_is_still_caught() {
        block_on(async {
            let bus = Bus::default();
            let mut events = bus.subscribe();
            let (_changed_tx, changed) = watch::channel(0u64);
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(serve(
                listener,
                Shared {
                    bus: bus.clone(),
                    hubs: Hubs::default(),
                    changed,
                    stall: Duration::from_millis(100),
                    settings_for: Arc::new(|_, _| HubSettings::default()),
                },
            ));
            let stream = TcpStream::connect(addr).await.unwrap();
            let (mut ws, _) = client_async(format!("ws://{addr}"), stream).await.unwrap();
            ws.send(Message::text(r#"{"type":"hello","userId":7}"#))
                .await
                .unwrap();
            assert!(matches!(
                next_event(&mut events).await,
                Event::HubConnected { user_id: 7, .. }
            ));
            assert!(matches!(
                next_event(&mut events).await,
                Event::ClientStalled { user_id: 7, .. }
            ));
        });
    }

    #[test]
    fn hello_apply_stall_resume_and_lost() {
        block_on(async {
            let bus = Bus::default();
            let mut events = bus.subscribe();
            let (changed_tx, changed) = watch::channel(0u64);
            let full_everywhere = Arc::new(AtomicBool::new(false));
            let flag = full_everywhere.clone();
            let hubs = Hubs::default();
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(serve(
                listener,
                Shared {
                    bus: bus.clone(),
                    hubs: hubs.clone(),
                    changed,
                    stall: Duration::from_millis(300),
                    settings_for: Arc::new(move |user, place| {
                        let full =
                            flag.load(Ordering::Relaxed) || user == Some(8) || place == Some(99);
                        HubSettings {
                            render3d: full,
                            fps_cap: (!full).then_some(10),
                            ..HubSettings::default()
                        }
                    }),
                },
            ));

            let stream = TcpStream::connect(addr).await.unwrap();
            let (mut ws, _) = client_async(format!("ws://{addr}"), stream).await.unwrap();
            let first = ws.next().await.unwrap().unwrap();
            assert_eq!(first.to_text().unwrap(), LOW);

            ws.send(Message::text(
                r#"{"type":"hello","userId":7,"placeId":42,"hub":"CloverHub"}"#,
            ))
            .await
            .unwrap();
            assert!(matches!(
                next_event(&mut events).await,
                Event::HubConnected {
                    user_id: 7,
                    place_id: Some(42),
                    ..
                }
            ));
            let early = tokio::time::timeout(Duration::from_millis(900), events.recv()).await;
            assert!(early.is_err(), "called frozen before its first beat");
            ws.send(Message::text(r#"{"type":"beat","fps":59.5,"low":40}"#))
                .await
                .unwrap();
            let frames = tokio::time::timeout(Duration::from_secs(5), events.recv())
                .await
                .unwrap()
                .unwrap();
            assert_eq!(
                frames,
                Event::ClientFrames {
                    user_id: 7,
                    fps: 59.5,
                    low: 40.0
                }
            );
            assert_eq!(lock(&hubs).values().next().unwrap().fps, Some(59.5));

            assert!(matches!(
                next_event(&mut events).await,
                Event::ClientStalled { user_id: 7, .. }
            ));
            assert!(lock(&hubs).values().all(|h| h.stalled));
            ws.send(Message::text(r#"{"type":"beat"}"#)).await.unwrap();
            assert!(matches!(
                next_event(&mut events).await,
                Event::HubResumed { user_id: 7 }
            ));

            ws.send(Message::text(
                r#"{"type":"report","title":"Game","stats":[],"groups":[]}"#,
            ))
            .await
            .unwrap();
            let Event::AccountReported {
                user_id: 7,
                place_id: Some(42),
                report,
            } = next_event(&mut events).await
            else {
                panic!("the report was not passed on");
            };
            assert_eq!(report.title, "Game");

            full_everywhere.store(true, Ordering::Relaxed);
            changed_tx.send(1).unwrap();
            let pushed = ws.next().await.unwrap().unwrap();
            assert_eq!(pushed.to_text().unwrap(), FULL);

            ws.close(None).await.unwrap();
            assert!(matches!(
                next_event(&mut events).await,
                Event::HubLost { user_id: 7 }
            ));
            assert!(lock(&hubs).is_empty());

            full_everywhere.store(false, Ordering::Relaxed);
            for hello in [
                r#"{"type":"hello","userId":8}"#,
                r#"{"type":"hello","userId":9,"placeId":99}"#,
            ] {
                let stream = TcpStream::connect(addr).await.unwrap();
                let (mut client, _) = client_async(format!("ws://{addr}"), stream).await.unwrap();
                assert_eq!(
                    client.next().await.unwrap().unwrap().to_text().unwrap(),
                    LOW
                );
                client.send(Message::text(hello)).await.unwrap();
                let mine = client.next().await.unwrap().unwrap();
                assert_eq!(mine.to_text().unwrap(), FULL);
            }
        });
    }

    #[test]
    fn browsers_are_refused_and_executors_are_not() {
        block_on(async {
            let (_tx, changed) = watch::channel(0u64);
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            tokio::spawn(serve(
                listener,
                Shared {
                    bus: Bus::default(),
                    hubs: Hubs::default(),
                    changed,
                    stall: Duration::from_secs(30),
                    settings_for: Arc::new(|_, _| HubSettings::default()),
                },
            ));
            for (origin, accepted) in [
                ("https://evil.example".to_owned(), false),
                (format!("http://{addr}"), false),
                ("null".to_owned(), false),
                ("ws://evil.example".to_owned(), false),
                (format!("ws://{addr}"), true),
            ] {
                let mut request = format!("ws://{addr}").into_client_request().unwrap();
                request
                    .headers_mut()
                    .insert("origin", origin.parse().unwrap());
                let stream = TcpStream::connect(addr).await.unwrap();
                assert_eq!(
                    client_async(request, stream).await.is_ok(),
                    accepted,
                    "{origin}"
                );
            }
        });
    }
}
