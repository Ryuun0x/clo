use std::{
    cell::Cell,
    mem, ptr,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread::sleep,
    time::Duration,
};

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        BeginPaint, ClientToScreen, CreateSolidBrush, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE,
        DT_VCENTER, DeleteObject, DrawTextW, EndPaint, FillRect, InvalidateRect, PAINTSTRUCT,
        ScreenToClient, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
    },
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{
        HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow,
            SetThreadDpiAwarenessContext,
        },
        Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
            MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT,
        },
        WindowsAndMessaging::{
            CallNextHookEx, CreateWindowExW, DefWindowProcW, DispatchMessageW, GA_ROOT,
            GetAncestor, GetClientRect, GetCursorPos, GetForegroundWindow, GetMessageW,
            GetSystemMetrics, GetWindowThreadProcessId, HHOOK, HWND_TOPMOST, IsIconic, LWA_ALPHA,
            MSG, MSLLHOOKSTRUCT, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, RegisterClassW,
            SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_HIDE,
            SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_SHOWWINDOW,
            SetLayeredWindowAttributes, SetWindowPos, SetWindowsHookExW, ShowWindow,
            UnhookWindowsHookEx, WH_MOUSE_LL, WM_APP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP,
            WM_PAINT, WM_RBUTTONUP, WM_XBUTTONUP, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
            WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WindowFromPoint,
        },
    },
};

use super::{
    BUS, FRONT, MODULE,
    keys::{HELD, MARK, Quiet, RESTORED, send, to_front},
    tags, tiling, window,
};
use crate::app_core::{Event, Level};

const REFRESH: u32 = WM_APP + 1;
const PROGRESS: u32 = WM_APP + 2;
const STILL: i32 = 12;
const SAME_SIZE: i32 = 4;
const BACK: u32 = 0x0013_5a3a;
const TEXT: u32 = 0x00f0_f3ee;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mirror {
    pub main: u32,
    pub followers: Vec<u32>,
    pub pause: Duration,
    pub sign: String,
}

type Spot = (f64, f64);
type Size = (i32, i32);

static WANTED: Mutex<Option<Mirror>> = Mutex::new(None);
static THREAD: OnceLock<u32> = OnceLock::new();
static CLICKS: OnceLock<mpsc::Sender<Spot>> = OnceLock::new();
static BUSY: AtomicBool = AtomicBool::new(false);
static SIGN_TEXT: Mutex<String> = Mutex::new(String::new());

thread_local! {
    static PRESSED: Cell<Option<(POINT, Spot)>> = const { Cell::new(None) };
}

fn wanted() -> Option<Mirror> {
    WANTED.lock().unwrap_or_else(|p| p.into_inner()).clone()
}

pub fn is_on() -> bool {
    wanted().is_some()
}

pub fn set(mirror: Option<Mirror>) {
    if mirror.is_none() && THREAD.get().is_none() {
        return;
    }
    *WANTED.lock().unwrap_or_else(|p| p.into_inner()) = mirror;
    let thread = *THREAD.get_or_init(start);
    unsafe { PostThreadMessageW(thread, REFRESH, 0, 0) };
}

fn start() -> u32 {
    let (clicks, spots) = mpsc::channel();
    let _ = CLICKS.set(clicks);
    std::thread::Builder::new()
        .name("sync-clicks".into())
        .spawn(move || {
            aware();
            for spot in spots {
                repeat(spot);
            }
        })
        .expect("spawn sync clicks thread");
    let (ready, thread) = mpsc::channel();
    std::thread::Builder::new()
        .name("sync-watch".into())
        .spawn(move || watch(&ready))
        .expect("spawn sync watch thread");
    thread.recv().expect("sync watch thread started")
}

fn aware() {
    unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
}

fn watch(ready: &mpsc::Sender<u32>) {
    aware();
    let mut msg: MSG = unsafe { mem::zeroed() };
    unsafe { PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE) };
    let sign = new_sign();
    let _ = ready.send(unsafe { GetCurrentThreadId() });
    let mut hook: HHOOK = ptr::null_mut();
    while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
        match msg.message {
            REFRESH => {
                let on = wanted();
                if on.is_some() && hook.is_null() {
                    PRESSED.set(None);
                    hook = unsafe {
                        SetWindowsHookExW(
                            WH_MOUSE_LL,
                            Some(on_mouse),
                            GetModuleHandleW(ptr::null()),
                            0,
                        )
                    };
                    if hook.is_null()
                        && let Some(bus) = BUS.get()
                    {
                        bus.log(MODULE, Level::Error, "click sync can't see your clicks");
                    }
                } else if on.is_none() && !hook.is_null() {
                    unsafe { UnhookWindowsHookEx(hook) };
                    hook = ptr::null_mut();
                }
                show_sign(sign, on.as_ref(), None);
            }
            PROGRESS => show_sign(sign, wanted().as_ref(), Some((msg.wParam, msg.lParam))),
            _ => unsafe {
                DispatchMessageW(&msg);
            },
        }
    }
}

