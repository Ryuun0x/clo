use std::{
    cell::RefCell,
    collections::HashMap,
    mem, ptr,
    sync::{
        Mutex, Once,
        atomic::{AtomicU32, Ordering},
    },
};

use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM},
    Graphics::{
        Dwm::{
            DWMWA_USE_IMMERSIVE_DARK_MODE, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUNDSMALL,
            DwmGetWindowAttribute, DwmSetWindowAttribute,
        },
        Gdi::{
            AC_SRC_ALPHA, AC_SRC_OVER, ANTIALIASED_QUALITY, BITMAPINFO, BITMAPINFOHEADER,
            BLENDFUNCTION, BeginPaint, CreateCompatibleDC, CreateDIBSection, CreateFontW,
            CreatePen, CreateSolidBrush, DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS, DT_NOPREFIX,
            DT_SINGLELINE, DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, EndPaint, FW_SEMIBOLD,
            FillRect, GdiFlush, GetDC, GetStockObject, GetTextExtentPoint32W, HDC, HFONT,
            NULL_BRUSH, PAINTSTRUCT, PS_SOLID, Rectangle, ReleaseDC, SelectObject, SetBkMode,
            SetTextColor, TRANSPARENT,
        },
    },
    System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId},
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent},
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
        WindowsAndMessaging::{
            CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
            EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_REORDER, EVENT_OBJECT_SHOW,
            EVENT_SYSTEM_FOREGROUND, GW_HWNDNEXT, GW_HWNDPREV, GWL_EXSTYLE, GWLP_USERDATA,
            GetClientRect, GetDesktopWindow, GetMessageW, GetTopWindow, GetWindow,
            GetWindowLongPtrW, GetWindowRect, HWND_TOP, IDC_HAND, IsIconic, IsWindow,
            IsWindowVisible, KillTimer, LWA_ALPHA, LoadCursorW, MA_NOACTIVATE, MSG, OBJID_WINDOW,
            PM_NOREMOVE, PeekMessageW, PostThreadMessageW, RegisterClassW, SW_HIDE, SWP_NOACTIVATE,
            SWP_NOZORDER, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW,
            SetWindowPos, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WINEVENT_OUTOFCONTEXT,
            WM_APP, WM_ERASEBKGND, WM_LBUTTONUP, WM_MOUSEACTIVATE, WM_MOUSEMOVE, WM_NCDESTROY,
            WM_PAINT, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
            WS_EX_TRANSPARENT, WS_POPUP,
        },
    },
};

use super::{tiling, window::windows_of};

const SYNC: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3;
const INK: COLORREF = 0x0019_1714;
const TEXT: COLORREF = 0x00f0_f3ee;
const WHITE: COLORREF = 0x00ff_ffff;
const PAD: i32 = 8;
const ICON: i32 = 12;
const CAPTION_BUTTONS: i32 = 146;
const NARROW: i32 = 180;
const RESTACK_MS: u32 = 40;
const RESTACKS: u32 = 5;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Tags {
    pub names: bool,
    pub button: bool,
    pub tiny: (i32, i32),
    pub clients: Vec<(u32, Option<String>)>,
}

static WANTED: Mutex<Option<Tags>> = Mutex::new(None);
static THREAD: AtomicU32 = AtomicU32::new(0);
static SPAWN: Once = Once::new();

pub fn show(tags: Tags) {
    let on = tags.names || tags.button;
    {
        let mut wanted = WANTED.lock().unwrap_or_else(|p| p.into_inner());
        if wanted.as_ref() == Some(&tags) || (!on && wanted.is_none()) {
            return;
        }
        *wanted = Some(tags);
    }
    SPAWN.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("window-tags".into())
            .spawn(run);
    });
    let thread = THREAD.load(Ordering::SeqCst);
    if thread != 0 {
        unsafe { PostThreadMessageW(thread, SYNC, 0, 0) };
    }
}

struct Face {
    text: Vec<u16>,
    target: usize,
    button: bool,
    hover: bool,
    drawn: Option<(Look, bool)>,
}

#[derive(Clone, Copy, PartialEq)]
struct Look {
    size: (i32, i32),
    dpi: i32,
    expanded: bool,
    framed: bool,
    dark: bool,
}

