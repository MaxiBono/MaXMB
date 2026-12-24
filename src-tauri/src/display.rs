//! Display Settings > Resolution in full screen: the screen itself set to the resolution chosen
//! (Windows' display mode, as games in exclusive full screen do), so the whole system is drawn at
//! it -- a webview always draws at its window's own pixels, so there's no other way.
//!
//! The change is a temporary one (CDS_FULLSCREEN): Windows' own resolution comes back when the
//! system leaves full screen, the window loses the focus (Alt+Tab, a game started, the Internet
//! Browser in front) or is closed, Native is chosen -- and, by Windows itself, when the system's
//! process ends, a crash included. Back in the window, in full screen, it's set again.
//!
//! Only a resolution the screen (or the graphics driver: NVIDIA DSR, AMD VSR above the screen's
//! own) offers can be set; another isn't, and the page draws as before (only the wave and a PS3
//! theme's background at it).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, Manager};

/// The resolution wanted in full screen (None: Windows' own).
static WANT: Mutex<Option<(u32, u32)>> = Mutex::new(None);
/// The screen set to another resolution: its device (\\.\DISPLAYn) and that resolution.
static SET: Mutex<Option<(String, u32, u32)>> = Mutex::new(None);
static FOCUSED: AtomicBool = AtomicBool::new(true);
/// One change at a time (the page's and the focus's can come together).
static BUSY: Mutex<()> = Mutex::new(());
/// When the screen was last changed here: the focus lost in the 2 s after (the screen changing, the
/// window fitted again) isn't the window being left.
static CHANGED_AT: Mutex<Option<std::time::Instant>> = Mutex::new(None);
fn changed_now() { *CHANGED_AT.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now()); }

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    /// the screen is at the resolution wanted (set to it, or already its own)
    pub at: bool,
    /// the screen (or its driver) offers it
    pub offered: bool,
}

/// The page's Resolution: `width` x `height` in full screen (0 x 0: Native, or windowed).
#[tauri::command(async)]
pub fn set_display_resolution(app: AppHandle, width: u32, height: u32) -> Answer {
    *WANT.lock().unwrap_or_else(|e| e.into_inner()) = (width > 0 && height > 0).then_some((width, height));
    sync(&app)
}

/// The window got / lost the focus: the resolution set again / Windows' own put back (the loss a
/// moment later, if it's still out of focus: not for the focus passing between the window and
/// its page).
pub fn focused(app: &AppHandle, on: bool) {
    FOCUSED.store(on, Ordering::SeqCst);
    let app = app.clone();
    // (on a thread of its own: a change of resolution takes the screen a moment)
    if on { std::thread::spawn(move || { sync(&app); }); return; }
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(400));
        let since = CHANGED_AT.lock().unwrap_or_else(|e| e.into_inner()).map(|t| t.elapsed());
        if let Some(s) = since.filter(|s| *s < std::time::Duration::from_secs(2)) { std::thread::sleep(std::time::Duration::from_secs(2) - s); }
        if !FOCUSED.load(Ordering::SeqCst) { restore(&app, "the window lost the focus"); }
    });
}

/// Windows' own resolution back (closing, leaving full screen…). `why`: for the log.
pub fn restore(app: &AppHandle, why: &str) {
    let _g = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    put_back(app, why);
}
fn put_back(app: &AppHandle, why: &str) {
    let Some((dev, w, h)) = SET.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
    let r = win::reset(&dev);
    changed_now();
    crate::log::line(if r == 0 { "INFO" } else { "WARN" }, "display", &format!("{dev}: Windows' own resolution put back from {w}x{h} ({why}){}", if r == 0 { String::new() } else { format!(": failed ({r})") }));
    refit(app);
}

/// The system closing: Windows' own resolution back (the window not fitted again).
pub fn on_exit() {
    let _g = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((dev, w, h)) = SET.lock().unwrap_or_else(|e| e.into_inner()).take() {
        let r = win::reset(&dev);
        crate::log::line("INFO", "display", &format!("{dev}: Windows' own resolution put back from {w}x{h} (closing){}", if r == 0 { String::new() } else { format!(": failed ({r})") }));
    }
}

