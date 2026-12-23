use std::{collections::HashMap, time::Duration};

use super::{Aim, Perf, Priority, TunerMode};

pub const SHIELD_CAP: u32 = 25;
pub const THROTTLE_CAP: u32 = 5;
const FAIR_SHARE: u32 = 90;
const STEADY_MB: u64 = 25;
const FIRST_TRIM: Duration = Duration::from_secs(120);
const REBOUND: Duration = Duration::from_secs(60);
const GROWTH_GAP: Duration = Duration::from_secs(120);
const GROWTH_MB: u64 = 150;
const TRIM_EVERY: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, Copy)]
pub struct Client {
    pub pid: u32,
    pub protected: bool,
    pub loading: bool,
    pub throttled: bool,
    pub priority: Option<Priority>,
    pub cpu_limit: Option<u32>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Plan {
    pub priority: Priority,
    pub efficiency: bool,
    pub cpu_cap: Option<u32>,
    pub affinity: Option<u64>,
    pub give_way: bool,
}

fn block_mask(start: u32, len: u32, cores: u32) -> u64 {
    (0..len).fold(0u64, |mask, i| mask | 1u64 << ((start + i) % cores))
}

pub fn plan(
    perf: &Perf,
    clients: &[Client],
    foreground: u32,
    squeeze: u32,
    cores: u32,
) -> HashMap<u32, Plan> {
    let cores = cores.clamp(1, 64);
    let alts: Vec<&Client> = clients.iter().filter(|c| !c.protected).collect();
    let fair_share = (FAIR_SHARE / alts.len().max(1) as u32).max(2);
    let block = (cores / alts.len().max(1) as u32).clamp(2.min(cores), cores);
    let mut plans: HashMap<u32, Plan> = clients
        .iter()
        .filter(|c| c.protected)
        .map(|c| (c.pid, Plan::default()))
        .collect();
    for (i, c) in alts.iter().enumerate() {
        let background = c.pid != foreground;
        let adaptive = perf.adaptive.enabled && background;
        let shielded =
            perf.load_shield && !c.loading && clients.iter().any(|o| o.loading && o.pid != c.pid);
        let mut cap = [
            match c.cpu_limit {
                Some(own) => (background && own > 0).then_some(own),
                None => adaptive.then_some(perf.adaptive.cpu_limit).flatten(),
            },
            (perf.fair_cpu_cap && !c.loading && c.cpu_limit.is_none()).then_some(fair_share),
            shielded.then_some(SHIELD_CAP),
            c.throttled.then_some(THROTTLE_CAP),
        ]
        .into_iter()
        .flatten()
        .min();
        if squeeze < 100 {
            cap = Some((cap.unwrap_or(fair_share) * squeeze / 100).max(2));
        }
        plans.insert(
            c.pid,
            Plan {
                priority: c.priority.unwrap_or(perf.priority),
                efficiency: perf.efficiency || (adaptive && perf.adaptive.efficiency),
                cpu_cap: cap,
                affinity: perf
                    .spread_cores
                    .then(|| block_mask(i as u32 * block % cores, block, cores)),
                give_way: perf.give_way && background,
            },
        );
    }
    plans
}

#[derive(Debug)]
pub struct Growth {
    base: Option<u64>,
    gap: Duration,
    grown: bool,
}

impl Default for Growth {
    fn default() -> Self {
        Self {
            base: None,
            gap: GROWTH_GAP,
            grown: false,
        }
    }
}

fn steady(now: u64, before: u64) -> bool {
    now.abs_diff(before) <= (before / 20).max(STEADY_MB)
}

impl Growth {
    pub fn forget(&mut self) {
        self.base = None;
    }