struct Pair {
    pid: u32,
    name: HWND,
    button: HWND,
}

#[derive(Default)]
struct State {
    tags: Tags,
    front: Option<[HWINEVENTHOOK; 2]>,
    timer: usize,
    restacks: u32,
    hooks: HashMap<u32, HWINEVENTHOOK>,
    pairs: HashMap<usize, Pair>,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::default();
}

fn run() {
    let mut msg: MSG = unsafe { mem::zeroed() };
    unsafe {
        PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);
        let class = WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: GetModuleHandleW(ptr::null()),
            hCursor: LoadCursorW(ptr::null_mut(), IDC_HAND),
            lpszClassName: class_name().as_ptr(),
            ..mem::zeroed()
        };
        RegisterClassW(&class);
        THREAD.store(GetCurrentThreadId(), Ordering::SeqCst);
    }
    sync();
    while unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) } > 0 {
        if msg.message == SYNC && msg.hwnd.is_null() {
            sync();
        } else {
            unsafe { DispatchMessageW(&msg) };
        }
    }
}

fn class_name() -> &'static [u16] {
    const NAME: &[u16] = &[
        b'C' as u16,
        b'l' as u16,
        b'o' as u16,
        b'v' as u16,
        b'e' as u16,
        b'r' as u16,
        b'T' as u16,
        b'a' as u16,
        b'g' as u16,
        0,
    ];
    NAME
}

fn hook(event_from: u32, event_to: u32, pid: u32) -> HWINEVENTHOOK {
    unsafe {
        SetWinEventHook(
            event_from,
            event_to,
            ptr::null_mut(),
            Some(on_event),
            pid,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    }
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if hwnd == unsafe { GetDesktopWindow() } {
        STATE.with(|s| {
            if let Ok(mut s) = s.try_borrow_mut() {
                s.restacks = 0;
                s.restack_soon();
            }
        });
        return;
    }
    if object != OBJID_WINDOW || hwnd.is_null() {
        return;
    }
    STATE.with(|s| {
        let Ok(mut s) = s.try_borrow_mut() else {
            return;
        };
        if s.pairs.contains_key(&(hwnd as usize)) {
            s.follow(hwnd);
            return;
        }
        let mut pid = 0;
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd, &mut pid)
        };
        if s.hooks.contains_key(&pid) && windows_of(pid).contains(&hwnd) {
            s.add(hwnd, pid);
        }
    });
}

unsafe extern "system" fn on_restack(_hwnd: HWND, _msg: u32, _id: usize, _time: u32) {
    STATE.with(|s| {
        if let Ok(mut s) = s.try_borrow_mut() {
            s.restack();
        }
    });
}

fn sync() {
    let tags = WANTED
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
        .unwrap_or_default();
    STATE.with(|s| s.borrow_mut().apply(tags));
}

fn face(target: HWND, button: bool, text: &str) -> HWND {
    let face = Box::new(Face {
        text: text.encode_utf16().collect(),
        target: target as usize,
        button,
        hover: false,
        drawn: None,
    });
    let through = if button { 0 } else { WS_EX_TRANSPARENT };
    unsafe {
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | through,
            class_name().as_ptr(),
            ptr::null(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            ptr::null_mut(),
            ptr::null_mut(),
            GetModuleHandleW(ptr::null()),
            ptr::null(),
        );
        if hwnd.is_null() {
            return hwnd;
        }
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(face) as isize);
        if button {
            return hwnd;
        }
        SetLayeredWindowAttributes(hwnd, 0, 225, LWA_ALPHA);
        let corner = DWMWCP_ROUNDSMALL;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&raw const corner).cast(),
            mem::size_of_val(&corner) as u32,
        );
        hwnd
    }
}

fn hide(hwnd: HWND) {
    if !hwnd.is_null() {
        unsafe { ShowWindow(hwnd, SW_HIDE) };
    }
}

fn topmost(hwnd: HWND) -> bool {
    unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0 }
}

