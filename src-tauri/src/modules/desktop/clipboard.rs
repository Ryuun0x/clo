use std::{io, ptr};

use windows_sys::Win32::{
    Foundation::GlobalFree,
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, GetClipboardSequenceNumber, OpenClipboard,
            SetClipboardData,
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

pub fn set_text(text: &str) -> io::Result<u32> {
    let wide: Vec<u16> = text.encode_utf16().chain(Some(0)).collect();
    let bytes = wide.len() * 2;
    let _open = Open::new()?;
    unsafe { EmptyClipboard() };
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
    if unsafe { SetClipboardData(u32::from(CF_UNICODETEXT), memory) }.is_null() {
        unsafe { GlobalFree(memory) };
        return Err(io::Error::last_os_error());
    }
    Ok(unsafe { GetClipboardSequenceNumber() })
}

pub fn clear_if_unchanged(sequence: u32) -> io::Result<bool> {
    if unsafe { GetClipboardSequenceNumber() } != sequence {
        return Ok(false);
    }
    let _open = Open::new()?;
    unsafe { EmptyClipboard() };
    Ok(true)
}