    pub fn trim_due(
        &mut self,
        age: Duration,
        since_trim: Option<Duration>,
        previous: Option<u64>,
        now: u64,
    ) -> bool {
        let settled = previous.is_some_and(|p| steady(now, p));
        let Some(since) = since_trim else {
            return age >= FIRST_TRIM && settled;
        };
        if since >= TRIM_EVERY {
            if !self.grown {
                self.gap = GROWTH_GAP;
            }
            self.base = None;
            self.grown = false;
            return true;
        }
        if since < REBOUND {
            return false;
        }
        match self.base {
            Some(base) if now > base + (base / 4).max(GROWTH_MB) => {
                self.grown = true;
                if since < self.gap {
                    return false;
                }
                self.gap = (self.gap * 2).min(TRIM_EVERY);
                self.base = None;
                self.grown = false;
                true
            }
            Some(base) => {
                if now < base && !steady(now, base) {
                    self.base = None;
                }
                false
            }
            None => {
                self.base = settled.then_some(now);
                false
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Verdict {
    Steady,
    Behind { fps: f32, usual: f32 },
    Squeezed(u32),
    Relaxed(u32),
}

#[derive(Debug)]
pub struct Tuner {
    usual: Option<f32>,
    pub squeeze: u32,
    good: u32,
}

impl Default for Tuner {
    fn default() -> Self {
        Self {
            usual: None,
            squeeze: 100,
            good: 0,
        }
    }
}

fn ratio(aim: Aim) -> f32 {
    match aim {
        Aim::Strict => 0.92,
        Aim::Balanced => 0.85,
        Aim::Relaxed => 0.75,
    }
}

impl Tuner {
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    pub fn observe(&mut self, mode: TunerMode, aim: Aim, fps: f32) -> Verdict {
        if mode == TunerMode::Off {
            let was = self.squeeze;
            self.squeeze = 100;
            return if was < 100 {
                Verdict::Relaxed(100)
            } else {
                Verdict::Steady
            };
        }
        let usual = self.usual.map_or(fps, |u| fps.max(u * 0.995));
        self.usual = Some(usual);
        if fps < usual * ratio(aim) {
            self.good = 0;
            if mode == TunerMode::Auto && self.squeeze > 10 {
                self.squeeze = (self.squeeze * 7 / 10).max(10);
                return Verdict::Squeezed(self.squeeze);
            }
            return Verdict::Behind { fps, usual };
        }
        self.good += 1;
        if self.squeeze < 100 && self.good >= 3 {
            self.good = 0;
            self.squeeze = (self.squeeze * 10 / 7 + 1).min(100);
            return Verdict::Relaxed(self.squeeze);
        }
        Verdict::Steady
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alt(pid: u32) -> Client {
        Client {
            pid,
            protected: false,
            loading: false,
            throttled: false,
            priority: None,
            cpu_limit: None,
        }
    }

    #[test]
    fn main_is_left_alone_and_alts_get_the_smallest_cap() {
        let mut perf = Perf::default();
        perf.adaptive.enabled = true;
        perf.adaptive.cpu_limit = Some(50);
        perf.adaptive.efficiency = true;
        perf.fair_cpu_cap = true;
        let main = Client {
            protected: true,
            ..alt(1)
        };
        let plans = plan(&perf, &[main, alt(2), alt(3), alt(4)], 1, 100, 8);
        assert_eq!(plans[&1], Plan::default());
        assert_eq!(plans[&2].cpu_cap, Some(30));
        assert!(plans[&2].efficiency);

        let front = plan(&perf, &[main, alt(2), alt(3), alt(4)], 2, 100, 8);
        assert_eq!(front[&2].cpu_cap, Some(30));
        assert!(!front[&2].efficiency);
        perf.fair_cpu_cap = false;
        let front = plan(&perf, &[main, alt(2), alt(3)], 2, 100, 8);
        assert_eq!(front[&2].cpu_cap, None);
        assert_eq!(front[&3].cpu_cap, Some(50));
    }

    #[test]
    fn an_account_can_have_its_own_priority_and_cpu_limit() {
        let mut perf = Perf {
            fair_cpu_cap: true,
            priority: Priority::Idle,
            ..Perf::default()
        };
        perf.adaptive.enabled = true;
        perf.adaptive.cpu_limit = Some(10);
        let free = Client {
            cpu_limit: Some(0),
            priority: Some(Priority::Normal),
            ..alt(1)
        };
        let own = Client {
            cpu_limit: Some(50),
            ..alt(2)
        };
        let plans = plan(&perf, &[free, own, alt(3)], 0, 100, 8);
        assert_eq!(plans[&1].cpu_cap, None);
        assert_eq!(plans[&1].priority, Priority::Normal);
        assert_eq!(plans[&2].cpu_cap, Some(50));
        assert_eq!(plans[&3].cpu_cap, Some(10));
        assert_eq!(plans[&3].priority, Priority::Idle);
    }

    #[test]
    fn loading_shields_and_memory_throttles() {
        let perf = Perf {
            load_shield: true,
            ..Perf::default()
        };
        let loading = Client {
            loading: true,
            ..alt(2)
        };
        let throttled = Client {
            throttled: true,
            ..alt(3)
        };
        let plans = plan(&perf, &[alt(1), loading, throttled], 0, 100, 8);
        assert_eq!(plans[&1].cpu_cap, Some(SHIELD_CAP));
        assert_eq!(plans[&2].cpu_cap, None);
        assert_eq!(plans[&3].cpu_cap, Some(THROTTLE_CAP));
    }

    #[test]
    fn spreads_alts_over_cores_and_squeezes() {
        let perf = Perf {
            spread_cores: true,
            ..Perf::default()
        };
        let plans = plan(&perf, &[alt(1), alt(2), alt(3)], 0, 100, 8);
        assert_eq!(plans[&1].affinity, Some(0b0000_0011));
        assert_eq!(plans[&2].affinity, Some(0b0000_1100));
        assert_eq!(plans[&3].affinity, Some(0b0011_0000));
        let wrap = plan(&perf, &[alt(1), alt(2), alt(3)], 0, 100, 4);
        assert_eq!(wrap[&3].affinity, Some(0b0011));
        let squeezed = plan(&perf, &[alt(1), alt(2), alt(3)], 0, 50, 8);
        assert_eq!(squeezed[&1].cpu_cap, Some(15));
    }

    #[test]
    fn only_background_alts_give_way() {
        let perf = Perf {
            give_way: true,
            ..Perf::default()
        };
        let main = Client {
            protected: true,
            ..alt(1)
        };
        let plans = plan(&perf, &[main, alt(2), alt(3)], 2, 100, 8);
        assert!(!plans[&1].give_way && !plans[&2].give_way && plans[&3].give_way);
    }

    #[test]
    fn trims_after_settling_then_every_fifteen_minutes() {
        let min = |m: u64| Duration::from_secs(m * 60);
        let due = |age, since, before, now| Growth::default().trim_due(age, since, before, now);
        assert!(!due(min(1), None, Some(900), 900));
        assert!(!due(min(3), None, None, 900));
        assert!(!due(min(3), None, Some(700), 900));
        assert!(due(min(3), None, Some(880), 900));
        assert!(due(min(3), None, Some(1500), 1560));
        assert!(!due(min(30), Some(min(14)), Some(300), 900));
        assert!(due(min(30), Some(min(15)), Some(300), 900));
    }

    #[test]
    fn growth_trims_early_but_less_often_each_time() {
        let min = |m: u64| Some(Duration::from_secs(m * 60));
        let age = Duration::from_secs(3600);
        let mut g = Growth::default();
        assert!(!g.trim_due(age, Some(Duration::from_secs(30)), Some(300), 300));
        assert!(!g.trim_due(age, min(1), Some(200), 400));
        assert!(!g.trim_due(age, min(2), Some(400), 410));
        assert!(!g.trim_due(age, min(3), Some(410), 550));
        assert!(g.trim_due(age, min(4), Some(550), 570));
        assert!(!g.trim_due(age, min(2), Some(400), 400));
        assert!(!g.trim_due(age, min(3), Some(400), 600));
        assert!(g.trim_due(age, min(4), Some(600), 600));
        assert_eq!(g.gap, Duration::from_secs(8 * 60));
        assert!(g.trim_due(age, min(15), Some(400), 400));
        assert_eq!(g.gap, GROWTH_GAP);
    }

    #[test]
    fn tuner_squeezes_when_main_drops_and_relaxes_after() {
        let mut t = Tuner::default();
        assert_eq!(
            t.observe(TunerMode::Auto, Aim::Balanced, 60.0),
            Verdict::Steady
        );
        assert_eq!(
            t.observe(TunerMode::Auto, Aim::Balanced, 40.0),
            Verdict::Squeezed(70)
        );
        assert_eq!(
            t.observe(TunerMode::Auto, Aim::Balanced, 59.0),
            Verdict::Steady
        );
        assert_eq!(
            t.observe(TunerMode::Auto, Aim::Balanced, 59.0),
            Verdict::Steady
        );
        assert_eq!(
            t.observe(TunerMode::Auto, Aim::Balanced, 59.0),
            Verdict::Relaxed(100)
        );
        let mut watch = Tuner::default();
        watch.observe(TunerMode::Watch, Aim::Strict, 60.0);
        assert!(matches!(
            watch.observe(TunerMode::Watch, Aim::Strict, 50.0),
            Verdict::Behind { .. }
        ));
        assert_eq!(watch.squeeze, 100);
    }
}
