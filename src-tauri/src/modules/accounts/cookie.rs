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

#[cfg(test)]
mod tests {
    use super::normalize;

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
    fn rejects_other_text() {
        assert!(normalize("hello").is_err());
        assert!(normalize("").is_err());
    }

    #[test]
    fn rejects_inner_whitespace() {
        assert!(normalize("_|WARNING:abc def").is_err());
    }
}