unsafe extern "system" fn on_mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == 0 {
        let event = unsafe { &*(l as *const MSLLHOOKSTRUCT) };
        if event.dwExtraInfo != MARK && holds_back(w as u32, event.pt) {
            return 1;
        }
    }
    unsafe { CallNextHookEx(ptr::null_mut(), code, w, l) }
}

fn holds_back(message: u32, at: POINT) -> bool {
    if BUSY.load(Ordering::SeqCst) {
        return !matches!(
            message,
            WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP
        );
    }
    match message {
        WM_LBUTTONDOWN => PRESSED.set(spot_in_main(at).map(|spot| (at, spot))),
        WM_LBUTTONUP => {
            if let Some((from, spot)) = PRESSED.take()
                && is_click(from, at)
                && let Some(clicks) = CLICKS.get()
            {
                BUSY.store(true, Ordering::SeqCst);
                if clicks.send(spot).is_err() {
                    BUSY.store(false, Ordering::SeqCst);
                }
            }
        }
        _ => {}
    }
    false
}

fn is_click(from: POINT, to: POINT) -> bool {
    (from.x - to.x).abs() <= STILL && (from.y - to.y).abs() <= STILL
}

fn share_of(at: Size, size: Size) -> Option<Spot> {
    let inside = (0..size.0).contains(&at.0) && (0..size.1).contains(&at.1);
    inside.then(|| {
        (
            (f64::from(at.0) + 0.5) / f64::from(size.0),
            (f64::from(at.1) + 0.5) / f64::from(size.1),
        )
    })
}

fn place_of(spot: Spot, size: Size) -> Size {
    (
        (spot.0 * f64::from(size.0)) as i32,
        (spot.1 * f64::from(size.1)) as i32,
    )
}

fn root_at(at: POINT) -> HWND {
    unsafe { GetAncestor(WindowFromPoint(at), GA_ROOT) }
}

fn inside_of(hwnd: HWND) -> Size {
    let mut r: RECT = unsafe { mem::zeroed() };
    unsafe { GetClientRect(hwnd, &mut r) };
    (r.right, r.bottom)
}

fn spot_in_main(at: POINT) -> Option<Spot> {
    let main = wanted()?.main;
    let hwnd = root_at(at);
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid != main {
        return None;
    }
    let mut inside = at;
    unsafe { ScreenToClient(hwnd, &mut inside) };
    share_of((inside.x, inside.y), inside_of(hwnd))
}

fn mouse(at: Option<POINT>, flags: u32) {
    let (mut dx, mut dy) = (0, 0);
    let mut dw_flags = flags;
    if let Some(at) = at {
        let metric = |n| unsafe { GetSystemMetrics(n) };
        let share = |at: i32, start: i32, size: i32| {
            let size = i64::from(size.max(1));
            ((i64::from(at - start) * 65_536 + size - 1) / size) as i32
        };
        dx = share(at.x, metric(SM_XVIRTUALSCREEN), metric(SM_CXVIRTUALSCREEN));
        dy = share(at.y, metric(SM_YVIRTUALSCREEN), metric(SM_CYVIRTUALSCREEN));
        dw_flags |= MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
    }
    send(INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: dw_flags,
                time: 0,
                dwExtraInfo: MARK,
            },
        },
    });
}

struct Busy;

impl Drop for Busy {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

fn repeat(spot: Spot) {
    let _busy = Busy;
    let Some(mirror) = wanted() else { return };
    let Some(main) = window::windows_of(mirror.main).first().copied() else {
        return;
    };
    let _front = FRONT.lock().unwrap_or_else(|p| p.into_inner());
    let _quiet = Quiet::new();
    sleep(HELD);
    let size = inside_of(main);
    let mut cursor = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut cursor) };
    let total = mirror.followers.len();
    let (mut done, mut other_size) = (0, 0);
    for (i, pid) in mirror.followers.iter().enumerate() {
        if !is_on() {
            break;
        }
        if let Some(thread) = THREAD.get() {
            unsafe { PostThreadMessageW(*thread, PROGRESS, i + 1, total as isize) };
        }
        let Some(hwnd) = window::answering(*pid).first().copied() else {
            continue;
        };
        let Some(own) = click(hwnd, spot, mirror.pause) else {
            continue;
        };
        done += 1;
        if (own.0 - size.0).abs() > SAME_SIZE || (own.1 - size.1).abs() > SAME_SIZE {
            other_size += 1;
        }
    }
    to_front(main);
    mouse(Some(cursor), 0);
    if let Some(thread) = THREAD.get() {
        unsafe { PostThreadMessageW(*thread, REFRESH, 0, 0) };
    }
    if let Some(bus) = BUS.get() {
        bus.publish(Event::ClickRepeated {
            done,
            total,
            other_size,
        });
    }
}

