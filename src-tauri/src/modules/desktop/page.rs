use std::ptr;

use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};

fn roblox_page(url: &str) -> Option<String> {
    let url = url::Url::parse(url).ok()?;
    let host = url.host_str()?;
    let ours = host == "roblox.com" || host.ends_with(".roblox.com");
    (url.scheme() == "https" && ours).then(|| url.into())
}

pub fn open_roblox_page(url: &str) -> Result<(), String> {
    let url = roblox_page(url).ok_or("That isn't a Roblox page")?;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, url) = (wide("open"), wide(&url));
    let code = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            verb.as_ptr(),
            url.as_ptr(),
            ptr::null(),
            ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if code as usize > 32 {
        Ok(())
    } else {
        Err("Windows couldn't open the page".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_roblox_pages_open() {
        assert!(roblox_page("https://en.help.roblox.com/hc/en-us/articles/1").is_some());
        for bad in [
            "http://www.roblox.com",
            "https://roblox.com.evil.test",
            "https://evilroblox.com",
            "https://www.roblox.com@evil.test/",
            "file:///C:/Windows/notepad.exe",
            "calc.exe",
        ] {
            assert!(roblox_page(bad).is_none(), "{bad}");
        }
    }
}