fn slot(target: HWND, own: [HWND; 2]) -> Option<HWND> {
    let mut missing = own.iter().filter(|tag| !tag.is_null()).count();
    let mut above = unsafe { GetWindow(target, GW_HWNDPREV) };
    while !above.is_null() && own.contains(&above) {
        missing -= 1;
        above = unsafe { GetWindow(above, GW_HWNDPREV) };
    }
    if missing == 0 {
        None
    } else if above.is_null() || (topmost(above) && !topmost(target)) {
        Some(HWND_TOP)
    } else {
        Some(above)
    }
}

fn put(tag: HWND, after: Option<HWND>, at: RECT) {
    let keep = if after.is_none() { SWP_NOZORDER } else { 0 };
    unsafe {
        SetWindowPos(
            tag,
            after.unwrap_or(ptr::null_mut()),
            at.left,
            at.top,
            at.right - at.left,
            at.bottom - at.top,
            SWP_NOACTIVATE | SWP_SHOWWINDOW | keep,
        )
    };
}

impl State {
    fn apply(&mut self, tags: Tags) {
        let on = tags.names || tags.button;
        let wanted: Vec<u32> = if on {
            tags.clients.iter().map(|(pid, _)| *pid).collect()
        } else {
            Vec::new()
        };
        self.tags = tags;
        if on && self.front.is_none() {
            self.front = Some([
                hook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0),
                hook(EVENT_OBJECT_REORDER, EVENT_OBJECT_REORDER, 0),
            ]);
        } else if !on && let Some(hooks) = self.front.take() {
            for h in hooks {
                unsafe { UnhookWinEvent(h) };
            }
        }
        self.hooks.retain(|pid, h| {
            let keep = wanted.contains(pid);
            if !keep {
                unsafe { UnhookWinEvent(*h) };
            }
            keep
        });
        let gone: Vec<usize> = self
            .pairs
            .iter()
            .filter(|(_, p)| !wanted.contains(&p.pid))
            .map(|(t, _)| *t)
            .collect();
        for target in gone {
            self.drop_pair(target);
        }
        for pid in wanted {
            self.hooks
                .entry(pid)
                .or_insert_with(|| hook(EVENT_OBJECT_SHOW, EVENT_OBJECT_LOCATIONCHANGE, pid));
            for hwnd in windows_of(pid) {
                self.drop_pair(hwnd as usize);
                self.add(hwnd, pid);
            }
        }
    }

    fn add(&mut self, target: HWND, pid: u32) {
        let name = self
            .tags
            .clients
            .iter()
            .find(|(p, _)| *p == pid)
            .and_then(|(_, name)| name.clone());
        let name = name.filter(|_| self.tags.names);
        let pair = Pair {
            pid,
            name: name.map_or(ptr::null_mut(), |n| face(target, false, &n)),
            button: if self.tags.button {
                face(target, true, "")
            } else {
                ptr::null_mut()
            },
        };
        self.pairs.insert(target as usize, pair);
        self.follow(target);
    }

    fn restack_soon(&mut self) {
        if self.timer == 0 && !self.pairs.is_empty() {
            self.timer = unsafe { SetTimer(ptr::null_mut(), 0, RESTACK_MS, Some(on_restack)) };
        }
    }

    fn restack(&mut self) {
        unsafe { KillTimer(ptr::null_mut(), std::mem::take(&mut self.timer)) };
        let mut below: Vec<usize> = Vec::new();
        let mut passed: Vec<HWND> = Vec::new();
        let mut next = unsafe { GetTopWindow(ptr::null_mut()) };
        while !next.is_null() {
            if let Some(pair) = self.pairs.get(&(next as usize)) {
                let hidden = |tag: HWND| !tag.is_null() && !passed.contains(&tag);
                if unsafe { IsIconic(next) } == 0 && (hidden(pair.name) || hidden(pair.button)) {
                    below.push(next as usize);
                }
            } else {
                passed.push(next);
            }
            next = unsafe { GetWindow(next, GW_HWNDNEXT) };
        }
        if below.is_empty() || self.restacks >= RESTACKS {
            return;
        }
        self.restacks += 1;
        for target in below {
            self.follow(target as HWND);
        }
        self.restack_soon();
    }

    fn drop_pair(&mut self, target: usize) {
        if let Some(pair) = self.pairs.remove(&target) {
            for hwnd in [pair.name, pair.button] {
                if !hwnd.is_null() {
                    unsafe { DestroyWindow(hwnd) };
                }
            }
        }
    }

    fn follow(&mut self, target: HWND) {
        if unsafe { IsWindow(target) } == 0 {
            self.drop_pair(target as usize);
            return;
        }
        let Some(pair) = self.pairs.get(&(target as usize)) else {
            return;
        };
        let mut frame: RECT = unsafe { mem::zeroed() };
        let mut client: RECT = unsafe { mem::zeroed() };
        let mut origin = POINT { x: 0, y: 0 };
        let shown = unsafe {
            IsWindowVisible(target) != 0
                && IsIconic(target) == 0
                && GetWindowRect(target, &mut frame) != 0
                && GetClientRect(target, &mut client) != 0
                && windows_sys::Win32::Graphics::Gdi::ClientToScreen(target, &mut origin) != 0
        };
        if !shown {
            hide(pair.name);
            hide(pair.button);
            return;
        }
        let dpi = unsafe { GetDpiForWindow(target) }.max(96) as i32;
        let px = |n: i32| n * dpi / 96;
        let slot = slot(target, [pair.name, pair.button]);
        if !pair.name.is_null() {
            let (w, h) = text_size(pair.name, dpi);
            let (w, h) = (
                (w + px(14)).min(client.right - px(12)).max(px(24)),
                h + px(6),
            );
            let (x, y) = (origin.x + px(6), origin.y + client.bottom - px(6) - h);
            put(
                pair.name,
                slot,
                RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
            );
        }
        if pair.button.is_null() {
            return;
        }
        if frame.right - frame.left < px(NARROW) {
            hide(pair.button);
            return;
        }
        let framed = origin.y - frame.top > px(20);
        let right = if framed {
            frame.right - px(CAPTION_BUTTONS)
        } else {
            origin.x + client.right - px(6)
        };
        let w = px(PAD + ICON + PAD);
        let h = px(26);
        let y = if framed {
            origin.y - px(16) - h / 2
        } else {
            origin.y + px(6)
        };
        draw(
            pair.button,
            Look {
                size: (w, h),
                dpi,
                expanded: tiling::is_expanded(target),
                framed,
                dark: has_dark_bar(target),
            },
        );
        put(
            pair.button,
            slot.map(|above| {
                if pair.name.is_null() {
                    above
                } else {
                    pair.name
                }
            }),
            RECT {
                left: right - w,
                top: y,
                right,
                bottom: y + h,
            },
        );
    }
}

