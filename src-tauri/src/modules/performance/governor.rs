use std::{collections::HashMap, time::Duration};

use tokio::time::Instant;

use super::{Aim, Perf, Priority, TunerMode};

pub const THROTTLE_CAP: u32 = 5;
const BUDGET: u32 = 75;
const FLOOR: u32 = 25;
const FIRST_TRIM: Duration = Duration::from_secs(120);
pub const TRIM_EVERY: Duration = Duration::from_secs(15 * 60);
const REBOUND: Duration = Duration::from_secs(60);
const SETTLE: Duration = Duration::from_secs(60);
const TRIM_GAP: Duration = Duration::from_secs(120);
const TRIM_RETRY: Duration = Duration::from_secs(60);
const STEADY_MB: u64 = 25;
const GROWTH_MB: u64 = 150;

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

fn fair_cap(clients: u32, cores: u32) -> u32 {
    (BUDGET / clients.max(1)).max(FLOOR.div_ceil(cores.max(1)))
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
    let fair_share = fair_cap(alts.len() as u32, cores);
    let shield = fair_cap(alts.len() as u32 * 2, cores);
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
            shielded.then_some(shield),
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

fn grew(mb: u64, base: u64) -> bool {
    mb > base + (base / 4).max(GROWTH_MB)
}

fn steady(mb: u64, base: u64) -> bool {
    mb.abs_diff(base) <= (base / 20).max(STEADY_MB)
}

#[derive(Debug, Clone, Copy)]
pub struct Trimmer {
    next: Option<Instant>,
    last: Option<Instant>,
    gap: Duration,
    regrew: bool,
    baseline: Option<u64>,
    settling: Option<(Instant, u64)>,
}

impl Default for Trimmer {
    fn default() -> Self {
        Self {
            next: None,
            last: None,
            gap: TRIM_GAP,
            regrew: false,
            baseline: None,
            settling: None,
        }
    }
}

impl Trimmer {
    pub fn pause(&mut self) {
        self.next = None;
        self.baseline = None;
        self.settling = None;
    }

    pub fn failed(&mut self, now: Instant) {
        self.next = Some(now + TRIM_RETRY);
    }

    pub fn trimmed(&mut self, now: Instant) {
        self.next = Some(now + TRIM_EVERY);
        self.last = Some(now);
        self.regrew = false;
        self.baseline = None;
        self.settling = None;
    }

    pub fn due(&mut self, now: Instant, mb: u64) -> bool {
        let next = *self.next.get_or_insert_with(|| {
            let settled = now + FIRST_TRIM;
            self.last.map_or(settled, |t| settled.max(t + TRIM_EVERY))
        });
        if now >= next {
            if !self.regrew {
                self.gap = TRIM_GAP;
            }
            return true;
        }
        let Some(last) = self.last.filter(|t| now >= *t + REBOUND) else {
            return false;
        };
        match (self.baseline, self.settling) {
            (Some(base), _) if grew(mb, base) => {
                self.regrew = true;
                if now >= last + self.gap {
                    self.gap = (self.gap * 2).min(TRIM_EVERY);
                    return true;
                }
            }
            (Some(base), _) if mb < base && !steady(mb, base) => {
                self.baseline = None;
                self.settling = None;
            }
            (Some(_), _) => {}
            (None, Some((since, from))) if steady(mb, from) => {
                if now >= since + SETTLE {
                    self.baseline = Some(mb);
                }
            }
            _ => self.settling = Some((now, mb)),
        }
        false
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
        assert_eq!(plans[&2].cpu_cap, Some(25));
        assert!(plans[&2].efficiency);

        let front = plan(&perf, &[main, alt(2), alt(3), alt(4)], 2, 100, 8);
        assert_eq!(front[&2].cpu_cap, Some(25));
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
        assert_eq!(plans[&1].cpu_cap, Some(12));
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
        assert_eq!(squeezed[&1].cpu_cap, Some(12));
        assert_eq!(
            [fair_cap(1, 16), fair_cap(25, 16), fair_cap(50, 16)],
            [75, 3, 2]
        );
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
    fn trims_after_settling_then_on_schedule_and_early_when_it_grows() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut t = Trimmer::default();
        assert!(!t.due(at(0), 900));
        assert!(!t.due(at(110), 1500));
        assert!(t.due(at(120), 900));
        t.trimmed(at(120));
        assert!(!t.due(at(150), 900));
        assert!(!t.due(at(200), 400));
        assert!(!t.due(at(260), 400));
        assert_eq!(t.baseline, Some(400));
        assert!(!t.due(at(270), 540));
        assert!(t.due(at(280), 560));
        t.trimmed(at(280));
        assert!(!t.due(at(340), 400));
        assert!(!t.due(at(400), 400));
        assert!(!t.due(at(410), 900));
        assert!(t.due(at(520), 900));
        t.trimmed(at(520));
        assert!(!t.due(at(520 + 899), 400));
        assert!(t.due(at(520 + 900), 400));
        assert_eq!(t.gap, TRIM_GAP);
    }

    #[test]
    fn a_client_back_from_the_front_keeps_its_trim_schedule() {
        let start = Instant::now();
        let at = |s: u64| start + Duration::from_secs(s);
        let mut t = Trimmer::default();
        t.trimmed(at(0));
        t.pause();
        assert!(!t.due(at(300), 400));
        assert!(!t.due(at(890), 400));
        assert!(t.due(at(900), 400));
        t.failed(at(900));
        assert!(!t.due(at(950), 400));
        assert!(t.due(at(960), 400));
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
