//! Internet Browser: Windows glue.

use std::path::Path;

pub type HWND = isize;
type BOOL = i32;
type DWORD = u32;
type LPARAM = isize;
type WPARAM = usize;

#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct RECT { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 }
#[repr(C)]
#[derive(Default, Clone, Copy)]
pub struct POINT { pub x: i32, pub y: i32 }
#[repr(C)]
struct MSG { hwnd: isize, message: u32, wparam: usize, lparam: isize, time: u32, pt: POINT, l_private: u32 }
#[repr(C)]
struct MOUSEINPUT { dx: i32, dy: i32, mouse_data: u32, flags: u32, time: u32, extra: usize }
// INPUT with the mouse member only: MOUSEINPUT is the union's largest
// member, so the layout/size match the Win32 INPUT struct.
#[repr(C)]
struct INPUT { kind: u32, mi: MOUSEINPUT }

const GWL_EXSTYLE: i32 = -20;
const GWL_STYLE: i32 = -16;
const WS_THICKFRAME: u32 = 0x0004_0000;
const WS_EX_TOPMOST: u32 = 0x0000_0008;
const SWP_NOSIZE: u32 = 0x0001;
const SWP_NOMOVE: u32 = 0x0002;
const SWP_NOACTIVATE: u32 = 0x0010;
const SWP_NOZORDER: u32 = 0x0004;
const SWP_SHOWWINDOW: u32 = 0x0040;
const HWND_TOPMOST: isize = -1;
const HWND_NOTOPMOST: isize = -2;
const HWND_BOTTOM: isize = 1;
const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;
const SW_SHOW: i32 = 5;
const GW_HWNDNEXT: u32 = 2;
const WM_CLOSE: u32 = 0x0010;
const PM_NOREMOVE: u32 = 0x0000;
const INPUT_MOUSE: u32 = 0;
const MOUSEEVENTF_MOVE: u32 = 0x0001;
const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
const MOUSEEVENTF_WHEEL: u32 = 0x0800;
const LR_LOADFROMFILE: u32 = 0x0010;
const IMAGE_CURSOR: u32 = 2;
const SPI_SETCURSORS: u32 = 0x0057;
const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
const OCR_NORMAL: u32 = 32512;
const OCR_IBEAM: u32 = 32513;
const OCR_WAIT: u32 = 32514;
const OCR_SIZEALL: u32 = 32646;
const OCR_HAND: u32 = 32649;
const OCR_APPSTARTING: u32 = 32650;
/// Windows' other cursors a set's scheme (.crs) can give, by the name its file is written
/// under (themes.rs CURSOR_EXTRAS): busy, working in background, help, unavailable, precision,
/// alternate, the resizing ones, handwriting, location, person.
const OCR_EXTRAS: [(&str, u32); 13] = [("wait", 32514), ("appstarting", 32650), ("help", 32651), ("no", 32648), ("cross", 32515), ("uparrow", 32516),
    ("sizens", 32645), ("sizewe", 32644), ("sizenwse", 32642), ("sizenesw", 32643), ("nwpen", 32631), ("pin", 32671), ("person", 32672)];
/// The set's own for each of Windows' other cursors it gives (the others stay as they are).
fn set_extras(dir: &Path) {
    for (n, id) in OCR_EXTRAS {
        if dir.join(format!("{n}.cur")).is_file() || dir.join(format!("{n}.ani")).is_file() { set_cursor(dir, &format!("{n}.cur"), &[id]); }
    }
}