pub(super) fn font(dpi: i32) -> HFONT {
    let name: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
    unsafe {
        CreateFontW(
            -12 * dpi / 96,
            0,
            0,
            0,
            FW_SEMIBOLD as i32,
            0,
            0,
            0,
            0,
            0,
            0,
            ANTIALIASED_QUALITY as u32,
            0,
            name.as_ptr(),
        )
    }
}

fn face_of(hwnd: HWND) -> *mut Face {
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Face }
}

fn text_size(hwnd: HWND, dpi: i32) -> (i32, i32) {
    let face = face_of(hwnd);
    if face.is_null() {
        return (0, 0);
    }
    let mut size: SIZE = unsafe { mem::zeroed() };
    unsafe {
        let text = &(*face).text;
        let dc = GetDC(hwnd);
        let font = font(dpi);
        let old = SelectObject(dc, font);
        GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
        SelectObject(dc, old);
        DeleteObject(font);
        ReleaseDC(hwnd, dc);
    }
    (size.cx, size.cy)
}

fn icon(dc: HDC, left: i32, height: i32, dpi: i32, expanded: bool) {
    let px = |n: i32| n * dpi / 96;
    let boxed = |x: i32, y: i32, w: i32, h: i32| unsafe {
        Rectangle(dc, x, y, x + w, y + h);
    };
    unsafe {
        let line = CreatePen(PS_SOLID, px(1).max(1), WHITE);
        let fill = SelectObject(dc, GetStockObject(NULL_BRUSH));
        let pen = SelectObject(dc, line);
        if expanded {
            let step = px(5) + px(2);
            let top = (height - step - px(5)) / 2;
            for (column, row) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                boxed(left + column * step, top + row * step, px(5), px(5));
            }
        } else {
            boxed(left, (height - px(10)) / 2, px(12), px(10));
        }
        SelectObject(dc, pen);
        SelectObject(dc, fill);
        DeleteObject(line);
    }
}

