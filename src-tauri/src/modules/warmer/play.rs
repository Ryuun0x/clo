use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, State};
use tokio::{
    sync::{Mutex as Lock, Semaphore, broadcast::error::RecvError, watch},
    time::{Instant, sleep, sleep_until},
};

use super::roll;
use crate::app_core::{Core, Event, Level};
use crate::modules::{
    accounts::{Stored, stored_cookies},
    farms::now_ms,
    launcher::{
        self, Destination, Launcher,
        games::{Game, popular},
    },
};

const AREA: &str = "warmerPlay";
const MODULE: &str = "warmer";
const MAX_GAMES: usize = 20;
const CLOSING: u32 = 40;
const FRESH: Duration = Duration::from_secs(60 * 60);

static MIX: Lock<Option<(Instant, Vec<Game>)>> = Lock::const_new(None);

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    ids: Vec<i64>,
    place_ids: Vec<i64>,
    random: bool,
    minutes: u64,
    games_each: usize,
    at_once: usize,
}

impl Plan {
    fn check(&self) -> Result<(), String> {
        if self.ids.is_empty() {
            return Err("Pick at least one account".into());
        }
        if self.random {
            return self.check_numbers();
        }
        if self.place_ids.is_empty() || self.place_ids.iter().any(|p| *p <= 0) {
            return Err("Pick at least one game".into());
        }
        if self.place_ids.len() > MAX_GAMES {
            return Err(format!("Up to {MAX_GAMES} games"));
        }
        self.check_numbers()
    }

    fn check_numbers(&self) -> Result<(), String> {
        if !(1..=600).contains(&self.minutes)
            || !(1..=MAX_GAMES).contains(&self.games_each)
            || !(1..=30).contains(&self.at_once)
        {
            return Err("Pick 1 to 600 minutes, 1 to 20 games and 1 to 30 at once".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Row {
    state: &'static str,
    place_id: Option<i64>,
    until: Option<u64>,
    played: usize,
    text: Option<String>,
}

#[derive(Default)]
struct Now {
    stop: Option<watch::Sender<bool>>,
    rows: HashMap<i64, Row>,
}

#[derive(Default)]
pub struct Play(Mutex<Now>);

impl Play {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }
}

#[derive(Serialize)]
pub struct Status {
    running: bool,
    rows: HashMap<i64, Row>,
}

fn changed(core: &Core) {
    core.bus
        .publish(Event::SettingsChanged { area: AREA.into() });
}

fn show(app: &AppHandle, id: i64, change: impl FnOnce(&mut Row)) {
    change(app.state::<Play>().now().rows.entry(id).or_default());
    changed(&app.state::<Core>());
}

fn order(games: &[i64], count: usize, mut roll: impl FnMut(usize) -> usize) -> Vec<i64> {
    let mut picked: Vec<i64> = Vec::new();
    let mut left = Vec::new();
    while picked.len() < count && !games.is_empty() {
        if left.is_empty() {
            left = games.to_vec();
        }
        let mut i = roll(left.len());
        if left.len() > 1 && picked.last() == Some(&left[i]) {
            i = (i + 1) % left.len();
        }
        picked.push(left.swap_remove(i));
    }
    picked
}

fn mixed(games: &[Game], count: usize, mut roll: impl FnMut(usize) -> usize) -> Vec<i64> {
    let mut kinds: Vec<Vec<i64>> = Vec::new();
    let mut names: Vec<&Option<String>> = Vec::new();
    for game in games {
        match names.iter().position(|n| **n == game.genre) {
            Some(i) => kinds[i].push(game.place_id),
            None => {
                names.push(&game.genre);
                kinds.push(vec![game.place_id]);
            }
        }
    }
    let turns: Vec<i64> = (0..kinds.len() as i64).collect();
    order(&turns, count, &mut roll)
        .into_iter()
        .filter_map(|kind| {
            let left = &mut kinds[kind as usize];
            (!left.is_empty()).then(|| left.swap_remove(roll(left.len())))
        })
        .collect()
}

async fn mix(core: &Core) -> Result<Vec<Game>, String> {
    let mut kept = MIX.lock().await;
    if let Some((at, games)) = &*kept
        && at.elapsed() < FRESH
    {
        return Ok(games.clone());
    }
    let games = popular(&core.web).await?;
    if games.is_empty() {
        return Err("Roblox sent no popular games. Try again later".into());
    }
    *kept = Some((Instant::now(), games.clone()));
    Ok(games)
}

#[tauri::command]
pub async fn warmer_play_mix(core: State<'_, Core>) -> Result<Vec<Game>, String> {
    mix(&core).await
}

#[tauri::command]
pub fn warmer_play_status(play: State<'_, Play>) -> Status {
    let now = play.now();
    Status {
        running: now.stop.is_some(),
        rows: now.rows.clone(),
    }
}

#[tauri::command]
pub fn warmer_play_stop(play: State<'_, Play>) {
    if let Some(stop) = &play.now().stop {
        stop.send_replace(true);
    }
}

#[tauri::command]
pub async fn warmer_play(app: AppHandle, play: State<'_, Play>, plan: Plan) -> Result<(), String> {
    plan.check()?;
    let core = app.state::<Core>();
    let popular = if plan.random {
        mix(&core).await?
    } else {
        Vec::new()
    };
    let accounts = stored_cookies(&core.store, &plan.ids).map_err(|e| e.to_string())?;
    let (stop, stopped) = watch::channel(false);
    {
        let mut now = play.now();
        if now.stop.is_some() {
            return Err("Already playing. Stop it first".into());
        }
        now.stop = Some(stop);
        now.rows = accounts
            .iter()
            .map(|a| {
                let waiting = Row {
                    state: "waiting",
                    ..Row::default()
                };
                (a.id, waiting)
            })
            .collect();
    }
    changed(&core);
    let seats = Arc::new(Semaphore::new(plan.at_once));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let all = accounts.into_iter().map(|account| {
            let (app, seats, stopped) = (app.clone(), seats.clone(), stopped.clone());
            let games = if plan.random {
                mixed(&popular, plan.games_each, roll)
            } else {
                order(&plan.place_ids, plan.games_each, roll)
            };
            async move {
                let _seat = seats.acquire().await;
                let id = account.id;
                let length = Duration::from_secs(plan.minutes * 60);
                let (state, text) = match session(&app, &account, games, length, stopped).await {
                    Ok(state) => (state, None),
                    Err(e) => ("failed", Some(e)),
                };
                show(&app, id, |row| {
                    *row = Row {
                        state,
                        text,
                        played: row.played,
                        ..Row::default()
                    };
                });
            }
        });
        futures_util::future::join_all(all).await;
        app.state::<Play>().now().stop = None;
        let core = app.state::<Core>();
        core.bus.log(MODULE, Level::Info, "play session finished");
        changed(&core);
    });
    Ok(())
}

async fn asked(stopped: &mut watch::Receiver<bool>) {
    let _ = stopped.wait_for(|s| *s).await;
}

async fn session(
    app: &AppHandle,
    account: &Stored,
    games: Vec<i64>,
    length: Duration,
    mut stopped: watch::Receiver<bool>,
) -> Result<&'static str, String> {
    let core = app.state::<Core>();
    let launcher = app.state::<Launcher>();
    let id = account.id;
    for place_id in games {
        if *stopped.borrow() {
            return Ok("stopped");
        }
        show(app, id, |row| {
            row.state = "joining";
            row.place_id = Some(place_id);
            row.until = None;
        });
        let to = Destination {
            ids: vec![id],
            place_id: Some(place_id),
            vip: None,
        };
        let launching = launcher::launch_into(app, vec![to]);
        tokio::pin!(launching);
        let result = tokio::select! {
            result = &mut launching => result?,
            () = asked(&mut stopped) => {
                launcher.stop_waiting(&core, Some(&[id]));
                launching.await?
            }
        };
        if result.skipped > 0 {
            return Err("already open".into());
        }
        if result.launched == 0 {
            launcher.close(&core, &[id], false);
            return match result.failed.into_iter().next() {
                Some(why) => Err(why),
                None => Ok("stopped"),
            };
        }
        let mut events = core.bus.subscribe();
        let end = Instant::now() + length;
        show(app, id, |row| {
            row.state = "playing";
            row.until = Some(now_ms() + length.as_millis() as u64);
        });
        loop {
            tokio::select! {
                () = sleep_until(end) => break,
                () = asked(&mut stopped) => break,
                event = events.recv() => match event {
                    Ok(Event::ClientsClosed { user_ids }) if user_ids.contains(&account.user_id) => {
                        return Ok("stopped");
                    }
                    Err(RecvError::Closed) => return Ok("stopped"),
                    _ => {}
                }
            }
        }
        launcher.close(&core, &[id], true);
        for _ in 0..CLOSING {
            if launcher.clients().iter().all(|c| c.account_id != id) {
                break;
            }
            sleep(Duration::from_secs(1)).await;
        }
        if !*stopped.borrow() {
            show(app, id, |row| row.played += 1);
        }
    }
    Ok("done")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_game_comes_once_before_any_repeats() {
        let games = [1, 2, 3];
        for _ in 0..50 {
            let mut picked = order(&games, 6, roll);
            assert!(picked.windows(2).all(|w| w[0] != w[1]));
            picked[..3].sort_unstable();
            picked[3..].sort_unstable();
            assert_eq!(picked, [1, 2, 3, 1, 2, 3]);
        }
        assert_eq!(order(&[7], 2, roll), [7, 7]);
        assert_eq!(order(&games, 2, |_| 0).len(), 2);
    }

