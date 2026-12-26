pub mod audio;
mod clipboard;
mod hotkey;
mod keys;
pub mod mirror;
mod page;
pub mod tags;
pub mod tiling;
pub mod window;

use std::{
    ptr,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU32, Ordering},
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
            GetAsyncKeyState, RegisterHotKey, UnregisterHotKey, VK_LBUTTON, VK_LWIN, VK_MBUTTON,
            VK_MENU, VK_RBUTTON, VK_RWIN,
        },
        WindowsAndMessaging::{
            DispatchMessageW, EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND,
            EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND, GetCursorPos,
            GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, MSG, PostThreadMessageW,
            WINEVENT_OUTOFCONTEXT, WM_APP, WM_HOTKEY, WindowFromPoint,
        },
    },
};

pub use clipboard::{clear_if_unchanged, set_text};
pub use hotkey::parse as parse_hotkey;
pub use keys::press_while_away;
pub use page::open_roblox_page;

use crate::app_core::{Bus, Event, Level};

const MODULE: &str = "desktop";
const SET_HOTKEY: u32 = WM_APP + 1;
const SET_AWAKE: u32 = WM_APP + 2;
const PANIC_ID: i32 = 1;
const SYNC_ID: i32 = 2;

static BUS: OnceLock<Bus> = OnceLock::new();
static THREAD: AtomicU32 = AtomicU32::new(0);
static FOREGROUND: AtomicU32 = AtomicU32::new(0);
static FRONT_SINCE: AtomicU32 = AtomicU32::new(0);
static QUIET: AtomicBool = AtomicBool::new(false);
static FRONT: Mutex<()> = Mutex::new(());
static SYNC_KEY_TAKEN: AtomicBool = AtomicBool::new(false);

const MOUSE: [u16; 3] = [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON];
const SWITCHING: [u16; 3] = [VK_MENU, VK_LWIN, VK_RWIN];

fn touched() -> bool {
    keys::last_input()
        .is_some_and(|at| at.wrapping_sub(FRONT_SINCE.load(Ordering::Relaxed)) as i32 > 0)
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
    if pid == 0 || QUIET.load(Ordering::Relaxed) {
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

unsafe extern "system" fn on_fold(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if QUIET.load(Ordering::Relaxed) {
        return;
    }
    if event == EVENT_SYSTEM_MINIMIZEEND {
        if tiling::is_parked(hwnd) {
            let hwnd = hwnd as usize;
            std::thread::spawn(move || tiling::on_restored(hwnd as HWND));
        }
    } else if tiling::on_minimized(hwnd)
        && let Some(bus) = BUS.get()
    {
        let mut pid = 0u32;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        bus.publish(Event::WindowMinimized { pid });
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
            let folds = unsafe {
                SetWinEventHook(
                    EVENT_SYSTEM_MINIMIZESTART,
                    EVENT_SYSTEM_MINIMIZEEND,
                    ptr::null_mut(),
                    Some(on_fold),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
            if folds.is_null() {
                bus.log(MODULE, Level::Warn, "can't tell when a window is minimized");
            }
            let mut msg: MSG = unsafe { std::mem::zeroed() };
            while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
                match msg.message {
                    WM_HOTKEY if msg.wParam == PANIC_ID as usize => {
                        bus.publish(Event::PanicPressed)
                    }
                    WM_HOTKEY if msg.wParam == SYNC_ID as usize => bus.publish(Event::SyncPressed),
                    SET_HOTKEY => {
                        let id = (msg.wParam >> 32) as i32;
                        unsafe { UnregisterHotKey(ptr::null_mut(), id) };
                        let (mods, vk) = (msg.wParam as u32, msg.lParam as u32);
                        let taken = vk != 0
                            && unsafe { RegisterHotKey(ptr::null_mut(), id, mods, vk) } == 0;
                        if taken {
                            let name = if id == PANIC_ID { "panic" } else { "sync" };
                            bus.log(
                                MODULE,
                                Level::Warn,
                                format!("that {name} hotkey is already taken; pick another"),
                            );
                        }
                        if id == SYNC_ID && SYNC_KEY_TAKEN.swap(taken, Ordering::Relaxed) != taken {
                            bus.publish(Event::SettingsChanged {
                                area: "sync".into(),
                            });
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

fn set_hotkey(id: i32, hotkey: Option<(u32, u32)>) {
    let (mods, vk) = hotkey.unwrap_or_default();
    post(SET_HOTKEY, (id as usize) << 32 | mods as usize, vk as isize);
}

pub fn set_panic_hotkey(hotkey: Option<(u32, u32)>) {
    set_hotkey(PANIC_ID, hotkey);
}

pub fn set_sync_hotkey(hotkey: Option<(u32, u32)>) {
    set_hotkey(SYNC_ID, hotkey);
}

pub fn sync_hotkey_taken() -> bool {
    SYNC_KEY_TAKEN.load(Ordering::Relaxed)
}

pub fn keep_awake(on: bool) {
    post(SET_AWAKE, usize::from(on), 0);
}
