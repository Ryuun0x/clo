use std::{mem, ptr, sync::Mutex, thread::sleep, time::Duration};

use serde::Serialize;
use windows_sys::{
    Win32::{
        Foundation::{LPARAM, RECT},
        Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute},
        Graphics::Gdi::{
            EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
            MONITORINFO, MONITORINFOEXW, MonitorFromWindow,
        },
        UI::WindowsAndMessaging::{
            GWL_STYLE, GetWindowLongPtrW, GetWindowPlacement, GetWindowRect,
            GetWindowThreadProcessId, IsIconic, IsWindow, IsZoomed, MONITORINFOF_PRIMARY,
            SW_SHOWMINNOACTIVE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
            SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPlacement,
            SetWindowPos, ShowWindow, WINDOWPLACEMENT, WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX,
            WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
        },
    },
    core::BOOL,
};

use super::window::{answering, answers, windows_of};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Monitor {
    pub id: String,
    pub primary: bool,
    pub bounds: Area,
    pub work: Area,
}

fn info(monitor: HMONITOR) -> Option<Monitor> {
    let mut info: MONITORINFOEXW = unsafe { mem::zeroed() };
    info.monitorInfo.cbSize = mem::size_of::<MONITORINFOEXW>() as u32;
    if unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) } == 0 {
        return None;
    }
    let name = &info.szDevice;
    let len = name.iter().position(|c| *c == 0).unwrap_or(name.len());
    Some(Monitor {
        id: String::from_utf16_lossy(&name[..len]),
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        bounds: area(&info.monitorInfo.rcMonitor),
        work: area(&info.monitorInfo.rcWork),
    })
}

pub fn monitor_of(pid: u32) -> Option<String> {
    let hwnd = *windows_of(pid).first()?;
    info(unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) }).map(|m| m.id)
}

pub fn fit(areas: &[Area], count: usize) -> Vec<Area> {
    if areas.is_empty() || count == 0 {
        return Vec::new();
    }
    let per = count / areas.len();
    let extra = count % areas.len();
    areas
        .iter()
        .enumerate()
        .flat_map(|(i, a)| {
            let n = (per + usize::from(i < extra)) as i32;
            if n == 0 {
                return Vec::new();
            }
            let cols = (1..=n)
                .max_by_key(|&c| {
                    let rows = (n + c - 1) / c;
                    (a.width / c).min(a.height / rows * 16 / 9)
                })
                .unwrap_or(1);
            let rows = (n + cols - 1) / cols;
            let (w, h) = (a.width / cols, a.height / rows);
            (0..n)
                .map(|k| Area {
                    x: a.x + (k % cols) * w,
                    y: a.y + (k / cols) * h,
                    width: w,
                    height: h,
                })
                .collect()
        })
        .collect()
}

fn area(r: &RECT) -> Area {
    Area {
        x: r.left,
        y: r.top,
        width: r.right - r.left,
        height: r.bottom - r.top,
    }
}

unsafe extern "system" fn visit(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
    let list = unsafe { &mut *(list as *mut Vec<Monitor>) };
    list.extend(info(monitor));
    1
}

pub fn monitors() -> Vec<Monitor> {
    let mut list: Vec<Monitor> = Vec::new();
    unsafe {
        EnumDisplayMonitors(
            ptr::null_mut(),
            ptr::null(),
            Some(visit),
            (&raw mut list) as LPARAM,
        )
    };
    list.sort_by_key(|m| (m.bounds.x, m.bounds.y));
    list
}

pub fn layout(areas: &[Area], width: i32, height: i32, count: usize) -> Vec<Area> {
    let width = width.max(1);
    let height = height.max(1);
    let slots: Vec<Area> = areas
        .iter()
        .flat_map(|a| {
            let cols = (a.width / width).max(1);
            let rows = (a.height / height).max(1);
            (0..rows).flat_map(move |r| {
                (0..cols).map(move |c| Area {
                    x: a.x + c * width,
                    y: a.y + r * height,
                    width,
                    height,
                })
            })
        })
        .collect();
    if slots.is_empty() {
        return Vec::new();
    }
    (0..count).map(|i| slots[i % slots.len()]).collect()
}

