use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, VK_DELETE, VK_END, VK_F1, VK_HOME,
    VK_INSERT, VK_NEXT, VK_PAUSE, VK_PRIOR, VK_SCROLL,
};

pub fn parse(text: &str) -> Result<(u32, u32), String> {
    let mut mods = MOD_NOREPEAT;
    let mut key = None;
    for part in text.split('+').map(str::trim) {
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => mods |= MOD_CONTROL,
            "alt" => mods |= MOD_ALT,
            "shift" => mods |= MOD_SHIFT,
            "win" | "meta" => mods |= MOD_WIN,
            _ if key.is_none() => key = Some(vk(part).ok_or(format!("{part} can't be a hotkey"))?),
            _ => return Err("A hotkey has one key plus Ctrl, Alt, Shift or Win".into()),
        }
    }
    let key = key.ok_or("Add a key, not only Ctrl, Alt, Shift or Win")?;
    let is_f_key = (u32::from(VK_F1)..u32::from(VK_F1) + 24).contains(&key);
    if mods == MOD_NOREPEAT && !is_f_key {
        return Err("Use Ctrl, Alt, Shift or Win with that key, or an F key".into());
    }
    Ok((mods, key))
}

fn vk(name: &str) -> Option<u32> {
    let upper = name.to_ascii_uppercase();
    let mut chars = upper.chars();
    if let (Some(c), None) = (chars.next(), chars.next())
        && c.is_ascii_alphanumeric()
    {
        return Some(c as u32);
    }
    if let Some(n) = upper.strip_prefix('F').and_then(|n| n.parse::<u32>().ok())
        && (1..=24).contains(&n)
    {
        return Some(u32::from(VK_F1) + n - 1);
    }
    Some(u32::from(match upper.as_str() {
        "PAUSE" => VK_PAUSE,
        "SCROLLLOCK" => VK_SCROLL,
        "INSERT" => VK_INSERT,
        "DELETE" => VK_DELETE,
        "HOME" => VK_HOME,
        "END" => VK_END,
        "PAGEUP" => VK_PRIOR,
        "PAGEDOWN" => VK_NEXT,
        _ => return None,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hotkeys() {
        assert_eq!(
            parse("Ctrl+Shift+P"),
            Ok((MOD_NOREPEAT | MOD_CONTROL | MOD_SHIFT, 'P' as u32))
        );
        assert_eq!(parse("F12"), Ok((MOD_NOREPEAT, u32::from(VK_F1) + 11)));
        assert_eq!(
            parse("Alt+Pause"),
            Ok((MOD_NOREPEAT | MOD_ALT, u32::from(VK_PAUSE)))
        );
        assert!(parse("P").is_err());
        assert!(parse("Ctrl").is_err());
        assert!(parse("Ctrl+A+B").is_err());
        assert!(parse("Ctrl+Tab").is_err());
    }
}
