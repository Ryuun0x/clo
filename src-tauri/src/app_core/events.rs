use std::sync::Arc;

use serde::Serialize;
use tokio::sync::broadcast;

use super::Report;

const CAPACITY: usize = 1024;

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Warn,
    Error,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Event {
    Logged {
        module: String,
        level: Level,
        message: String,
    },
    AccountSaved {
        user_id: i64,
        name: String,
        is_new: bool,
    },
    AccountsRemoved {
        count: usize,
    },
    AccountChecked {
        user_id: i64,
        name: String,
        state: CookieState,
    },
    ClientLaunched {
        account_id: i64,
        user_id: i64,
        name: String,
        pid: u32,
    },
    ClientExited {
        account_id: i64,
        user_id: i64,
        name: String,
        pid: u32,
        code: Option<i32>,
        abnormal: bool,
        asked: bool,
    },
    ClientJoined {
        user_id: i64,
        place_id: Option<i64>,
        job_id: Option<String>,
    },
    ClientDisconnected {
        user_id: i64,
        reason: String,
    },
    ClientLeft {
        user_id: i64,
    },
    SignInLimited {
        tracker: u64,
    },
    ClientsStopped {
        account_ids: Vec<i64>,
    },
    ClientsQueued {
        count: usize,
    },
    ClientsClosed {
        user_ids: Vec<i64>,
    },
    RelaunchScheduled {
        user_id: i64,
        attempt: u32,
        at_ms: u64,
        reason: String,
    },
    RelaunchGaveUp {
        user_id: i64,
        attempts: u32,
        reason: String,
    },
    ProxiesChanged {
        count: usize,
    },
    ProxyChecked {
        id: i64,
        ok: bool,
    },
    AccountsProxySet {
        count: usize,
    },
    PerformanceChanged,
    HubConnected {
        user_id: i64,
        place_id: Option<i64>,
        hub: Option<String>,
    },
    HubLost {
        user_id: i64,
    },
    ClientStalled {
        user_id: i64,
        silent_secs: u64,
    },
    HubResumed {
        user_id: i64,
    },
    FriendRequested {
        from: i64,
        to: i64,
    },
    AccountSecured {
        id: i64,
    },
    AccountAliased {
        id: i64,
    },
    AccountsArranged {
        count: usize,
    },
    AccountsQualitySet {
        count: usize,
    },
    SettingsChanged {
        area: String,
    },
    AccountWarming {
        id: i64,
        step: &'static str,
        item_id: Option<i64>,
        item: Option<String>,
        wait: Option<u64>,
    },
    AccountWarmed {
        id: i64,
        worn: usize,
        got_free: usize,
        gifts: usize,
        error: Option<String>,
    },
    WindowMoved {
        pid: u32,
    },
    WindowMinimized {
        pid: u32,
    },
    ForegroundChanged {
        pid: u32,
        left: u32,
        clicked: bool,
        over: bool,
        touched: bool,
    },
    PanicPressed,
    SyncPressed,
    ClickRepeated {
        done: usize,
        total: usize,
        other_size: usize,
    },
    ClientMemoryHigh {
        user_id: i64,
        pid: u32,
    },
    ClientFrames {
        user_id: i64,
        fps: f32,
        low: f32,
    },
    AccountReported {
        user_id: i64,
        place_id: Option<i64>,
        #[serde(skip)]
        report: Arc<Report>,
    },
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum CookieState {
    Valid,
    Invalid,
    Banned,
    Unchecked,
}

impl CookieState {
    pub fn as_str(self) -> &'static str {
        match self {
            CookieState::Valid => "valid",
            CookieState::Invalid => "invalid",
            CookieState::Banned => "banned",
            CookieState::Unchecked => "unchecked",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "valid" => CookieState::Valid,
            "invalid" => CookieState::Invalid,
            "banned" => CookieState::Banned,
            _ => CookieState::Unchecked,
        }
    }
}

