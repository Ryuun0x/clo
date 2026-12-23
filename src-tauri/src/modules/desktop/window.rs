use std::ptr;

use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM},
        UI::WindowsAndMessaging::{
            EnumWindows, GW_OWNER, GetWindow, GetWindowThreadProcessId, IsWindowVisible,
            PostMessageW, SMTO_ABORTIFHUNG, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
            SWP_NOMOVE, SWP_NOZORDER, SendMessageTimeoutW, SetWindowPos, SetWindowTextW,
            ShowWindow, WM_CLOSE, WM_NULL,
        },
    },
    core::BOOL,
};

pub const TINY: (i32, i32) = (480, 300);

struct Search {
    pid: u32,
    found: Vec<HWND>,
}

unsafe extern "system" fn visit(hwnd: HWND, lparam: LPARAM) -> BOOL {
    let search = unsafe { &mut *(lparam as *mut Search) };
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == search.pid
        && unsafe { IsWindowVisible(hwnd) } != 0
        && unsafe { GetWindow(hwnd, GW_OWNER) }.is_null()
    {
        search.found.push(hwnd);
    }
    1
}

pub(super) fn windows_of(pid: u32) -> Vec<HWND> {
    let mut search = Search {
        pid,
        found: Vec::new(),
    };
    unsafe { EnumWindows(Some(visit), (&raw mut search) as LPARAM) };
    search.found
}

const ANSWER_MS: u32 = 1000;

pub(super) fn answers(hwnd: HWND) -> bool {
    unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_NULL,
            0,
            0,
            SMTO_ABORTIFHUNG,
            ANSWER_MS,
            ptr::null_mut(),
        ) != 0
    }
}

pub(super) fn answering(pid: u32) -> Vec<HWND> {
    let mut windows = windows_of(pid);
    windows.retain(|hwnd| answers(*hwnd));
    windows
}

pub fn has_window(pid: u32) -> bool {
    !windows_of(pid).is_empty()
}

pub fn minimize(pid: u32) -> bool {
    let windows = answering(pid);
    for hwnd in &windows {
        unsafe { ShowWindow(*hwnd, SW_SHOWMINNOACTIVE) };
    }
    !windows.is_empty()
}

pub fn restore(pid: u32) -> bool {
    let windows = answering(pid);
    for hwnd in &windows {
        unsafe { ShowWindow(*hwnd, SW_SHOWNOACTIVATE) };
    }
    !windows.is_empty()
}

pub fn resize(pid: u32, (width, height): (i32, i32)) -> bool {
    let windows = answering(pid);
    for hwnd in &windows {
        unsafe {
            SetWindowPos(
                *hwnd,
                ptr::null_mut(),
                0,
                0,
                width,
                height,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
    }
    !windows.is_empty()
}

pub fn set_title(pid: u32, title: &str) -> bool {
    let wide: Vec<u16> = title.encode_utf16().chain(Some(0)).collect();
    let windows = answering(pid);
    for hwnd in &windows {
        unsafe { SetWindowTextW(*hwnd, wide.as_ptr()) };
    }
    !windows.is_empty()
}

pub fn ask_to_close(pid: u32) -> bool {
    let windows = windows_of(pid);
    for hwnd in &windows {
        unsafe { PostMessageW(*hwnd, WM_CLOSE, 0, 0) };
    }
    !windows.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::mpsc,
        time::{Duration, Instant},
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DispatchMessageW, GetMessageW, MSG, WS_POPUP,
    };

    fn window(pumps: bool) -> HWND {
        let (tx, rx) = mpsc::channel::<usize>();
        std::thread::spawn(move || unsafe {
            let class: Vec<u16> = "STATIC\0".encode_utf16().collect();
            let hwnd = CreateWindowExW(
                0,
                class.as_ptr(),
                ptr::null(),
                WS_POPUP,
                0,
                0,
                10,
                10,
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null(),
            );
            tx.send(hwnd as usize).unwrap();
            if !pumps {
                std::thread::sleep(Duration::from_secs(20));
                return;
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
        });
        rx.recv().unwrap() as HWND
    }

    #[test]
    fn a_frozen_window_is_given_up_on_quickly() {
        assert!(answers(window(true)));
        let stuck = window(false);
        let started = Instant::now();
        assert!(!answers(stuck));
        assert!(started.elapsed() < Duration::from_secs(5));
    }
}
