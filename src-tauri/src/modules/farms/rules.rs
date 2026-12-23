use serde::{Deserialize, Serialize};

pub const DAY: u32 = 24 * 60;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub struct Hours {
    pub from: u32,
    pub to: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Farm {
    pub id: u64,
    pub name: String,
    pub accounts: Vec<i64>,
    pub place_id: Option<i64>,
    pub servers: Vec<String>,
    pub per_server: Option<u32>,
    pub on: bool,
    pub hours: Option<Hours>,
}

impl Farm {
    pub fn active(&self, minute: u32) -> bool {
        self.on
            && match self.hours {
                None => true,
                Some(Hours { from, to }) if from < to => (from..to).contains(&minute),
                Some(Hours { from, to }) => minute >= from || minute < to,
            }
    }

    pub fn seats(&self) -> Vec<(Option<String>, Vec<i64>)> {
        if self.accounts.is_empty() {
            return Vec::new();
        }
        if self.servers.is_empty() {
            return vec![(None, self.accounts.clone())];
        }
        let last = self.servers.len() - 1;
        let size = match self.per_server {
            Some(n) => n.max(1) as usize,
            None => self.accounts.len().div_ceil(self.servers.len()),
        };
        let mut seats: Vec<(Option<String>, Vec<i64>)> = self
            .servers
            .iter()
            .map(|s| (Some(s.clone()), Vec::new()))
            .collect();
        for (i, id) in self.accounts.iter().enumerate() {
            seats[(i / size).min(last)].1.push(*id);
        }
        seats.retain(|(_, ids)| !ids.is_empty());
        seats
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Fine,
    Missing,
    NeverJoined,
}

pub fn state(open: bool, seen: bool, open_for_secs: u64, joins_a_game: bool) -> State {
    const TIME_TO_JOIN: u64 = 5 * 60;
    if !open {
        State::Missing
    } else if joins_a_game && !seen && open_for_secs > TIME_TO_JOIN {
        State::NeverJoined
    } else {
        State::Fine
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn farm(accounts: std::ops::Range<i64>, servers: &[&str], per_server: Option<u32>) -> Farm {
        Farm {
            accounts: accounts.collect(),
            servers: servers.iter().map(|s| s.to_string()).collect(),
            per_server,
            on: true,
            ..Farm::default()
        }
    }

    fn sizes(f: &Farm) -> Vec<usize> {
        f.seats().iter().map(|(_, ids)| ids.len()).collect()
    }

    #[test]
    fn accounts_fill_servers_in_order_and_none_is_left_out() {
        assert_eq!(sizes(&farm(0..18, &["a", "b", "c"], None)), [6, 6, 6]);
        assert_eq!(sizes(&farm(0..7, &["a", "b"], None)), [4, 3]);
        assert_eq!(sizes(&farm(0..10, &["a", "b"], Some(3))), [3, 7]);
        assert_eq!(sizes(&farm(0..2, &["a", "b", "c"], Some(4))), [2]);
        assert_eq!(farm(0..2, &[], None).seats(), [(None, vec![0, 1])]);
        assert!(farm(0..0, &["a"], None).seats().is_empty());
        let seats = farm(0..4, &["a", "b"], Some(2)).seats();
        assert_eq!(seats[1], (Some("b".into()), vec![2, 3]));
    }

    #[test]
    fn hours_can_cross_midnight() {
        let mut f = farm(0..1, &[], None);
        assert!(f.active(0));
        f.hours = Some(Hours { from: 540, to: 600 });
        assert_eq!(
            [539, 540, 599, 600].map(|m| f.active(m)),
            [false, true, true, false]
        );
        f.hours = Some(Hours {
            from: 1320,
            to: 360,
        });
        assert_eq!(
            [1319, 1320, 0, 359, 360].map(|m| f.active(m)),
            [false, true, true, true, false]
        );
        f.on = false;
        assert!(!f.active(0));
    }

    #[test]
    fn a_client_stuck_outside_the_game_is_noticed() {
        assert_eq!(state(false, false, 0, true), State::Missing);
        assert_eq!(state(true, false, 60, true), State::Fine);
        assert_eq!(state(true, false, 301, true), State::NeverJoined);
        assert_eq!(state(true, true, 9999, true), State::Fine);
        assert_eq!(state(true, false, 9999, false), State::Fine);
    }
}
