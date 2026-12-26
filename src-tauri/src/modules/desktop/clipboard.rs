use std::{io, ptr};

use windows_sys::Win32::{
    Foundation::GlobalFree,
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard,
            RegisterClipboardFormatW, SetClipboardData,
        },
        Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock},
        Ole::CF_UNICODETEXT,
    },
};

struct Open;

impl Open {
    fn new() -> io::Result<Self> {
        for _ in 0..10 {
            if unsafe { OpenClipboard(ptr::null_mut()) } != 0 {
                return Ok(Self);
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        Err(io::Error::last_os_error())
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        unsafe { CloseClipboard() };
    }
}

const KEEP_OUT_OF_HISTORY: [&str; 3] = [
    "ExcludeClipboardContentFromMonitorProcessing",
    "CanIncludeInClipboardHistory",
    "CanUploadToCloudClipboard",
];

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

pub fn set_text(text: &str) -> io::Result<u32> {
    let open = Open::new()?;
    unsafe { EmptyClipboard() };
    for name in KEEP_OUT_OF_HISTORY {
        let format = unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) };
        if format == 0 {
            return Err(io::Error::last_os_error());
        }
        put(format, &[0, 0])?;
    }
    put(u32::from(CF_UNICODETEXT), &wide(text))?;
    drop(open);
    Ok(unsafe { GetClipboardSequenceNumber() })
}

fn put(format: u32, wide: &[u16]) -> io::Result<()> {
    let bytes = wide.len() * 2;
    let memory = unsafe { GlobalAlloc(GMEM_MOVEABLE, bytes) };
    if memory.is_null() {
        return Err(io::Error::last_os_error());
    }
    let target = unsafe { GlobalLock(memory) };
    if target.is_null() {
        unsafe { GlobalFree(memory) };
        return Err(io::Error::last_os_error());
    }
    unsafe {
        ptr::copy_nonoverlapping(wide.as_ptr().cast::<u8>(), target.cast::<u8>(), bytes);
        GlobalUnlock(memory);
    }
    if unsafe { SetClipboardData(format, memory) }.is_null() {
        unsafe { GlobalFree(memory) };
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn clear_if_unchanged(sequence: u32) -> io::Result<bool> {
    if unsafe { GetClipboardSequenceNumber() } != sequence {
        return Ok(false);
    }
    let _open = Open::new()?;
    unsafe { EmptyClipboard() };
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::DataExchange::IsClipboardFormatAvailable;

    #[test]
    #[ignore = "replaces what is on the clipboard"]
    fn copied_text_stays_out_of_the_history_and_is_cleared() {
        let sequence = set_text("made-up").unwrap();
        for name in KEEP_OUT_OF_HISTORY {
            let format = unsafe { RegisterClipboardFormatW(wide(name).as_ptr()) };
            assert_ne!(unsafe { IsClipboardFormatAvailable(format) }, 0, "{name}");
        }
        assert!(clear_if_unchanged(sequence).unwrap());
        assert_eq!(
            unsafe { IsClipboardFormatAvailable(u32::from(CF_UNICODETEXT)) },
            0
        );
    }

    #[test]
    #[ignore = "moves the test process to its own window station, run it alone"]
    fn a_long_list_is_copied_whole() {
        use windows_sys::Win32::System::{
            DataExchange::GetClipboardData,
            StationsAndDesktops::{CreateWindowStationW, SetProcessWindowStation},
        };
        let station = unsafe { CreateWindowStationW(ptr::null(), 0, 0x37F, ptr::null()) };
        assert!(!station.is_null());
        assert_ne!(unsafe { SetProcessWindowStation(station) }, 0);
        for accounts in [4, 100] {
            let text = (0..accounts)
                .map(|i| {
                    format!(
                        "alt{i}:_|WARNING:-DO-NOT-SHARE-THIS.|_{}end{i}",
                        "Ab9-_".repeat(400)
                    )
                })
                .collect::<Vec<_>>()
                .join("\r\n");
            set_text(&text).unwrap();
            let _open = Open::new().unwrap();
            let memory = unsafe { GetClipboardData(u32::from(CF_UNICODETEXT)) };
            assert!(!memory.is_null());
            let start = unsafe { GlobalLock(memory) }.cast::<u16>();
            let len = (0..).take_while(|&i| unsafe { *start.add(i) } != 0).count();
            let back = String::from_utf16(unsafe { std::slice::from_raw_parts(start, len) });
            unsafe { GlobalUnlock(memory) };
            assert!(back.unwrap() == text, "{accounts} accounts");
        }
    }
}
