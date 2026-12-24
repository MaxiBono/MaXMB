//! Sign-in windows (Account Management > Linked Accounts: Epic Games, GOG): the controller as the
//! mouse and the keyboard.
//!
//! A sign-in window is shown as the Internet Browser's page is: in its panel, between the grey bars
//! MaXMB's page draws (its title and address on them), with no title bar or edges, the pointer kept
//! on it. While it's in front, the controller and the keyboard drive it as they do the
//! Internet Browser (start_pad_thread, launch.rs): left stick → pointer (kept inside the window),
//! ✕ → left button (held: drag), right stick → scroll, △ → right button, ○ held → the sign-in
//! closed (cancelled), L1 / R1 → back / forward, L3 → full screen on / off (the windows the page asks
//! for -- signing in with Steam, Google, Discord... -- open in the sign-in window itself), R3 → screenshot, START → MaXMB's on-screen
//! keyboard for the field chosen (the browser's: an address); a text field chosen with ✕ opens it by
//! itself. The keyboard keys bound to the controller's buttons are those buttons there (not while
//! typing in a field, nor with Ctrl / Alt), Esc held → cancelled, the screenshot, full screen, next tab
//! and music keys as in the browser.
//!
//! Another program in front (Alt+Tab, a click on it), as with the Internet Browser: the controller
//! does nothing, Windows' own cursors are back and the window is no longer kept above the others (it
//! goes behind that program). The sign-in window or MaXMB in front again: MaXMB's cursors, the window
//! above the others again, MaXMB's window above the other programs' (raise_app) and -- MaXMB's in
//! front -- the sign-in window brought up over it (MaXMB waits on it).
//!
//! Safe by design:
//!   * the pointer and the clicks are Windows' own (the page sees an ordinary mouse: no script in it
//!     acts for the user, so captchas and the stores' checks work as they do with a mouse);
//!   * the on-screen keyboard is MaXMB's own, in MaXMB's window (a password field's text shown as
//!     dots); what's typed is put in the field chosen by the page's own value setter, as the Internet
//!     Browser's helper does (browser-ext/helper.js doType) -- the field kept from when it was
//!     chosen, so the sign-in window stepping aside meanwhile (its page losing the focus) doesn't
//!     matter --; a field inside a frame the page's script can't reach: typed as a keyboard types it,
//!     only while the sign-in window is in front. It's never written anywhere (not the log, not a
//!     file), never sent anywhere but that window, and dropped right after;
//!   * the page tells when a text field is chosen (SIGNIN_SCRIPT): with the controller (✕ on it a
//!     moment before) the keyboard opens by itself, as in the Internet Browser; △ opens it for the
//!     field chosen. It says whether it's a password field, and a text field's text (not a
//!     password's), so the keyboard starts with it, as the browser's.

use super::*;

/// The sign-in window open (its label), and whether MaXMB's keyboard is up for it.
static SIGNIN: Mutex<Option<String>> = Mutex::new(None);
static SIGNIN_OSK: AtomicBool = AtomicBool::new(false);
/// A sign-in window is open and reads the controller (focus.rs's watch leaves it alone); not while
/// MaXMB's keyboard is up for it (that's MaXMB's page's: the watch gives the page the focus, if it
/// lost it, at a press).
#[cfg_attr(not(windows), allow(dead_code))]
pub fn signin_active() -> bool { SIGNIN.lock().unwrap_or_else(|e| e.into_inner()).is_some() && !SIGNIN_OSK.load(Ordering::SeqCst) }
/// The windows the sign-in's page opened (signing in through Google, Discord...: window.open), in
/// order: its "tabs" after the sign-in window itself.
static SIGNIN_TABS: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// The sign-in window (or tab) in front last: brought up again over MaXMB.
static SIGNIN_CUR: Mutex<Option<String>> = Mutex::new(None);
/// The window whose field MaXMB's keyboard is for.
static FIELD_LABEL: Mutex<Option<String>> = Mutex::new(None);
/// A text field has the focus in the sign-in's page: the keyboard keys are keys there, not buttons.
static SIGNIN_TYPING: AtomicBool = AtomicBool::new(false);
/// ✕ on a sign-in page with the controller: when it was let go (a text field chosen by it, the
/// keyboard opens by itself: signin_field).
static SIGNIN_TAP: Mutex<Option<Instant>> = Mutex::new(None);
/// The field the keyboard is for: set by the page's script (its text put in by it), or not (a frame:
/// typed as a keyboard types it).
static SIGNIN_SCRIPTED: AtomicBool = AtomicBool::new(false);
/// Put in every sign-in window the user sees (accounts.rs web_window): a text field chosen is told
/// (SIGNIN_FIELD; the navigation stopped, the page stays as it is) and kept, and __mxType(text) puts
/// text in it -- the Internet Browser's helper's way (browser-ext/helper.js: editable, doType).
pub const SIGNIN_SCRIPT: &str = r#"(function(){if(window.__mxReport)return;
var F="https://maxmb.invalid/field",T=["text","search","url","email","tel","password","number",""],quiet=0,lw=0,last=null;
function ed(e){if(!e||e.nodeType!==1)return false;var g=e.tagName;if(g==="TEXTAREA")return !e.readOnly&&!e.disabled;
if(g==="INPUT"){var t=(e.getAttribute("type")||"text").toLowerCase();return T.indexOf(t)>=0&&!e.readOnly&&!e.disabled;}return !!e.isContentEditable;}
function deep(){var e=document.activeElement;while(e&&e.shadowRoot&&e.shadowRoot.activeElement)e=e.shadowRoot.activeElement;return e;}
function tgt(ev){var p=ev.composedPath&&ev.composedPath();return p&&p.length?p[0]:ev.target;}
window.__mxDeep=deep;
try{window.close=function(){location.replace("https://maxmb.invalid/close");};}catch(x){}
window.__mxReport=function(e,auto){
 if(!ed(e)){if(!auto)location.replace(F+"?none=1&frame="+(e&&e.tagName==="IFRAME"?1:0));return;}
 window.__mxField=e;
 var pw=e.tagName==="INPUT"&&(e.getAttribute("type")||"").toLowerCase()==="password";
 var v=(!pw&&(e.tagName==="INPUT"||e.tagName==="TEXTAREA"))?String(e.value||"").slice(0,2000):"";
 location.replace(F+"?pw="+(pw?1:0)+"&auto="+(auto?1:0)+"&v="+encodeURIComponent(v));};