fn click(hwnd: HWND, spot: Spot, pause: Duration) -> Option<Size> {
    let minimized = unsafe { IsIconic(hwnd) } != 0;
    if minimized {
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
        tiling::on_restored(hwnd);
        sleep(RESTORED);
    }
    let mut clicked = None;
    if to_front(hwnd) {
        let size = inside_of(hwnd);
        let (x, y) = place_of(spot, size);
        let mut at = POINT { x, y };
        unsafe { ClientToScreen(hwnd, &mut at) };
        mouse(Some(at), 0);
        sleep(pause);
        if root_at(at) == hwnd && unsafe { GetForegroundWindow() } == hwnd {
            mouse(None, MOUSEEVENTF_LEFTDOWN);
            sleep(pause);
            mouse(None, MOUSEEVENTF_LEFTUP);
            sleep(pause);
            clicked = Some(size);
        }
    }
    if minimized {
        tiling::on_minimized(hwnd);
        unsafe { ShowWindow(hwnd, SW_SHOWMINNOACTIVE) };
    }
    clicked
}

fn new_sign() -> HWND {
    let class: Vec<u16> = "CloSyncSign\0".encode_utf16().collect();
    unsafe {
        let instance = GetModuleHandleW(ptr::null());
        let mut wc: WNDCLASSW = mem::zeroed();
        wc.lpfnWndProc = Some(sign_proc);
        wc.hInstance = instance;
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            class.as_ptr(),
            ptr::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            instance,
            ptr::null(),
        );
        SetLayeredWindowAttributes(hwnd, 0, 235, LWA_ALPHA);
        hwnd
    }
}

