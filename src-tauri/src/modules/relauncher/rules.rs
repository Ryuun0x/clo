use std::time::{Duration, Instant};

const DELAYS: [u64; 5] = [10, 30, 60, 120, 300];
pub const MAX_TRIES: std::ops::RangeInclusive<u32> = 1..=20;
const STABLE: Duration = Duration::from_secs(5 * 60);
const NEVER_REJOIN: [&str; 3] = ["another device", "banned", "ban "];

pub fn should_rejoin(reason: &str) -> bool {
    let reason = reason.to_lowercase();
    !NEVER_REJOIN.iter().any(|word| reason.contains(word))
}

pub fn exit_reason(abnormal: bool, code: Option<i32>) -> String {
    match (abnormal, code) {
        (true, Some(code)) => format!("the client crashed (code {code:#X})"),
        (true, None) => "the client crashed".into(),
        (false, _) => "the client was closed outside Clo".into(),
    }
}

#[derive(Debug, Default)]
pub struct Backoff {
    failures: Vec<Instant>,
    joined_at: Option<Instant>,
}

impl Backoff {
    pub fn joined(&mut self, now: Instant) {
        self.joined_at = Some(now);
    }

    pub fn failed(&mut self, now: Instant, max_tries: u32, window: Duration) -> Option<Duration> {
        if self
            .joined_at
            .take()
            .is_some_and(|at| now.duration_since(at) >= STABLE)
        {
            self.failures.clear();
        }
        self.failures.retain(|at| now.duration_since(*at) < window);
        if self.failures.len() >= max_tries as usize {
            return None;
        }
        let delay = DELAYS[self.failures.len().min(DELAYS.len() - 1)];
        self.failures.push(now);
        Some(Duration::from_secs(delay))
    }

    pub fn attempts(&self) -> u32 {
        self.failures.len() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: Duration = Duration::from_secs(3600);

    #[test]
    fn old_failures_fall_out_of_the_window() {
        let mut b = Backoff::default();
        let now = Instant::now();
        let window = Duration::from_secs(600);
        assert!(b.failed(now, 2, window).is_some());
        assert!(b.failed(now, 2, window).is_some());
        assert!(b.failed(now, 2, window).is_none());
        assert_eq!(
            b.failed(now + window, 2, window),
            Some(Duration::from_secs(10))
        );
    }

    #[test]
    fn some_reasons_never_rejoin() {
        assert!(!should_rejoin(
            "Disconnected from game, possibly due to game joined from another device"
        ));
        assert!(!should_rejoin("You have been banned from this experience"));
        assert!(should_rejoin(
            "You were kicked from this experience: idle for 20 minutes"
        ));
        assert!(should_rejoin(
            "Lost connection to the game server, please reconnect"
        ));
        assert!(should_rejoin("The game has shut down"));
    }

    #[test]
    fn delays_grow_then_give_up() {
        let mut b = Backoff::default();
        let now = Instant::now();
        let delays: Vec<_> = (0..8)
            .map(|_| b.failed(now, 7, HOUR).map(|d| d.as_secs()))
            .collect();
        assert_eq!(
            delays,
            [
                Some(10),
                Some(30),
                Some(60),
                Some(120),
                Some(300),
                Some(300),
                Some(300),
                None
            ]
        );
        assert_eq!(b.attempts(), 7);
        let mut once = Backoff::default();
        assert!(once.failed(now, 1, HOUR).is_some());
        assert!(once.failed(now, 1, HOUR).is_none());
    }

    #[test]
    fn a_short_stay_keeps_counting() {
        let mut b = Backoff::default();
        let now = Instant::now();
        b.failed(now, 5, HOUR);
        b.joined(now);
        assert_eq!(
            b.failed(now + Duration::from_secs(60), 5, HOUR),
            Some(Duration::from_secs(30))
        );
    }

    #[test]
    fn a_long_stay_starts_over() {
        let mut b = Backoff::default();
        let now = Instant::now();
        b.failed(now, 5, HOUR);
        b.failed(now, 5, HOUR);
        b.joined(now);
        assert_eq!(
            b.failed(now + STABLE, 5, HOUR),
            Some(Duration::from_secs(10))
        );
    }
}
