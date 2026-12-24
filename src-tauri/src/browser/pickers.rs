//! Native file / folder pickers: the controller as the mouse.

use super::*;

// ---------------------------------------------------------------------------
// native file / folder pickers: the controller as the mouse
// ---------------------------------------------------------------------------

/// While a Windows file / folder dialog is open the XMB gets no input, so the
/// controller drives the dialog with the same controls as the Internet
/// Browser (and the same XMB cursors):
///   * left stick → pointer, ✕ → left button (hold and move = grab / drag),
///     right stick → scroll;
///   * ○ → close the dialog (Esc; held, the same);
///   * START → the address bar (Alt+D), L1 / R1 → back / forward
///     (Alt+Left / Alt+Right), L2 / R2 → the previous / next pane of the
///     dialog (Shift+F6 / F6), L3 → maximize / restore the dialog;
///   * R3 → screenshot.
/// Everything stops (and the normal cursors come back) when the guard drops.
pub struct PickerPointer {
    stop: std::sync::Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    #[cfg_attr(not(windows), allow(dead_code))]
    marker: PathBuf,
}

impl Drop for PickerPointer {
    fn drop(&mut self) {
        PICKING.store(false, Ordering::SeqCst);
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() { let _ = t.join(); }
        #[cfg(windows)]
        {
            // the browser keeps its own cursors while it's up
            if !sess().open {
                win::end_picker_ui();
                let _ = std::fs::remove_file(&self.marker);
            }
        }
    }
}

#[cfg_attr(not(windows), allow(unused_variables, unused_mut, unused_assignments))]
pub fn picker_pointer(app: &AppHandle) -> PickerPointer {
    use crate::gamepad::*;
    let stop = std::sync::Arc::new(AtomicBool::new(false));
    PICKING.store(true, Ordering::SeqCst);
    let marker = ui_marker(app);
    #[cfg(windows)]
    {
        let cdir = crate::paths::browser_dir(app).join("cursors");
        write_cursor_files(&cdir);
        let _ = std::fs::write(&marker, b"1");
        if let Ok(mut d) = CURSOR_DIR.lock() { *d = Some(cdir.clone()); }
        win::begin_picker_ui(&cdir);
    }
    let flag = stop.clone();
    let app = app.clone();
    let thread = std::thread::spawn(move || {
        use tauri::Emitter;
        #[cfg(windows)]
        use tauri::Manager;
        let mut reader = Reader::new();
        let (mut acc_x, mut acc_y, mut acc_w) = (0.0f32, 0.0f32, 0.0f32);
        let mut btn_down = false;
        // the ✕ / ○ that opened the picker may still be held: wait for a release
        let mut cross_armed = false;
        let mut circle_armed = false;
        let mut circle_was = false;
        let mut centered = false;
        #[cfg_attr(not(windows), allow(unused_mut, unused_variables))]
        let mut fallback = false;
        let mut prev_buttons = 0u32;
        let mut first = true;
        let started = Instant::now();
        while !flag.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(8));
            #[cfg(windows)]
            if !centered && started.elapsed() < Duration::from_secs(15) {
                // the file / folder window, once it's up: put in the middle of
                // the app's screen (Windows opens it at the top left), with the
                // pointer shown in its middle; without one after 1.5 s, the
                // pointer goes to the middle of the screen meanwhile, and to the
                // window's middle when it does open (it can take a while the
                // first time: the pointer was left over the app, where it's hidden)
                let dlg = win::own_dialog();
                if dlg != 0 {
                    centered = true;
                    let area = app.get_webview_window("main").and_then(|w| w.hwnd().ok())
                        .and_then(|h| win::window_area(h.0 as isize)).unwrap_or_else(win::screen_rect);
                    win::center_window(dlg, area);
                    win::center_on_foreground();
                } else if !fallback && started.elapsed() >= Duration::from_millis(1500) {
                    fallback = true;
                    win::center_on_foreground();
                }
            }
            let Some(p) = reader.poll() else { continue; };
            if first { first = false; prev_buttons = p.buttons; }   // nothing held from the XMB fires
            let edge = |bit: u32| p.buttons & bit != 0 && prev_buttons & bit == 0;
            let shot = || { let _ = app.emit("xmb-pad", json!({ "screenshot": true })); };
            // screenshots: R3
            if edge(B_R3) { shot(); }
            let r1_tap = edge(B_R1);
            #[cfg(windows)]
            {
                let rect = win::screen_rect();
                let scale = win::dpi_scale(win::foreground());
                let dz = 0.16f32;
                let curve = |v: f32| { let a = v.abs(); if a < dz { 0.0 } else { v.signum() * ((a - dz) / (1.0 - dz)).powf(1.7) } };
                let speed = 13.0 * scale;
                acc_x += curve(p.lx) * speed;
                acc_y += curve(p.ly) * speed;
                let (dx, dy) = (acc_x.trunc(), acc_y.trunc());
                acc_x -= dx; acc_y -= dy;
                if dx != 0.0 || dy != 0.0 { win::move_cursor(dx as i32, dy as i32, rect); }
                acc_w += -curve(p.ry) * 16.0;
                let w = acc_w.trunc();
                acc_w -= w;
                if w != 0.0 { win::wheel_raw(w as i32); }
                let cross = p.buttons & B_CROSS != 0;
                if !cross { cross_armed = true; }
                if cross && cross_armed && !btn_down {
                    win::mouse_button(true); btn_down = true;
                    if let Ok(d) = CURSOR_DIR.lock() { if let Some(d) = d.as_ref() { win::cursor_mode(d, "click"); } }
                } else if !cross && btn_down {
                    win::mouse_button(false); btn_down = false;
                    if let Ok(d) = CURSOR_DIR.lock() { if let Some(d) = d.as_ref() { win::cursor_mode(d, "normal"); } }
                }
                let circle = p.buttons & B_CIRCLE != 0;
                if !circle { circle_armed = true; }
                if circle && !circle_was && circle_armed { win::key_tap(0x1B); }   // Esc: close the dialog
                circle_was = circle;
                if edge(B_START) { win::key_combo(&[0x12, 0x44]); }       // Alt+D: address bar
                if edge(B_L1) { win::key_combo(&[0x12, 0x25]); }          // Alt+Left: back
                if r1_tap { win::key_combo(&[0x12, 0x27]); }              // Alt+Right: forward
                if edge(B_L2) { win::key_combo(&[0x10, 0x75]); }          // Shift+F6: previous pane
                if edge(B_R2) { win::key_tap(0x75); }                      // F6: next pane
                if edge(B_L3) { win::toggle_maximize(win::foreground()); }
            }
            prev_buttons = p.buttons;
            #[cfg(not(windows))]
            let _ = (p, r1_tap, &mut acc_x, &mut acc_y, &mut acc_w,
                     &mut cross_armed, &mut circle_armed, &mut circle_was, &mut centered, started);
        }
        #[cfg(windows)]
        {
            if btn_down { win::mouse_button(false); }
        }
        #[cfg(not(windows))]
        let _ = btn_down;
    });
    PickerPointer { stop, thread: Some(thread), marker }
}