fn show_sign(sign: HWND, mirror: Option<&Mirror>, progress: Option<(usize, isize)>) {
    let Some(mirror) = mirror else {
        unsafe { ShowWindow(sign, SW_HIDE) };
        return;
    };
    *SIGN_TEXT.lock().unwrap_or_else(|p| p.into_inner()) = match progress {
        Some((at, total)) => format!("Clicking {at} of {total}"),
        None => mirror.sign.clone(),
    };
    let on = tiling::monitor_of(mirror.main);
    let monitors = tiling::monitors();
    let Some(work) = monitors
        .iter()
        .find(|m| Some(&m.id) == on.as_ref())
        .or(monitors.first())
        .map(|m| m.work)
    else {
        return;
    };
    unsafe {
        SetWindowPos(sign, HWND_TOPMOST, work.x, work.y, 1, 1, SWP_NOACTIVATE);
        let dpi = GetDpiForWindow(sign).max(96) as i32;
        let (width, height) = (300 * dpi / 96, 28 * dpi / 96);
        SetWindowPos(
            sign,
            HWND_TOPMOST,
            work.x + (work.width - width) / 2,
            work.y,
            width,
            height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        InvalidateRect(sign, ptr::null(), 0);
    }
}

unsafe extern "system" fn sign_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg != WM_PAINT {
        return unsafe { DefWindowProcW(hwnd, msg, w, l) };
    }
    let text: Vec<u16> = SIGN_TEXT
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .encode_utf16()
        .collect();
    unsafe {
        let mut ps: PAINTSTRUCT = mem::zeroed();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut area: RECT = mem::zeroed();
        GetClientRect(hwnd, &mut area);
        let brush = CreateSolidBrush(BACK);
        FillRect(dc, &area, brush);
        DeleteObject(brush);
        let font = tags::font(GetDpiForWindow(hwnd).max(96) as i32);
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, TEXT);
        DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            &mut area,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(dc, old);
        DeleteObject(font);
        EndPaint(hwnd, &ps);
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        process::{Child, Command, Stdio},
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::SetCursorPos;

    #[test]
    fn a_spot_lands_on_the_same_part_of_any_window() {
        for at in [(0, 0), (799, 599), (400, 300), (13, 587)] {
            let spot = share_of(at, (800, 600)).unwrap();
            assert_eq!(place_of(spot, (800, 600)), at);
            let (x, y) = place_of(spot, (400, 300));
            assert_eq!((x, y), (at.0 / 2, at.1 / 2));
        }
        assert!(share_of((800, 10), (800, 600)).is_none());
        assert!(share_of((10, -1), (800, 600)).is_none());
        assert!(share_of((0, 0), (0, 0)).is_none());
    }

    #[test]
    fn dragging_is_not_a_click() {
        let at = |x, y| POINT { x, y };
        assert!(is_click(at(100, 100), at(104, 97)));
        assert!(!is_click(at(100, 100), at(160, 100)));
    }

    fn stand_in(
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        minimized: bool,
    ) -> (Child, mpsc::Receiver<String>) {
        let state = if minimized { "Minimized" } else { "Normal" };
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = 'Clo sync test'; $f.StartPosition = 'Manual'; $f.SetBounds({x},{y},{w},{h}); $f.WindowState = '{state}'; $f.Add_MouseClick({{ param($s,$e) [Console]::WriteLine(('click {{0:N3}} {{1:N3}}' -f ($e.X / $f.ClientSize.Width), ($e.Y / $f.ClientSize.Height))) }}); [void]$f.ShowDialog()"
        );
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", &script])
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let out = BufReader::new(child.stdout.take().unwrap());
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            for line in out.lines().map_while(Result::ok) {
                let _ = tx.send(line);
            }
        });
        for _ in 0..60 {
            if window::has_window(child.id()) {
                break;
            }
            sleep(Duration::from_millis(250));
        }
        (child, rx)
    }

    fn press() {
        for flags in [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP] {
            let mut input: INPUT = unsafe { mem::zeroed() };
            input.r#type = INPUT_MOUSE;
            input.Anonymous.mi.dwFlags = flags;
            send(input);
            sleep(Duration::from_millis(30));
        }
    }

    fn user_clicks(hwnd: HWND, at: POINT) -> bool {
        let ours = root_at(at) == hwnd;
        if ours {
            press();
        }
        ours
    }

    #[test]
    #[ignore = "moves the mouse for a few seconds; leave the PC alone while it runs"]
    fn one_click_reaches_every_follower_and_the_mouse_comes_back() {
        aware();
        let (mut main, heard) = stand_in(200, 200, 800, 600, false);
        let (mut same, same_heard) = stand_in(260, 240, 800, 600, false);
        let (mut small, small_heard) = stand_in(300, 260, 420, 320, true);
        let hwnd = window::windows_of(main.id())[0];
        let tucked = window::windows_of(small.id())[0];
        to_front(hwnd);
        set(Some(Mirror {
            main: main.id(),
            followers: vec![same.id(), small.id()],
            pause: Duration::from_millis(50),
            sign: "Sync is on".into(),
        }));
        sleep(Duration::from_millis(300));
        let (w, h) = inside_of(hwnd);
        let mut at = POINT { x: w / 4, y: h / 2 };
        unsafe { ClientToScreen(hwnd, &mut at) };
        unsafe { SetCursorPos(at.x, at.y) };
        sleep(Duration::from_millis(100));
        let first = user_clicks(hwnd, at);
        let seen = BUSY.load(Ordering::SeqCst);
        if seen {
            press();
        }
        sleep(Duration::from_millis(2500));
        let mut now = POINT { x: 0, y: 0 };
        unsafe { GetCursorPos(&mut now) };
        let front = unsafe { GetForegroundWindow() };
        let tucked_again = unsafe { IsIconic(tucked) } != 0;
        set(None);
        sleep(Duration::from_millis(200));
        let last = user_clicks(hwnd, at);
        sleep(Duration::from_millis(700));
        for child in [&mut main, &mut same, &mut small] {
            let _ = child.kill();
            let _ = child.wait();
        }
        let clicks = |rx: mpsc::Receiver<String>| rx.try_iter().collect::<Vec<_>>();
        let (heard, same_heard, small_heard) =
            (clicks(heard), clicks(same_heard), clicks(small_heard));
        println!(
            "clicked {first} {last} seen {seen} front {} at {:?} now {:?}",
            front == hwnd,
            (at.x, at.y),
            (now.x, now.y)
        );
        println!("main {heard:?} same {same_heard:?} small {small_heard:?}");
        assert!(first && last, "another window was in the way");
        assert!(seen, "the click was not seen");
        assert_eq!(
            heard.len(),
            2,
            "one synced click and one after sync was off"
        );
        for list in [&same_heard, &small_heard] {
            assert_eq!(list.len(), 1);
            let part: Vec<f64> = list[0]
                .split(' ')
                .skip(1)
                .map(|n| n.parse().unwrap())
                .collect();
            assert!((part[0] - 0.25).abs() < 0.01 && (part[1] - 0.5).abs() < 0.01);
        }
        assert_eq!((now.x, now.y), (at.x, at.y));
        assert_eq!(front, hwnd);
        assert!(tucked_again);
    }
}
