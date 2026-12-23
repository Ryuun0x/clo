use std::{
    collections::HashMap,
    fs::{File, OpenOptions},
    io::{self, Read, Seek, SeekFrom},
    os::windows::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    time::SystemTime,
};

use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;

use super::parse::{LogLine, parse};

#[derive(Debug, PartialEq, Eq)]
pub enum Update {
    SignInLimited {
        tracker: u64,
    },
    Joined {
        user_id: i64,
        place_id: Option<i64>,
        job_id: Option<String>,
    },
    Disconnected {
        user_id: i64,
        reason: String,
    },
}

#[derive(Default)]
struct Tail {
    offset: u64,
    partial: Vec<u8>,
    user_id: Option<i64>,
    joining: Option<(i64, String)>,
    closed: bool,
    catching_up: bool,
    tracker: Option<u64>,
}

pub struct Tails {
    started: SystemTime,
    files: HashMap<PathBuf, Tail>,
}

impl Tails {
    pub fn new(started: SystemTime) -> Self {
        Self {
            started,
            files: HashMap::new(),
        }
    }

    pub fn left(&mut self) -> Vec<i64> {
        let mut gone = Vec::new();
        for (path, tail) in &mut self.files {
            if let Some(user_id) = tail.user_id.filter(|_| !tail.closed)
                && !still_written(path)
            {
                tail.closed = true;
                gone.push(user_id);
            }
        }
        gone.retain(|user_id| {
            !self
                .files
                .values()
                .any(|t| t.user_id == Some(*user_id) && !t.closed)
        });
        gone
    }

    pub fn read(&mut self, path: &Path) -> io::Result<Vec<Update>> {
        let mut file = File::open(path)?;
        let meta = file.metadata()?;
        let len = meta.len();
        let started = self.started;
        let tail = self.files.entry(path.to_owned()).or_insert_with(|| {
            let new = meta.created().is_ok_and(|created| created >= started);
            let catching_up = !new && still_written(path);
            Tail {
                offset: if new || catching_up { 0 } else { len },
                catching_up,
                ..Tail::default()
            }
        });
        if len < tail.offset {
            *tail = Tail::default();
        }
        if len == tail.offset {
            return Ok(Vec::new());
        }
        file.seek(SeekFrom::Start(tail.offset))?;
        let mut chunk = Vec::new();
        file.take(len - tail.offset).read_to_end(&mut chunk)?;
        tail.offset += chunk.len() as u64;
        tail.partial.extend_from_slice(&chunk);

        let Some(end) = tail.partial.iter().rposition(|b| *b == b'\n') else {
            return Ok(Vec::new());
        };
        let complete: Vec<u8> = tail.partial.drain(..=end).collect();
        let mut updates = Vec::new();
        for line in String::from_utf8_lossy(&complete).lines() {
            match parse(line) {
                Some(LogLine::Joining { place_id, job_id }) => {
                    tail.joining = Some((place_id, job_id))
                }
                Some(LogLine::Joined { user_id }) => {
                    tail.user_id = Some(user_id);
                    let (place_id, job_id) = tail.joining.take().unzip();
                    updates.push(Update::Joined {
                        user_id,
                        place_id,
                        job_id,
                    });
                }
                Some(LogLine::Disconnected { reason }) => {
                    if let Some(user_id) = tail.user_id {
                        updates.push(Update::Disconnected { user_id, reason });
                    }
                }
                Some(LogLine::Tracker(tracker)) => tail.tracker = Some(tracker),
                Some(LogLine::SignInLimited) => {
                    if let Some(tracker) = tail.tracker {
                        updates.push(Update::SignInLimited { tracker });
                    }
                }
                None => {}
            }
        }
        if std::mem::take(&mut tail.catching_up) {
            updates = updates.pop().into_iter().collect();
        }
        Ok(updates)
    }
}

