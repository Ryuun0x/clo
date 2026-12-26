use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use tauri::{AppHandle, Manager};

use super::MODULE;
use crate::app_core::{Core, Level};
use crate::modules::{desktop, launcher::Launcher};

const LOOK: Duration = Duration::from_secs(10);

fn due(seen: &mut HashMap<u32, Instant>, pids: &[u32], every: Duration, now: Instant) -> Vec<u32> {
    seen.retain(|pid, _| pids.contains(pid));
    pids.iter()
        .copied()
        .filter(|pid| now.duration_since(*seen.entry(*pid).or_insert(now)) >= every)
        .collect()
}

pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        let mut seen = HashMap::new();
        loop {
            tokio::time::sleep(LOOK).await;
            let pids: Vec<u32> = app
                .state::<Launcher>()
                .clients()
                .into_iter()
                .filter(|c| c.joined)
                .map(|c| c.pid)
                .collect();
            if pids.is_empty() {
                seen.clear();
                continue;
            }
            let core = app.state::<Core>();
            let Some(minutes) = super::anti_afk_min(&core) else {
                seen.clear();
                continue;
            };
            let every = Duration::from_secs(u64::from(minutes) * 60);
            let waiting = due(&mut seen, &pids, every, Instant::now());
            if waiting.is_empty() {
                continue;
            }
            let total = waiting.len();
            let pressed =
                tauri::async_runtime::spawn_blocking(move || desktop::press_while_away(&waiting))
                    .await
                    .unwrap_or_default();
            if pressed.is_empty() {
                continue;
            }
            let now = Instant::now();
            seen.extend(pressed.iter().map(|pid| (*pid, now)));
            core.bus.log(
                MODULE,
                Level::Info,
                format!(
                    "Anti-AFK: pressed a key in {} of {total} clients",
                    pressed.len()
                ),
            );
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_is_due_only_after_its_own_wait() {
        let every = Duration::from_secs(540);
        let start = Instant::now();
        let mut seen = HashMap::new();
        assert!(due(&mut seen, &[1, 2], every, start).is_empty());
        let later = start + every;
        assert_eq!(due(&mut seen, &[1, 2, 3], every, later), [1, 2]);
        seen.insert(1, later);
        assert_eq!(due(&mut seen, &[1, 2, 3], every, later), [2]);
        assert!(due(&mut seen, &[1], every, later).is_empty());
        assert_eq!(seen.len(), 1);
    }
}
