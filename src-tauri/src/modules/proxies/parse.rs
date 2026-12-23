use url::Url;

const SCHEMES: [&str; 4] = ["http", "https", "socks5", "socks5h"];

#[derive(Debug, PartialEq, Eq)]
pub struct Parsed {
    pub label: String,
    pub url: String,
}

pub fn parse_line(line: &str) -> Result<Option<Parsed>, &'static str> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return Ok(None);
    }
    let (scheme, rest) = match line.split_once("://") {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest),
        None => ("http".to_owned(), line),
    };
    if !SCHEMES.contains(&scheme.as_str()) {
        return Err("only http, https and socks5 proxies are supported");
    }

    let at_form = rest.rsplit_once('@').filter(|(_, host_port)| {
        host_port
            .rsplit_once(':')
            .is_some_and(|(_, port)| port.parse::<u16>().is_ok())
    });
    let (host_port, creds) = match at_form {
        Some((creds, host_port)) => (host_port.to_owned(), Some(creds.to_owned())),
        None => {
            let parts: Vec<&str> = rest.splitn(4, ':').collect();
            match parts[..] {
                [_, _] => (rest.to_owned(), None),
                [host, port, user, pass] => {
                    (format!("{host}:{port}"), Some(format!("{user}:{pass}")))
                }
                _ => return Err("use host:port, host:port:user:pass or user:pass@host:port"),
            }
        }
    };
    let (host, port) = host_port.rsplit_once(':').ok_or("missing port")?;
    let port: u16 = port.parse().map_err(|_| "the port must be a number")?;
    if host.is_empty() || port == 0 {
        return Err("missing host or port");
    }

    let mut url = Url::parse(&format!("{scheme}://{host}:{port}")).map_err(|_| "invalid host")?;
    let mut user_label = String::new();
    if let Some(creds) = creds {
        let (user, pass) = creds.split_once(':').ok_or("credentials need user:pass")?;
        if user.is_empty() {
            return Err("credentials need user:pass");
        }
        url.set_username(user).map_err(|_| "invalid user")?;
        url.set_password(Some(pass))
            .map_err(|_| "invalid password")?;
        user_label = format!("{user}@");
    }
    Ok(Some(Parsed {
        label: format!("{scheme}://{user_label}{host}:{port}"),
        url: url.into(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok(line: &str) -> Parsed {
        parse_line(line).unwrap().unwrap()
    }

    #[test]
    fn plain_host_port_is_http() {
        let p = ok(" 1.2.3.4:8080 ");
        assert_eq!(p.label, "http://1.2.3.4:8080");
        assert_eq!(p.url, "http://1.2.3.4:8080/");
    }

    #[test]
    fn seller_format_with_credentials() {
        let p = ok("proxy.example.com:3128:bob:p@ss:word");
        assert_eq!(p.label, "http://bob@proxy.example.com:3128");
        assert_eq!(p.url, "http://bob:p%40ss%3Aword@proxy.example.com:3128/");
    }

    #[test]
    fn url_format_with_scheme_and_credentials() {
        let p = ok("SOCKS5://alice:secret@10.0.0.1:1080");
        assert_eq!(p.label, "socks5://alice@10.0.0.1:1080");
        assert!(p.url.starts_with("socks5://alice:secret@10.0.0.1:1080"));
    }

    #[test]
    fn blanks_and_comments_are_skipped() {
        assert_eq!(parse_line("   "), Ok(None));
        assert_eq!(parse_line("# list from seller"), Ok(None));
    }

    #[test]
    fn bad_lines_are_refused() {
        for line in [
            "ftp://1.2.3.4:21",
            "1.2.3.4",
            "1.2.3.4:http",
            "1.2.3.4:80:user",
            ":80",
            "x:0",
        ] {
            assert!(parse_line(line).is_err(), "{line}");
        }
    }
}