const FRAME: u32 = WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX;

type Hwnd = windows_sys::Win32::Foundation::HWND;

type Size = (i32, i32);

static SHRUNK: Mutex<Vec<(usize, Size, Size)>> = Mutex::new(Vec::new());

static HOMES: Mutex<Vec<(usize, Area)>> = Mutex::new(Vec::new());

const TINY_MAX: Size = (800, 620);

#[derive(Clone, Copy)]
enum Back {
    Size(Size),
    At(Area),
}

static PARKED: Mutex<Vec<(usize, Back)>> = Mutex::new(Vec::new());

const UNFOLDED: Duration = Duration::from_millis(60);

fn parked(hwnd: Hwnd) -> Option<Back> {
    let parked = PARKED.lock().unwrap_or_else(|e| e.into_inner());
    parked
        .iter()
        .find(|(h, _)| *h == hwnd as usize)
        .map(|(_, back)| *back)
}

fn park(hwnd: Hwnd, back: Option<Back>) {
    let mut parked = PARKED.lock().unwrap_or_else(|e| e.into_inner());
    parked.retain(|(h, _)| *h != hwnd as usize && unsafe { IsWindow(*h as Hwnd) } != 0);
    parked.extend(back.map(|back| (hwnd as usize, back)));
}

fn placement(hwnd: Hwnd) -> Option<WINDOWPLACEMENT> {
    let mut wp: WINDOWPLACEMENT = unsafe { mem::zeroed() };
    wp.length = mem::size_of::<WINDOWPLACEMENT>() as u32;
    (unsafe { GetWindowPlacement(hwnd, &mut wp) } != 0).then_some(wp)
}

fn park_at_own_size(hwnd: Hwnd) {
    if parked(hwnd).is_none()
        && let Some(wp) = placement(hwnd)
    {
        park(hwnd, Some(Back::Size(dims(wp.rcNormalPosition))));
    }
}

pub(super) fn on_minimized(hwnd: Hwnd) -> bool {
    let known = home(hwnd).is_some();
    if known {
        park_at_own_size(hwnd);
    }
    known
}

pub fn adopt(pid: u32) {
    for hwnd in windows_of(pid) {
        if unsafe { IsIconic(hwnd) } != 0 {
            park_at_own_size(hwnd);
        }
    }
    note_home(pid);
}

pub fn park_home(pid: u32) {
    for hwnd in windows_of(pid) {
        if unsafe { IsIconic(hwnd) } != 0
            && let Some(at) = home(hwnd)
        {
            park(hwnd, Some(Back::At(at)));
        }
    }
}

pub(super) fn is_parked(hwnd: Hwnd) -> bool {
    parked(hwnd).is_some()
}

pub(super) fn on_restored(hwnd: Hwnd) {
    sleep(UNFOLDED);
    let Some(back) = parked(hwnd) else { return };
    if unsafe { IsIconic(hwnd) } != 0 || !answers(hwnd) {
        return;
    }
    if unsafe { IsZoomed(hwnd) } == 0 {
        match back {
            Back::At(at) => place_window(hwnd, at, false, workspace_offset(&monitors())),
            Back::Size(size) => set_size(hwnd, size),
        }
    }
    park(hwnd, None);
}

fn set_size(hwnd: Hwnd, size: Size) {
    let Some(now) = outer(hwnd) else { return };
    if dims(now) == size {
        return;
    }
    free_size(
        hwnd,
        RECT {
            right: now.left + size.0,
            bottom: now.top + size.1,
            ..now
        },
    );
    remember(hwnd, Some((size, dims(now))));
}

pub fn shrink_to(pid: u32, (width, height): Size) -> bool {
    let windows = answering(pid);
    for hwnd in &windows {
        if let Some(now) = seen(*hwnd) {
            let at = Area {
                width,
                height,
                ..now
            };
            place_window(*hwnd, at, false, workspace_offset(&monitors()));
        }
    }
    !windows.is_empty()
}