fn still_written(path: &Path) -> bool {
    OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .is_err_and(|e| e.raw_os_error() == Some(super::SHARING_VIOLATION))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{io::Write, time::Duration};

    const JOINING: &str = "[FLog::Output] ! Joining game 'abc' place 42 at 1.2.3.4\n";
    const JOINED: &str =
        "[FLog::GameJoinLoadTime] Report game_join_loadtime: placeid:42, userid:7, \n";
    const LOST: &str = "[FLog::Network] Lost connection with reason : Kicked\r\n";

    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("clover-tail-{}-{name}.log", std::process::id()))
    }

    fn append(path: &Path, text: &str) {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap()
            .write_all(text.as_bytes())
            .unwrap();
    }

    #[test]
    fn a_new_log_is_read_from_the_start_and_split_lines_wait() {
        let path = temp("new");
        let mut tails = Tails::new(SystemTime::now() - Duration::from_secs(60));
        append(&path, JOINING);
        append(&path, &JOINED[..20]);
        assert_eq!(tails.read(&path).unwrap(), vec![]);
        append(&path, &JOINED[20..]);
        assert_eq!(
            tails.read(&path).unwrap(),
            vec![Update::Joined {
                user_id: 7,
                place_id: Some(42),
                job_id: Some("abc".into())
            }]
        );
        append(&path, LOST);
        assert_eq!(
            tails.read(&path).unwrap(),
            vec![Update::Disconnected {
                user_id: 7,
                reason: "Kicked".into()
            }]
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_client_has_left_once_nothing_writes_its_log() {
        let path = temp("left");
        let mut tails = Tails::new(SystemTime::now() - Duration::from_secs(60));
        let mut writer = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        writer.write_all(JOINED.as_bytes()).unwrap();
        tails.read(&path).unwrap();
        assert!(tails.left().is_empty());
        drop(writer);
        assert_eq!(tails.left(), vec![7]);
        assert!(tails.left().is_empty());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_client_open_since_before_start_shows_where_it_is_now() {
        let path = temp("open");
        let mut writer = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
            .unwrap();
        for text in [JOINING, JOINED, LOST, JOINING, JOINED] {
            writer.write_all(text.as_bytes()).unwrap();
        }
        let mut tails = Tails::new(SystemTime::now() + Duration::from_secs(60));
        let first = tails.read(&path).unwrap();
        assert!(
            matches!(first[..], [Update::Joined { user_id: 7, .. }]),
            "{first:?}"
        );
        writer.write_all(LOST.as_bytes()).unwrap();
        assert_eq!(tails.read(&path).unwrap().len(), 1);
        drop(writer);
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    #[ignore = "reads the logs of the clients open on this PC"]
    fn open_clients_are_found_in_their_logs() {
        let dir = Path::new(&std::env::var_os("LOCALAPPDATA").unwrap()).join("Roblox/logs");
        let mut tails = Tails::new(SystemTime::now());
        let (mut open, mut in_game, mut out) = (0, 0, 0);
        for path in std::fs::read_dir(dir).unwrap().flatten().map(|f| f.path()) {
            if path.is_file() && still_written(&path) {
                open += 1;
                match tails.read(&path).unwrap().pop() {
                    Some(Update::Joined { .. }) => in_game += 1,
                    Some(Update::Disconnected { .. }) => out += 1,
                    _ => {}
                }
            }
        }
        println!("{open} open logs, {in_game} in game, {out} disconnected");
        assert!(in_game + out <= open);
    }

    #[test]
    fn a_refused_sign_in_names_its_launch() {
        let path = temp("limited");
        let mut tails = Tails::new(SystemTime::now() - Duration::from_secs(60));
        append(&path, "x?suggestedBrowserTrackerId=77\r\n");
        append(
            &path,
            "[FLog::Warning] WebLogin HTTP error, statusCode: 429\r\n",
        );
        assert_eq!(
            tails.read(&path).unwrap(),
            vec![Update::SignInLimited { tracker: 77 }]
        );
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn a_log_from_before_start_is_read_from_its_end() {
        let path = temp("old");
        append(&path, JOINING);
        append(&path, JOINED);
        let mut tails = Tails::new(SystemTime::now() + Duration::from_secs(60));
        assert_eq!(tails.read(&path).unwrap(), vec![]);
        append(&path, LOST);
        assert_eq!(tails.read(&path).unwrap(), vec![]);
        append(&path, JOINED);
        append(&path, LOST);
        assert_eq!(tails.read(&path).unwrap().len(), 2);
        std::fs::remove_file(path).unwrap();
    }
}