fn blend(coverage: u32, ink: u32, wash: u32, wash_alpha: u32) -> u32 {
    let under = wash_alpha * (255 - coverage) / 255;
    let level = (ink * coverage + wash * under) / 255;
    (coverage + under) << 24 | level << 16 | level << 8 | level
}

fn draw(hwnd: HWND, look: Look) {
    let raw = face_of(hwnd);
    if raw.is_null() {
        return;
    }
    let face = unsafe { &mut *raw };
    if face.drawn == Some((look, face.hover)) {
        return;
    }
    let (width, height) = look.size;
    let (ink, wash, alpha) = match (look.framed, look.dark, face.hover) {
        (false, _, hover) => (240, 0, if hover { 190 } else { 120 }),
        (true, true, hover) => (240, 255, if hover { 36 } else { 1 }),
        (true, false, hover) => (0, 0, if hover { 26 } else { 1 }),
    };
    unsafe {
        let screen = GetDC(ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = mem::zeroed();
        info.bmiHeader.biSize = mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = width;
        info.bmiHeader.biHeight = -height;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits: *mut core::ffi::c_void = ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
        if !bitmap.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bitmap);
            let px = |n: i32| n * look.dpi / 96;
            icon(dc, px(PAD), height, look.dpi, look.expanded);
            GdiFlush();
            let pixels =
                std::slice::from_raw_parts_mut(bits.cast::<u32>(), (width * height) as usize);
            for pixel in pixels {
                *pixel = blend(*pixel >> 8 & 255, ink, wash, alpha);
            }
            let size = SIZE {
                cx: width,
                cy: height,
            };
            let from = POINT { x: 0, y: 0 };
            let mix = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            if UpdateLayeredWindow(
                hwnd,
                screen,
                ptr::null(),
                &size,
                dc,
                &from,
                0,
                &mix,
                ULW_ALPHA,
            ) != 0
            {
                face.drawn = Some((look, face.hover));
            }
            SelectObject(dc, old);
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
        ReleaseDC(ptr::null_mut(), screen);
    }
}

fn has_dark_bar(target: HWND) -> bool {
    let mut dark = 0i32;
    unsafe {
        DwmGetWindowAttribute(
            target,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&raw mut dark).cast(),
            mem::size_of::<i32>() as u32,
        ) == 0
            && dark != 0
    }
}