fn set_style(hwnd: Hwnd, style: u32) {
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_STYLE, style as isize);
        SetWindowPos(
            hwnd,
            ptr::null_mut(),
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub fn reframe(pid: u32) {
    for hwnd in answering(pid) {
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
        if style & WS_POPUP != 0 && style & WS_CAPTION == 0 {
            set_style(hwnd, (style & !WS_POPUP) | FRAME);
        }
    }
}

fn outer(hwnd: Hwnd) -> Option<RECT> {
    let mut r: RECT = unsafe { mem::zeroed() };
    (unsafe { GetWindowRect(hwnd, &mut r) } != 0).then_some(r)
}

fn dims(r: RECT) -> Size {
    (r.right - r.left, r.bottom - r.top)
}

fn free_size(hwnd: Hwnd, r: RECT) {
    let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32;
    let (w, h) = dims(r);
    unsafe {
        SetWindowLongPtrW(hwnd, GWL_STYLE, ((style & !FRAME) | WS_POPUP) as isize);
        SetWindowPos(
            hwnd,
            ptr::null_mut(),
            r.left,
            r.top,
            w,
            h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
    set_style(hwnd, style);
}

fn remember(hwnd: Hwnd, small: Option<(Size, Size)>) {
    let mut shrunk = SHRUNK.lock().unwrap_or_else(|e| e.into_inner());
    shrunk.retain(|(h, ..)| *h != hwnd as usize);
    if let Some((small, clamped)) = small {
        shrunk.push((hwnd as usize, small, clamped));
    }
}

pub fn keep_small(pid: u32) {
    for hwnd in answering(pid) {
        let Some((_, small, clamped)) = SHRUNK
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .iter()
            .find(|(h, ..)| *h == hwnd as usize)
            .copied()
        else {
            continue;
        };
        let Some(now) = outer(hwnd) else { continue };
        let (w, h) = dims(now);
        if (w, h) == small || unsafe { IsIconic(hwnd) } != 0 {
            continue;
        }
        if w <= clamped.0 && h <= clamped.1 {
            free_size(
                hwnd,
                RECT {
                    left: now.left,
                    top: now.top,
                    right: now.left + small.0,
                    bottom: now.top + small.1,
                },
            );
        } else {
            remember(hwnd, None);
        }
    }
}

fn invisible_border(hwnd: windows_sys::Win32::Foundation::HWND) -> RECT {
    let mut outer: RECT = unsafe { mem::zeroed() };
    let mut seen: RECT = unsafe { mem::zeroed() };
    let ok = unsafe { GetWindowRect(hwnd, &mut outer) } != 0
        && unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS as u32,
                (&raw mut seen).cast(),
                mem::size_of::<RECT>() as u32,
            )
        } == 0;
    if !ok || unsafe { IsIconic(hwnd) } != 0 {
        return unsafe { mem::zeroed() };
    }
    RECT {
        left: (seen.left - outer.left).max(0),
        top: (seen.top - outer.top).max(0),
        right: (outer.right - seen.right).max(0),
        bottom: (outer.bottom - seen.bottom).max(0),
    }
}

fn home(hwnd: Hwnd) -> Option<Area> {
    let homes = HOMES.lock().unwrap_or_else(|e| e.into_inner());
    homes
        .iter()
        .find(|(h, _)| *h == hwnd as usize)
        .map(|(_, at)| *at)
}

fn set_home(hwnd: Hwnd, at: Area) {
    let mut homes = HOMES.lock().unwrap_or_else(|e| e.into_inner());
    homes.retain(|(h, _)| *h != hwnd as usize && unsafe { IsWindow(*h as Hwnd) } != 0);
    homes.push((hwnd as usize, at));
}

fn seen(hwnd: Hwnd) -> Option<Area> {
    if unsafe { IsIconic(hwnd) } != 0 {
        return None;
    }
    let r = outer(hwnd)?;
    let pad = invisible_border(hwnd);
    Some(area(&RECT {
        left: r.left + pad.left,
        top: r.top + pad.top,
        right: r.right - pad.right,
        bottom: r.bottom - pad.bottom,
    }))
}

pub fn note_home(pid: u32) {
    for hwnd in windows_of(pid) {
        if home(hwnd).is_none()
            && unsafe { IsZoomed(hwnd) } == 0
            && let Some(at) = seen(hwnd)
            && at.width <= TINY_MAX.0
            && at.height <= TINY_MAX.1
        {
            set_home(hwnd, at);
        }
    }
}

fn is_bigger(hwnd: Hwnd, now: Area, at: Area) -> bool {
    unsafe { IsZoomed(hwnd) != 0 || now.width > at.width || now.height > at.height }
}

pub(super) fn is_expanded(hwnd: Hwnd) -> bool {
    let Some(now) = seen(hwnd) else { return false };
    let small = home(hwnd).unwrap_or(Area {
        width: TINY_MAX.0,
        height: TINY_MAX.1,
        ..now
    });
    let clamped = SHRUNK
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|(h, ..)| *h == hwnd as usize);
    is_bigger(hwnd, now, small) && !(clamped && now.width <= TINY_MAX.0 && now.height <= TINY_MAX.1)
}

