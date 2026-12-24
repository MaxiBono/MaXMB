//! Bundled-engine Internet Browser (LibreWolf / Gecko).
//!
//! How it works:
//!   * LibreWolf runs on YOUR profile — the portable launcher's
//!     `content/Browser/Profiles/Default` — so your settings, default search
//!     engine, extensions and userscripts all apply. (Falls back to the older
//!     in-app profile only if that's the one that exists.)
//!   * The app opens a new LibreWolf window on a tiny local bootstrap page. The
//!     bundled helper extension turns that ONE window into the XMB window: it
//!     marks it (title preface "[XMB] "), sizes it to the centered panel and
//!     opens your default search engine / home page / URL. A scoped userChrome
//!     rule hides the toolbars in that window only; your normal windows are
//!     untouched.
//!   * The app finds the window by that title marker (LibreWolf's launcher
//!     process re-spawns the real browser, so the PID we start is useless),
//!     then a watchdog keeps it centered, sized and topmost and notices when it
//!     closes. Closing uses WM_CLOSE so LibreWolf shuts down cleanly.
//!   * Controller: read natively (gamepad.rs) because the webview gets no
//!     gamepad input while LibreWolf has focus. The right stick moves the real
//!     pointer, Cross presses / releases the left button (so drags work), L2/R2
//!     scroll, and every press is forwarded to the app as an `xmb-pad` event.
//!     Typing from the on-screen keyboard is inserted by the helper.
//!   * The pointer is confined to the page (ClipCursor) so the window's edges
//!     can't be grabbed to stretch or move it.
//!   * All commands run off the main thread (`command(async)`), and a launch
//!     guard prevents double launches.
//!
//! Window control and input synthesis are Windows-only (the shipping target);
//! elsewhere those parts are no-ops so the rest still builds.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use tauri::AppHandle;

// ---- bundled helper-extension sources (baked into the binary) --------------
const EXT_MANIFEST_TMPL: &str = include_str!("../browser-ext/manifest.json");
const EXT_BACKGROUND_JS: &str = include_str!("../browser-ext/background.js");
const EXT_HELPER_JS: &str = include_str!("../browser-ext/helper.js");

// Windows cursors swapped in while browsing (all share one tip position).
const CURF_ARROW: &[u8] = include_bytes!("../browser-ext/cursors/arrow.cur");
const CURF_FINGER: &[u8] = include_bytes!("../browser-ext/cursors/finger.cur");
const CURF_PEN: &[u8] = include_bytes!("../browser-ext/cursors/pen.cur");
const CURF_HAND: &[u8] = include_bytes!("../browser-ext/cursors/hand.cur");
// pressing (short index finger) and dragging (closed fist): swapped in by the
// helper while the button is down, the same way and size as the others
const CURF_CLICK: &[u8] = include_bytes!("../browser-ext/cursors/click.cur");
const CURF_GRAB: &[u8] = include_bytes!("../browser-ext/cursors/grab.cur");
/// Where the cursor files were written (for the press / drag swaps).
#[cfg_attr(not(windows), allow(dead_code))]
static CURSOR_DIR: Mutex<Option<PathBuf>> = Mutex::new(None);

const HELPER_EXT_ID: &str = "xmb-helper@ps3xmb.local";
// Add-ons older versions force-installed (uBlock Origin, Violentmonkey). They aren't any more:
// their entries are taken out of policies.json, only when they're exactly the ones MaXMB
// wrote (an entry of your own for them stays). Install them yourself if you want them.
const OLD_FORCED: [(&str, &str); 2] = [
    ("uBlock0@raymondhill.net", "https://addons.mozilla.org/firefox/downloads/latest/ublock-origin/latest.xpi"),
    ("{aecec67f-0d10-4fa7-b7c7-609a2db280cf}", "https://addons.mozilla.org/firefox/downloads/latest/violentmonkey/latest.xpi"),
];
const PORT: u16 = 48219;

const UJS_BEGIN: &str = "// >>> XMB launcher (managed block: edits inside it are overwritten)";
const UJS_END: &str = "// <<< XMB launcher";
const UCSS_BEGIN: &str = "/* >>> XMB launcher (managed block: edits inside it are overwritten) */";
const UCSS_END: &str = "/* <<< XMB launcher */";
// headers of the files older builds wrote wholesale (they get replaced)
const OLD_UJS_HEADER: &str = "// Managed by PS3 XMB Launcher";
const OLD_UCSS_HEADER: &str = "/* Managed by PS3 XMB Launcher";