window.addEventListener("focus",function(){lw=Date.now();},true);
document.addEventListener("focusin",function(ev){var e=tgt(ev);if(!ed(e))return;var n=Date.now();
 if(n-quiet<1500||(e===last&&n-lw<1000)){last=e;return;}last=e;setTimeout(function(){if(deep()===e)window.__mxReport(e,true);},120);},true);
document.addEventListener("focusout",function(){setTimeout(function(){if(!ed(deep()))location.replace(F+"?blur=1");},40);},true);
window.addEventListener("keydown",function(e){var k=window.__mxPadKeys||[];if(!k.length||k.indexOf(e.code)<0||e.ctrlKey||e.altKey||e.metaKey)return;
 if(ed(deep()))return;e.preventDefault();e.stopImmediatePropagation();},true);
document.addEventListener("click",function(ev){var e=tgt(ev);if(ed(e)&&deep()===e&&Date.now()-quiet>=1500)setTimeout(function(){window.__mxReport(e,true);},60);},true);
window.__mxType=function(text){var e=window.__mxField;if(!e||!e.isConnected)e=deep();if(!ed(e))return;quiet=Date.now();last=e;
 try{e.focus();}catch(x){}
 if(e.tagName==="INPUT"||e.tagName==="TEXTAREA"){
  var pr=e.tagName==="INPUT"?HTMLInputElement.prototype:HTMLTextAreaElement.prototype,set=Object.getOwnPropertyDescriptor(pr,"value").set;
  set.call(e,text);try{e.setSelectionRange(text.length,text.length);}catch(x){}
  e.dispatchEvent(new InputEvent("input",{bubbles:true,composed:true,inputType:"insertText",data:text}));
  e.dispatchEvent(new Event("change",{bubbles:true}));
 }else{document.execCommand("selectAll",false);document.execCommand("insertText",false,text);}};
})();"#;
/// SIGNIN_SCRIPT with the keyboard keys bound to the controller's buttons: the page doesn't also take
/// them (not while typing in a field, nor with Ctrl / Alt), as the browser's helper does.
pub fn signin_script() -> String {
    let codes = PAD_CODES.lock().map(|c| c.clone()).unwrap_or_default();
    format!("window.__mxPadKeys={};\n{SIGNIN_SCRIPT}", serde_json::Value::from(codes))
}
/// The address a sign-in page is sent to, to tell whether its field is a password field (the
/// navigation is stopped: the page stays as it is).
pub const SIGNIN_FIELD: &str = "https://maxmb.invalid/field";

pub struct SignInControls {
    app: AppHandle,
    stop: std::sync::Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}
impl Drop for SignInControls {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
        *SIGNIN.lock().unwrap_or_else(|e| e.into_inner()) = None;
        SIGNIN_OSK.store(false, Ordering::SeqCst);
        SIGNIN_TYPING.store(false, Ordering::SeqCst);
        *SIGNIN_RETURN.lock().unwrap_or_else(|e| e.into_inner()) = None;
        *SIGNIN_CUR.lock().unwrap_or_else(|e| e.into_inner()) = None;
        // (the windows its page opened go with it)
        let tabs = std::mem::take(&mut *SIGNIN_TABS.lock().unwrap_or_else(|e| e.into_inner()));
        { use tauri::Manager; for l in tabs { if let Some(w) = self.app.get_webview_window(&l) { let _ = w.destroy(); } } }
        #[cfg(windows)]
        { if !sess().open && !PICKING.load(Ordering::SeqCst) { win::end_picker_ui(); let _ = std::fs::remove_file(ui_marker(&self.app)); } }
    }
}