const BIG: Size = (1280, 720);

fn enlarge(hwnd: Hwnd, now: Area) {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    let on = monitor_of(pid);
    let Some(work) = monitors()
        .into_iter()
        .find(|m| Some(&m.id) == on.as_ref())
        .map(|m| m.work)
    else {
        return;
    };
    if home(hwnd).is_none() {
        set_home(hwnd, now);
    }
    let pad = invisible_border(hwnd);
    let width = BIG.0.max(now.width).min(work.width);
    let height = BIG.1.max(now.height).min(work.height);
    remember(hwnd, None);
    unsafe {
        SetForegroundWindow(hwnd);
        SetWindowPos(
            hwnd,
            ptr::null_mut(),
            work.x + (work.width - width) / 2 - pad.left,
            work.y + (work.height - height) / 2 - pad.top,
            width + pad.left + pad.right,
            height + pad.top + pad.bottom,
            SWP_NOZORDER,
        );
    }
}

pub(super) fn switch_size(target: usize, tiny: Size) {
    let hwnd = target as Hwnd;
    if !answers(hwnd) {
        return;
    }
    let Some(now) = seen(hwnd) else { return };
    if is_expanded(hwnd) {
        shrink(hwnd, now, tiny);
    } else {
        enlarge(hwnd, now);
    }
}

fn shrink(hwnd: Hwnd, now: Area, (width, height): Size) {
    let at = home(hwnd).unwrap_or(Area {
        width,
        height,
        ..now
    });
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    reframe(pid);
    place_window(hwnd, at, false, workspace_offset(&monitors()));
}

pub fn go_home(pid: u32, expanded: bool, moved: bool) {
    let offset = workspace_offset(&monitors());
    for hwnd in answering(pid) {
        let Some(at) = home(hwnd) else { continue };
        let Some(now) = seen(hwnd) else { continue };
        if now == at {
            continue;
        }
        let bigger = is_bigger(hwnd, now, at);
        if (bigger && expanded) || (!bigger && moved) {
            reframe(pid);
            place_window(hwnd, at, false, offset);
        } else if !bigger {
            set_home(hwnd, now);
        }
    }
}

pub fn plan_home(pid: u32, at: Area) {
    for hwnd in windows_of(pid) {
        set_home(hwnd, at);
    }
}

pub fn place(pid: u32, at: Area, restore: bool, workspace_offset: (i32, i32)) -> bool {
    let windows = answering(pid);
    for hwnd in &windows {
        place_window(*hwnd, at, restore, workspace_offset);
    }
    !windows.is_empty()
}