const XUL_KEY: &str = "chrome://browser/content/browser.xhtml";

// ---------------------------------------------------------------------------
// session state
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Session {
    gen: u64,
    open: bool,
    phase: String,
    token: String,
    mode: String,
    value: String,
    rect: (i32, i32, i32, i32),     // panel in physical px
    css: (f64, f64, f64, f64),      // the same panel in CSS px (for the helper)
    hidden: bool,
    hwnd: isize,
    marked: bool,
    started: Option<Instant>,
    focus: bool,
    focus_seq: u64,
    focus_value: String,
    focus_replace: bool,
    focus_password: bool,
    title: String,
    url: String,
    hover: String,
    cmds: Vec<Value>,
    profile: PathBuf,
    // Some(prev) when we snapshotted the window geometry LibreWolf remembers,
    // so your own LibreWolf doesn't reopen at the panel's size afterwards.
    xul_snapshot: Option<Option<Value>>,
    // LibreWolf's folder: its windows are recognised by their program's path
    bin_dir: PathBuf,
    // LibreWolf windows that were already open before this launch (left alone)
    #[cfg_attr(not(windows), allow(dead_code))]
    pre_windows: Vec<isize>,
    // new LibreWolf windows kept hidden until they're in place (or closed at the end)
    parked: Vec<isize>,
    // L3: the page fills the whole screen (and the pointer may roam all of it)
    fullscreen: bool,
    // the window has reached its spot (until then it's kept behind the app)
    settled: bool,
    // LibreWolf's own full screen (F11, a video's full screen button)
    lw_fullscreen: bool,
    // the page wants the pointer seen where it is (helper.js: not over a
    // playing video's "cursor: none"); false until the page has said so
    want_cursor: bool,
    // another program is in front (Alt+Tab, a click on it): the pointer, the browser's window, the
    // cursors and the taskbar let go of until the browser or MaXMB is in front again
    away: bool,
}

/// Who's in front while the browser is up: MaXMB or the browser (LibreWolf's own windows and dialogs:
/// its process), another program, or not known (no window in front for a moment, as while switching).
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Front { Ours, Other, Unknown }
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn front_of(fg_pid: u32, browser_pid: u32, own_pid: u32) -> Front {
    if fg_pid == 0 { Front::Unknown }
    else if fg_pid == own_pid || (browser_pid != 0 && fg_pid == browser_pid) { Front::Ours }
    else { Front::Other }
}
/// What to do as the front changes: Some(true) let go (another program came in front), Some(false)
/// take back (the browser or MaXMB in front again), None nothing.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn away_change(away: bool, f: Front) -> Option<bool> {
    match (away, f) { (false, Front::Other) => Some(true), (true, Front::Ours) => Some(false), _ => None }
}

fn session() -> &'static Mutex<Session> {
    static S: OnceLock<Mutex<Session>> = OnceLock::new();
    S.get_or_init(|| Mutex::new(Session::default()))
}
fn sess() -> MutexGuard<'static, Session> {
    session().lock().unwrap_or_else(|e| e.into_inner())
}

static LAUNCHING: AtomicBool = AtomicBool::new(false);
/// Virtual-key code of the screenshot key while the browser has focus (F12).
static SHOT_VK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x7B);
/// The key (KeyboardEvent.code) that switches to the next tab while browsing
/// ("Tab"; "" = none). Handled inside the page by the helper.
static TAB_CODE: Mutex<String> = Mutex::new(String::new());
static TAB_CODE_SET: AtomicBool = AtomicBool::new(false);
/// The same key as a Windows virtual-key code, read directly while LibreWolf
/// has focus (Tab = 0x09; 0 = none)
static TAB_VK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x09);
/// Keyboard keys that act as controller buttons while the browser has focus:
/// (Windows virtual-key code, the XMB action it's bound to: "enter", "back",
/// "options", "up", "ls_left"...). The keys' KeyboardEvent codes go to the
/// helper so the page doesn't also take them (unless typing in a field).
static PAD_KEYS: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());
static PAD_CODES: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The browser's full screen key (F11 = 0x7A by default; 0 = none). F11 itself
/// is LibreWolf's own full screen key, so it's only read here when it's another
static FS_VK: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x7A);
/// The music keys (F7 / F8 / F9 by default), read while LibreWolf has focus: (key, "prev" /
/// "playpause" / "next").
static MUSIC_KEYS: Mutex<Vec<(u32, String)>> = Mutex::new(Vec::new());
fn pad_codes() -> Vec<String> { PAD_CODES.lock().map(|c| c.clone()).unwrap_or_default() }
fn tab_code() -> String {
    if !TAB_CODE_SET.load(Ordering::SeqCst) { return "Tab".into(); }
    TAB_CODE.lock().map(|c| c.clone()).unwrap_or_default()
}
static SERVER_UP: AtomicBool = AtomicBool::new(false);

