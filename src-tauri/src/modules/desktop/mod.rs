pub mod audio;
mod clipboard;
mod hotkey;
pub mod tags;
pub mod tiling;
pub mod window;

use std::{
    ptr,
    sync::{
        OnceLock,
        atomic::{AtomicU32, Ordering},
    },
};

use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    System::{
        Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState},
        Threading::GetCurrentThreadId,
    },
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook},
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, RegisterHotKey, UnregisterHotKey,
            VK_LBUTTON, VK_LWIN, VK_MBUTTON, VK_MENU, VK_RBUTTON, VK_RWIN,
        },
        WindowsAndMessaging::{
            DispatchMessageW, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MOVESIZEEND, GetCursorPos,
            GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, MSG, PostThreadMessageW,
            WINEVENT_OUTOFCONTEXT, WM_APP, WM_HOTKEY, WindowFromPoint,
        },
    },
};

pub use clipboard::{clear_if_unchanged, set_text};
pub use hotkey::parse as parse_hotkey;

use crate::app_core::{Bus, Event, Level};

const MODULE: &str = "desktop";
const SET_HOTKEY: u32 = WM_APP + 1;
const SET_AWAKE: u32 = WM_APP + 2;
const PANIC_ID: i32 = 1;

static BUS: OnceLock<Bus> = OnceLock::new();
static THREAD: AtomicU32 = AtomicU32::new(0);
static FOREGROUND: AtomicU32 = AtomicU32::new(0);
static FRONT_SINCE: AtomicU32 = AtomicU32::new(0);

const MOUSE: [u16; 3] = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON];
const SWITCHING: [u16; 3] = [VK_MENU, VK_LWIN, VK_RWIN];

fn touched() -> bool {
    let mut last = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    let known = unsafe { GetLastInputInfo(&mut last) } != 0;
    known
        && last
            .dwTime
            .wrapping_sub(FRONT_SINCE.load(Ordering::Relaxed)) as i32
            > 0
}

pub fn in_hand(pid: u32) -> bool {
    foreground_pid() == pid && touched()
}

fn under_cursor() -> u32 {
    let mut at = POINT { x: 0, y: 0 };
    let mut pid = 0;
    unsafe {
        GetCursorPos(&mut at);
        GetWindowThreadProcessId(WindowFromPoint(at), &mut pid);
    }
    pid
}

unsafe extern "system" fn on_foreground(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    time: u32,
) {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 {
        return;
    }
    let touched = touched();
    let keys = |keys: [u16; 3]| keys.map(|k| unsafe { GetAsyncKeyState(k.into()) });
    let mouse = keys(MOUSE);
    let clicked = mouse.iter().chain(&keys(SWITCHING)).any(|k| *k < 0);
    let over = mouse.iter().any(|k| k & 1 != 0) && under_cursor() == pid;
    let left = FOREGROUND.swap(pid, Ordering::Relaxed);
    if left != pid
        && let Some(bus) = BUS.get()
    {
        FRONT_SINCE.store(time, Ordering::Relaxed);
        bus.publish(Event::ForegroundChanged {
            pid,
            left,
            clicked,
            over,
            touched,
        });
    }
}

unsafe extern "system" fn on_move_end(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid != 0
        && let Some(bus) = BUS.get()
    {
        bus.publish(Event::WindowMoved { pid });
    }
}

pub fn minute_of_day() -> u32 {
    let mut now = unsafe { std::mem::zeroed() };
    unsafe { windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut now) };
    u32::from(now.wHour) * 60 + u32::from(now.wMinute)
}

pub fn foreground_pid() -> u32 {
    FOREGROUND.load(Ordering::Relaxed)
}

pub fn start(bus: Bus) {
    if BUS.set(bus.clone()).is_err() {
        return;
    }
    let mut front = 0;
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut front) };
    FOREGROUND.store(front, Ordering::Relaxed);
    std::thread::Builder::new()
        .name("desktop".into())
        .spawn(move || {
            THREAD.store(unsafe { GetCurrentThreadId() }, Ordering::Release);
            let hook = unsafe {
                SetWinEventHook(
                    EVENT_SYSTEM_FOREGROUND,
                    EVENT_SYSTEM_FOREGROUND,
                    ptr::null_mut(),
                    Some(on_foreground),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
            if hook.is_null() {
                bus.log(MODULE, Level::Warn, "can't follow the window in front");
            }
            let moves = unsafe {
                SetWinEventHook(
                    EVENT_SYSTEM_MOVESIZEEND,
                    EVENT_SYSTEM_MOVESIZEEND,
                    ptr::null_mut(),
                    Some(on_move_end),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
            if moves.is_null() {
                bus.log(MODULE, Level::Warn, "can't tell when a window is moved");
            }
            let mut msg: MSG = unsafe { std::mem::zeroed() };
            while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
                match msg.message {
                    WM_HOTKEY if msg.wParam == PANIC_ID as usize => {
                        bus.publish(Event::PanicPressed)
                    }
                    SET_HOTKEY => {
                        unsafe { UnregisterHotKey(ptr::null_mut(), PANIC_ID) };
                        let (mods, vk) = (msg.wParam as u32, msg.lParam as u32);
                        if vk != 0
                            && unsafe { RegisterHotKey(ptr::null_mut(), PANIC_ID, mods, vk) } == 0
                        {
                            bus.log(
                                MODULE,
                                Level::Warn,
                                "that panic hotkey is taken by another app; pick another",
                            );
                        }
                    }
                    SET_AWAKE => {
                        let flags = if msg.wParam != 0 {
                            ES_CONTINUOUS | ES_SYSTEM_REQUIRED
                        } else {
                            ES_CONTINUOUS
                        };
                        unsafe { SetThreadExecutionState(flags) };
                    }
                    _ => unsafe {
                        DispatchMessageW(&msg);
                    },
                }
            }
        })
        .expect("spawn desktop thread");
}

fn post(message: u32, wparam: usize, lparam: isize) {
    let thread = THREAD.load(Ordering::Acquire);
    if thread != 0 {
        unsafe { PostThreadMessageW(thread, message, wparam, lparam) };
    }
}

pub fn set_panic_hotkey(hotkey: Option<(u32, u32)>) {
    let (mods, vk) = hotkey.unwrap_or_default();
    post(SET_HOTKEY, mods as usize, vk as isize);
}

pub fn keep_awake(on: bool) {
    post(SET_AWAKE, usize::from(on), 0);
}