impl Event {
    pub fn kept(&self) -> bool {
        !matches!(
            self,
            Event::ForegroundChanged { .. }
                | Event::ClientFrames { .. }
                | Event::WindowMoved { .. }
                | Event::WindowMinimized { .. }
                | Event::ClickRepeated { .. }
                | Event::AccountReported { .. }
        )
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Event::Logged { .. } => "logged",
            Event::AccountSaved { .. } => "accountSaved",
            Event::AccountsRemoved { .. } => "accountsRemoved",
            Event::AccountChecked { .. } => "accountChecked",
            Event::ClientLaunched { .. } => "clientLaunched",
            Event::ClientExited { .. } => "clientExited",
            Event::ClientJoined { .. } => "clientJoined",
            Event::ClientDisconnected { .. } => "clientDisconnected",
            Event::SignInLimited { .. } => "signInLimited",
            Event::ClientsStopped { .. } => "clientsStopped",
            Event::ClientsQueued { .. } => "clientsQueued",
            Event::ClientsClosed { .. } => "clientsClosed",
            Event::RelaunchScheduled { .. } => "relaunchScheduled",
            Event::RelaunchGaveUp { .. } => "relaunchGaveUp",
            Event::ProxiesChanged { .. } => "proxiesChanged",
            Event::ProxyChecked { .. } => "proxyChecked",
            Event::AccountsProxySet { .. } => "accountsProxySet",
            Event::PerformanceChanged => "performanceChanged",
            Event::HubConnected { .. } => "hubConnected",
            Event::HubLost { .. } => "hubLost",
            Event::ClientStalled { .. } => "clientStalled",
            Event::HubResumed { .. } => "hubResumed",
            Event::FriendRequested { .. } => "friendRequested",
            Event::AccountSecured { .. } => "accountSecured",
            Event::AccountAliased { .. } => "accountAliased",
            Event::AccountsArranged { .. } => "accountsArranged",
            Event::ClientLeft { .. } => "clientLeft",
            Event::AccountsQualitySet { .. } => "accountsQualitySet",
            Event::SettingsChanged { .. } => "settingsChanged",
            Event::AccountWarming { .. } => "accountWarming",
            Event::AccountWarmed { .. } => "accountWarmed",
            Event::ForegroundChanged { .. } => "foregroundChanged",
            Event::WindowMoved { .. } => "windowMoved",
            Event::WindowMinimized { .. } => "windowMinimized",
            Event::PanicPressed => "panicPressed",
            Event::SyncPressed => "syncPressed",
            Event::ClickRepeated { .. } => "clickRepeated",
            Event::ClientMemoryHigh { .. } => "clientMemoryHigh",
            Event::ClientFrames { .. } => "clientFrames",
            Event::AccountReported { .. } => "accountReported",
        }
    }
}

#[derive(Clone)]
pub struct Bus {
    tx: broadcast::Sender<Event>,
}

impl Default for Bus {
    fn default() -> Self {
        Self {
            tx: broadcast::channel(CAPACITY).0,
        }
    }
}

impl Bus {
    pub fn publish(&self, event: Event) {
        let _ = self.tx.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.tx.subscribe()
    }

    pub fn log(&self, module: &str, level: Level, message: impl Into<String>) {
        self.publish(Event::Logged {
            module: module.to_owned(),
            level,
            message: message.into(),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subscribers_get_published_events() {
        let bus = Bus::default();
        let mut a = bus.subscribe();
        let mut b = bus.subscribe();
        bus.log("test", Level::Warn, "hello");
        let expected = Event::Logged {
            module: "test".into(),
            level: Level::Warn,
            message: "hello".into(),
        };
        assert_eq!(a.try_recv().unwrap(), expected);
        assert_eq!(b.try_recv().unwrap(), expected);
    }

    #[test]
    fn publishing_without_subscribers_is_fine() {
        Bus::default().log("test", Level::Info, "nobody listens");
    }

    #[test]
    fn events_serialize_with_a_type_tag() {
        let json = serde_json::to_string(&Event::Logged {
            module: "shell".into(),
            level: Level::Error,
            message: "x".into(),
        })
        .unwrap();
        assert_eq!(
            json,
            r#"{"type":"logged","module":"shell","level":"error","message":"x"}"#
        );
    }
}