fn paint(hwnd: HWND, face: &Face) {
    unsafe {
        let mut ps: PAINTSTRUCT = mem::zeroed();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut area: RECT = mem::zeroed();
        GetClientRect(hwnd, &mut area);
        let brush = CreateSolidBrush(INK);
        FillRect(dc, &area, brush);
        DeleteObject(brush);
        let font = font(GetDpiForWindow(hwnd).max(96) as i32);
        let old = SelectObject(dc, font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, TEXT);
        DrawTextW(
            dc,
            face.text.as_ptr(),
            face.text.len() as i32,
            &mut area,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SelectObject(dc, old);
        DeleteObject(font);
        EndPaint(hwnd, &ps);
    }
}

fn set_hover(hwnd: HWND, face: &mut Face, on: bool) {
    if face.hover == on {
        return;
    }
    face.hover = on;
    unsafe {
        if on {
            let mut track = TRACKMOUSEEVENT {
                cbSize: mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            TrackMouseEvent(&mut track);
        }
    }
    if let Some((look, _)) = face.drawn {
        draw(hwnd, look);
    }
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let raw = face_of(hwnd);
    if raw.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, w, l) };
    }
    match msg {
        WM_PAINT if !unsafe { (*raw).button } => {
            paint(hwnd, unsafe { &*raw });
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_MOUSEMOVE => {
            set_hover(hwnd, unsafe { &mut *raw }, true);
            0
        }
        WM_MOUSELEAVE => {
            set_hover(hwnd, unsafe { &mut *raw }, false);
            0
        }
        WM_LBUTTONUP => {
            let target = unsafe { (*raw).target };
            let tiny = WANTED
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .as_ref()
                .map(|t| t.tiny);
            if let Some(tiny) = tiny {
                std::thread::spawn(move || tiling::switch_size(target, tiny));
            }
            0
        }
        WM_NCDESTROY => unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(raw));
            DefWindowProcW(hwnd, msg, w, l)
        },
        _ => unsafe { DefWindowProcW(hwnd, msg, w, l) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, MoveWindow, PostMessageW, SW_MINIMIZE, SW_RESTORE,
    };

    fn is_ours(hwnd: HWND) -> bool {
        let mut pid = 0;
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(hwnd, &mut pid)
        };
        pid == std::process::id()
    }

    fn tags_shown() -> Vec<(HWND, bool, RECT)> {
        let mut all = Vec::new();
        let mut last = ptr::null_mut();
        loop {
            last =
                unsafe { FindWindowExW(ptr::null_mut(), last, class_name().as_ptr(), ptr::null()) };
            if last.is_null() {
                return all;
            }
            if is_ours(last) && unsafe { IsWindowVisible(last) } != 0 {
                let mut at: RECT = unsafe { mem::zeroed() };
                unsafe { GetWindowRect(last, &mut at) };
                let through =
                    unsafe { GetWindowLongPtrW(last, GWL_EXSTYLE) } as u32 & WS_EX_TRANSPARENT != 0;
                all.push((last, !through, at));
            }
        }
    }

    fn hidden_behind(targets: &[HWND]) -> Vec<usize> {
        let stack: Vec<HWND> = std::iter::successors(
            Some(unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::GetTopWindow(ptr::null_mut())
            }),
            |h| {
                Some(unsafe {
                    GetWindow(*h, windows_sys::Win32::UI::WindowsAndMessaging::GW_HWNDNEXT)
                })
            },
        )
        .take_while(|h| !h.is_null())
        .collect();
        let depth = |h: HWND| stack.iter().position(|x| *x == h).unwrap();
        let shown = tags_shown();
        targets
            .iter()
            .enumerate()
            .filter(|(_, target)| unsafe { IsIconic(**target) } == 0)
            .filter(|(_, target)| {
                let mut frame: RECT = unsafe { mem::zeroed() };
                unsafe { GetWindowRect(**target, &mut frame) };
                let own = shown.iter().filter(|(_, _, at)| {
                    at.left >= frame.left
                        && at.right <= frame.right
                        && at.top >= frame.top
                        && at.bottom <= frame.bottom
                });
                own.filter(|(tag, _, _)| depth(*tag) < depth(**target))
                    .count()
                    < 2
            })
            .map(|(i, _)| i)
            .collect()
    }

    #[test]
    #[ignore = "opens three windows for a few seconds"]
    fn names_stay_above_their_windows_however_they_are_stacked() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            HWND_BOTTOM, SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        };
        let mut children: Vec<_> = (0..3)
            .map(|i| {
                let script = format!(
                    "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = 'Clo tag test'; $f.StartPosition = 'Manual'; $f.SetBounds({}, 200, 420, 300); $f.ShowDialog()",
                    100 + i * 430
                );
                std::process::Command::new("powershell.exe")
                    .args(["-NoProfile", "-Command", &script])
                    .spawn()
                    .unwrap()
            })
            .collect();
        let wait = |ms| std::thread::sleep(Duration::from_millis(ms));
        for _ in 0..60 {
            if children.iter().all(|c| !windows_of(c.id()).is_empty()) {
                break;
            }
            wait(250);
        }
        wait(500);
        let all: Vec<HWND> = children.iter().map(|c| windows_of(c.id())[0]).collect();
        let tags = |suffix: &str| Tags {
            names: true,
            button: true,
            tiny: (320, 240),
            clients: children
                .iter()
                .enumerate()
                .map(|(i, c)| (c.id(), Some(format!("Player{i}{suffix}"))))
                .collect(),
        };
        let mut found = Vec::new();
        let mut look = |step: &str| {
            wait(400);
            found.push((step.to_string(), hidden_behind(&all)));
        };
        show(tags(""));
        look("shown");
        let stay = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
        for round in 0..2 {
            for h in &all {
                unsafe { ShowWindow(*h, SW_SHOWMINNOACTIVE) };
            }
            wait(200);
            for h in &all {
                unsafe { ShowWindow(*h, SW_SHOWNOACTIVATE) };
            }
            look(&format!("restored {round}"));
            for h in &all {
                unsafe { SetWindowPos(*h, HWND_TOP, 0, 0, 0, 0, stay) };
            }
            look(&format!("raised {round}"));
            unsafe { SetWindowPos(all[1], HWND_BOTTOM, 0, 0, 0, 0, stay) };
            look(&format!("lowered {round}"));
            unsafe { SetWindowPos(all[1], HWND_TOP, 0, 0, 0, 0, stay) };
            look(&format!("raised again {round}"));
            show(tags("x"));
            look(&format!("renamed {round}"));
            show(tags(""));
            look(&format!("renamed back {round}"));
        }
        show(Tags::default());
        for child in &mut children {
            let _ = child.kill();
            let _ = child.wait();
        }
        for (step, hidden) in &found {
            println!("{step}: hidden {hidden:?}");
        }
        assert!(found.iter().all(|(_, hidden)| hidden.is_empty()));
    }

    #[test]
    fn empty_pixels_stay_clickable() {
        assert_eq!(blend(0, 0, 0, 1), 1 << 24);
        assert_eq!(blend(255, 0, 0, 1), 0xff00_0000);
        assert_eq!(blend(255, 240, 0, 120), 0xfff0_f0f0);
    }

    #[test]
    #[ignore]
    fn a_window_gets_its_name_and_a_button_that_switches_its_size() {
        let mut child = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-Command",
                "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.Text = 'Roblox'; $f.StartPosition = 'Manual'; $f.ShowDialog()",
            ])
            .spawn()
            .unwrap();
        let pid = child.id();
        let wait = || std::thread::sleep(Duration::from_millis(500));
        for _ in 0..40 {
            if !windows_of(pid).is_empty() {
                break;
            }
            wait();
        }
        let hwnd = windows_of(pid)[0];
        unsafe { MoveWindow(hwnd, 120, 120, 900, 600, 1) };
        wait();
        show(Tags {
            names: true,
            button: true,
            tiny: (320, 240),
            clients: vec![(pid, Some("ExamplePlayer6".into()))],
        });
        wait();
        let big = tags_shown();
        std::thread::sleep(Duration::from_secs(3));
        unsafe { MoveWindow(hwnd, 320, 220, 900, 600, 1) };
        wait();
        let moved = tags_shown();
        let button = moved.iter().find(|t| t.1).map(|t| t.0);
        if let Some(button) = button {
            unsafe { PostMessageW(button, WM_LBUTTONUP, 0, 0) };
        }
        wait();
        wait();
        let tiny = tags_shown();
        let mut now: RECT = unsafe { mem::zeroed() };
        unsafe { GetWindowRect(hwnd, &mut now) };
        std::thread::sleep(Duration::from_secs(2));
        unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
        wait();
        let minimized = tags_shown().len();
        unsafe { ShowWindow(hwnd, SW_RESTORE) };
        wait();
        let reopened = tags_shown().len();
        if let Some(button) = button {
            unsafe { PostMessageW(button, WM_LBUTTONUP, 0, 0) };
        }
        wait();
        wait();
        let mut grown: RECT = unsafe { mem::zeroed() };
        unsafe { GetWindowRect(hwnd, &mut grown) };
        if let Some(button) = button {
            unsafe { PostMessageW(button, WM_LBUTTONUP, 0, 0) };
        }
        wait();
        wait();
        let mut again: RECT = unsafe { mem::zeroed() };
        unsafe { GetWindowRect(hwnd, &mut again) };
        show(Tags::default());
        wait();
        let off = tags_shown();
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(big.len(), 2);
        assert_eq!(moved.len(), 2);
        for (hwnd, _, before) in &big {
            let after = moved.iter().find(|t| t.0 == *hwnd).unwrap().2;
            assert_eq!(
                (after.left - before.left, after.top - before.top),
                (200, 100)
            );
        }
        assert_eq!((tiny.len(), minimized, reopened), (2, 0, 2));
        assert!(grown.right - grown.left > 900);
        assert_eq!(
            (again.left, again.top, again.right, again.bottom),
            (now.left, now.top, now.right, now.bottom)
        );
        assert!(now.right - now.left < 360 && now.bottom - now.top < 280);
        assert!(off.is_empty());
    }
}
