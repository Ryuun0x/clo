#[derive(Debug, PartialEq, Eq)]
pub enum LogLine {
    Joining { place_id: i64, job_id: String },
    Joined { user_id: i64 },
    Disconnected { reason: String },
    Tracker(u64),
    SignInLimited,
}

pub fn parse(line: &str) -> Option<LogLine> {
    if let Some(rest) = after(line, "! Joining game '") {
        let (job_id, rest) = rest.split_once('\'')?;
        let place_id = after(rest, " place ")?.split(' ').next()?.parse().ok()?;
        return Some(LogLine::Joining {
            place_id,
            job_id: job_id.to_owned(),
        });
    }
    if line.contains("game_join_loadtime:") {
        let user_id = after(line, "userid:")?
            .split(',')
            .next()?
            .trim()
            .parse()
            .ok()?;
        return Some(LogLine::Joined { user_id });
    }
    if let Some(id) = after(line, "suggestedBrowserTrackerId=") {
        let digits = id.split(|c: char| !c.is_ascii_digit()).next()?;
        return Some(LogLine::Tracker(digits.parse().ok()?));
    }
    if line.contains("WebLogin HTTP error, statusCode: 429") {
        return Some(LogLine::SignInLimited);
    }
    if let Some(reason) = after(line, "Lost connection with reason : ") {
        return Some(LogLine::Disconnected {
            reason: reason.trim().to_owned(),
        });
    }
    if line.contains("] Failed to connect to server after falling back")
        && let Some(code) = after(line, "Disconnect code: ")
    {
        let code = code.split('.').next()?;
        return Some(LogLine::Disconnected {
            reason: format!("the server didn't answer (error {code})"),
        });
    }
    None
}

fn after<'a>(line: &'a str, marker: &str) -> Option<&'a str> {
    line.find(marker).map(|i| &line[i + marker.len()..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn joining_gives_place_and_server() {
        let line = "2026-12-19T17:23:31.228Z,2.228349,0b38,6 [FLog::Output] ! Joining game '057e9aa4-8020-46df-a4fa-1585262961f5' place 127888232241302 at 10.32.33.206";
        assert_eq!(
            parse(line),
            Some(LogLine::Joining {
                place_id: 127888232241302,
                job_id: "057e9aa4-8020-46df-a4fa-1585262961f5".into()
            })
        );
    }

    #[test]
    fn join_report_gives_the_user() {
        let line = "2026-12-19T17:23:31.228Z,2.228349,0b38,6 [FLog::GameJoinLoadTime] Report game_join_loadtime: placeid:107778070777162, join_time:1.48, universeid:10563114921, referral_page:RequestGame, sid:x, clienttime:1796550858.86, userid:123456789, ";
        assert_eq!(parse(line), Some(LogLine::Joined { user_id: 123456789 }));
    }

    #[test]
    fn lost_connection_gives_the_reason() {
        let line = "2026-12-19T18:17:21.019Z,3784.019287,1504,7,Warning [FLog::Network] Lost connection with reason : Disconnected from game, possibly due to game joined from another device\r";
        assert_eq!(
            parse(line),
            Some(LogLine::Disconnected {
                reason: "Disconnected from game, possibly due to game joined from another device"
                    .into()
            })
        );
    }

    #[test]
    fn a_failed_rejoin_counts_as_disconnected() {
        let line = "2026-12-22T22:03:29.387Z,1413.387451,69ec,6,Info [DFLog::NetworkClient] Failed to connect to server after falling back from RbxTransport to RakNet. Disconnect code: 279. Original connection failure reason: NoResponse: 1 (No Response)";
        assert_eq!(
            parse(line),
            Some(LogLine::Disconnected {
                reason: "the server didn't answer (error 279)".into()
            })
        );
    }

    #[test]
    fn a_refused_sign_in_and_its_launch_are_read() {
        let line = "2026-12-23T02:13:33.573Z,0.573403,2a94,6,Warning [FLog::Warning] Set-Cookie RBXEventTrackerV2 detected from https://apis.roblox.com/browser-tracker-api/device/initialize?suggestedBrowserTrackerId=92010728283";
        assert_eq!(parse(line), Some(LogLine::Tracker(92010728283)));
        let line = "2026-12-23T02:13:39.403Z,6.403358,4db8,6,Warning [FLog::Warning] WebLogin HTTP error, statusCode: 429";
        assert_eq!(parse(line), Some(LogLine::SignInLimited));
    }

    #[test]
    fn other_lines_are_ignored() {
        for line in [
            "2026-12-19T17:47:40.625Z,1451.625000,0b38,6,Info [DFLog::NetworkClient] Client:Disconnect",
            "2026-12-19T17:48:39.652Z,1581.652588,7d9c,7 [FLog::Network] Disconnection Notification. Reason: 285",
            "2026-12-19T18:17:20.986Z,3783.986816,1504,7 [FLog::Network] Client has been disconnected with reason: x",
            "",
        ] {
            assert_eq!(parse(line), None, "{line}");
        }
    }
}
