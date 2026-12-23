use url::form_urlencoded::byte_serialize;

const PLACE_LAUNCHER: &str = "https://assetgame.roblox.com/game/PlaceLauncher.ashx";

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Target {
    App,
    Place(i64),
    Server { place: i64, job: String },
    Private { place: i64, link_code: String },
}

impl Target {
    pub fn place(&self) -> Option<i64> {
        match self {
            Target::App => None,
            Target::Place(place) | Target::Server { place, .. } | Target::Private { place, .. } => {
                Some(*place)
            }
        }
    }
}

pub fn target(place: Option<i64>, job: Option<&str>, vip: Option<&str>) -> Result<Target, String> {
    let job = job.map(str::trim).filter(|s| !s.is_empty());
    let vip = vip.map(str::trim).filter(|s| !s.is_empty());

    if let Some(vip) = vip {
        let (vip_place, link_code) = parse_vip(vip)?;
        let place = place
            .or(vip_place)
            .ok_or("Enter the Place ID for this VIP code")?;
        return Ok(Target::Private { place, link_code });
    }
    let Some(place) = place.filter(|p| *p > 0) else {
        return match job {
            Some(_) => Err("A Job ID needs the game's Place ID too".into()),
            None => Ok(Target::App),
        };
    };
    match job {
        Some(job) if is_job_id(job) => Ok(Target::Server {
            place,
            job: job.to_owned(),
        }),
        Some(_) => Err("A Job ID looks like 8-4-4-4-12 letters and digits".into()),
        None => Ok(Target::Place(place)),
    }
}

fn is_job_id(s: &str) -> bool {
    s.len() == 36
        && s.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            _ => c.is_ascii_hexdigit(),
        })
}

pub fn player(vip: &str) -> Option<Result<&str, String>> {
    let name = vip.trim().strip_prefix('@')?;
    let fine = (3..=20).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
    Some(
        fine.then_some(name)
            .ok_or_else(|| format!("@{name} isn't a Roblox username")),
    )
}

pub fn share_code(vip: &str) -> Option<Result<String, String>> {
    let (_, query) = vip.trim().split_once("/share?")?;
    let param = |name: &str| {
        query
            .split('&')
            .find_map(|kv| kv.strip_prefix(name)?.strip_prefix('='))
    };
    if param("type").is_some_and(|t| !t.eq_ignore_ascii_case("Server")) {
        return Some(Err(
            "That share link isn't for a server. Use a private server's share link".into(),
        ));
    }
    Some(
        param("code")
            .filter(|c| {
                !c.is_empty()
                    && c.chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
            })
            .map(str::to_owned)
            .ok_or_else(|| "That share link has no valid code".to_owned()),
    )
}

fn parse_vip(s: &str) -> Result<(Option<i64>, String), String> {
    if s.contains("/share?") {
        return Err("Share links are read when you launch".into());
    }
    let code = match s.split_once("privateServerLinkCode=") {
        Some((_, rest)) => rest.split('&').next().unwrap_or_default(),
        None => s,
    };
    if code.is_empty()
        || !code
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err("That VIP link or code isn't valid".into());
    }
    let place = s
        .split_once("/games/")
        .and_then(|(_, rest)| rest.split(['/', '?']).next())
        .and_then(|id| id.parse().ok());
    Ok((place, code.to_owned()))
}

pub fn place_launcher_url(target: &Target, tracker: u64) -> String {
    let base = format!("{PLACE_LAUNCHER}?browserTrackerId={tracker}");
    match target {
        Target::App => base,
        Target::Place(place) => {
            format!("{base}&request=RequestGame&placeId={place}&isPlayTogetherGame=false")
        }
        Target::Server { place, job } => format!(
            "{base}&request=RequestGameJob&placeId={place}&gameId={job}&isPlayTogetherGame=false"
        ),
        Target::Private { place, link_code } => {
            format!(
                "{base}&request=RequestPrivateGame&placeId={place}&accessCode=&linkCode={link_code}"
            )
        }
    }
}