#[link(name = "user32")]
extern "system" {
    fn EnumWindows(cb: extern "system" fn(HWND, LPARAM) -> BOOL, l: LPARAM) -> BOOL;
    fn GetClassNameW(h: HWND, buf: *mut u16, max: i32) -> i32;
    fn GetWindowTextW(h: HWND, buf: *mut u16, max: i32) -> i32;
    fn IsWindowVisible(h: HWND) -> BOOL;
    fn IsWindow(h: HWND) -> BOOL;
    fn IsIconic(h: HWND) -> BOOL;
    fn IsZoomed(h: HWND) -> BOOL;
    fn GetWindowRect(h: HWND, r: *mut RECT) -> BOOL;
    fn GetWindowLongW(h: HWND, idx: i32) -> i32;
    fn SetWindowPos(h: HWND, after: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> BOOL;
    fn ShowWindow(h: HWND, cmd: i32) -> BOOL;
    fn PostMessageW(h: HWND, msg: u32, w: WPARAM, l: LPARAM) -> BOOL;
    fn GetForegroundWindow() -> HWND;
    fn GetWindow(h: HWND, cmd: u32) -> HWND;
    fn GetTopWindow(h: HWND) -> HWND;
    fn SetForegroundWindow(h: HWND) -> BOOL;
    fn BringWindowToTop(h: HWND) -> BOOL;
    fn SwitchToThisWindow(h: HWND, alt_tab: BOOL);
    fn GetWindowThreadProcessId(h: HWND, pid: *mut DWORD) -> DWORD;
    fn AttachThreadInput(attach: DWORD, to: DWORD, a: BOOL) -> BOOL;
    fn PeekMessageW(msg: *mut MSG, h: HWND, min: u32, max: u32, remove: u32) -> BOOL;
    fn GetCursorPos(p: *mut POINT) -> BOOL;
    fn SetCursorPos(x: i32, y: i32) -> BOOL;
    fn SendInput(n: u32, inputs: *const INPUT, cb: i32) -> u32;
    fn FindWindowW(class: *const u16, title: *const u16) -> HWND;
    fn LoadImageW(hinst: isize, name: *const u16, typ: u32, cx: i32, cy: i32, fu: u32) -> isize;
    fn SetSystemCursor(hcur: isize, id: u32) -> BOOL;
    fn LoadCursorFromFileW(name: *const u16) -> isize;
    fn SystemParametersInfoW(action: u32, ui: u32, pv: *mut core::ffi::c_void, winini: u32) -> BOOL;
    fn ClipCursor(r: *const RECT) -> BOOL;
    fn GetAsyncKeyState(vk: i32) -> i16;
    fn GetDpiForWindow(h: HWND) -> u32;
    fn GetSystemMetrics(index: i32) -> i32;
    fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
    fn MonitorFromWindow(h: HWND, flags: u32) -> isize;
    fn GetMonitorInfoW(m: isize, mi: *mut MONITORINFO) -> BOOL;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetCurrentThreadId() -> DWORD;
    fn OpenProcess(access: DWORD, inherit: BOOL, pid: DWORD) -> isize;
    fn QueryFullProcessImageNameW(h: isize, flags: DWORD, buf: *mut u16, size: *mut DWORD) -> BOOL;
    fn CloseHandle(h: isize) -> BOOL;
}
const PROCESS_QUERY_LIMITED_INFORMATION: DWORD = 0x1000;

fn process_path(h: HWND) -> String {
    unsafe {
        let mut pid: DWORD = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid == 0 { return String::new(); }
        let ph = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if ph == 0 { return String::new(); }
        let mut buf = [0u16; 1024];
        let mut n: DWORD = buf.len() as DWORD;
        let ok = QueryFullProcessImageNameW(ph, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(ph);
        if ok == 0 { String::new() } else { String::from_utf16_lossy(&buf[..n as usize]) }
    }
}
struct LwFinder { dir: String, out: Vec<HWND> }
extern "system" fn lw_cb(h: HWND, l: LPARAM) -> BOOL {
    unsafe {
        let f = &mut *(l as *mut LwFinder);
        if IsWindowVisible(h) != 0 && class_name(h).starts_with("MozillaWindowClass")
            && process_path(h).to_lowercase().starts_with(&f.dir) {
            f.out.push(h);
        }
    }
    1
}
/// The visible top-level windows of the LibreWolf in `dir` (the one the
/// app runs: your own Firefox / LibreWolf elsewhere isn't touched).
pub fn librewolf_windows(dir: &std::path::Path) -> Vec<HWND> {
    let d = dir.to_string_lossy().to_lowercase();
    if d.is_empty() { return Vec::new(); }
    let mut f = LwFinder { dir: d, out: Vec::new() };
    unsafe { EnumWindows(lw_cb, &mut f as *mut LwFinder as LPARAM); }
    f.out
}
pub fn title_is_xmb(h: HWND) -> bool { is_window(h) && window_text(h).starts_with("[XMB]") }
#[link(name = "dwmapi")]
extern "system" {
    fn DwmGetWindowAttribute(h: HWND, attr: u32, pv: *mut core::ffi::c_void, cb: u32) -> i32;
    fn DwmSetWindowAttribute(h: HWND, attr: u32, pv: *const core::ffi::c_void, cb: u32) -> i32;
}
/// Square corners (Windows 11 rounds them by default; the panel is square), and no coloured
/// outline (Windows 11 draws one round a window, in the accent colour when "Show accent colour on
/// title bars and window borders" is on): the XMB's window only, never Windows' settings.
fn square_corners(h: HWND) {
    let pref: u32 = 1;   // DWMWCP_DONOTROUND
    unsafe { DwmSetWindowAttribute(h, 33, &pref as *const u32 as *const core::ffi::c_void, 4); }   // DWMWA_WINDOW_CORNER_PREFERENCE
    let none: u32 = 0xFFFF_FFFE;   // DWMWA_COLOR_NONE
    let r = unsafe { DwmSetWindowAttribute(h, 34, &none as *const u32 as *const core::ffi::c_void, 4) };   // DWMWA_BORDER_COLOR
    // (Windows 10 and the first Windows 11 have no such outline to take away: refused there)
    if r != 0 { static ONCE: std::sync::Once = std::sync::Once::new(); ONCE.call_once(|| crate::log::line("INFO", "browser", &format!("the window's outline couldn't be taken away (0x{:08X}: this Windows has none to take away)", r as u32))); }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}
fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 128];
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}
fn window_text(h: HWND) -> String {
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

struct Finder { found: HWND }
extern "system" fn find_cb(h: HWND, l: LPARAM) -> BOOL {
    unsafe {
        let f = &mut *(l as *mut Finder);
        if IsWindowVisible(h) == 0 {
            return 1;
        }
        if !class_name(h).starts_with("MozillaWindowClass") {
            return 1;
        }
        if window_text(h).starts_with("[XMB]") {
            f.found = h;
            return 0;
        }
    }
    1
}

/// The LibreWolf window marked "[XMB] …" (by its bootstrap page title, then
/// by the helper's title preface).
pub fn find_xmb_window() -> HWND {
    let mut f = Finder { found: 0 };
    unsafe { EnumWindows(find_cb, &mut f as *mut Finder as LPARAM); }
    f.found
}

pub fn is_window(h: HWND) -> bool {
    h != 0 && unsafe { IsWindow(h) } != 0
}

/// Keep the window at the panel rect (compensating for the invisible
/// resize borders Windows adds around it), restored, visible and topmost.
pub fn enforce(h: HWND, rect: (i32, i32, i32, i32), hidden: bool, behind: bool) {
    unsafe {
        if hidden {
            if IsWindowVisible(h) != 0 {
                ShowWindow(h, SW_HIDE);
            }
            return;
        }
        square_corners(h);
        if IsIconic(h) != 0 || IsZoomed(h) != 0 || IsWindowVisible(h) == 0 {
            ShowWindow(h, SW_SHOWNOACTIVATE);
        }
        let mut wr = RECT::default();
        if GetWindowRect(h, &mut wr) == 0 {
            return;
        }
        let mut er = RECT::default();
        let ok = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut er as *mut RECT as *mut core::ffi::c_void, std::mem::size_of::<RECT>() as u32) == 0;
        let sane = |v: i32| if (0..=24).contains(&v) { v } else { 0 };
        let (ml, mt, mr, mb) = if ok {
            (sane(er.left - wr.left), sane(er.top - wr.top), sane(wr.right - er.right), sane(wr.bottom - er.bottom))
        } else {
            (0, 0, 0, 0)
        };
        let (x, y, w, hh) = rect;
        let (tx, ty, tw, th) = (x - ml, y - mt, w + ml + mr, hh + mt + mb);
        // LibreWolf's own full screen (F11 / a video's button): it drops the
        // window's frame and covers the monitor; left as it is (the app
        // hears about it from the helper a moment later)
        let thick = (GetWindowLongW(h, GWL_STYLE) as u32) & WS_THICKFRAME != 0;
        if !thick && !behind {
            let (mx, my, mw, mh) = monitor_rect(h);
            if mw > 0 && wr.left == mx && wr.top == my && wr.right - wr.left == mw && wr.bottom - wr.top == mh {
                let topmost = (GetWindowLongW(h, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST != 0;
                if !topmost { SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
                return;
            }
        }
        if behind {
            // in place, but under every other window (the app covers it)
            SetWindowPos(h, HWND_BOTTOM, tx, ty, tw, th, SWP_NOACTIVATE | SWP_SHOWWINDOW);
            return;
        }
        let topmost = (GetWindowLongW(h, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST != 0;
        let off = wr.left != tx || wr.top != ty || wr.right - wr.left != tw || wr.bottom - wr.top != th;
        if off || !topmost {
            SetWindowPos(h, HWND_TOPMOST, tx, ty, tw, th, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        }
    }
}

pub fn keep_topmost(h: HWND) {
    unsafe {
        if (GetWindowLongW(h, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST == 0 {
            SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}
/// Is the page area of the window exactly at `rect`?
pub fn at_rect(h: HWND, rect: (i32, i32, i32, i32)) -> bool {
    unsafe {
        let mut er = RECT::default();
        let ok = DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut er as *mut RECT as *mut core::ffi::c_void, std::mem::size_of::<RECT>() as u32) == 0;
        if !ok && GetWindowRect(h, &mut er) == 0 { return false; }
        let (x, y, w, hh) = rect;
        (er.left - x).abs() <= 2 && (er.top - y).abs() <= 2
            && (er.right - (x + w)).abs() <= 2 && (er.bottom - (y + hh)).abs() <= 2
    }
}

#[repr(C)]
struct MONITORINFO { cb: u32, monitor: RECT, work: RECT, flags: u32 }
/// The whole monitor the window is on (physical px).
pub fn monitor_rect(h: HWND) -> (i32, i32, i32, i32) {
    unsafe {
        let m = MonitorFromWindow(h, 2);   // MONITOR_DEFAULTTONEAREST
        let mut mi = MONITORINFO { cb: std::mem::size_of::<MONITORINFO>() as u32,
                                   monitor: RECT::default(), work: RECT::default(), flags: 0 };
        if m == 0 || GetMonitorInfoW(m, &mut mi) == 0 { return (0, 0, 0, 0); }
        let r = mi.monitor;
        (r.left, r.top, r.right - r.left, r.bottom - r.top)
    }
}

/// Is this virtual key held right now (works whichever window has focus)?
pub fn key_down(vk: i32) -> bool {
    (unsafe { GetAsyncKeyState(vk) } as u16) & 0x8000 != 0
}

/// Display scale of the window (1.0 = 96 dpi).
pub fn dpi_scale(h: HWND) -> f32 {
    let d = unsafe { GetDpiForWindow(h) };
    if d == 0 { 1.0 } else { d as f32 / 96.0 }
}

/// Confine the pointer to the page, a little inside the window edges.
/// LibreWolf answers its own resize hit-test along the window border (it
/// ignores the window styles), so keeping the pointer off that strip is
/// what makes the window impossible to stretch or drag. Windows drops the
/// clip on focus changes, so the watchdog re-applies it every tick.
pub fn clip_to(h: HWND, rect: (i32, i32, i32, i32)) {
    let (x, y, w, hh) = rect;
    if w <= 40 || hh <= 40 { return; }
    let s = dpi_scale(h);
    let side = (4.0 * s).ceil() as i32;
    let top = (10.0 * s).ceil() as i32;
    let r = RECT { left: x + side, top: y + top, right: x + w - side, bottom: y + hh - side };
    unsafe { ClipCursor(&r); }
}
/// The pointer kept inside (x, y, w, h) exactly (a window with no title bar or edges: the sign-in's).
pub fn clip_exact(rect: (i32, i32, i32, i32)) {
    let (x, y, w, hh) = rect;
    if w <= 40 || hh <= 40 { return; }
    let r = RECT { left: x, top: y, right: x + w, bottom: y + hh };
    unsafe { ClipCursor(&r); }
}
pub fn unclip() {
    unsafe { ClipCursor(std::ptr::null()); }
}

pub fn close_window(h: HWND) {
    unsafe {
        SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        PostMessageW(h, WM_CLOSE, 0, 0);
    }
}

pub fn hide(h: HWND) {
    unsafe { ShowWindow(h, SW_HIDE); }
}
pub fn show(h: HWND) {
    unsafe {
        ShowWindow(h, SW_SHOWNOACTIVATE);
        SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

/// Bring a window to the front even when our process isn't the foreground
/// one (input from a controller doesn't count as user input for Windows).
pub fn force_foreground(h: HWND) {
    if h == 0 {
        return;
    }
    unsafe {
        if GetForegroundWindow() == h {
            return;
        }
        let mut msg: MSG = std::mem::zeroed();
        PeekMessageW(&mut msg, 0, 0, 0, PM_NOREMOVE); // make sure this thread has a queue
        let fg = GetForegroundWindow();
        let me = GetCurrentThreadId();
        let fg_tid = if fg != 0 { GetWindowThreadProcessId(fg, std::ptr::null_mut()) } else { 0 };
        let attached = fg_tid != 0 && fg_tid != me && AttachThreadInput(me, fg_tid, 1) != 0;
        BringWindowToTop(h);
        SetForegroundWindow(h);
        if attached {
            AttachThreadInput(me, fg_tid, 0);
        }
        if GetForegroundWindow() != h {
            SwitchToThisWindow(h, 1);
        }
    }
}

fn send_mouse(flags: u32, data: u32) {
    let inp = INPUT { kind: INPUT_MOUSE, mi: MOUSEINPUT { dx: 0, dy: 0, mouse_data: data, flags, time: 0, extra: 0 } };
    unsafe { SendInput(1, &inp, std::mem::size_of::<INPUT>() as i32); }
}
/// A one-pixel move there and back, as a real mouse would make: Windows
/// shows a pointer it had hidden (it stays hidden for moves made by
/// SetCursorPos alone until a mouse moves, so with only a controller it
/// would never show) and the window under it sets its cursor shape.
pub fn wake_pointer() {
    for dx in [1, -1] {
        let inp = INPUT { kind: INPUT_MOUSE, mi: MOUSEINPUT { dx, dy: 0, mouse_data: 0, flags: MOUSEEVENTF_MOVE, time: 0, extra: 0 } };
        unsafe { SendInput(1, &inp, std::mem::size_of::<INPUT>() as i32); }
    }
}
/// A window of this app's own (a file / folder window) that's in front.
pub fn own_dialog() -> HWND {
    let h = foreground();
    if h == 0 { return 0; }
    let mut pid: DWORD = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid); }
    if pid != std::process::id() { return 0; }
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), 64) };
    if n <= 0 { return 0; }
    // (#32770: the Windows dialog class the file / folder windows use)
    if String::from_utf16_lossy(&buf[..n as usize]) == "#32770" { h } else { 0 }
}
/// Put a window in the middle of the area (x, y, w, h), its size kept.
pub fn center_window(h: HWND, area: (i32, i32, i32, i32)) {
    let mut r = RECT::default();
    if h == 0 || unsafe { GetWindowRect(h, &mut r) } == 0 { return; }
    let (ww, wh) = (r.right - r.left, r.bottom - r.top);
    let (x, y, w, hh) = area;
    if ww <= 0 || wh <= 0 || w <= 0 || hh <= 0 { return; }
    let nx = x + (w - ww).max(0) / 2;
    let ny = y + (hh - wh).max(0) / 2;
    unsafe { SetWindowPos(h, 0, nx, ny, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
}
/// A window's rectangle as (x, y, w, h).
pub fn window_area(h: HWND) -> Option<(i32, i32, i32, i32)> {
    let mut r = RECT::default();
    (h != 0 && unsafe { GetWindowRect(h, &mut r) } != 0 && r.right > r.left).then(|| (r.left, r.top, r.right - r.left, r.bottom - r.top))
}

/// Move the real pointer by (dx, dy), clamped inside the panel.
pub fn move_cursor(dx: i32, dy: i32, rect: (i32, i32, i32, i32)) {
    let (x, y, w, h) = rect;
    if w <= 0 || h <= 0 {
        return;
    }
    unsafe {
        let mut p = POINT::default();
        GetCursorPos(&mut p);
        let nx = (p.x + dx).clamp(x, x + w - 1);
        let ny = (p.y + dy).clamp(y, y + h - 1);
        SetCursorPos(nx, ny);
    }
    // a zero-distance move so the page gets a mouse-move (hover, cursor shape)
    send_mouse(MOUSEEVENTF_MOVE, 0);
}

#[repr(C)]
struct CURSORINFO { cb: u32, flags: u32, hcursor: isize, pt: POINT }
#[link(name = "user32")]
extern "system" { fn GetCursorInfo(ci: *mut CURSORINFO) -> BOOL; }
fn cursor_info() -> Option<CURSORINFO> {
    let mut ci = CURSORINFO { cb: std::mem::size_of::<CURSORINFO>() as u32, flags: 0, hcursor: 0, pt: POINT::default() };
    (unsafe { GetCursorInfo(&mut ci) } != 0).then_some(ci)
}
/// Is no pointer shown right now (hidden, held back by Windows after a touch
/// or pen, or the window under it showing none)?
pub fn pointer_hidden() -> bool {
    // (CURSOR_SHOWING 1, CURSOR_SUPPRESSED 2)
    cursor_info().map(|c| c.flags & 1 == 0 || c.flags & 2 != 0 || c.hcursor == 0).unwrap_or(false)
}
/// The pointer as Windows has it, for the log.
pub fn pointer_state() -> String {
    match cursor_info() {
        Some(c) => format!("{}{}", if c.flags & 2 != 0 { "held back by Windows" } else if c.flags & 1 == 0 { "hidden by Windows" } else { "shown" },
            if c.hcursor == 0 { ", no pointer picture" } else { "" }),
        None => "unknown".into(),
    }
}
/// Take the pointer just outside the window (x, y, w, h) and back where it
/// was, each with a small move, as a real mouse leaving and coming back in.
/// false when there's no room outside it (the window fills the screen).
pub fn reenter_pointer(h: HWND, rect: (i32, i32, i32, i32)) -> bool {
    let (x, y, w, hh) = rect;
    let (sx, sy, sw, sh) = monitor_rect(h);
    let mid = y + hh / 2;
    let out = if x - 3 >= sx { (x - 3, mid) } else if x + w + 2 < sx + sw { (x + w + 2, mid) }
        else if y - 3 >= sy { (x + w / 2, y - 3) } else if y + hh + 2 < sy + sh { (x + w / 2, y + hh + 2) } else { return false };
    let mut p = POINT::default();
    unsafe { GetCursorPos(&mut p); }
    unclip();
    unsafe { SetCursorPos(out.0, out.1); }
    wake_pointer();
    std::thread::sleep(std::time::Duration::from_millis(40));
    unsafe { SetCursorPos(p.x, p.y); }
    wake_pointer();
    true
}

pub fn center_cursor(rect: (i32, i32, i32, i32)) {
    let (x, y, w, h) = rect;
    unsafe { SetCursorPos(x + w / 2, y + h / 2); }
    wake_pointer();
}

pub fn wheel(notches: i32) {
    send_mouse(MOUSEEVENTF_WHEEL, (notches * 120) as u32);
}
/// Scroll by raw wheel units (120 = one notch; + = up), for smooth scrolling.
/// A pointer hidden while scrolling (a video's own, in full screen too,
/// which only comes back on a move) gets a small move, as a mouse would
/// make, so it shows again (at most every 0.4 s).
pub fn wheel_raw(units: i32) {
    send_mouse(MOUSEEVENTF_WHEEL, units as u32);
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    if pointer_hidden() {
        let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if l.map(|t| t.elapsed() >= std::time::Duration::from_millis(400)).unwrap_or(true) { *l = Some(std::time::Instant::now()); wake_pointer(); }
    }
}

pub fn mouse_button(down: bool) {
    send_mouse(if down { MOUSEEVENTF_LEFTDOWN } else { MOUSEEVENTF_LEFTUP }, 0);
}
pub fn mouse_right(down: bool) {
    send_mouse(if down { MOUSEEVENTF_RIGHTDOWN } else { MOUSEEVENTF_RIGHTUP }, 0);
}

// ---- system cursors + taskbar while browsing ---------------------------
fn set_cursor(dir: &Path, file: &str, ids: &[u32]) {
    // (a cursor set's animated one, "arrow.ani", in place of "arrow.cur": loaded as an animated cursor)
    let ani = dir.join(Path::new(file).with_extension("ani"));
    let is_ani = ani.is_file();
    let w = wide(&(if is_ani { ani } else { dir.join(file) }).to_string_lossy());
    for &id in ids {
        // SetSystemCursor takes ownership, so load a fresh handle per id
        let h = unsafe { if is_ani { LoadCursorFromFileW(w.as_ptr()) } else { LoadImageW(0, w.as_ptr(), IMAGE_CURSOR, 0, 0, LR_LOADFROMFILE) } };
        if h != 0 {
            unsafe { SetSystemCursor(h, id); }
        }
    }
}

fn taskbars(show: bool) { taskbars_cmd(if show { SW_SHOW } else { SW_HIDE }); }
fn taskbars_cmd(cmd: i32) {
    for class in ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"] {
        let c = wide(class);
        let h = unsafe { FindWindowW(c.as_ptr(), std::ptr::null()) };
        if h != 0 {
            unsafe { ShowWindow(h, cmd); }
        }
    }
}

/// The browser's cursors in place now: "normal", "click" or "grab" (see cursor_mode), and since
/// when the button has been up while one of the pressed ones is (see keep_cursors).
static MODE: std::sync::Mutex<(String, Option<std::time::Instant>, Option<bool>, Vec<std::time::Instant>)> =
    std::sync::Mutex::new((String::new(), None, None, Vec::new()));

/// Press / drag cursors: swap the XMB click (short finger) or fist in
/// for the arrow, link and text cursors until the button is released.
pub fn cursor_mode(cursor_dir: &Path, mode: &str) {
    { let mut m = MODE.lock().unwrap_or_else(|e| e.into_inner()); m.0 = mode.to_string(); m.1 = None; }
    match mode {
        "click" => set_cursor(cursor_dir, "click.cur", &[OCR_HAND, OCR_NORMAL]),
        "grab" => set_cursor(cursor_dir, "grab.cur", &[OCR_NORMAL, OCR_HAND, OCR_IBEAM, OCR_SIZEALL]),
        _ => {
            set_cursor(cursor_dir, "arrow.cur", &[OCR_NORMAL]);
            set_cursor(cursor_dir, "pen.cur", &[OCR_IBEAM]);
            set_cursor(cursor_dir, "finger.cur", &[OCR_HAND]);
            set_cursor(cursor_dir, "hand.cur", &[OCR_SIZEALL]);
        }
    }
}
/// `hide_taskbar`: MaXMB in full screen (the taskbar would show over it while LibreWolf is in front);
/// in a window it's left as it is.
pub fn begin_browser_ui(cursor_dir: &Path, hide_taskbar: bool) {
    TASKBAR_HIDDEN.store(hide_taskbar, std::sync::atomic::Ordering::SeqCst);
    if hide_taskbar { taskbars(false); }
    browser_cursors(cursor_dir);
    *MODE.lock().unwrap_or_else(|e| e.into_inner()) = ("normal".into(), None, None, Vec::new());
}
/// The browser's cursors, all of them: the arrow (busy ones too), text, link and move, and the
/// set's own for Windows' other cursors it gives.
fn browser_cursors(cursor_dir: &Path) {
    set_cursor(cursor_dir, "arrow.cur", &[OCR_NORMAL, OCR_WAIT, OCR_APPSTARTING]);
    set_cursor(cursor_dir, "pen.cur", &[OCR_IBEAM]);
    set_cursor(cursor_dir, "finger.cur", &[OCR_HAND]);
    set_cursor(cursor_dir, "hand.cur", &[OCR_SIZEALL]);
    set_extras(cursor_dir);
}
/// The browser's cursors kept as they should be, a few times a second while it's up:
/// * a press's or a drag's cursor ("click", "grab") with the button up for a moment: back to the
///   normal ones. The page tells when the button comes up, but it can't when the press ends
///   somewhere else (the page left for the next one, full screen entered or left, another frame,
///   the window covered meanwhile): the link's short finger stood in for the arrow, the fist for
///   the arrow, link and text, for the rest of the session.
/// * full screen entered or left (LibreWolf's own, or the app's): Windows may put its own
///   cursors back as the window changes (the original arrow for the rest of the session): the
///   browser's put in again, at once and a moment later.
pub fn keep_cursors(cursor_dir: &Path, full: bool) {
    use std::time::{Duration, Instant};
    let mut m = MODE.lock().unwrap_or_else(|e| e.into_inner());
    if m.0.is_empty() { return; }
    let now = Instant::now();
    // (full screen changed: put in again now, after 0.4 s and after 1.5 s)
    if m.2.is_some_and(|was| was != full) {
        crate::log::line("INFO", "browser", &format!("full screen {}: the browser's cursors put in again (Windows may have put its own back)", if full { "entered" } else { "left" }));
        m.3 = vec![now, now + Duration::from_millis(400), now + Duration::from_millis(1500)];
    }
    m.2 = Some(full);
    if m.3.first().is_some_and(|t| *t <= now) {
        m.3.retain(|t| *t > now);
        let mode = m.0.clone();
        drop(m);
        browser_cursors(cursor_dir);
        if mode != "normal" { cursor_mode(cursor_dir, &mode); }
        m = MODE.lock().unwrap_or_else(|e| e.into_inner());
    }
    if m.0 == "normal" { m.1 = None; return; }
    if key_down(0x01) { m.1 = None; return; }   // VK_LBUTTON: still pressed
    let since = *m.1.get_or_insert(now);
    if now.duration_since(since) >= Duration::from_millis(300) {
        let was = m.0.clone();
        drop(m);
        crate::log::line("INFO", "browser", &format!("the {was} cursor stayed with the button up (its release wasn't told by the page): back to the normal cursors"));
        cursor_mode(cursor_dir, "normal");
    }
}

/// File / folder pickers: the XMB cursors, the taskbar left alone.
pub fn begin_picker_ui(cursor_dir: &Path) {
    set_cursor(cursor_dir, "arrow.cur", &[OCR_NORMAL, OCR_WAIT, OCR_APPSTARTING]);
    set_cursor(cursor_dir, "pen.cur", &[OCR_IBEAM]);
    set_cursor(cursor_dir, "finger.cur", &[OCR_HAND]);
    set_cursor(cursor_dir, "hand.cur", &[OCR_SIZEALL]);
    set_extras(cursor_dir);
}
pub fn end_picker_ui() {
    unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, std::ptr::null_mut(), 0); }
}
/// The whole desktop (every monitor) as (x, y, w, h).
pub fn screen_rect() -> (i32, i32, i32, i32) {
    unsafe { (GetSystemMetrics(76), GetSystemMetrics(77), GetSystemMetrics(78), GetSystemMetrics(79)) }
}
pub fn foreground() -> HWND {
    unsafe { GetForegroundWindow() }
}
/// Put the pointer in the middle of the foreground window (the dialog).
/// Maximize the window, or restore it if it already is.
pub fn toggle_maximize(h: HWND) {
    if h == 0 { return; }
    unsafe { ShowWindow(h, if IsZoomed(h) != 0 { 9 } else { 3 }); }   // SW_RESTORE / SW_MAXIMIZE
}
pub fn center_on_foreground() {
    let h = foreground();
    let mut r = RECT::default();
    if h != 0 && unsafe { GetWindowRect(h, &mut r) } != 0 && r.right > r.left && r.bottom > r.top {
        center_cursor((r.left, r.top, r.right - r.left, r.bottom - r.top));
    } else {
        center_cursor(screen_rect());
    }
}
/// Hold the keys in order, then release them in reverse (a shortcut).
pub fn key_combo(vks: &[u8]) {
    unsafe {
        for &vk in vks { keybd_event(vk, 0, 0, 0); }
        for &vk in vks.iter().rev() { keybd_event(vk, 0, 0x0002, 0); }
    }
}
// A keyboard INPUT: KEYBDINPUT in the union, padded to the Win32 INPUT's size (the mouse member's).
#[repr(C)]
struct KEYBDINPUT { vk: u16, scan: u16, flags: u32, time: u32, extra: usize }
#[repr(C)]
struct KINPUT { kind: u32, ki: KEYBDINPUT, _pad: u64 }
const _: () = assert!(std::mem::size_of::<KINPUT>() == std::mem::size_of::<INPUT>());
/// Text typed into window `h` as a keyboard types it (each character a key press Windows makes,
/// KEYEVENTF_UNICODE): the page gets ordinary typing. Only while `h` is the window in front -- checked
/// before every character --, so nothing typed ever goes to another window; false: stopped there.
pub fn type_text_into(h: HWND, text: &str) -> bool {
    const INPUT_KEYBOARD: u32 = 1;
    const KEYEVENTF_KEYUP: u32 = 0x0002;
    const KEYEVENTF_UNICODE: u32 = 0x0004;
    for u in text.encode_utf16() {
        if h == 0 || foreground() != h { return false; }
        let k = |flags: u32| KINPUT { kind: INPUT_KEYBOARD, ki: KEYBDINPUT { vk: 0, scan: u, flags, time: 0, extra: 0 }, _pad: 0 };
        let both = [k(KEYEVENTF_UNICODE), k(KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)];
        unsafe { SendInput(2, both.as_ptr() as *const INPUT, std::mem::size_of::<INPUT>() as i32); }
        std::thread::sleep(std::time::Duration::from_millis(3));
    }
    true
}
/// Press and release one key.
pub fn key_tap(vk: u8) {
    unsafe {
        keybd_event(vk, 0, 0, 0);
        keybd_event(vk, 0, 0x0002, 0);   // KEYEVENTF_KEYUP
    }
}

/// The taskbar hidden for this browser session (MaXMB in full screen).
static TASKBAR_HIDDEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn taskbar_hidden() -> bool { TASKBAR_HIDDEN.load(std::sync::atomic::Ordering::SeqCst) }
/// The process a window is of (0: none).
pub fn window_pid(h: HWND) -> u32 {
    if h == 0 { return 0; }
    let mut pid: DWORD = 0;
    unsafe { GetWindowThreadProcessId(h, &mut pid); }
    pid
}
/// A window's program's file name ("" not known), for the log.
pub fn program_name(h: HWND) -> String {
    let p = process_path(h);
    Path::new(&p).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}
/// Another program in front: the pointer let go, the browser's window no longer kept above the
/// others (put right behind the one in front, so it doesn't cover it), Windows' own cursors back and
/// the taskbar shown (if it was hidden).
pub fn let_go(h: HWND, fg: HWND) {
    unclip();
    *MODE.lock().unwrap_or_else(|e| e.into_inner()) = (String::new(), None, None, Vec::new());
    unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, std::ptr::null_mut(), 0); }
    // (shown without being made the active window: SW_SHOW would take the front from that program --
    // found testing it --)
    if TASKBAR_HIDDEN.load(std::sync::atomic::Ordering::SeqCst) { taskbars_cmd(8); }   // SW_SHOWNA
    unsafe {
        SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        // (one in front kept above everything itself: the browser is already under it)
        if fg != 0 && fg != h && (GetWindowLongW(fg, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST == 0 {
            SetWindowPos(h, fg, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}
/// While another program is in front: the browser kept under it (put back under if it came above it,
/// as it can after having been kept on top -- found testing it --). Not under one kept on top itself
/// (it's above the browser already).
pub fn keep_behind(h: HWND, fg: HWND) {
    unsafe {
        if fg == 0 || fg == h || (GetWindowLongW(fg, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST != 0 { return; }
        if (GetWindowLongW(h, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST != 0 {
            SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        // (above it: it's found going down from the browser)
        let mut w = GetWindow(h, GW_HWNDNEXT);
        while w != 0 && w != fg { w = GetWindow(w, GW_HWNDNEXT); }
        if w == fg { SetWindowPos(h, fg, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
    }
}
/// MaXMB's window put above every other program's (not made the active window; under the browser,
/// which is kept above all): coming back to the browser, MaXMB around it again, not the program
/// that was in front -- the browser alone is brought up by Windows -- (found by Maxi, tested).
/// Windows lets a program not in front raise its own window only with the right to take the front,
/// and MaXMB hasn't it then (the browser is in front: why changes-112's raise alone did nothing on
/// Maxi's PC): the other programs' windows still over MaXMB's are put behind it instead -- lowering
/// another's window needs no such right --, in their order. Not one kept on top itself, the
/// browser's or MaXMB's own, a hidden or minimized one, or one not over MaXMB's window.
/// (MaXMB's window above them all: true; the ones put behind it: their programs' names.)
pub fn raise_app(app_h: HWND, browser: HWND) -> (bool, Vec<String>) {
    if app_h == 0 { return (false, Vec::new()); }
    unsafe { SetWindowPos(app_h, 0, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }   // HWND_TOP
    let (own, bpid) = (std::process::id(), window_pid(browser));
    let over = windows_over(app_h, own, bpid);
    let mut names = Vec::new();
    let mut after = app_h;
    for w in &over {
        unsafe { SetWindowPos(*w, after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        let n = program_name(*w);
        if !n.is_empty() && !names.contains(&n) { names.push(n); }
        after = *w;
    }
    (windows_over(app_h, own, bpid).is_empty(), names)
}
/// Other programs' windows over MaXMB's (from the top down): shown, not minimized, not kept on top,
/// not the browser's or MaXMB's, overlapping MaXMB's window.
fn windows_over(app_h: HWND, own: u32, bpid: u32) -> Vec<HWND> {
    let mut out = Vec::new();
    unsafe {
        let mut ar = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(app_h, &mut ar) == 0 { return out; }
        let mut w = GetTopWindow(0);
        while w != 0 && w != app_h {
            let pid = window_pid(w);
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            if IsWindowVisible(w) != 0 && IsIconic(w) == 0 && (GetWindowLongW(w, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST == 0
                && pid != own && pid != bpid && GetWindowRect(w, &mut r) != 0
                && r.left < ar.right && ar.left < r.right && r.top < ar.bottom && ar.top < r.bottom {
                out.push(w);
            }
            w = GetWindow(w, GW_HWNDNEXT);
        }
        // (MaXMB's window not met going down: none known over it)
        if w != app_h { out.clear(); }
    }
    out
}
/// The browser or MaXMB in front again: the browser's cursors and the hidden taskbar as they were
/// (its window kept above the others and the pointer on the page again by the watchdog).
pub fn take_back(cursor_dir: &Path) {
    if TASKBAR_HIDDEN.load(std::sync::atomic::Ordering::SeqCst) { taskbars(false); }
    browser_cursors(cursor_dir);
    *MODE.lock().unwrap_or_else(|e| e.into_inner()) = ("normal".into(), None, None, Vec::new());
}

/// A sign-in window (browser/signin.rs), another program in front: Windows' own cursors back, the
/// window no longer kept above the others (put right behind the one in front, as the browser's: see
/// let_go). The browser's own state (its cursors' mode, the taskbar) isn't touched.
pub fn signin_let_go(h: HWND, fg: HWND) {
    unsafe {
        SystemParametersInfoW(SPI_SETCURSORS, 0, std::ptr::null_mut(), 0);
        SetWindowPos(h, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        if fg != 0 && fg != h && (GetWindowLongW(fg, GWL_EXSTYLE) as u32) & WS_EX_TOPMOST == 0 {
            SetWindowPos(h, fg, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}
/// A sign-in window, MaXMB or itself in front again: MaXMB's cursors, and the window kept above the
/// others again (not made the active window here).
pub fn signin_take_back(h: HWND, cursor_dir: &Path) {
    begin_picker_ui(cursor_dir);
    unsafe { SetWindowPos(h, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
}
pub fn is_visible(h: HWND) -> bool { h != 0 && unsafe { IsWindowVisible(h) } != 0 }

pub fn end_browser_ui() {
    TASKBAR_HIDDEN.store(false, std::sync::atomic::Ordering::SeqCst);
    MODE.lock().unwrap_or_else(|e| e.into_inner()).0.clear();
    unclip();
    unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, std::ptr::null_mut(), 0); }
    taskbars(true);
}