/// The address a sign-in page's window.close() is sent to (SIGNIN_SCRIPT): back to the sign-in page.
pub const SIGNIN_CLOSE: &str = "https://maxmb.invalid/close";
/// Where a sign-in window was when its page asked for a window of its own (signin_new_window): its
/// page's close() comes back there.
static SIGNIN_RETURN: Mutex<Option<(String, String)>> = Mutex::new(None);
/// A window the sign-in's page asks for (window.open: signing in through Steam, Google, Discord...):
/// opened in the sign-in window itself, as a link in the same tab -- a window of its own was one more
/// to keep in front and drive, and a click outside it left the controller with none (found by Maxi).
/// Where the sign-in window was is kept: the page closing itself at the end (window.close(), as such
/// windows do) brings it back there; L1 goes back too. Not while no sign-in is open (refused).
pub fn signin_new_window(app: &AppHandle, from: &str, url: tauri::Url, _features: tauri::webview::NewWindowFeatures) -> tauri::webview::NewWindowResponse<tauri::Wry> {
    use tauri::{webview::NewWindowResponse, Manager};
    let host = url.host_str().unwrap_or("").to_string();
    if SIGNIN.lock().unwrap_or_else(|e| e.into_inner()).is_none() {
        crate::log::line("INFO", "accounts", &format!("sign-in: a window the page asked for ({host}) refused: no sign-in open"));
        return NewWindowResponse::Deny;
    }
    if let Some(w) = app.get_webview_window(from) {
        // (the first page kept: one opened from the one opened goes back to the sign-in page too)
        let mut r = SIGNIN_RETURN.lock().unwrap_or_else(|e| e.into_inner());
        if r.as_ref().map_or(true, |(l, _)| l != from) { if let Ok(u) = w.url() { *r = Some((from.to_string(), u.to_string())); } }
        drop(r);
        // (navigated a moment later, off this handler: the page's request is answered first)
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(30)); let _ = w.navigate(url); });
        crate::log::line("INFO", "accounts", &format!("sign-in: its page asked for a window ({host}): opened in the sign-in window itself (its close, or L1, back to the sign-in page)"));
    }
    NewWindowResponse::Deny
}
/// The sign-in's page closed itself (window.close(): a page opened in its place at the end of its own
/// sign-in): back to the sign-in page it was opened from. None kept: nothing.
pub fn signin_closed(app: &AppHandle, from: &str) {
    use tauri::Manager;
    let back = SIGNIN_RETURN.lock().unwrap_or_else(|e| e.into_inner()).take_if(|(l, _)| l == from).map(|(_, u)| u);
    let Some(u) = back.and_then(|u| u.parse::<tauri::Url>().ok()) else { return };
    if let Some(w) = app.get_webview_window(from) {
        let host = u.host_str().unwrap_or("").to_string();
        std::thread::spawn(move || { std::thread::sleep(Duration::from_millis(30)); let _ = w.navigate(u); });
        crate::log::line("INFO", "accounts", &format!("sign-in: the page opened in its place closed itself: back to the sign-in page ({host})"));
    }
}

/// The page told whether its field is a password field (`url`: SIGNIN_FIELD's): the sign-in window
/// steps aside and MaXMB's on-screen keyboard opens in front ("xmb-signin-osk").
pub fn signin_field(app: &AppHandle, from: &str, url: &str) {
    use tauri::{Emitter, Manager};
    let q = |k: &str| crate::net::query_val(url, k);
    // (a field let go of: the keyboard keys are the controller's buttons again)
    if q("blur").is_some() { SIGNIN_TYPING.store(false, Ordering::SeqCst); return; }
    let auto = q("auto").is_some_and(|v| v == "1");
    if q("none").is_none() { SIGNIN_TYPING.store(true, Ordering::SeqCst); }
    if auto {
        // (a field chosen by the controller -- ✕ on it a moment before --: the keyboard by itself, as in
        // the Internet Browser; chosen with the mouse or the page itself: nothing, typed as usual)
        let tapped = SIGNIN_TAP.lock().unwrap_or_else(|e| e.into_inner()).is_some_and(|t| t.elapsed() < Duration::from_millis(1500));
        if !tapped || SIGNIN_OSK.load(Ordering::SeqCst) { return; }
        *SIGNIN_TAP.lock().unwrap_or_else(|e| e.into_inner()) = None;
        SIGNIN_OSK.store(true, Ordering::SeqCst);
    }
    // (△ with no text field chosen: nothing to type into -- a field in a frame the page's script can't
    // reach: typed as a keyboard types it --)
    let none = q("none").is_some();
    let frame = q("frame").is_some_and(|v| v == "1");
    if none && !frame {
        SIGNIN_OSK.store(false, Ordering::SeqCst);
        crate::log::line("INFO", "accounts", "sign-in window: START with no text field chosen: no keyboard (✕ on a field opens it)");
        return;
    }
    SIGNIN_SCRIPTED.store(!none, Ordering::SeqCst);
    let pw = if none { true } else { q("pw").map(|v| v != "0").unwrap_or(true) };
    let value = if pw { String::new() } else { q("v").unwrap_or_default() };
    *FIELD_LABEL.lock().unwrap_or_else(|e| e.into_inner()) = Some(from.to_string());
    // (off this callback: the picture first, then the window steps aside)
    let (app, from) = (app.clone(), from.to_string());
    std::thread::spawn(move || {
        // the screen as it is, the sign-in page in it: shown behind MaXMB's keyboard while the window
        // steps aside, as the browser's page is (screenshot.rs browser_snapshot)
        let snap = crate::screenshot::browser_snapshot(app.clone()).ok();
        if let Some(w) = app.get_webview_window(&from) { let _ = w.hide(); }
        if let Some(m) = app.get_webview_window("main") {
            let _ = m.set_focus();
            #[cfg(windows)]
            if let Ok(h) = m.hwnd() { win::force_foreground(h.0 as isize); }
        }
        // (the page itself focused too: a page without the focus gets no controller input -- the
        // keyboard opened, but nothing moved on it)
        crate::focus::focus_page(&app);
        crate::log::line("INFO", "accounts", &format!("sign-in window: MaXMB's on-screen keyboard opened for it ({} field{}; {}), MaXMB's window and page in front{}",
            if pw { "a password" } else { "a text" }, if none { " in a frame" } else { "" }, if auto { "chosen with ✕" } else { "START" },
            if snap.is_some() { ", the page's picture behind it" } else { "" }));
        let _ = app.emit("xmb-signin-osk", json!({ "password": pw, "value": value, "snap": snap }));
    });
}