    #[test]
    fn random_games_are_of_different_kinds_first() {
        let games: Vec<Game> = [(1, "RPG"), (2, "RPG"), (3, "Puzzle"), (4, "Obby")]
            .map(|(place_id, genre)| Game {
                place_id,
                genre: Some(genre.into()),
                ..Game::default()
            })
            .into();
        for _ in 0..50 {
            let picked = mixed(&games, 3, roll);
            assert_eq!(picked.len(), 3);
            assert_eq!(picked.iter().filter(|p| **p <= 2).count(), 1);
            let mut long = mixed(&games, 20, roll);
            let all = long.len();
            long.sort_unstable();
            long.dedup();
            assert_eq!(long.len(), all);
        }
    }

    #[test]
    fn bad_plans_are_refused() {
        let good = Plan {
            ids: vec![1],
            place_ids: vec![5],
            random: false,
            minutes: 20,
            games_each: 3,
            at_once: 3,
        };
        assert!(good.check().is_ok());
        let mut any = good.clone();
        any.random = true;
        any.place_ids.clear();
        assert!(any.check().is_ok());
        any.minutes = 0;
        assert!(any.check().is_err());
        for change in [
            (|p| p.ids.clear()) as fn(&mut Plan),
            |p| p.place_ids.clear(),
            |p| p.place_ids = vec![0],
            |p| p.minutes = 0,
            |p| p.at_once = 0,
        ] {
            let mut p = good.clone();
            change(&mut p);
            assert!(p.check().is_err());
        }
    }
}