fn place_window(hwnd: Hwnd, at: Area, restore: bool, workspace_offset: (i32, i32)) {
    set_home(hwnd, at);
    if unsafe { IsZoomed(hwnd) } != 0 {
        unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
    }
    if seen(hwnd) == Some(at) {
        return;
    }
    let pad = invisible_border(hwnd);
    let Some(mut wp) = placement(hwnd) else {
        return;
    };
    let minimized = unsafe { IsIconic(hwnd) } != 0;
    wp.flags = 0;
    wp.showCmd = if minimized && !restore {
        SW_SHOWMINNOACTIVE as u32
    } else {
        SW_SHOWNOACTIVATE as u32
    };
    let (dx, dy) = workspace_offset;
    wp.rcNormalPosition = RECT {
        left: at.x - dx - pad.left,
        top: at.y - dy - pad.top,
        right: at.x - dx + at.width + pad.right,
        bottom: at.y - dy + at.height + pad.bottom,
    };
    unsafe { SetWindowPlacement(hwnd, &wp) };
    if minimized {
        park(hwnd, Some(Back::At(at)));
        if !restore {
            return;
        }
    }
    let want = RECT {
        left: at.x - pad.left,
        top: at.y - pad.top,
        right: at.x + at.width + pad.right,
        bottom: at.y + at.height + pad.bottom,
    };
    match outer(hwnd).map(dims) {
        Some(got) if got != dims(want) => {
            free_size(hwnd, want);
            remember(hwnd, Some((dims(want), got)));
        }
        _ => remember(hwnd, None),
    }
}

#[cfg(test)]
fn size(pid: u32) -> Option<(i32, i32)> {
    let hwnd = *windows_of(pid).first()?;
    if unsafe { IsIconic(hwnd) } != 0 {
        return None;
    }
    let mut r: RECT = unsafe { mem::zeroed() };
    let pad = invisible_border(hwnd);
    (unsafe { GetWindowRect(hwnd, &mut r) } != 0).then(|| {
        (
            r.right - r.left - pad.left - pad.right,
            r.bottom - r.top - pad.top - pad.bottom,
        )
    })
}