/// L3: full screen on / off. It's LibreWolf's own full screen (as F11): the
/// page is laid out again for the whole screen by LibreWolf itself. (Resizing
/// the window to the screen from outside left the page drawn at its old size
/// in the top left corner now and then, and from then on every time.) Only
/// without the helper extension is the window itself stretched over the screen.
fn toggle_fullscreen(gen: u64) {
    let mut st = sess();
    if st.gen != gen || !st.open { return; }
    if st.lw_fullscreen {
        st.fullscreen = false;
        st.cmds.push(json!({ "cmd": "exitfullscreen", "value": null }));
    } else if st.fullscreen {
        st.fullscreen = false;
    } else if st.phase == "nohelper" {
        st.fullscreen = true;
    } else {
        st.cmds.push(json!({ "cmd": "enterfullscreen", "value": null }));
    }
}

/// Where the page goes: the panel, or (full screen) the whole monitor.
fn page_rect(st: &Session) -> (i32, i32, i32, i32) {
    #[cfg(windows)]
    if (st.fullscreen || st.lw_fullscreen) && st.hwnd != 0 {
        let r = win::monitor_rect(st.hwnd);
        if r.2 > 0 && r.3 > 0 { return r; }
    }
    st.rect
}

fn set_phase(p: &str) {
    sess().phase = p.to_string();
}

// The parts, each in browser/: setup (discovery, profile, helper extension, cursors, geometry,
// .xpi), server (the local server), launch (launch, controller, watchdog, close), pickers (file
// and folder dialogs), win (Windows glue).
mod setup;
mod server;
mod launch;
mod pickers;
mod signin;
use self::setup::*;
use self::server::*;
pub use self::launch::*;
pub use self::pickers::*;
pub use self::signin::*;

// ---------------------------------------------------------------------------
// tauri commands (all off the main thread)
// ---------------------------------------------------------------------------

/// Theme Settings > Browser Cursor: the set the browser (and the file pickers) use from now on.
#[tauri::command]
pub fn browser_cursor_set(app: AppHandle, dir: Option<String>) {
    let d = dir.filter(|d| !d.is_empty()).map(PathBuf::from);
    *CURSOR_SET.lock().unwrap_or_else(|e| e.into_inner()) = d;
    write_cursor_files(&crate::paths::browser_dir(&app).join("cursors"));
}

#[tauri::command(async)]
pub fn browser_status(app: AppHandle) -> Value {
    let bin = find_librewolf(&app);
    json!({
        "installed": bin.is_some(),
        "ready": bin.is_some(),
        "path": bin.map(|p| p.display().to_string()),
        "browserDir": crate::paths::browser_dir(&app).display().to_string(),
        "profile": profile_dir(&app).display().to_string(),
    })
}

/// Open the XMB browser window. mode "search" (url = the query, run on your
/// default engine), "url" (url = address), anything else = home page.
/// x/y/w/h: the panel in physical px; cx/cy/cw/ch: the same in CSS px.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)]
pub fn browser_open(app: AppHandle, mode: String, url: Option<String>,
                    x: f64, y: f64, w: f64, h: f64,
                    cx: f64, cy: f64, cw: f64, ch: f64) -> Result<(), String> {
    launch(&app, mode, url, (x as i32, y as i32, w as i32, h as i32), (cx, cy, cw, ch))
}

#[tauri::command(async)]
pub fn browser_close(app: AppHandle) {
    close_session(&app);
}

#[tauri::command(async)]
pub fn browser_state() -> Value {
    let st = sess();
    json!({
        "open": st.open, "phase": st.phase,
        "focus": st.focus, "focusSeq": st.focus_seq, "focusValue": st.focus_value,
        "focusReplace": st.focus_replace, "focusPassword": st.focus_password,
        "title": st.title, "url": st.url, "hover": st.hover,
    })
}