/// MaXMB's keyboard closed: the sign-in window back in front, and what was typed (None: cancelled)
/// typed into it -- only while it's in front --, then dropped.
#[tauri::command]
pub async fn signin_type(app: AppHandle, text: Option<String>) -> bool {
    tauri::async_runtime::spawn_blocking(move || {
        use tauri::Manager;
        let label = FIELD_LABEL.lock().unwrap_or_else(|e| e.into_inner()).clone().or_else(|| SIGNIN.lock().unwrap_or_else(|e| e.into_inner()).clone());
        let Some((label, w)) = label.and_then(|l| app.get_webview_window(&l).map(|w| (l, w))) else { SIGNIN_OSK.store(false, Ordering::SeqCst); return false; };
        let _ = w.show();
        let _ = w.set_focus();
        // (the page inside it given the focus too, on the window's thread: the window alone in front,
        // the keys typed reached the window, never the page's field -- nothing showed in it)
        let focus_page = || {
            let (a, l) = (app.clone(), label.clone());
            let _ = app.run_on_main_thread(move || { if let Some(v) = a.get_webview(&l) { let _ = v.set_focus(); } });
        };
        focus_page();
        #[allow(unused_mut)]
        let mut typed = false;
        #[cfg(windows)]
        if let Ok(h) = w.hwnd() {
            let h = h.0 as isize;
            win::force_foreground(h);
            let t0 = Instant::now();
            while win::foreground() != h && t0.elapsed() < Duration::from_millis(1500) { std::thread::sleep(Duration::from_millis(20)); win::force_foreground(h); }
            let scripted = SIGNIN_SCRIPTED.load(Ordering::SeqCst);
            match text.as_deref() {
                // (the field the page told of: its text put in by the page's own value setter -- the window
                // in front or not --; empty text too: the field emptied, as the browser's keyboard does)
                Some(t) if scripted => {
                    let js = format!("window.__mxType&&window.__mxType({});", serde_json::Value::String(t.to_string()));
                    typed = w.eval(&js).is_ok();
                    drop(js);
                    let n = t.chars().count();
                    crate::log::line(if typed { "INFO" } else { "WARN" }, "accounts", &format!("sign-in window: {n} character{} put in its field{} (the text itself never written down)",
                        if n == 1 { "" } else { "s" }, if typed { "" } else { ": the page couldn't be reached" }));
                }
                Some("") => crate::log::line("INFO", "accounts", "sign-in window: MaXMB's keyboard closed with nothing typed"),
                Some(t) if win::foreground() == h => {
                    // (in front: the page focused again -- Windows gives the window the focus as it comes
                    // in front --, and a moment for it to reach the field)
                    focus_page();
                    std::thread::sleep(Duration::from_millis(150));
                    typed = win::type_text_into(h, t);
                    let n = t.chars().count();
                    if typed { crate::log::line("INFO", "accounts", &format!("sign-in window: {n} character{} typed into it (the text itself never written down)", if n == 1 { "" } else { "s" })); }
                    else { crate::log::line("WARN", "accounts", "sign-in window: typing stopped (the window wasn't in front any more): the rest left out"); }
                }
                Some(_) => crate::log::line("WARN", "accounts", "sign-in window: not in front again within 1.5 s: nothing typed (typed only into it, never another window)"),
                None => crate::log::line("INFO", "accounts", "sign-in window: MaXMB's keyboard closed without text (cancelled, or nothing typed)"),
            }
        }
        #[cfg(not(windows))]
        let _ = (&text, &w);
        drop(text);
        SIGNIN_OSK.store(false, Ordering::SeqCst);
        typed
    }).await.unwrap_or(false)
}