pub fn launch_uri(ticket: &str, launch_ms: u128, tracker: u64, target: &Target) -> String {
    if *target == Target::App {
        return format!(
            "roblox-player:1+launchmode:app+gameinfo:{ticket}+launchtime:{launch_ms}+browsertrackerid:{tracker}+robloxLocale:en_us+gameLocale:en_us+channel:"
        );
    }
    let launcher: String = byte_serialize(place_launcher_url(target, tracker).as_bytes()).collect();
    format!(
        "roblox-player:1+launchmode:play+gameinfo:{ticket}+launchtime:{launch_ms}+placelauncherurl:{launcher}+browsertrackerid:{tracker}+robloxLocale:en_us+gameLocale:en_us+channel:"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOB: &str = "0f1e2d3c-4b5a-6978-8a9b-acbdcedf0011";

    #[test]
    fn a_player_to_follow_starts_with_an_at_sign() {
        assert_eq!(player(" @void_26 "), Some(Ok("void_26")));
        assert_eq!(player("void26"), None);
        assert!(player("@a b").unwrap().is_err());
        assert!(player("@").unwrap().is_err());
    }

    #[test]
    fn place_only() {
        assert_eq!(target(Some(123), None, Some("  ")), Ok(Target::Place(123)));
    }

    #[test]
    fn nothing_entered_opens_the_roblox_app() {
        assert_eq!(target(None, None, None), Ok(Target::App));
        assert_eq!(target(Some(0), Some(" "), Some("")), Ok(Target::App));
        assert!(target(None, Some(JOB), None).is_err());
        let uri = launch_uri("T", 1, 2, &Target::App);
        assert!(uri.contains("launchmode:app") && !uri.contains("placelauncherurl"));
    }

    #[test]
    fn job_id_must_look_like_a_guid() {
        assert_eq!(
            target(Some(1), Some(JOB), None),
            Ok(Target::Server {
                place: 1,
                job: JOB.into()
            })
        );
        assert!(target(Some(1), Some("abc"), None).is_err());
    }

    #[test]
    fn vip_link_gives_place_and_code() {
        let link = "https://www.roblox.com/games/920587237/Adopt-Me?privateServerLinkCode=12345678901234567890&x=1";
        assert_eq!(
            target(None, None, Some(link)),
            Ok(Target::Private {
                place: 920587237,
                link_code: "12345678901234567890".into()
            })
        );
    }

    #[test]
    fn bare_vip_code_needs_a_place() {
        assert!(target(None, None, Some("abc123")).is_err());
        assert_eq!(
            target(Some(5), None, Some("abc123")),
            Ok(Target::Private {
                place: 5,
                link_code: "abc123".into()
            })
        );
    }

    #[test]
    fn share_links_give_their_code() {
        assert_eq!(
            share_code("https://www.roblox.com/share?code=0123456789abcdef0123456&type=Server"),
            Some(Ok("0123456789abcdef0123456".into()))
        );
        assert!(
            share_code("https://www.roblox.com/share?code=x&type=ExperienceDetails")
                .is_some_and(|r| r.is_err())
        );
        assert!(share_code("https://www.roblox.com/share?type=Server").is_some_and(|r| r.is_err()));
        assert_eq!(share_code("abc123"), None);
    }

    #[test]
    fn uri_has_ticket_and_encoded_launcher() {
        let uri = launch_uri("TICKET", 1700000000000, 42, &Target::Place(123));
        assert!(uri.starts_with("roblox-player:1+launchmode:play+gameinfo:TICKET+launchtime:1700000000000+placelauncherurl:https%3A%2F%2Fassetgame.roblox.com%2Fgame%2FPlaceLauncher.ashx%3FbrowserTrackerId%3D42%26request%3DRequestGame%26placeId%3D123"));
        assert!(uri.ends_with("+browsertrackerid:42+robloxLocale:en_us+gameLocale:en_us+channel:"));
    }

    #[test]
    fn launcher_url_per_target() {
        assert!(
            place_launcher_url(
                &Target::Server {
                    place: 1,
                    job: JOB.into()
                },
                7
            )
            .contains(&format!("request=RequestGameJob&placeId=1&gameId={JOB}"))
        );
        assert!(
            place_launcher_url(
                &Target::Private {
                    place: 1,
                    link_code: "abc".into()
                },
                7
            )
            .contains("request=RequestPrivateGame&placeId=1&accessCode=&linkCode=abc")
        );
    }
}
