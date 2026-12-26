use crate::app_core::Secret;

const PREFIX: &str = "_|WARNING:";

pub fn normalize(input: &str) -> Result<String, &'static str> {
    let s = input.trim().trim_matches('"').trim();
    let s = s.strip_prefix(".ROBLOSECURITY=").unwrap_or(s);
    let s = s.trim_end_matches(';').trim().trim_matches('"');
    if !s.starts_with(PREFIX) {
        return Err("That doesn't look like a .ROBLOSECURITY cookie (it starts with _|WARNING:)");
    }
    if !s.chars().all(|c| c.is_ascii_graphic()) {
        return Err("The cookie has spaces or line breaks in it; copy it again as one line");
    }
    Ok(s.to_owned())
}

pub fn list(accounts: &[(String, Secret)]) -> Secret {
    if let [(_, only)] = accounts {
        return Secret::new(only.expose().to_owned());
    }
    Secret::new(
        accounts
            .iter()
            .map(|(name, cookie)| format!("{name}:{}", cookie.expose()))
            .collect::<Vec<_>>()
            .join("\r\n"),
    )
}

#[cfg(test)]
mod tests {
    use super::{list, normalize};
    use crate::app_core::Secret;
    use crate::modules::accounts::ram;

    const C: &str = "_|WARNING:-DO-NOT-SHARE-THIS.--abc123";

    #[test]
    fn accepts_a_plain_cookie() {
        assert_eq!(normalize(C).unwrap(), C);
    }

    #[test]
    fn strips_name_quotes_semicolon_and_whitespace() {
        assert_eq!(normalize(&format!("  .ROBLOSECURITY={C};\n")).unwrap(), C);
        assert_eq!(normalize(&format!("\"{C}\"")).unwrap(), C);
    }

    #[test]
    fn a_copied_list_can_be_read_again() {
        let picked = |n: usize| -> Vec<(String, Secret)> {
            (1..=n)
                .map(|i| (format!("alt{i}"), Secret::new(format!("{C}|_{i}"))))
                .collect()
        };
        assert_eq!(list(&picked(1)).expose(), format!("{C}|_1"));
        let many = list(&picked(3));
        assert_eq!(many.expose().lines().count(), 3);
        let read = ram::read(many.expose().as_bytes()).unwrap();
        assert_eq!(read[2].username, "alt3");
        assert_eq!(read[2].cookie.expose(), format!("{C}|_3"));
    }

    #[test]
    fn rejects_other_text() {
        assert!(normalize("hello").is_err());
        assert!(normalize("").is_err());
    }

    #[test]
    fn rejects_inner_whitespace() {
        assert!(normalize("_|WARNING:abc def").is_err());
    }
}