/// Controller pointer: relative move (physical px), button "down"/"up",
/// scroll in wheel notches (+ = up).
#[tauri::command(async)]
pub fn browser_input(dx: f64, dy: f64, button: Option<String>, scroll: f64) {
    let (hwnd, hidden, rect) = {
        let st = sess();
        (st.hwnd, st.hidden, page_rect(&st))
    };
    if hwnd == 0 || hidden {
        return;
    }
    #[cfg(windows)]
    {
        if dx != 0.0 || dy != 0.0 {
            win::move_cursor(dx.round() as i32, dy.round() as i32, rect);
        }
        if scroll != 0.0 {
            let u = (scroll * 120.0).round() as i32;
            if u != 0 { win::wheel_raw(u); }
        }
        match button.as_deref() {
            Some("down") => win::mouse_button(true),
            Some("up") => win::mouse_button(false),
            _ => {}
        }
    }
    #[cfg(not(windows))]
    let _ = (dx, dy, button, scroll, rect);
}

/// Hide the window while the app's on-screen keyboard is up (and give the app
/// focus), or show it again.
#[tauri::command(async)]
pub fn browser_visible(app: AppHandle, visible: bool) {
    let hwnd = {
        let mut st = sess();
        st.hidden = !visible;
        st.hwnd
    };
    #[cfg(windows)]
    {
        if hwnd != 0 {
            if visible {
                win::show(hwnd);
                win::force_foreground(hwnd);
            } else {
                win::unclip();
                win::hide(hwnd);
                focus_app(&app);
            }
        }
    }
    #[cfg(not(windows))]
    let _ = (app, hwnd);
}

/// The browser's window while it's open (0 = none).
pub fn browser_hwnd() -> isize {
    let st = sess();
    if st.open { st.hwnd } else { 0 }
}

/// The key that takes a screenshot while the browser has focus (Windows
/// virtual-key code; 0 = none).
#[tauri::command(async)]
pub fn browser_set_hotkeys(screenshot_vk: u32, tab_key: Option<String>, tab_vk: Option<u32>,
                           pad_keys: Option<Vec<(u32, String, String)>>, fs_vk: Option<u32>, music_keys: Option<Vec<(u32, String)>>) {
    SHOT_VK.store(screenshot_vk, Ordering::SeqCst);
    if let Some(m) = music_keys { if let Ok(mut k) = MUSIC_KEYS.lock() { *k = m.into_iter().filter(|e| e.0 != 0).collect(); } }
    if let Some(v) = fs_vk { FS_VK.store(v, Ordering::SeqCst); }
    if let Some(list) = pad_keys {
        if let Ok(mut k) = PAD_KEYS.lock() { *k = list.iter().filter(|e| e.0 != 0).map(|e| (e.0, e.2.clone())).collect(); }
        if let Ok(mut c) = PAD_CODES.lock() { *c = list.iter().map(|e| e.1.clone()).filter(|c| !c.is_empty()).collect(); }
    }
    if let Some(v) = tab_vk { TAB_VK.store(v, Ordering::SeqCst); }
    if let Some(k) = tab_key {
        if let Ok(mut c) = TAB_CODE.lock() { *c = k; }
        TAB_CODE_SET.store(true, Ordering::SeqCst);
    }
}

/// Queue a command for the helper: back, forward, reload, closetab, nexttab, prevtab,
/// navigate (value = address or search text), search (value = text); "fullscreen"
/// (L3) toggles full screen instead.
#[tauri::command(async)]
pub fn browser_cmd(cmd: String, value: Option<String>) {
    let mut st = sess();
    if st.open && cmd == "fullscreen" {
        // (done here: the window's size is the watchdog's business)
        let gen = st.gen;
        drop(st);
        toggle_fullscreen(gen);
        return;
    }
    if st.open {
        st.cmds.push(json!({ "cmd": cmd, "value": value }));
    }
}

/// Type text into the focused page field (inserted by the helper).
#[tauri::command(async)]
pub fn browser_type(text: String, replace: bool, enter: bool) {
    let mut st = sess();
    if st.open {
        st.cmds.push(json!({ "cmd": "type", "text": text, "replace": replace, "enter": enter }));
    }
}

// ---------------------------------------------------------------------------
// Windows glue
// ---------------------------------------------------------------------------

#[cfg(windows)]
#[allow(dead_code, non_snake_case, clippy::upper_case_acronyms)]
mod win;

#[cfg(test)]
mod policy_tests;
#[cfg(test)]
mod part_tests;