#[cfg_attr(not(windows), allow(unused_variables, unused_mut, unused_assignments, dead_code))]
pub fn signin_controls(app: &AppHandle, label: &str) -> SignInControls {
    use crate::gamepad::*;
    *SIGNIN.lock().unwrap_or_else(|e| e.into_inner()) = Some(label.to_string());
    *SIGNIN_CUR.lock().unwrap_or_else(|e| e.into_inner()) = Some(label.to_string());
    SIGNIN_TABS.lock().unwrap_or_else(|e| e.into_inner()).clear();
    SIGNIN_OSK.store(false, Ordering::SeqCst);
    SIGNIN_TYPING.store(false, Ordering::SeqCst);
    #[cfg(windows)]
    {
        let cdir = crate::paths::browser_dir(app).join("cursors");
        write_cursor_files(&cdir);
        if let Ok(mut d) = CURSOR_DIR.lock() { *d = Some(cdir.clone()); }
        if !sess().open {
            win::begin_picker_ui(&cdir);
            // (marked, as the browser's: MaXMB ending before the sign-in does -- closed, or crashed --
            // the next start puts Windows' own cursors back, on_app_start)
            let _ = std::fs::write(ui_marker(app), b"signin");
        }
    }
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    let app_keep = app.clone();
    let app = app.clone();
    let label = label.to_string();
    let thread = std::thread::spawn(move || {
        #[cfg(windows)]
        use tauri::{Emitter, Manager};
        let mut reader = Reader::new();
        let (mut acc_x, mut acc_y, mut acc_w) = (0.0f32, 0.0f32, 0.0f32);
        let (mut btn_down, mut rbtn_down) = (false, false);
        let mut prev = PadState::default();
        let mut first = true;
        let mut centered = false;
        let mut circ_since: Option<Instant> = None;
        let mut circ_fired = false;
        let mut esc_since: Option<Instant> = None;
        let mut keys_was: Vec<u32> = Vec::new();
        let mut away = false;
        let mut announced = false;
        let mut last_raise: Option<Instant> = None;
        while !flag.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(8));
            // (MaXMB's keyboard up: it reads the controller itself)
            if SIGNIN_OSK.load(Ordering::SeqCst) {
                prev = reader.poll().unwrap_or_default(); circ_since = None; circ_fired = false; esc_since = None;
                #[cfg(windows)]
                { if btn_down { win::mouse_button(false); btn_down = false; } if rbtn_down { win::mouse_right(false); rbtn_down = false; } win::unclip(); }
                continue;
            }
            #[cfg(windows)]
            {
                // the sign-in's windows: the sign-in window, then the ones its page opened
                let mut all = vec![label.clone()];
                all.extend(SIGNIN_TABS.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned());
                let wins: Vec<(String, isize)> = all.iter().filter_map(|l| app.get_webview_window(l).and_then(|w| w.hwnd().ok()).map(|h| (l.clone(), h.0 as isize))).collect();
                if wins.is_empty() { continue; }
                let fg = win::foreground();
                let cur = wins.iter().find(|(_, h)| *h == fg).cloned();
                if let Some((l, _)) = &cur { *SIGNIN_CUR.lock().unwrap_or_else(|e| e.into_inner()) = Some(l.clone()); }
                let last = SIGNIN_CUR.lock().unwrap_or_else(|e| e.into_inner()).clone();
                let back_h = wins.iter().find(|(l, _)| Some(l) == last.as_ref()).map(|w| w.1).unwrap_or(wins[0].1);
                let release = |btn: &mut bool, rbtn: &mut bool| { if *btn { win::mouse_button(false); *btn = false; } if *rbtn { win::mouse_right(false); *rbtn = false; } };
                // (another program in front: let go; MaXMB or a sign-in window again: taken back)
                if let Some(a) = super::away_change(away, super::front_of(win::window_pid(fg), 0, std::process::id())) {
                    away = a;
                    if a {
                        release(&mut btn_down, &mut rbtn_down);
                        for (_, h) in &wins { win::signin_let_go(*h, fg); }
                        crate::log::line("INFO", "accounts", &format!("sign-in window: another program in front ({}): the controller does nothing, Windows' cursors back, the sign-in's windows no longer kept above the others",
                            { let n = win::program_name(fg); if n.is_empty() { "not known".to_string() } else { n } }));
                    } else {
                        if let Ok(d) = CURSOR_DIR.lock() { if let Some(d) = d.as_ref() { for (_, h) in &wins { win::signin_take_back(*h, d); } } }
                        let raised = crate::focus::main_hwnd(&app).map(|m| win::raise_app(m, back_h));
                        crate::log::line("INFO", "accounts", &format!("sign-in window: MaXMB or a sign-in window in front again: {}, MaXMB's cursors and the sign-in's windows above the others",
                            match &raised {
                                None => "MaXMB's window not known (not raised)".to_string(),
                                Some((ok, put)) => format!("MaXMB {} other programs' windows{}", if *ok { "above" } else { "NOT above all" },
                                    if put.is_empty() { String::new() } else { format!(" ({} put behind it)", put.join(", ")) }),
                            }));
                    }
                }
                if away {
                    win::unclip();
                    for (_, h) in &wins { win::keep_behind(*h, fg); }
                    release(&mut btn_down, &mut rbtn_down);
                    prev = reader.poll().unwrap_or_default(); circ_since = None; circ_fired = false; esc_since = None;
                    continue;
                }
                // (MaXMB's own window in front -- come back to with Alt+Tab or a click, or it kept the
                // front as the sign-in window opened --: the sign-in window in front last brought up over it)
                if cur.is_none() && win::is_visible(back_h) && crate::focus::main_hwnd(&app) == Some(fg)
                    && last_raise.map_or(true, |t| t.elapsed() >= Duration::from_millis(400)) {
                    last_raise = Some(Instant::now());
                    win::force_foreground(back_h);
                    crate::log::line("INFO", "accounts", &format!("sign-in window: MaXMB's window was in front: the sign-in window brought up over it ({})", if win::foreground() == back_h { "done" } else { "Windows didn't let it yet" }));
                }
                // (only while one of the sign-in's windows is in front)
                let Some((cur_l, h)) = cur else {
                    win::unclip();
                    release(&mut btn_down, &mut rbtn_down);
                    prev = reader.poll().unwrap_or_default(); circ_since = None; circ_fired = false; esc_since = None;
                    continue;
                };
                // the keyboard keys bound to the controller's buttons: those buttons (not while typing in a
                // field, nor with Ctrl / Alt held, so the page's own shortcuts still work)
                let typing = SIGNIN_TYPING.load(Ordering::SeqCst);
                let kb = {
                    let mut k = PadState::default();
                    let keys = PAD_KEYS.lock().map(|k| k.clone()).unwrap_or_default();
                    let bound_mod = keys.iter().any(|e| matches!(e.0, 0x10 | 0x11 | 0x12 | 0xA0..=0xA5));
                    if !typing && (bound_mod || (!win::key_down(0x11) && !win::key_down(0x12))) {
                        for (vk, a) in keys.iter() {
                            if !win::key_down(*vk as i32) { continue; }
                            match a.as_str() {
                                "enter" => k.buttons |= B_CROSS, "back" => k.buttons |= B_CIRCLE,
                                "options" => k.buttons |= B_TRIANGLE, "square" => k.buttons |= B_SQUARE,
                                "select" => k.buttons |= B_SELECT, "start" => k.buttons |= B_START,
                                "l1" => k.buttons |= B_L1, "r1" => k.buttons |= B_R1,
                                "l2" => k.buttons |= B_L2, "r2" => k.buttons |= B_R2,
                                "l3" => k.buttons |= B_L3, "r3" => k.buttons |= B_R3,
                                "up" => k.buttons |= B_UP, "down" => k.buttons |= B_DOWN,
                                "left" => k.buttons |= B_LEFT, "right" => k.buttons |= B_RIGHT,
                                "ls_up" => k.ly = -1.0, "ls_down" => k.ly = 1.0,
                                "ls_left" => k.lx = -1.0, "ls_right" => k.lx = 1.0,
                                _ => {}
                            }
                        }
                    }
                    k
                };
                let p = match reader.poll() {
                    Some(mut p) => { p.buttons |= kb.buttons; if kb.lx != 0.0 { p.lx = kb.lx; } if kb.ly != 0.0 { p.ly = kb.ly; } p }
                    None => kb,
                };
                if first { first = false; prev = p; }   // nothing held from the XMB fires
                if !announced { announced = true; crate::log::line("INFO", "accounts", "sign-in window in front: the controller and keyboard drive it as the Internet Browser's (left stick: pointer, ✕: click, △: right click, right stick: scroll, ○ held: cancel, L1 / R1: back / forward, L3: full screen, START: keyboard for the field, R3: screenshot)"); }
                let Some(area) = win::window_area(h) else { prev = p; continue };
                // (the pointer kept on the page, as in the browser -- Windows drops the clip as the front
                // changes: put again each time --; nothing outside it to press)
                win::clip_exact(area);
                if !centered { centered = true; win::center_cursor(area); win::wake_pointer(); }
                let pressed = |bit: u32| p.buttons & bit != 0 && prev.buttons & bit == 0;
                let shot = || { let _ = app.emit("xmb-pad", json!({ "screenshot": true })); };
                let cancel = |why: &str| {
                    crate::log::line("INFO", "accounts", &format!("sign-in window closed: cancelled ({why})"));
                    if let Some(w) = app.get_webview_window(&label) { let _ = w.close(); }
                };
                // another of the sign-in's windows (L2 / R2, the next-tab key): in front
                let switch = |step: i32| {
                    if wins.len() < 2 { return; }
                    let i = wins.iter().position(|(l, _)| *l == cur_l).unwrap_or(0) as i32;
                    let n = wins.len() as i32;
                    let (l, wh) = &wins[((i + step) % n + n) as usize % wins.len()];
                    if let Some(w) = app.get_webview_window(l) { let _ = w.show(); }
                    win::force_foreground(*wh);
                };
                let fullscreen = || {
                    if let Some(w) = app.get_webview_window(&cur_l) { let on = w.is_fullscreen().unwrap_or(false); let _ = w.set_fullscreen(!on); }
                };
                // ---- keys read directly (as the browser's): screenshot, full screen, next tab, music, Esc held
                {
                    let mods = win::key_down(0x11) || win::key_down(0x12) || win::key_down(0x10);
                    let mut now_keys: Vec<u32> = Vec::new();
                    let shot_vk = SHOT_VK.load(Ordering::SeqCst);
                    let fs_vk = FS_VK.load(Ordering::SeqCst);
                    let tab_vk = TAB_VK.load(Ordering::SeqCst);
                    for vk in [shot_vk, fs_vk, tab_vk] { if vk != 0 && win::key_down(vk as i32) { now_keys.push(vk); } }
                    let music = MUSIC_KEYS.lock().map(|k| k.clone()).unwrap_or_default();
                    for (vk, _) in &music { if *vk != 0 && win::key_down(*vk as i32) && !now_keys.contains(vk) { now_keys.push(*vk); } }
                    let new = |vk: u32| vk != 0 && now_keys.contains(&vk) && !keys_was.contains(&vk);
                    if new(shot_vk) { shot(); }
                    if new(fs_vk) && !mods { fullscreen(); }
                    // (Tab: between the sign-in's windows when its page opened any; else the page's own Tab)
                    if new(tab_vk) && !mods && wins.len() > 1 { switch(1); }
                    for (vk, id) in &music { if new(*vk) { let _ = app.emit("xmb-pad", json!({ "music": id })); } }
                    keys_was = now_keys;
                    if win::key_down(0x1B) {
                        let t = *esc_since.get_or_insert_with(Instant::now);
                        if t.elapsed() >= Duration::from_millis(800) { esc_since = None; cancel("Esc held"); }
                    } else { esc_since = None; }
                }
                // ---- the pointer, the buttons, scrolling
                let scale = win::dpi_scale(h);
                let dz = 0.16f32;
                let curve = |v: f32| { let a = v.abs(); if a < dz { 0.0 } else { v.signum() * ((a - dz) / (1.0 - dz)).powf(1.7) } };
                acc_x += curve(p.lx) * 13.0 * scale;
                acc_y += curve(p.ly) * 13.0 * scale;
                let (dx, dy) = (acc_x.trunc(), acc_y.trunc());
                acc_x -= dx; acc_y -= dy;
                if dx != 0.0 || dy != 0.0 { win::move_cursor(dx as i32, dy as i32, area); }
                acc_w += -curve(p.ry) * 16.0;
                let wv = acc_w.trunc(); acc_w -= wv;
                if wv != 0.0 { win::wheel_raw(wv as i32); }
                // ✕: the left button, held as long as ✕ is (grab / drag)
                if pressed(B_CROSS) && !btn_down {
                    win::mouse_button(true); btn_down = true;
                    if let Ok(d) = CURSOR_DIR.lock() { if let Some(d) = d.as_ref() { win::cursor_mode(d, "click"); } }
                } else if p.buttons & B_CROSS == 0 && btn_down {
                    win::mouse_button(false); btn_down = false;
                    *SIGNIN_TAP.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
                    if let Ok(d) = CURSOR_DIR.lock() { if let Some(d) = d.as_ref() { win::cursor_mode(d, "normal"); } }
                }
                // △: the right button (the page's own menu), held as long as △ is
                if pressed(B_TRIANGLE) && !rbtn_down { win::mouse_right(true); rbtn_down = true; }
                else if p.buttons & B_TRIANGLE == 0 && rbtn_down { win::mouse_right(false); rbtn_down = false; }
                if pressed(B_R3) { shot(); }
                if pressed(B_L1) { if let Some(w) = app.get_webview_window(&cur_l) { let _ = w.eval("history.back()"); } }
                if pressed(B_R1) { if let Some(w) = app.get_webview_window(&cur_l) { let _ = w.eval("history.forward()"); } }
                if pressed(B_L2) { switch(-1); }
                if pressed(B_R2) { switch(1); }
                if pressed(B_L3) { fullscreen(); }
                if pressed(B_START) {
                    // the keyboard for the field chosen (a field in a frame: typed as keys)
                    SIGNIN_OSK.store(true, Ordering::SeqCst);
                    if let Some(w) = app.get_webview_window(&cur_l) {
                        let _ = w.eval(&format!(r#"(function(){{try{{if(window.__mxReport){{window.__mxReport(window.__mxDeep(),false);return;}}}}catch(x){{}}
var pw=1;try{{var e=document.activeElement;while(e&&e.shadowRoot&&e.shadowRoot.activeElement)e=e.shadowRoot.activeElement;
if(e&&e.tagName!=="IFRAME")pw=(e.tagName==="INPUT"&&String(e.type||"").toLowerCase()==="password")?1:0;}}catch(x){{}}location.replace("{SIGNIN_FIELD}?frame=1&none=1&pw="+pw);}})();"#));
                    }
                }
                // ○: a tap closes a window the page opened (the sign-in window itself: nothing), held -> cancel
                if pressed(B_CIRCLE) { circ_since = Some(Instant::now()); circ_fired = false; }
                if p.buttons & B_CIRCLE != 0 {
                    if let Some(t) = circ_since { if !circ_fired && t.elapsed() >= Duration::from_millis(600) { circ_fired = true; cancel("○ held"); } }
                } else if circ_since.take().is_some() {
                    if !circ_fired && cur_l != label {
                        crate::log::line("INFO", "accounts", "sign-in: a window its page opened closed with ○");
                        if let Some(w) = app.get_webview_window(&cur_l) { let _ = w.close(); }
                    }
                    circ_fired = false;
                }
                prev = p;
            }
            #[cfg(not(windows))]
            { let _ = (&mut reader, &mut acc_x, &mut acc_y, &mut acc_w, &mut btn_down, &mut rbtn_down, &mut prev, &mut first, &mut centered,
                &mut circ_since, &mut circ_fired, &mut esc_since, &mut keys_was, &mut away, &mut announced, &mut last_raise, &label, &app); }
        }
        #[cfg(windows)]
        { if btn_down { win::mouse_button(false); } if rbtn_down { win::mouse_right(false); } win::unclip(); }
    });
    SignInControls { app: app_keep, stop, thread: Some(thread) }
}