/// What's wanted, for the window as it is: set, or put back.
fn sync(app: &AppHandle) -> Answer {
    let _g = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    let want = *WANT.lock().unwrap_or_else(|e| e.into_inner());
    let Some(win) = app.get_webview_window("main") else { return Answer { at: false, offered: false } };
    let fs = win.is_fullscreen().unwrap_or(false);
    let Some((w, h)) = want.filter(|_| fs) else {
        put_back(app, if want.is_some() { "not in full screen" } else { "Native" });
        return Answer { at: want.is_none(), offered: true };
    };
    let Some(dev) = win.current_monitor().ok().flatten().and_then(|m| m.name().cloned()) else { return Answer { at: false, offered: false } };
    let offered = win::modes(&dev).contains(&(w, h));
    if !FOCUSED.load(Ordering::SeqCst) { return Answer { at: false, offered }; }
    {
        let set = SET.lock().unwrap_or_else(|e| e.into_inner());
        if set.as_ref().is_some_and(|(d, sw, sh)| *d == dev && (*sw, *sh) == (w, h)) { return Answer { at: true, offered }; }
    }
    // (another resolution set before: Windows' own first)
    put_back(app, "another resolution chosen");
    if win::current(&dev) == Some((w, h)) { return Answer { at: true, offered }; }
    if !offered {
        crate::log::line("INFO", "display", &format!("{dev}: {w}x{h} isn't offered by the screen or its driver (offered: {}): drawn at its own", win::modes(&dev).iter().map(|(a, b)| format!("{a}x{b}")).collect::<Vec<_>>().join(", ")));
        return Answer { at: false, offered };
    }
    let r = win::set(&dev, w, h);
    changed_now();
    if r != 0 {
        crate::log::line("WARN", "display", &format!("{dev}: couldn't be set to {w}x{h} ({r}): drawn at its own"));
        return Answer { at: false, offered };
    }
    crate::log::line("INFO", "display", &format!("{dev}: set to {w}x{h} for full screen (Display Settings > Resolution)"));
    *SET.lock().unwrap_or_else(|e| e.into_inner()) = Some((dev, w, h));
    refit(app);
    Answer { at: true, offered }
}

/// The full-screen window fitted to the screen's new size.
fn refit(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        if w.is_fullscreen().unwrap_or(false) { let _ = w.set_fullscreen(false); let _ = w.set_fullscreen(true); }
    }
}

