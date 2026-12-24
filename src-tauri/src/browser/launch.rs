//! Internet Browser: launching LibreWolf, the controller thread, the watchdog and closing.

use super::*;

// ---------------------------------------------------------------------------
// launch / watchdog / close
// ---------------------------------------------------------------------------

/// A session's secret (128 bits): every request of the helper's carries it (server.rs), so nothing
/// else on this computer -- a page in any browser, another program -- can read what the on-screen
/// keyboard types, or act as the helper. From Windows' own random source (std's RandomState keys,
/// new for each), with the time and a count mixed in.
pub(super) fn new_token() -> String {
    use std::hash::{BuildHasher, Hasher};
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let c = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let part = |salt: u64| { let mut h = std::collections::hash_map::RandomState::new().build_hasher(); h.write_u128(n); h.write_u64(c); h.write_u64(salt); h.finish() };
    format!("{:016x}{:016x}", part(1), part(2))
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(super) fn ui_marker(app: &AppHandle) -> PathBuf {
    crate::paths::browser_dir(app).join(".xmb_ui_active")
}

/// The app's window always on top (while the browser window gets into place
/// behind it), or back to normal.
#[cfg(windows)]
pub(super) fn app_topmost(app: &AppHandle, on: bool) {
    use tauri::Manager;
    if let Some(w) = app.get_webview_window("main") { let _ = w.set_always_on_top(on); }
}

/// The app back in front with its page focused (again a few times while
/// LibreWolf's window goes away), so the controller works on it at once.
#[cfg(windows)]
pub(super) fn focus_app(app: &AppHandle) {
    crate::focus::bring_to_front(app);
}

/// A browser session is going on (starting, showing or closing).
pub fn session_active() -> bool { sess().open || LAUNCHING.load(Ordering::SeqCst) }
/// A Windows file / folder window is open (its controller pointer is on).
pub(super) static PICKING: AtomicBool = AtomicBool::new(false);
pub fn picker_active() -> bool { PICKING.load(Ordering::SeqCst) }

pub(super) fn launch(app: &AppHandle, mode: String, value: Option<String>,
          rect: (i32, i32, i32, i32), css: (f64, f64, f64, f64)) -> Result<(), String> {
    if LAUNCHING.swap(true, Ordering::SeqCst) {
        return Err("busy".into());
    }
    let r = launch_inner(app, mode, value, rect, css);
    LAUNCHING.store(false, Ordering::SeqCst);
    if let Err(e) = &r {
        {
            let mut st = sess();
            if st.open {
                st.open = false;
                st.gen += 1;
            }
            if e != "cancelled" {
                st.phase = "failed".into();
            }
        }
        // undo anything the failed launch already changed
        #[cfg(windows)]
        {
            if ui_marker(app).exists() {
                win::end_browser_ui();
                let _ = std::fs::remove_file(ui_marker(app));
            }
        }
    }
    r
}

pub(super) fn launch_inner(app: &AppHandle, mode: String, value: Option<String>,
                rect: (i32, i32, i32, i32), css: (f64, f64, f64, f64)) -> Result<(), String> {
    if sess().open {
        close_session(app);
    }
    let (gen, token) = {
        let mut st = sess();
        st.gen += 1;
        st.open = true;
        st.phase = "starting".into();
        st.token = new_token();
        st.mode = mode;
        st.value = value.unwrap_or_default();
        st.rect = rect;
        st.css = css;
        st.hidden = false;
        st.hwnd = 0;
        st.marked = false;
        st.fullscreen = false;
        st.lw_fullscreen = false;
        st.want_cursor = false;
        st.away = false;
        st.settled = false;
        st.started = None;
        st.focus = false;
        st.focus_value.clear();
        st.title.clear();
        st.url.clear();
        st.hover.clear();
        st.cmds.clear();
        (st.gen, st.token.clone())
    };

    let bin = ensure_browser_binary(app)?;
    if !sess().open || sess().gen != gen {
        return Err("cancelled".into());
    }
    let prof = profile_dir(app);
    ensure_setup(app, &bin, &prof)?;
    {
        let mut st = sess();
        st.bin_dir = bin.parent().map(|p| p.to_path_buf()).unwrap_or_default();
        st.parked.clear();
        #[cfg(windows)]
        { st.pre_windows = win::librewolf_windows(&st.bin_dir); }
    }
    start_server();
    let snap = if profile_in_use(&prof) { None } else { Some(read_xul_geometry(&prof)) };
    if snap.is_some() {
        // LibreWolf opens its window right where the panel is (no jump)
        let (x, y, w, h) = css;
        write_xul_geometry(&prof, &Some(json!({ "screenX": x.round().to_string(), "screenY": y.round().to_string(),
            "width": w.round().to_string(), "height": h.round().to_string(), "sizemode": "normal" })));
    }
    {
        let mut st = sess();
        st.profile = prof.clone();
        st.xul_snapshot = snap;
        st.started = Some(Instant::now());
    }

    #[cfg(windows)]
    {
        let _ = std::fs::write(ui_marker(app), b"1");
        let cdir = crate::paths::browser_dir(app).join("cursors");
        if let Ok(mut d) = CURSOR_DIR.lock() { *d = Some(cdir.clone()); }
        // (the taskbar: hidden only with MaXMB in full screen; in a window it stays, as for any program)
        let full = { use tauri::Manager; app.get_webview_window("main").and_then(|w| w.is_fullscreen().ok()).unwrap_or(true) };
        crate::log::line("INFO", "browser", if full { "MaXMB in full screen: the taskbar hidden while browsing" } else { "MaXMB in a window: the taskbar left as it is while browsing" });
        win::begin_browser_ui(&cdir, full);
    }

    let mut cmd = Command::new(&bin);
    cmd.arg("--profile").arg(&prof)
        .arg("--new-window").arg(format!("http://127.0.0.1:{PORT}/xmb/open?t={token}"))
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(dir) = bin.parent() {
        cmd.current_dir(dir);
    }
    // LibreWolf's launcher process hands off to the real browser and exits; we
    // don't keep its handle (the window is found by its title marker instead).
    cmd.spawn().map_err(|e| format!("launch LibreWolf: {e}"))?;

    start_watchdog(app.clone(), gen);
    start_pad_thread(app.clone(), gen);
    Ok(())
}

/// Controller support while the browser session is up. With LibreWolf in the
/// foreground the webview gets no gamepad input, so the controller is read
/// natively (see gamepad.rs). While the page is showing:
///   * left stick → pointer, ✕ → left button (hold and move = grab / drag),
///     right stick → scroll up / down;
///   * ○ → close the current window (tab), ○ held → exit the browser;
///   * START → enter an address (the app's on-screen keyboard);
///   * L1 / R1 → back / forward, L2 / R2 → the window on the left / right;
///   * L3 → full screen on / off (the pointer may then roam the whole screen).
/// Anywhere: R3 takes a screenshot. While the page isn't
/// showing (loading, or the on-screen keyboard is up) every press goes to the
/// app as an `xmb-pad` event (with the XMB's own auto-repeat) instead.
pub(super) fn start_pad_thread(app: AppHandle, gen: u64) {
    use crate::gamepad::*;
    use tauri::Emitter;
    std::thread::spawn(move || {
        let mut reader = Reader::new();
        let mut prev = PadState::default();
        let mut announced = false;
        let (mut acc_x, mut acc_y, mut acc_w) = (0.0f32, 0.0f32, 0.0f32);
        let mut dir: Option<&'static str> = None;
        let mut dir_next = Instant::now();
        let mut rs_next = Instant::now();
        let mut rep_at: [Option<Instant>; 5] = [None; 5];
        let mut btn_down = false;
        #[cfg(windows)]
        let mut rbtn_down = false;
        #[cfg(windows)]
        let mut esc_since: Option<Instant> = None;
        #[cfg(windows)]
        let mut esc_fired = false;
        #[cfg(windows)]
        let mut shot_key_was = false;
        #[cfg(windows)]
        let mut tab_key_was = false;
        #[cfg(windows)]
        let mut fs_key_was = false;
        #[cfg(windows)]
        let mut music_was: Vec<u32> = Vec::new();
        // ○: a tap closes the window (on release), holding it ~0.6 s exits
        let mut circ_since: Option<Instant> = None;
        let mut circ_fired = false;
        let tick = Duration::from_millis(8);
        loop {
            std::thread::sleep(tick);
            let (open, cur_gen, hwnd, hidden, rect, phase, typing, away) = {
                let st = sess();
                (st.open, st.gen, st.hwnd, st.hidden, page_rect(&st), st.phase.clone(), st.focus, st.away)
            };
            if !open || cur_gen != gen {
                #[cfg(windows)]
                if btn_down { win::mouse_button(false); }
                #[cfg(windows)]
                if rbtn_down { win::mouse_right(false); }
                break;
            }
            // Another program in front: the controller and the keys read here (Esc held, the screenshot,
            // music and full screen keys) do nothing -- the pointer isn't moved or clicked over that
            // program --; a button held through it isn't a press on coming back
            if away {
                #[cfg(windows)]
                {
                    if btn_down { win::mouse_button(false); btn_down = false; }
                    if rbtn_down { win::mouse_right(false); rbtn_down = false; }
                    esc_since = None; esc_fired = false;
                    shot_key_was = true; tab_key_was = true; fs_key_was = true;
                    music_was = MUSIC_KEYS.lock().map(|k| k.iter().map(|(vk, _)| *vk).collect()).unwrap_or_default();
                }
                prev = reader.poll().unwrap_or_default();
                circ_since = None; circ_fired = false;
                dir = None; rep_at = [None; 5];
                acc_x = 0.0; acc_y = 0.0; acc_w = 0.0;
                continue;
            }
            // Keyboard exit: holding Esc for ~0.8 s while the page is showing
            // closes the browser (a quick Esc still reaches the page as usual).
            #[cfg(windows)]
            {
                let showing = hwnd != 0 && !hidden;
                if showing && win::key_down(0x1B) {
                    let t = *esc_since.get_or_insert_with(Instant::now);
                    if !esc_fired && t.elapsed() >= Duration::from_millis(800) {
                        esc_fired = true;
                        let _ = app.emit("xmb-pad", json!({ "exit": true }));
                    }
                } else {
                    esc_since = None;
                    esc_fired = false;
                }
            }
            // the screenshot key, read directly while LibreWolf has focus
            #[cfg(windows)]
            {
                let vk = SHOT_VK.load(Ordering::SeqCst) as i32;
                let down = vk != 0 && hwnd != 0 && !hidden && win::key_down(vk);
                if down && !shot_key_was { let _ = app.emit("xmb-pad", json!({ "screenshot": true })); }
                shot_key_was = down;
                // the next-tab key (Tab): the next tab, left to right and round
                // (read here, so it works on every page; the helper only keeps
                // the page from also moving its focus); not with Ctrl / Alt / Shift
                let tvk = TAB_VK.load(Ordering::SeqCst) as i32;
                let mods = win::key_down(0x11) || win::key_down(0x12) || win::key_down(0x10);
                let tdown = tvk != 0 && hwnd != 0 && !hidden && !mods && win::foreground() == hwnd && win::key_down(tvk);
                if tdown && !tab_key_was {
                    let mut st = sess();
                    if st.open && st.gen == gen { st.cmds.push(json!({ "cmd": "nexttab", "value": null })); }
                }
                tab_key_was = tdown;
                // the music keys: the background music, as in the menus
                {
                    let keys = MUSIC_KEYS.lock().map(|k| k.clone()).unwrap_or_default();
                    let fg = hwnd != 0 && !hidden && win::foreground() == hwnd;
                    let now: Vec<u32> = keys.iter().filter(|(vk, _)| fg && *vk != 0 && win::key_down(*vk as i32)).map(|(vk, _)| *vk).collect();
                    for (vk, id) in keys.iter() {
                        if now.contains(vk) && !music_was.contains(vk) { let _ = app.emit("xmb-pad", json!({ "music": id })); }
                    }
                    music_was = now;
                }
                // the browser's full screen key, when it isn't F11 (LibreWolf's own)
                let fvk = FS_VK.load(Ordering::SeqCst) as i32;
                let fdown = fvk != 0 && fvk != 0x7A && hwnd != 0 && !hidden && !mods && win::foreground() == hwnd && win::key_down(fvk);
                if fdown && !fs_key_was { toggle_fullscreen(gen); }
                fs_key_was = fdown;
            }
            // keyboard keys bound to controller buttons: while LibreWolf has
            // focus they're the controller (not while typing in a page's field,
            // nor with Ctrl / Alt held, so the browser's own shortcuts still work)
            #[cfg(windows)]
            let kb = {
                let mut k = PadState::default();
                let fg = hwnd != 0 && !hidden && win::foreground() == hwnd;
                let keys = PAD_KEYS.lock().map(|k| k.clone()).unwrap_or_default();
                // (a modifier bound as a button itself doesn't count as a shortcut)
                let bound_mod = keys.iter().any(|e| matches!(e.0, 0x10 | 0x11 | 0x12 | 0xA0..=0xA5));
                if fg && !typing && (bound_mod || (!win::key_down(0x11) && !win::key_down(0x12))) {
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
            #[cfg(not(windows))]
            let kb = { let _ = typing; PadState::default() };
            let kb_on = kb.buttons != 0 || kb.lx != 0.0 || kb.ly != 0.0;
            let polled = reader.poll();
            let from_pad = polled.is_some();
            // (no controller: the keyboard alone, or nothing; a key let go still
            // counts as a release, as a button would)
            let p = match polled {
                Some(mut p) => {
                    p.buttons |= kb.buttons;
                    if kb.lx != 0.0 { p.lx = kb.lx; }
                    if kb.ly != 0.0 { p.ly = kb.ly; }
                    p
                }
                None if kb_on || prev.buttons != 0 => kb,
                None => {
                    prev = PadState::default();
                    circ_since = None; circ_fired = false;
                    continue;
                }
            };
            if !announced && from_pad {
                announced = true;
                let _ = app.emit("xmb-pad", json!({ "native": true }));
            }
            let emit = |a: &str| { let _ = app.emit("xmb-pad", json!({ "a": a, "kb": !from_pad })); };
            let shot = || { let _ = app.emit("xmb-pad", json!({ "screenshot": true })); };
            let cmd = |c: &str| { let mut st = sess(); if st.open && st.gen == gen { st.cmds.push(json!({ "cmd": c, "value": null })); } };
            let pressed = |bit: u32| p.buttons & bit != 0 && prev.buttons & bit == 0;
            // the page is showing (not loading, no on-screen keyboard over it)
            let live = hwnd != 0 && !hidden && (phase == "ready" || phase == "nohelper");
            let now = Instant::now();

            // ---- screenshots: R3
            if pressed(B_R3) { shot(); }
            if pressed(B_R1) { if live { cmd("forward"); } else { emit("r1"); } }

            if live {
                dir = None;
                // ○: tap = close this window, hold = exit (only a press that
                // started on the page counts)
                if pressed(B_CIRCLE) { circ_since = Some(now); circ_fired = false; }
                if p.buttons & B_CIRCLE != 0 {
                    if let Some(t) = circ_since {
                        if !circ_fired && t.elapsed() >= Duration::from_millis(600) {
                            circ_fired = true;
                            let _ = app.emit("xmb-pad", json!({ "exit": true }));
                        }
                    }
                } else if circ_since.take().is_some() {
                    if !circ_fired { cmd("closetab"); }
                    circ_fired = false;
                }
                if pressed(B_START) { emit("start"); }               // enter an address
                // △: the right mouse button (the page's own context menu), held as long as △ is
                #[cfg(windows)]
                {
                    if pressed(B_TRIANGLE) && !rbtn_down { win::mouse_right(true); rbtn_down = true; }
                    else if p.buttons & B_TRIANGLE == 0 && rbtn_down { win::mouse_right(false); rbtn_down = false; }
                }
                if pressed(B_L1) { cmd("back"); }
                if pressed(B_L2) { cmd("prevtab"); }
                if pressed(B_R2) { cmd("nexttab"); }
                if pressed(B_L3) { toggle_fullscreen(gen); }
            } else {
                // a ○ held from the page (exit) or the keyboard doesn't carry over
                if circ_since.take().is_some() { circ_fired = false; }
                let edges = [(B_CROSS, "enter"), (B_CIRCLE, "back"), (B_TRIANGLE, "options"), (B_SQUARE, "square"),
                             (B_SELECT, "select"), (B_START, "start"), (B_L1, "l1"),
                             (B_L2, "l2"), (B_R2, "r2"), (B_L3, "l3")];
                for (bit, a) in edges { if pressed(bit) { emit(a); } }
                // held buttons keep going on the on-screen keyboard (✕ typing,
                // □ deleting, L1 / R1 moving the cursor…): once, then after a
                // moment over and over until let go (the app only uses these
                // "rep" presses while the keyboard is open)
                let reps = [(B_CROSS, "enter"), (B_TRIANGLE, "options"), (B_SQUARE, "square"), (B_L1, "l1"), (B_R1, "r1")];
                for (k, (bit, a)) in reps.iter().enumerate() {
                    if pressed(*bit) { rep_at[k] = Some(now + Duration::from_millis(420)); }
                    else if p.buttons & bit == 0 { rep_at[k] = None; }
                    else if let Some(t) = rep_at[k] {
                        if now >= t { rep_at[k] = Some(now + Duration::from_millis(75)); let _ = app.emit("xmb-pad", json!({ "a": a, "rep": true })); }
                    }
                }
                let d = if p.buttons & B_UP != 0 { Some("up") } else if p.buttons & B_DOWN != 0 { Some("down") }
                    else if p.buttons & B_LEFT != 0 { Some("left") } else if p.buttons & B_RIGHT != 0 { Some("right") }
                    else if p.ly < -0.5 { Some("up") } else if p.ly > 0.5 { Some("down") }
                    else if p.lx < -0.5 { Some("left") } else if p.lx > 0.5 { Some("right") } else { None };
                match d {
                    Some(x) if dir != Some(x) => { dir = Some(x); emit(x); dir_next = now + Duration::from_millis(380); }
                    Some(x) => if now >= dir_next { emit(x); dir_next = now + Duration::from_millis(130); },
                    None => dir = None,
                }
                // the right stick (it moves the on-screen keyboard), about 60
                // times a second while it's pushed
                if (p.rx.abs() > 0.2 || p.ry.abs() > 0.2) && now >= rs_next {
                    rs_next = now + Duration::from_millis(16);
                    let _ = app.emit("xmb-pad", json!({ "rs": [p.rx, p.ry] }));
                }
            }

            // ---- the pointer and scrolling: only while the page is showing
            #[cfg(windows)]
            {
                if live {
                    let scale = win::dpi_scale(hwnd);
                    let dz = 0.16f32;
                    let curve = |v: f32| { let a = v.abs(); if a < dz { 0.0 } else { v.signum() * ((a - dz) / (1.0 - dz)).powf(1.7) } };
                    let speed = 13.0 * scale;   // px per 8 ms tick at full tilt
                    acc_x += curve(p.lx) * speed;
                    acc_y += curve(p.ly) * speed;
                    let (dx, dy) = (acc_x.trunc(), acc_y.trunc());
                    acc_x -= dx; acc_y -= dy;
                    if dx != 0.0 || dy != 0.0 { win::move_cursor(dx as i32, dy as i32, rect); }
                    // ✕: press / grab (only a press that started on the page)
                    if pressed(B_CROSS) && !btn_down { win::mouse_button(true); btn_down = true; }
                    else if p.buttons & B_CROSS == 0 && btn_down { win::mouse_button(false); btn_down = false; }
                    // right stick: scroll, faster the further it's pushed
                    // (wheel units per tick; 120 = one notch)
                    acc_w += -curve(p.ry) * 16.0;
                    let w = acc_w.trunc();
                    acc_w -= w;
                    if w != 0.0 { win::wheel_raw(w as i32); }
                } else {
                    acc_x = 0.0; acc_y = 0.0; acc_w = 0.0;
                    if btn_down { win::mouse_button(false); btn_down = false; }
                }
            }
            #[cfg(not(windows))]
            let _ = (rect, &mut acc_x, &mut acc_y, &mut acc_w, &mut btn_down);
            prev = p;
        }
    });
}


/// A pointer LibreWolf left hidden. Now and then, after a page has hidden the
/// pointer itself (a playing video, its full screen left with the controller),
/// the pointer stayed hidden when it shouldn't any more, until the window was
/// left and clicked again. When the page wants the pointer seen (helper.js) but
/// Windows still shows none for a moment: first a small move of the pointer, as
/// a real mouse makes; then, if still hidden, the pointer taken out of the page
/// and back in (LibreWolf sets its pointer again as it comes in). Logged, so it
/// can be followed if it happens anyway.
#[cfg(windows)]
#[derive(Default)]
pub(super) struct PointerStuck { since: Option<Instant>, stage: u8 }
#[cfg(windows)]
impl PointerStuck {
    fn tick(&mut self, wanted: bool, hwnd: isize, rect: (i32, i32, i32, i32), full: bool) {
        if !wanted || !win::pointer_hidden() {
            if self.stage >= 1 {
                crate::log::line("INFO", "browser", &format!("the pointer is seen again (after {})",
                    if self.stage == 1 { "a small move" } else { "taking it out of the page and back" }));
            }
            *self = Self::default();
            return;
        }
        let t = self.since.get_or_insert_with(Instant::now).elapsed();
        if self.stage == 0 && t >= Duration::from_millis(600) {
            crate::log::line("INFO", "browser", &format!("the pointer stayed hidden while the page wants it seen ({}): a small move", win::pointer_state()));
            win::wake_pointer();
            self.stage = 1;
        } else if self.stage == 1 && t >= Duration::from_millis(1200) {
            if !full && win::reenter_pointer(hwnd, rect) { self.stage = 2; }
            else { self.stage = 3; crate::log::line("WARN", "browser", &format!("the pointer is still hidden ({})", win::pointer_state())); }
        } else if self.stage == 2 && t >= Duration::from_millis(1800) {
            crate::log::line("WARN", "browser", &format!("the pointer is still hidden ({})", win::pointer_state()));
            self.stage = 3;
        }
    }
}

pub(super) fn start_watchdog(app: AppHandle, gen: u64) {
    std::thread::spawn(move || {
        #[cfg(windows)]
        let mut centered = false;
        #[cfg(windows)]
        let mut seen_window = false;
        #[cfg(windows)]
        let (bin_dir, pre) = { let st = sess(); (st.bin_dir.clone(), st.pre_windows.clone()) };
        #[cfg(windows)]
        let mut in_place_since: Option<Instant> = None;
        #[cfg(windows)]
        let mut app_on_top = false;
        #[cfg(windows)]
        let mut stuck = PointerStuck::default();
        loop {
            let waiting = { let st = sess(); st.hwnd == 0 || !st.settled };
            std::thread::sleep(Duration::from_millis(if waiting { 15 } else { 150 }));
            let (open, cur_gen, hwnd, hidden, rect, marked, started, phase, settled) = {
                let st = sess();
                // (in LibreWolf's own full screen the window is left to it, see
                // enforce(); the panel is where it goes back to)
                let r = if st.lw_fullscreen && !st.fullscreen { st.rect } else { page_rect(&st) };
                (st.open, st.gen, st.hwnd, st.hidden, r, st.marked, st.started, st.phase.clone(), st.settled)
            };
            if !open || cur_gen != gen {
                #[cfg(windows)]
                if app_on_top { app_topmost(&app, false); }
                break;
            }
            let elapsed = started.map(|t| t.elapsed()).unwrap_or_default();
            #[cfg(windows)]
            {
                // the app is kept on top until the window is in place, so
                // nothing LibreWolf does while it loads (like bringing itself
                // to the front) can show it early
                if !settled && !app_on_top { app_on_top = true; app_topmost(&app, true); }
                if hwnd == 0 {
                    let h = win::find_xmb_window();
                    if h != 0 {
                        let mut st = sess();
                        if st.gen == gen { st.hwnd = h; }
                        continue;
                    }
                    // Safeguard: every new LibreWolf window is hidden the moment
                    // it appears, so nothing can be seen, clicked or closed
                    // before it's in place; the page's own window ("[XMB]…",
                    // already opened at the panel's spot) is shown by
                    // enforce() below. If the windows vanish (closed, or
                    // LibreWolf quit), the browser screen closes instead of
                    // loading forever.
                    let mut parked = sess().parked.clone();
                    parked.retain(|h| win::is_window(*h));
                    for w in win::librewolf_windows(&bin_dir) {
                        if pre.contains(&w) { continue; }
                        win::hide(w);
                        if !parked.contains(&w) { parked.push(w); }
                    }
                    if let Some(&h) = parked.iter().find(|h| win::title_is_xmb(**h)) {
                        parked.retain(|x| *x != h);
                        let mut st = sess();
                        if st.gen == gen { st.hwnd = h; st.parked = parked; }
                        continue;
                    }
                    if !parked.is_empty() { seen_window = true; }
                    else if seen_window && elapsed > Duration::from_secs(2) {
                        finish_close(&app, gen);
                        break;
                    }
                    sess().parked = parked;
                    if elapsed > Duration::from_secs(45) {
                        set_phase("failed");
                    }
                    continue;
                }
                if !win::is_window(hwnd) {
                    // you (or LibreWolf) closed the window
                    {
                        let mut st = sess();
                        if st.gen == gen { st.hwnd = 0; }
                    }
                    finish_close(&app, gen);
                    break;
                }
                if !marked && phase == "starting" && elapsed > Duration::from_secs(10) {
                    set_phase("nohelper");
                }
                // Another program in front (Alt+Tab, a click on it): the pointer, the window kept above
                // the others, the browser's cursors and the hidden taskbar let go of, and nothing of
                // the below done, until the browser or MaXMB is in front again (then all taken back)
                if settled {
                    let fg = win::foreground();
                    let front = front_of(win::window_pid(fg), win::window_pid(hwnd), std::process::id());
                    let away = sess().away;
                    if let Some(a) = away_change(away, front) {
                        { let mut st = sess(); if st.gen == gen { st.away = a; } }
                        if a {
                            win::let_go(hwnd, fg);
                            centered = true;   // (not moved to the page's middle on coming back)
                            crate::log::line("INFO", "browser", &format!("another program in front ({}): the pointer let go, the browser no longer kept above other windows, Windows' cursors{} back", 
                                { let n = win::program_name(fg); if n.is_empty() { "not known".to_string() } else { n } },
                                if win::taskbar_hidden() { " and the taskbar" } else { "" }));
                        } else {
                            if let Some(d) = CURSOR_DIR.lock().ok().and_then(|d| d.clone()) { win::take_back(&d); }
                            let raised = crate::focus::main_hwnd(&app).map(|m| win::raise_app(m, hwnd));
                            crate::log::line("INFO", "browser", &format!("the browser or MaXMB in front again: {}, the pointer kept on the page, the browser above them and its cursors back",
                                match &raised {
                                    None => "MaXMB's window not known (not raised)".to_string(),
                                    Some((ok, put)) => format!("MaXMB {} other programs' windows{}", if *ok { "above" } else { "NOT above all" },
                                        if put.is_empty() { String::new() } else { format!(" ({} put behind it)", put.join(", ")) }),
                                }));
                        }
                    }
                    if sess().away { win::keep_behind(hwnd, fg); continue; }
                }
                // Until the window has reached the panel (sized and placed by the
                // helper, then held there for a moment) it stays BEHIND the app,
                // so it's never seen jumping into place; then it comes forward.
                // (LibreWolf's own full screen: the window is its business)
                let lw_full = { let st = sess(); st.lw_fullscreen && !st.fullscreen };
                if lw_full && settled && !hidden { win::keep_topmost(hwnd); }
                else { win::enforce(hwnd, rect, hidden, !settled); }
                if !settled {
                    if (marked || phase == "nohelper") && win::at_rect(hwnd, rect) {
                        let t = *in_place_since.get_or_insert_with(Instant::now);
                        if t.elapsed() >= Duration::from_millis(250) {
                            let mut st = sess();
                            if st.gen == gen { st.settled = true; }
                        }
                    } else {
                        in_place_since = None;
                    }
                    win::unclip();
                    continue;
                }
                if app_on_top { app_on_top = false; app_topmost(&app, false); }
                if marked && phase != "ready" {
                    set_phase("ready");
                }
                if !centered && !hidden {
                    // the page gets keyboard focus (so typing works at once)
                    win::force_foreground(hwnd);
                    win::center_cursor(rect);
                    centered = true;
                }
                // the pointer stays on the page (in full screen it may go anywhere)
                let full = { let st = sess(); st.fullscreen || st.lw_fullscreen };
                if hidden || full || !(phase == "ready" || phase == "nohelper") {
                    win::unclip();
                } else {
                    win::clip_to(hwnd, rect);
                }
                // (the browser's cursors as they should be: a press's let go of, full screen's change)
                if !hidden { if let Some(d) = CURSOR_DIR.lock().ok().and_then(|d| d.clone()) { win::keep_cursors(&d, full); } }
                let want = sess().want_cursor;
                stuck.tick(!hidden && phase == "ready" && want && win::foreground() == hwnd, hwnd, rect, full);
            }
            #[cfg(not(windows))]
            {
                let _ = (&app, hwnd, hidden, rect, settled);
                if marked && phase != "ready" {
                    set_phase("ready");
                } else if !marked && phase == "starting" && elapsed > Duration::from_secs(10) {
                    set_phase("nohelper");
                }
            }
        }
    });
}

/// Close the XMB window gracefully (WM_CLOSE) and put everything back.
pub(super) fn close_session(app: &AppHandle) {
    let gen = {
        let mut st = sess();
        if !st.open {
            return;
        }
        st.open = false;
        st.gen += 1;
        st.gen
    };
    #[cfg(windows)]
    {
        let hwnd = sess().hwnd;
        if hwnd != 0 && win::is_window(hwnd) {
            win::close_window(hwnd);
        } else {
            // closed while still starting: close the window when it shows up
            std::thread::spawn(move || {
                for _ in 0..80 {
                    std::thread::sleep(Duration::from_millis(250));
                    if sess().gen != gen || sess().open {
                        return;
                    }
                    let h = win::find_xmb_window();
                    if h != 0 {
                        win::close_window(h);
                        return;
                    }
                }
            });
        }
    }
    finish_close(app, gen);
}

/// Shared tail of closing (by the app or by the user closing the window).
pub(super) fn finish_close(app: &AppHandle, _gen: u64) {
    let (prof, snap) = {
        let mut st = sess();
        st.open = false;
        st.phase = "closed".into();
        st.hwnd = 0;
        st.hidden = false;
        st.fullscreen = false;
        st.lw_fullscreen = false;
        st.want_cursor = false;
        st.settled = false;
        st.focus = false;
        st.cmds.clear();
        (st.profile.clone(), st.xul_snapshot.take())
    };
    #[cfg(windows)]
    {
        let parked = std::mem::take(&mut sess().parked);
        for h in parked { if win::is_window(h) { win::close_window(h); } }
        win::end_browser_ui();
        let _ = std::fs::remove_file(ui_marker(app));
        app_topmost(app, false);
        focus_app(app);
    }
    #[cfg(not(windows))]
    let _ = app;
    if let Some(snap) = snap {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1500));
            for _ in 0..60 {
                if !profile_in_use(&prof) {
                    write_xul_geometry(&prof, &snap);
                    return;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        });
    }
}

/// Called once when the app starts: undo a browser session the app didn't get
/// to clean up (cursors / taskbar).
#[cfg_attr(not(windows), allow(unused_variables))]
pub fn on_app_start(app: &AppHandle) {
    #[cfg(windows)]
    {
        if ui_marker(app).exists() {
            win::end_browser_ui();
            let _ = std::fs::remove_file(ui_marker(app));
        }
    }
}

/// Called when the app is closing.
pub fn on_app_exit(app: &AppHandle) {
    close_session(app);
    #[cfg(windows)]
    {
        if ui_marker(app).exists() {
            win::end_browser_ui();
            let _ = std::fs::remove_file(ui_marker(app));
        }
    }
}