#[cfg(all(test, target_os = "linux"))]
mod signin_window_tests {
    use super::*;
    /// A window the sign-in's page asks for (window.open: "Sign in with Steam"...) opens in the sign-in
    /// window itself (no window of its own), and the page closing itself brings it back to the sign-in
    /// page (WebKitGTK here; WebView2 on Windows).
    #[test]
    fn a_window_the_page_opens_is_the_same_window() {
        if std::env::var("XMB_APP_TEST").ok().as_deref() != Some("1") { return; }
        let mut app = tauri::Builder::default().any_thread().build(tauri::generate_context!()).expect("the app");
        let h = app.handle().clone();
        let ctl = signin_controls(&h, "signintest");
        let (h2, h3) = (h.clone(), h.clone());
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        let w = tauri::WebviewWindowBuilder::new(&app, "signintest", tauri::WebviewUrl::App("popup.html".into()))
            .visible(false)
            .initialization_script(signin_script())
            .on_new_window(move |u, f| signin_new_window(&h2, "signintest", u, f))
            .on_navigation(move |u| {
                let s = u.as_str();
                if s.starts_with(SIGNIN_CLOSE) { signin_closed(&h3, "signintest"); return false; }
                if u.host_str() == Some("result.invalid") { let _ = tx.send(u.query().unwrap_or("").to_string()); return false; }
                true })
            .build().expect("the window");
        let t0 = Instant::now();
        let (mut step, mut log) = (0, Vec::new());
        let start = w.url().unwrap().to_string();
        while t0.elapsed() < Duration::from_secs(40) && step < 4 {
            #[allow(deprecated)] // (tauri 2.13: run_return suggested; the test drives the loop itself while it waits)
            app.run_iteration(|_, _| {});
            if let Ok(r) = rx.try_recv() { log.push(r); }
            let at = w.url().map(|u| u.to_string()).unwrap_or_default();
            match step {
                0 if t0.elapsed() > Duration::from_millis(800) => {
                    let _ = w.eval(r#"(function(){var p=window.open("data:text/html,<title>other</title>other","_blank","width=500,height=400");location.href="https://result.invalid/?"+(p?"window":"none");})()"#);
                    step = 1;
                }
                1 if at.starts_with("data:") => { let _ = w.eval("window.close()"); step = 2; }
                2 if at == start => { step = 3; }
                3 => { step = 4; }
                _ => {}
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        eprintln!("sign-in window: steps {step}, page said {log:?}, tabs {:?}, at {:?}", SIGNIN_TABS.lock().unwrap(), w.url().map(|u| u.to_string()));
        assert_eq!(log.first().map(String::as_str), Some("none"), "no window of its own: {log:?}");
        assert!(step >= 3, "opened in the sign-in window, then back to the sign-in page on close (step {step})");
        assert!(SIGNIN_TABS.lock().unwrap().is_empty());
        drop(ctl);
    }
}