#[cfg(windows)]
#[allow(non_snake_case, clippy::upper_case_acronyms)]
mod win {
    use std::ffi::c_void;
    #[repr(C)]
    struct DEVMODEW {
        dmDeviceName: [u16; 32], dmSpecVersion: u16, dmDriverVersion: u16, dmSize: u16, dmDriverExtra: u16,
        dmFields: u32, dmPositionX: i32, dmPositionY: i32, dmDisplayOrientation: u32, dmDisplayFixedOutput: u32,
        dmColor: i16, dmDuplex: i16, dmYResolution: i16, dmTTOption: i16, dmCollate: i16,
        dmFormName: [u16; 32], dmLogPixels: u16, dmBitsPerPel: u32, dmPelsWidth: u32, dmPelsHeight: u32,
        dmDisplayFlags: u32, dmDisplayFrequency: u32, dmICMMethod: u32, dmICMIntent: u32, dmMediaType: u32,
        dmDitherType: u32, dmReserved1: u32, dmReserved2: u32, dmPanningWidth: u32, dmPanningHeight: u32,
    }
    const _: () = assert!(std::mem::size_of::<DEVMODEW>() == 220);
    #[link(name = "user32")]
    extern "system" {
        fn EnumDisplaySettingsExW(dev: *const u16, mode: u32, dm: *mut DEVMODEW, flags: u32) -> i32;
        fn ChangeDisplaySettingsExW(dev: *const u16, dm: *const DEVMODEW, hwnd: *mut c_void, flags: u32, param: *mut c_void) -> i32;
    }
    const ENUM_CURRENT_SETTINGS: u32 = 0xFFFF_FFFF;
    const CDS_FULLSCREEN: u32 = 0x4;
    const DM_BITSPERPEL: u32 = 0x40000;
    const DM_PELSWIDTH: u32 = 0x80000;
    const DM_PELSHEIGHT: u32 = 0x100000;
    const DM_DISPLAYFREQUENCY: u32 = 0x400000;

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(std::iter::once(0)).collect() }
    fn blank() -> DEVMODEW {
        // SAFETY: plain integers and arrays; all zero is a valid DEVMODEW
        let mut d: DEVMODEW = unsafe { std::mem::zeroed() };
        d.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        d
    }
    fn each(dev: &str) -> Vec<DEVMODEW> {
        let name = wide(dev);
        let mut out = Vec::new();
        for i in 0..4096u32 {
            let mut d = blank();
            if unsafe { EnumDisplaySettingsExW(name.as_ptr(), i, &mut d, 0) } == 0 { break; }
            out.push(d);
        }
        out
    }
    /// The resolutions the screen offers (32 bits a pixel).
    pub fn modes(dev: &str) -> Vec<(u32, u32)> {
        let mut v: Vec<(u32, u32)> = each(dev).iter().filter(|d| d.dmBitsPerPel == 32).map(|d| (d.dmPelsWidth, d.dmPelsHeight)).collect();
        v.sort(); v.dedup(); v
    }
    pub fn current(dev: &str) -> Option<(u32, u32)> {
        let name = wide(dev);
        let mut d = blank();
        (unsafe { EnumDisplaySettingsExW(name.as_ptr(), ENUM_CURRENT_SETTINGS, &mut d, 0) } != 0).then_some((d.dmPelsWidth, d.dmPelsHeight))
    }
    /// Sets it, for now (CDS_FULLSCREEN): at the screen's current refresh rate when it has it at
    /// that resolution, else its fastest. 0: done (DISP_CHANGE_*).
    pub fn set(dev: &str, w: u32, h: u32) -> i32 {
        let name = wide(dev);
        let mut cur = blank();
        let hz = if unsafe { EnumDisplaySettingsExW(name.as_ptr(), ENUM_CURRENT_SETTINGS, &mut cur, 0) } != 0 { cur.dmDisplayFrequency } else { 0 };
        let all: Vec<DEVMODEW> = each(dev).into_iter().filter(|d| d.dmBitsPerPel == 32 && d.dmPelsWidth == w && d.dmPelsHeight == h).collect();
        let pick = all.iter().find(|d| d.dmDisplayFrequency == hz).or_else(|| all.iter().max_by_key(|d| d.dmDisplayFrequency));
        let Some(p) = pick else { return -2 };
        let mut d = blank();
        d.dmFields = DM_BITSPERPEL | DM_PELSWIDTH | DM_PELSHEIGHT | DM_DISPLAYFREQUENCY;
        d.dmBitsPerPel = 32; d.dmPelsWidth = w; d.dmPelsHeight = h; d.dmDisplayFrequency = p.dmDisplayFrequency;
        unsafe { ChangeDisplaySettingsExW(name.as_ptr(), &d, std::ptr::null_mut(), CDS_FULLSCREEN, std::ptr::null_mut()) }
    }
    /// Windows' own resolution (its saved one) back.
    pub fn reset(dev: &str) -> i32 {
        let name = wide(dev);
        unsafe { ChangeDisplaySettingsExW(name.as_ptr(), std::ptr::null(), std::ptr::null_mut(), 0, std::ptr::null_mut()) }
    }
}

#[cfg(not(windows))]
mod win {
    pub fn modes(_dev: &str) -> Vec<(u32, u32)> { Vec::new() }
    pub fn current(_dev: &str) -> Option<(u32, u32)> { None }
    pub fn set(_dev: &str, _w: u32, _h: u32) -> i32 { -1 }
    pub fn reset(_dev: &str) -> i32 { 0 }
}
