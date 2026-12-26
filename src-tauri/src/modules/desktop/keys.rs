use std::{ptr, sync::atomic::Ordering, thread::sleep, time::Duration};

use windows_sys::Win32::{
    Foundation::HWND,
    System::SystemInformation::GetTickCount,
    UI::{
        Input::KeyboardAndMouse::{
            GetLastInputInfo, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
            KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, LASTINPUTINFO, MOUSEEVENTF_MOVE, MOUSEINPUT,
            SendInput,
        },
        WindowsAndMessaging::{
            GUITHREADINFO, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
            IsIconic, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SetForegroundWindow, ShowWindow,
        },
    },
};

use super::{FOREGROUND, FRONT, QUIET, window};

const F13: u16 = 0x64;
const IDLE_MS: u32 = 5000;
pub(super) const MARK: usize = 0x436c_6f21;
pub(super) const RESTORED: Duration = Duration::from_millis(300);
pub(super) const HELD: Duration = Duration::from_millis(40);
const STEP: Duration = Duration::from_millis(10);
const STEPS: u32 = 50;

pub(super) fn last_input() -> Option<u32> {
    let mut last = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    (unsafe { GetLastInputInfo(&mut last) } != 0).then_some(last.dwTime)
}

fn user_is_away() -> bool {
    last_input().is_some_and(|at| unsafe { GetTickCount() }.wrapping_sub(at) >= IDLE_MS)
}

pub(super) fn send(input: INPUT) -> bool {
    unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) == 1 }
}

fn key(flags: u32) -> bool {
    send(INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0,
                wScan: F13,
                dwFlags: KEYEVENTF_SCANCODE | flags,
                time: 0,
                dwExtraInfo: MARK,
            },
        },
    })
}

pub(super) fn to_front(hwnd: HWND) -> bool {
    if unsafe { GetForegroundWindow() } == hwnd {
        return true;
    }
    if unsafe { SetForegroundWindow(hwnd) } == 0 {
        send(INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: 0,
                    dy: 0,
                    mouseData: 0,
                    dwFlags: MOUSEEVENTF_MOVE,
                    time: 0,
                    dwExtraInfo: MARK,
                },
            },
        });
        unsafe { SetForegroundWindow(hwnd) };
    }
    wait_for(|| unsafe { GetForegroundWindow() } == hwnd)
}

fn has_keyboard(hwnd: HWND) -> bool {
    let mut info: GUITHREADINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<GUITHREADINFO>() as u32;
    let thread = unsafe { GetWindowThreadProcessId(hwnd, ptr::null_mut()) };
    let known = unsafe { GetGUIThreadInfo(thread, &mut info) } != 0;
    known && !info.hwndFocus.is_null() && unsafe { GetForegroundWindow() } == hwnd
}

fn wait_for(ready: impl Fn() -> bool) -> bool {
    (0..STEPS).any(|_| {
        let there = ready();
        if !there {
            sleep(STEP);
        }
        there
    })
}

fn press(hwnd: HWND, back: HWND) -> bool {
    let minimized = unsafe { IsIconic(hwnd) } != 0;
    if minimized {
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        sleep(RESTORED);
    }
    let mut pressed = false;
    if to_front(hwnd) && wait_for(|| has_keyboard(hwnd)) {
        sleep(HELD);
        pressed = key(0);
        sleep(HELD);
        key(KEYEVENTF_KEYUP);
        sleep(HELD);
    }
    to_front(back);
    if minimized {
        unsafe { ShowWindow(hwnd, SW_SHOWMINNOACTIVE) };
    }
    pressed
}

pub(super) struct Quiet;

impl Quiet {
    pub(super) fn new() -> Self {
        QUIET.store(true, Ordering::Relaxed);
        Self
    }
}

impl Drop for Quiet {
    fn drop(&mut self) {
        sleep(HELD);
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut pid) };
        if pid != 0 {
            FOREGROUND.store(pid, Ordering::Relaxed);
        }
        QUIET.store(false, Ordering::Relaxed);
    }
}

pub fn press_while_away(pids: &[u32]) -> Vec<u32> {
    let Ok(_front) = FRONT.try_lock() else {
        return Vec::new();
    };
    let back = unsafe { GetForegroundWindow() };
    if back == ptr::null_mut() || !user_is_away() {
        return Vec::new();
    }
    let _quiet = Quiet::new();
    let mut ours = last_input();
    let mut done = Vec::new();
    for pid in pids {
        let Some(hwnd) = window::answering(*pid).first().copied() else {
            continue;
        };
        if last_input() != ours {
            break;
        }
        if press(hwnd, back) {
            done.push(*pid);
        }
        ours = last_input();
        if unsafe { GetForegroundWindow() } != back {
            break;
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU32;
    use windows_sys::Win32::{
        Foundation::{LPARAM, LRESULT, WPARAM},
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, RegisterClassW,
            WM_KEYDOWN, WNDCLASSW, WS_MINIMIZE, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
        },
    };

    static KEYS: AtomicU32 = AtomicU32::new(0);

    unsafe extern "system" fn count(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if msg == WM_KEYDOWN {
            KEYS.fetch_add(1, Ordering::Relaxed);
        }
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }

    #[test]
    #[ignore = "takes the focus for a moment; leave the PC alone for 5 seconds first"]
    fn a_minimized_window_gets_the_key_and_the_focus_goes_back() {
        std::thread::spawn(|| unsafe {
            let class: Vec<u16> = "CloKeyTest\0".encode_utf16().collect();
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(count);
            wc.hInstance = GetModuleHandleW(ptr::null());
            wc.lpszClassName = class.as_ptr();
            RegisterClassW(&wc);
            CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_MINIMIZE,
                50,
                50,
                300,
                200,
                ptr::null_mut(),
                ptr::null_mut(),
                wc.hInstance,
                ptr::null(),
            );
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
        });
        sleep(Duration::from_millis(500));
        let me = std::process::id();
        let (done, front) = (0..50)
            .find_map(|_| {
                let front = unsafe { GetForegroundWindow() };
                let done = press_while_away(&[me]);
                if done.is_empty() {
                    sleep(Duration::from_secs(1));
                }
                (!done.is_empty()).then_some((done, front))
            })
            .expect("the PC was in use the whole time");
        assert_eq!(done, [me]);
        assert_eq!(KEYS.load(Ordering::Relaxed), 1, "the key never arrived");
        assert_eq!(unsafe { GetForegroundWindow() }, front);
        let hwnd = window::windows_of(me)[0];
        assert!(unsafe { IsIconic(hwnd) } != 0);
        assert!(!QUIET.load(Ordering::Relaxed));
    }
}