pub fn workspace_offset(monitors: &[Monitor]) -> (i32, i32) {
    monitors
        .iter()
        .find(|m| m.primary)
        .map_or((0, 0), |m| (m.work.x - m.bounds.x, m.work.y - m.bounds.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = Area {
        x: 0,
        y: 0,
        width: 1920,
        height: 1040,
    };

    #[test]
    fn fills_rows_then_the_next_monitor_then_wraps() {
        let left = Area { x: -1920, ..SCREEN };
        let spots = layout(&[left, SCREEN], 640, 520, 13);
        assert_eq!((spots[0].x, spots[0].y), (-1920, 0));
        assert_eq!((spots[2].x, spots[2].y), (-640, 0));
        assert_eq!((spots[3].x, spots[3].y), (-1920, 520));
        assert_eq!((spots[6].x, spots[6].y), (0, 0));
        assert_eq!(spots[12], spots[0]);
        assert!(spots.iter().all(|s| s.width == 640 && s.height == 520));
    }

    #[test]
    fn fit_fills_each_monitor_with_a_grid() {
        let other = Area { x: 1920, ..SCREEN };
        let spots = fit(&[SCREEN, other], 7);
        assert_eq!(spots.len(), 7);
        assert_eq!(spots.iter().filter(|s| s.x < 1920).count(), 4);
        assert_eq!((spots[0].width, spots[0].height), (960, 520));
        assert!(
            spots
                .iter()
                .all(|s| s.x + s.width <= 3840 && s.y + s.height <= 1040)
        );
        assert_eq!(fit(&[SCREEN], 1)[0], SCREEN);
        assert!(fit(&[], 3).is_empty());
    }

    #[test]
    fn a_window_bigger_than_the_screen_still_gets_one_spot() {
        let spots = layout(&[SCREEN], 4000, 4000, 2);
        assert_eq!(spots.len(), 2);
        assert_eq!((spots[1].x, spots[1].y), (0, 0));
        assert!(layout(&[], 300, 300, 3).is_empty());
    }

    #[test]
    #[ignore = "opens a minimized window for a few seconds"]
    fn places_a_minimized_window_without_restoring_it() {
        let mut child = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-Command",
                "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.WindowState = 'Minimized'; $f.ShowDialog()",
            ])
            .spawn()
            .unwrap();
        let pid = child.id();
        let mut found = false;
        for _ in 0..50 {
            if !windows_of(pid).is_empty() {
                found = true;
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        assert!(found, "test window never appeared");
        let offset = workspace_offset(&monitors());
        let at = Area {
            x: 100,
            y: 120,
            width: 400,
            height: 250,
        };
        assert!(place(pid, at, false, offset));
        let hwnd = windows_of(pid)[0];
        let mut wp: WINDOWPLACEMENT = unsafe { mem::zeroed() };
        wp.length = mem::size_of::<WINDOWPLACEMENT>() as u32;
        unsafe { GetWindowPlacement(hwnd, &mut wp) };
        let still_minimized = unsafe { IsIconic(hwnd) } != 0;
        let _ = child.kill();
        let _ = child.wait();
        assert!(still_minimized);
        let r = wp.rcNormalPosition;
        assert_eq!((r.left + offset.0, r.top + offset.1), (100, 120));
        assert_eq!((r.right - r.left, r.bottom - r.top), (400, 250));
    }

    #[test]
    #[ignore = "opens a test window for a moment"]
    fn a_small_window_comes_back_small_after_minimizing() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DestroyWindow, MoveWindow, SW_MINIMIZE, SW_RESTORE,
        };
        crate::modules::desktop::start(crate::app_core::Bus::default());
        let hwnd = stubborn_window(816, 638);
        let pid = std::process::id();
        let wait = || sleep(Duration::from_millis(500));
        wait();
        let fold = || {
            unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
            wait();
            unsafe { ShowWindow(hwnd, SW_RESTORE) };
            let raw = outer(hwnd).map(dims).unwrap();
            wait();
            (raw, seen(hwnd))
        };
        let at = Area {
            x: 40,
            y: 40,
            width: 512,
            height: 348,
        };
        place(pid, at, true, workspace_offset(&monitors()));
        let placed = seen(hwnd);
        let (raw, first) = fold();
        let (_, second) = fold();
        unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
        wait();
        let elsewhere = Area { x: 90, y: 60, ..at };
        place(pid, elsewhere, false, workspace_offset(&monitors()));
        unsafe { ShowWindow(hwnd, SW_RESTORE) };
        wait();
        let arranged = seen(hwnd);
        unsafe { MoveWindow(hwnd, 60, 60, 1000, 700, 1) };
        let (_, kept_big) = fold();
        unsafe { ShowWindow(hwnd, SW_MINIMIZE) };
        wait();
        park_home(pid);
        unsafe { ShowWindow(hwnd, SW_RESTORE) };
        wait();
        let went_home = seen(hwnd);
        unsafe { DestroyWindow(hwnd) };
        println!(
            "raw {raw:?} first {first:?} second {second:?} arranged {arranged:?} big {kept_big:?} home {went_home:?}"
        );
        assert_eq!(placed, Some(at));
        assert_eq!(raw, (816, 638), "the window did not grow by itself");
        assert_eq!((first, second), (Some(at), Some(at)));
        assert_eq!(arranged, Some(elsewhere));
        assert!(kept_big.unwrap().width > 900);
        assert_eq!(went_home, Some(elsewhere));
    }

    fn stubborn_window(min_width: i32, min_height: i32) -> Hwnd {
        use std::sync::{
            atomic::{AtomicI32, Ordering},
            mpsc,
        };
        use windows_sys::Win32::{
            Foundation::{HWND, LPARAM, LRESULT, WPARAM},
            System::LibraryLoader::GetModuleHandleW,
            UI::WindowsAndMessaging::{
                CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MINMAXINFO, MSG,
                RegisterClassW, WM_GETMINMAXINFO, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
            },
        };

        static MIN: [AtomicI32; 2] = [AtomicI32::new(0), AtomicI32::new(0)];
        MIN[0].store(min_width, Ordering::Relaxed);
        MIN[1].store(min_height, Ordering::Relaxed);

        unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == WM_GETMINMAXINFO {
                let info = unsafe { &mut *(l as *mut MINMAXINFO) };
                info.ptMinTrackSize.x = MIN[0].load(Ordering::Relaxed);
                info.ptMinTrackSize.y = MIN[1].load(Ordering::Relaxed);
                return 0;
            }
            unsafe { DefWindowProcW(h, m, w, l) }
        }

        let (tx, rx) = mpsc::channel::<usize>();
        std::thread::spawn(move || unsafe {
            let name: Vec<u16> = "CloverMinTest\0".encode_utf16().collect();
            let instance = GetModuleHandleW(ptr::null());
            let class = WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                lpszClassName: name.as_ptr(),
                ..mem::zeroed()
            };
            RegisterClassW(&class);
            let hwnd = CreateWindowExW(
                0,
                name.as_ptr(),
                name.as_ptr(),
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                100,
                100,
                400,
                300,
                ptr::null_mut(),
                ptr::null_mut(),
                instance,
                ptr::null(),
            );
            tx.send(hwnd as usize).unwrap();
            let mut msg: MSG = mem::zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                DispatchMessageW(&msg);
            }
        });
        rx.recv().unwrap() as HWND
    }

    #[test]
    #[ignore = "opens a test window for a moment"]
    fn small_tiles_keep_their_title_bar() {
        use windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow;
        let hwnd = stubborn_window(336, 279);
        let pid = std::process::id();
        place(
            pid,
            Area {
                x: 20,
                y: 20,
                width: 200,
                height: 150,
            },
            true,
            (0, 0),
        );
        let small = size(pid).unwrap();
        let caption = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) } as u32 & WS_CAPTION;
        let at = outer(hwnd).unwrap();
        unsafe {
            SetWindowPos(
                hwnd,
                ptr::null_mut(),
                at.left + 40,
                at.top + 30,
                dims(at).0,
                dims(at).1,
                SWP_NOZORDER | SWP_NOACTIVATE,
            )
        };
        let dragged = size(pid).unwrap();
        keep_small(pid);
        let back = size(pid).unwrap();
        let moved_to = outer(hwnd).unwrap();
        unsafe { DestroyWindow(hwnd) };
        assert_eq!(small, (200, 150));
        assert_eq!(caption, WS_CAPTION);
        assert!(
            dragged.0 >= 320,
            "the move did not hit the minimum: {dragged:?}"
        );
        assert_eq!(back, (200, 150));
        assert_eq!((moved_to.left, moved_to.top), (at.left + 40, at.top + 30));
    }

    #[test]
    #[ignore = "opens a test window for a moment"]
    fn an_expanded_tiny_window_goes_home() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MoveWindow, SW_SHOWMAXIMIZED};

        let mut child = std::process::Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-Command",
                "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object Windows.Forms.Form; $f.StartPosition = 'Manual'; $f.ShowDialog()",
            ])
            .spawn()
            .unwrap();
        let pid = child.id();
        let wait = || std::thread::sleep(std::time::Duration::from_millis(400));
        for _ in 0..50 {
            if !windows_of(pid).is_empty() {
                break;
            }
            wait();
        }
        let hwnd = windows_of(pid)[0];
        let at = Area {
            x: 60,
            y: 80,
            width: 300,
            height: 200,
        };
        place(pid, at, true, workspace_offset(&monitors()));
        wait();
        let placed = seen(hwnd);
        unsafe { ShowWindow(hwnd, SW_SHOWMAXIMIZED) };
        wait();
        go_home(pid, true, false);
        wait();
        let from_full = (seen(hwnd), unsafe { IsZoomed(hwnd) });
        unsafe { MoveWindow(hwnd, 200, 200, 900, 700, 1) };
        wait();
        go_home(pid, false, true);
        let kept_big = seen(hwnd).unwrap();
        go_home(pid, true, false);
        wait();
        let from_big = seen(hwnd);
        unsafe { MoveWindow(hwnd, 400, 300, 314, 207, 1) };
        wait();
        go_home(pid, true, false);
        let moved = (seen(hwnd), home(hwnd));
        let _ = child.kill();
        let _ = child.wait();
        assert_eq!(placed, Some(at));
        assert_eq!(from_full, (Some(at), 0));
        assert!(kept_big.width > 800);
        assert_eq!(from_big, Some(at));
        assert_eq!(moved.0, moved.1);
        assert_ne!(moved.0, Some(at));
    }

    #[test]
    fn finds_at_least_one_monitor() {
        let all = monitors();
        assert!(all.iter().any(|m| m.primary && m.bounds.width > 0));
    }
}
