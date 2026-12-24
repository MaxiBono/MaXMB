//! Themes.
//!
//! * **PS3 themes**: real `.p3t` files in the Themes folder. Each one is
//!   unpacked once (see p3t.rs) into the cache folder, in a folder named after
//!   the theme and a checksum of the file; a changed file is unpacked again and
//!   a removed one's folder is deleted.
//! * **Icon Themes**: folders in the Icon folder, each a set of replacement
//!   icons named like the system's (`icon_game.png`, ...) with a small .json
//!   giving the theme's name (`{ "name": "My Icons" }`). Only the icons a theme
//!   has replace the system's; the others stay as they are.

use crate::p3t;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Bump when what's unpacked changes, so themes are unpacked again.
const UNPACK_VERSION: u64 = 3;   // 3: Overlay layers told apart; models with unreadable pieces still shown

fn stamp(p: &Path) -> Option<(u64, u64)> {
    let m = fs::metadata(p).ok()?;
    let t = m.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some((m.len(), t))
}

fn p3t_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { if depth < 3 { stack.push((p, depth + 1)); } continue; }
            if p.extension().map(|x| x.to_string_lossy().eq_ignore_ascii_case("p3t")).unwrap_or(false) { out.push(p); }
        }
    }
    out.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    out
}

/// What the page needs to show a theme: its theme.json plus the files' paths.
fn describe(dir: &Path, meta: &Value, source: &Path) -> Value {
    let f = |k: &str| meta[k].as_str().filter(|s| !s.is_empty()).map(|s| dir.join(s).display().to_string());
    let mut icons = serde_json::Map::new();
    for id in meta["icons"].as_array().into_iter().flatten().filter_map(|v| v.as_str()) {
        icons.insert(format!("{id}.png"), Value::from(dir.join("icons").join(format!("{id}.png")).display().to_string()));
    }
    let mut sounds = serde_json::Map::new();
    for (id, f) in meta["sounds"].as_object().into_iter().flatten() {
        if let Some(f) = f.as_str() { sounds.insert(id.clone(), Value::from(dir.join(f).display().to_string())); }
    }
    let mut pointers = serde_json::Map::new();
    for (id, p) in meta["pointers"].as_object().into_iter().flatten() {
        if let Some(f) = p["file"].as_str() {
            pointers.insert(id.clone(), json!({ "file": dir.join(f).display().to_string(), "x": p["x"], "y": p["y"] }));
        }
    }
    json!({
        "key": format!("p3t:{}", meta["id"].as_str().unwrap_or("")),
        "sounds": sounds, "pointers": pointers, "notification": f("notification"),
        "font": meta["font"], "color": meta["color"],
        "id": meta["id"], "name": meta["name"], "author": meta["author"], "comment": meta["comment"],
        "file": source.display().to_string(), "dir": dir.display().to_string(),
        "icons": icons, "background": f("background"), "screenshot": f("screenshot"), "thumb": f("thumb"),
        "dynamic": meta["dynamic"], "scene": meta["scene"],
    })
}

/// Every .p3t in the Themes folder (and its subfolders), unpacked when needed.
pub fn list_p3t(themes_dir: &Path, cache: &Path) -> Vec<Value> {
    // one at a time: two lists at once would unpack the same theme together,
    // and one could delete the other's folder as "not listed"
    static BUSY: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    let index_file = cache.join("index.json");
    let old: HashMap<String, Value> = fs::read_to_string(&index_file).ok()
        .and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
    let mut index = serde_json::Map::new();
    let mut keep = HashSet::new();
    let mut out = Vec::new();
    for path in p3t_files(themes_dir) {
        let key = path.display().to_string();
        let Some((len, time)) = stamp(&path) else { continue };
        // unpacked before, from this very file: use it as it is
        let known = old.get(&key).filter(|v| v["len"] == len && v["time"] == time && v["v"] == UNPACK_VERSION)
            .and_then(|v| v["id"].as_str()).map(|id| cache.join(id))
            .filter(|d| d.join("theme.json").is_file());
        let meta = match known.as_ref().and_then(|d| fs::read_to_string(d.join("theme.json")).ok()).and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
            Some(m) => m,
            None => match p3t::install(&path, cache) {
                Ok(m) => m,
                Err(e) => { warn_log!("theme {} can't be read: {e}", path.display()); continue; }
            },
        };
        let Some(id) = meta["id"].as_str().map(String::from) else { continue };
        index.insert(key, json!({ "len": len, "time": time, "id": id, "v": UNPACK_VERSION }));
        if !keep.insert(id.clone()) { continue; }   // the same theme twice
        out.push(describe(&cache.join(&id), &meta, &path));
    }
    // themes whose file is gone: their unpacked folders go too
    if let Ok(rd) = fs::read_dir(cache) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() && !keep.contains(&n) { let _ = fs::remove_dir_all(e.path()); }
        }
    }
    let _ = fs::write(&index_file, serde_json::to_vec_pretty(&Value::Object(index)).unwrap_or_default());
    crate::copies::number_listed(&mut out, "file");
    out
}

const PICTURES: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];

/// Every Icon Theme: { key, name, dir, icons: { "icon_game.png": path } }.
/// A picture counts under its name with ".png" (so `icon_game.jpg` replaces
/// `icon_game.png` too).
/// The media players' icon folders inside an icon set, and the prefix their
/// icons get ("mp:mp_play.png", "vp:pause.png", "pv:zoom_in.png").
pub const PLAYER_FOLDERS: &[(&str, &str)] = &[("music player", "mp"), ("video player", "vp"), ("photo viewer", "pv")];

/// The pictures in an icon set's folder (and its Music Player / Video Player /
/// Photo Viewer folders), by name: "icon_game.png" → path. A picture counts
/// under its name with ".png" (so `icon_game.jpg` replaces `icon_game.png`
/// too); a .png wins over another picture with the same name.
pub fn collect_icons(dir: &Path) -> serde_json::Map<String, Value> {
    fn scan(d: &Path, prefix: &str, icons: &mut serde_json::Map<String, Value>) {
        let Ok(files) = fs::read_dir(d) else { return };
        for f in files.flatten() {
            let p = f.path();
            if p.is_dir() {
                if prefix.is_empty() {
                    let n = f.file_name().to_string_lossy().to_lowercase();
                    if let Some((_, pre)) = PLAYER_FOLDERS.iter().find(|(name, _)| *name == n.trim()) { scan(&p, pre, icons); }
                }
                continue;
            }
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if !PICTURES.contains(&ext.as_str()) { continue; }
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            let k = if prefix.is_empty() { format!("{stem}.png") } else { format!("{prefix}:{stem}.png") };
            if ext == "png" || !icons.contains_key(&k) { icons.insert(k, Value::from(p.display().to_string())); }
        }
    }
    let mut icons = serde_json::Map::new();
    scan(dir, "", &mut icons);
    icons
}

/// The name a pack's folder gives itself: "name" in a .json file inside it.
fn pack_name(d: &Path) -> Option<String> {
    fs::read_dir(d).ok().into_iter().flatten().flatten().map(|f| f.path())
        .filter(|p| p.extension().map(|x| x.to_string_lossy().eq_ignore_ascii_case("json")).unwrap_or(false))
        .find_map(|p| fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok())
            .and_then(|v| v["name"].as_str().map(|s| s.trim().to_string())).filter(|s| !s.is_empty()))
}

/// The sound effects a Sound Effects pack (or a Custom Theme) can replace, by
/// file name: the system's own sound files (cursor, enter, back, coldboot)
/// and the ones that share them today (error, ok: the enter sound; options: silent).
pub const SOUND_NAMES: &[&str] = &["cursor", "enter", "back", "coldboot", "error", "ok", "options"];
const SOUND_EXTS: &[&str] = &["ogg", "wav", "mp3", "flac", "m4a", "aac", "opus"];

/// The sounds in a folder, by name: "cursor" → path (an .ogg wins over
/// another file with the same name; other names are left out).
pub fn collect_sounds(dir: &Path) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    let Ok(files) = fs::read_dir(dir) else { return out };
    let mut files: Vec<PathBuf> = files.flatten().map(|f| f.path()).filter(|p| p.is_file()).collect();
    files.sort();
    for p in files {
        let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        if !SOUND_EXTS.contains(&ext.as_str()) { continue; }
        let stem = p.file_stem().map(|s| s.to_string_lossy().trim().to_lowercase()).unwrap_or_default();
        if !SOUND_NAMES.contains(&stem.as_str()) { continue; }
        if ext == "ogg" || !out.contains_key(&stem) { out.insert(stem, Value::from(p.display().to_string())); }
    }
    out
}

/// Every Sound Effects pack: { key, name, dir, sounds: { "cursor": path } }.
pub fn list_sound_packs(dir: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return out };
    let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    for d in dirs {
        let folder = d.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let sounds = collect_sounds(&d);
        if sounds.is_empty() { continue; }
        out.push(json!({ "key": format!("sound:{folder}"), "name": pack_name(&d).unwrap_or_else(|| folder.clone()), "dir": d.display().to_string(), "sounds": sounds }));
    }
    crate::copies::number_listed(&mut out, "dir");
    out
}

/// Every Icon Theme: { key, name, dir, icons: { "icon_game.png": path }, folderOnly: the pictures
/// it has only for Theme Folders (a PS3 theme's album pictures, see extract_part) }.
pub fn list_icon_themes(dir: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return out };
    let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    for d in dirs {
        let folder = d.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let name = pack_name(&d);
        let icons = collect_icons(&d);
        if icons.is_empty() { continue; }
        let folder_only: Vec<Value> = pack_json(&d).and_then(|v| v["folderOnly"].as_array().cloned()).unwrap_or_default().into_iter()
            .filter_map(|v| v.as_str().map(|s| Value::from(s.to_lowercase()))).collect();
        out.push(json!({ "key": format!("icon:{folder}"), "name": name.unwrap_or_else(|| folder.clone()), "dir": d.display().to_string(), "icons": icons, "folderOnly": folder_only }));
    }
    crate::copies::number_listed(&mut out, "dir");
    out
}

// ---- Browser cursor sets -----------------------------------------------------
//
// A set is a folder in content\Cursor (with a .json giving its name, as the Icon Sets): its
// cursors named after the browser's own -- arrow, finger (over a link), pen (over text),
// hand (over what can be dragged), click (pressing), grab (dragging) --, each a .cur, an
// animated .ani or a .png (made into a cursor, its tip from the set's .json "tips": { "arrow":
// [x, y] }, or the top left). The ones a set doesn't have stay the system's own.

pub const CURSOR_NAMES: [&str; 6] = ["arrow", "finger", "pen", "hand", "click", "grab"];
const CURSOR_EXTS: [&str; 3] = ["ani", "cur", "png"];
/// A cursor scheme's (.crs, as RealWorld's sets come: an .ini, "[Arrow]\nPath=Normal Select.ani"
/// for each of Windows' cursors) names for the browser's cursors; Windows' other ones it gives
/// (busy, help, unavailable, resizing...) go in too, by their own names (CURSOR_EXTRAS).
const CRS_ROLES: [(&str, &str); 4] = [("arrow", "arrow"), ("hand", "finger"), ("ibeam", "pen"), ("sizeall", "hand")];
pub const CURSOR_EXTRAS: [&str; 13] = ["wait", "appstarting", "help", "no", "cross", "uparrow", "sizens", "sizewe", "sizenwse", "sizenesw", "nwpen", "pin", "person"];
/// A set's cursor scheme (its .crs): each cursor's name (the browser's, or Windows' for the others)
/// and its file, when it's there.
pub fn crs_cursors(dir: &Path) -> Vec<(String, PathBuf)> {
    let Some(crs) = fs::read_dir(dir).ok().into_iter().flatten().flatten().map(|e| e.path())
        .find(|p| p.is_file() && p.extension().map(|x| x.to_string_lossy().eq_ignore_ascii_case("crs")).unwrap_or(false)) else { return Vec::new() };
    let text = fs::read(&crs).map(|b| String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string()).unwrap_or_default();
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    let mut sec = String::new();
    for line in text.lines().map(str::trim) {
        if let Some(s) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) { sec = s.trim().to_lowercase(); continue; }
        let Some((k, v)) = line.split_once('=') else { continue };
        if !k.trim().eq_ignore_ascii_case("path") { continue; }
        let rel = v.trim().trim_matches('"').replace(['\\', '/'], std::path::MAIN_SEPARATOR_STR);
        if rel.is_empty() { continue; }
        // (its file beside it, whatever its letters' case)
        let file = Path::new(&rel);
        let p = if file.is_absolute() { file.to_path_buf() } else {
            let mut at = dir.to_path_buf();
            for part in file.components() { let s = part.as_os_str().to_string_lossy().to_string(); at = crate::ps3::child_ci(&at, &s).unwrap_or_else(|| at.join(&s)); }
            at
        };
        if !p.is_file() { continue; }
        if let Some(n) = scheme_role(&sec) { if !out.iter().any(|(m, _)| *m == n) { out.push((n, p)); } }
    }
    out
}
/// One of Windows' cursor names (a .crs's section, an .inf's value: "Arrow", "IBeam", "Crosshair"...)
/// as the system names it: the browser's (arrow, finger, pen, hand) or Windows' other ones.
fn scheme_role(name: &str) -> Option<String> {
    let k = name.trim().to_lowercase();
    let k = if k == "crosshair" { "cross".to_string() } else { k };
    CRS_ROLES.iter().find(|(w, _)| *w == k).map(|(_, r)| r.to_string())
        .or_else(|| CURSOR_EXTRAS.iter().find(|e| **e == k).map(|e| e.to_string()))
}
/// A set's install file (its .inf, as many sets come: the lines that put each cursor in Windows'
/// "Control Panel\Cursors", HKCU,"Control Panel\Cursors","Arrow",,"%10%\Cursors\Set\Normal.ani",
/// its [Strings] filled in): each cursor's name and its file in the set's folder, when it's there.
pub fn inf_cursors(dir: &Path) -> Vec<(String, PathBuf)> {
    let Some(inf) = fs::read_dir(dir).ok().into_iter().flatten().flatten().map(|e| e.path())
        .find(|p| p.is_file() && p.extension().map(|x| x.to_string_lossy().eq_ignore_ascii_case("inf")).unwrap_or(false)) else { return Vec::new() };
    let raw = fs::read(&inf).unwrap_or_default();
    // (saved as UTF-16 too, as Windows' own tools save them)
    let text = if raw.len() >= 2 && raw[0] == 0xFF && raw[1] == 0xFE {
        String::from_utf16_lossy(&raw[2..].chunks(2).map(|c| u16::from_le_bytes([c[0], *c.get(1).unwrap_or(&0)])).collect::<Vec<_>>())
    } else { String::from_utf8_lossy(&raw).trim_start_matches('\u{feff}').to_string() };
    // a line's fields: split at the commas outside quotes, the quotes taken off
    let fields = |l: &str| -> Vec<String> {
        let (mut v, mut cur, mut q) = (Vec::new(), String::new(), false);
        for ch in l.chars() { match ch { '"' => q = !q, ',' if !q => { v.push(cur.trim().to_string()); cur.clear(); } _ => cur.push(ch) } }
        v.push(cur.trim().to_string()); v
    };
    let lines: Vec<(String, String)> = { let mut sec = String::new(); let mut v = Vec::new();
        for l in text.lines() {
            let l = l.split(';').next().unwrap_or("").trim();
            if l.is_empty() { continue; }
            if let Some(s) = l.strip_prefix('[').and_then(|x| x.strip_suffix(']')) { sec = s.trim().to_lowercase(); continue; }
            v.push((sec.clone(), l.to_string()));
        }
        v };
    let strings: std::collections::HashMap<String, String> = lines.iter().filter(|(s, _)| s == "strings")
        .filter_map(|(_, l)| l.split_once('=').map(|(k, v)| (k.trim().to_lowercase(), v.trim().trim_matches('"').to_string()))).collect();
    // %name% → its [Strings] value; %10% (Windows' own folder) and the like → nothing
    let fill = |s: &str| -> String {
        let mut out = String::new(); let mut rest = s;
        while let Some(a) = rest.find('%') {
            out.push_str(&rest[..a]);
            let after = &rest[a + 1..];
            let Some(b) = after.find('%') else { out.push_str(&rest[a..]); rest = ""; break };
            let key = &after[..b];
            if key.is_empty() { out.push('%'); } else { out.push_str(strings.get(&key.to_lowercase()).map(String::as_str).unwrap_or("")); }
            rest = &after[b + 1..];
        }
        out.push_str(rest); out
    };
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for (sec, l) in &lines {
        if sec == "strings" { continue; }
        let f = fields(l);
        if f.len() < 5 || !f[0].to_uppercase().starts_with("HK") { continue; }
        if !fill(&f[1]).replace('/', "\\").trim_end_matches('\\').eq_ignore_ascii_case("Control Panel\\Cursors") { continue; }
        let Some(n) = scheme_role(&fill(&f[2])) else { continue };
        let path = fill(&f[4]);
        let file = path.rsplit(['\\', '/']).next().unwrap_or("").trim();
        if file.is_empty() { continue; }
        let Some(p) = crate::ps3::child_ci(dir, file).filter(|p| p.is_file()) else { continue };
        if !out.iter().any(|(m, _)| *m == n) { out.push((n, p)); }
    }
    out
}

/// A cursor file's name as the usual sets name them (Windows' own: "Normal Select", "Link
/// Select", "Text Select", "Move"...): the browser's cursor it stands for, or None (the ones the
/// browser has none of: help, busy, working in background, unavailable, precision, resizing,
/// handwriting, alternate...). Looked at in this order, so "Link Select" is the link's.
pub fn cursor_role_of(stem: &str) -> Option<&'static str> {
    let s: String = stem.to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { ' ' }).collect();
    let has = |k: &str| s.split_whitespace().any(|w| w == k) || s.replace(' ', "").contains(&k.replace(' ', ""));
    const NONE: [&str; 15] = ["help", "busy", "wait", "working", "background", "unavailable", "precision", "cross",
        "vertical", "horizontal", "diagonal", "resize", "handwriting", "alternate", "person"];
    const ROLES: [(&str, &[&str]); 6] = [
        ("pen", &["text", "ibeam", "beam", "caret", "edit"]),
        ("finger", &["link", "hyperlink", "finger"]),
        ("grab", &["grabbing", "grab", "fist", "closed hand", "dragging"]),
        ("hand", &["move", "size all", "sizeall", "drag", "pan", "open hand", "hand"]),
        ("click", &["click", "press", "pressed"]),
        ("arrow", &["normal", "arrow", "pointer", "default", "select", "cursor"]),
    ];
    if NONE.iter().any(|k| has(k)) { return None; }
    ROLES.iter().find(|(_, ks)| ks.iter().any(|k| has(k))).map(|(r, _)| *r)
}

/// The cursors in a folder, by name: "arrow" → path (an .ani before a .cur before a .png). First
/// the set's cursor scheme (its .crs): every cursor it gives -- Windows' ones the browser's own
/// sets don't have too (busy, help, unavailable, resizing...) --; then, for the browser's ones it
/// doesn't give, a cursor named as the browser's ("arrow.cur"); then a file whose name says it's
/// that one as the usual sets name them (cursor_role_of: "Normal Select.ani" the arrow, "Link
/// Select.cur" the finger, "Text Select.cur" the pen...).
pub fn collect_cursors(dir: &Path) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    for (n, p) in crs_cursors(dir) { out.insert(n, Value::from(p.display().to_string())); }
    // then its install file's (.inf) for the ones the .crs doesn't give
    for (n, p) in inf_cursors(dir) { if !out.contains_key(&n) { out.insert(n, Value::from(p.display().to_string())); } }
    let Ok(rd) = fs::read_dir(dir) else { return out };
    let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_file()).collect();
    files.sort();
    let ext_is = |p: &Path, x: &str| p.extension().map(|e| e.to_string_lossy().eq_ignore_ascii_case(x)).unwrap_or(false);
    let stem = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().trim().to_string()).unwrap_or_default();
    // (a file already given to one cursor isn't taken for another by the closest name)
    let mut used: Vec<PathBuf> = out.values().filter_map(|v| v.as_str()).map(PathBuf::from).collect();
    // the ones the .crs doesn't give: by the Original Cursor's names first, all of them...
    for n in CURSOR_NAMES {
        if out.contains_key(n) { continue; }
        // (named as the browser's own: taken even when the scheme gave it to another of Windows'
        // cursors -- Blue Paw's "Pen.ani", its handwriting one, is its pen too)
        let pick = CURSOR_EXTS.iter().find_map(|x| files.iter().find(|p| stem(p).eq_ignore_ascii_case(n) && ext_is(p, x)));
        if let Some(p) = pick { used.push(p.clone()); out.insert(n.to_string(), Value::from(p.display().to_string())); }
    }
    // ...then, the ones still missing, by the closest name
    for n in CURSOR_NAMES {
        if out.contains_key(n) { continue; }
        let pick = CURSOR_EXTS.iter().find_map(|x| files.iter().find(|p| ext_is(p, x) && !used.contains(p)
            && !CURSOR_NAMES.iter().any(|m| stem(p).eq_ignore_ascii_case(m)) && cursor_role_of(&stem(p)) == Some(n)));
        if let Some(p) = pick { used.push(p.clone()); out.insert(n.to_string(), Value::from(p.display().to_string())); }
    }
    out
}

/// Every cursor set: { key, name, dir, cursors: { "arrow": path } }.
pub fn list_cursor_sets(dir: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return out };
    let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    for d in dirs {
        let folder = d.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let cursors = collect_cursors(&d);
        if cursors.is_empty() { continue; }
        // (each set keeps a .json of its own with its name: one written, named as its folder, when it has none)
        if pack_json(&d).is_none() { let _ = write_pack_json(&d, &folder, json!({})); }
        out.push(json!({ "key": format!("cursor:{folder}"), "name": pack_name(&d).unwrap_or_else(|| folder.clone()), "dir": d.display().to_string(), "cursors": cursors }));
    }
    crate::copies::number_listed(&mut out, "dir");
    out
}

/// The tip of a picture made into a cursor, as the set's .json gives it.
fn cursor_tip(set: &Path, name: &str) -> (u16, u16) {
    let v = fs::read_dir(set).ok().into_iter().flatten().flatten().map(|f| f.path())
        .filter(|p| p.extension().map(|x| x.to_string_lossy().eq_ignore_ascii_case("json")).unwrap_or(false))
        .find_map(|p| fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok()))
        .unwrap_or(Value::Null);
    let t = &v["tips"][name];
    (t[0].as_u64().unwrap_or(0).min(255) as u16, t[1].as_u64().unwrap_or(0).min(255) as u16)
}

/// A picture (RGBA, at most 256 x 256) as a Windows cursor (.cur: one 32-bit image, its tip at x, y).
pub fn cur_from_rgba(w: u32, h: u32, rgba: &[u8], x: u16, y: u16) -> Option<Vec<u8>> {
    if w == 0 || h == 0 || w > 256 || h > 256 || rgba.len() < (w * h * 4) as usize { return None; }
    let mask_row = ((w + 31) / 32 * 4) as usize;
    let img_len = 40 + (w * h * 4) as usize + mask_row * h as usize;
    let mut b = Vec::with_capacity(22 + img_len);
    b.extend_from_slice(&[0, 0, 2, 0, 1, 0]);
    b.push(if w == 256 { 0 } else { w as u8 }); b.push(if h == 256 { 0 } else { h as u8 }); b.push(0); b.push(0);
    b.extend_from_slice(&x.to_le_bytes()); b.extend_from_slice(&y.to_le_bytes());
    b.extend_from_slice(&(img_len as u32).to_le_bytes()); b.extend_from_slice(&22u32.to_le_bytes());
    // BITMAPINFOHEADER (its height twice: the picture, then its mask)
    b.extend_from_slice(&40u32.to_le_bytes()); b.extend_from_slice(&(w as i32).to_le_bytes()); b.extend_from_slice(&((h * 2) as i32).to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes()); b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(&[0u8; 24]);
    for row in (0..h as usize).rev() {
        for col in 0..w as usize {
            let i = (row * w as usize + col) * 4;
            b.extend_from_slice(&[rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]]);
        }
    }
    b.extend(std::iter::repeat(0u8).take(mask_row * h as usize));
    Some(b)
}

/// The cursors a set may not have, and its own that stands in for each: the press's (click) its
/// link cursor, the drag's (grab) its move cursor.
const CURSOR_STAND_INS: [(&str, &str); 2] = [("click", "finger"), ("grab", "hand")];
/// A set's cursors written where the browser takes them from (`out`: arrow.cur / arrow.ani...):
/// each one the set has (a picture made into a cursor), the system's own (`own`) for the rest.
pub fn write_cursor_set(set: Option<&Path>, out: &Path, own: &[(&str, &[u8])]) {
    let _ = fs::create_dir_all(out);
    let have = set.map(collect_cursors).unwrap_or_default();
    for (n, bytes) in own {
        let (cur, ani) = (out.join(format!("{n}.cur")), out.join(format!("{n}.ani")));
        let _ = fs::remove_file(&ani);
        // (a set without a press's or a drag's own cursor -- a Windows cursor scheme has none --: its
        // own link cursor while pressing, its own move cursor while dragging, never the Original
        // Cursor's among the set's: the same set throughout)
        let (from, tip_of) = match have.get(*n).and_then(|v| v.as_str()) {
            Some(p) => (Some(PathBuf::from(p)), *n),
            None => match CURSOR_STAND_INS.iter().find(|(k, _)| k == n).and_then(|(_, o)| have.get(*o).and_then(|v| v.as_str()).map(|p| (p, *o))) {
                Some((p, o)) => (Some(PathBuf::from(p)), o),
                None => (None, *n),
            },
        };
        let ext = from.as_ref().and_then(|p| p.extension()).map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        let done = match (from.as_ref(), ext.as_str()) {
            (Some(p), "ani") => fs::copy(p, &ani).is_ok(),
            (Some(p), "cur") => fs::copy(p, &cur).is_ok(),
            (Some(p), "png") => fs::read(p).ok().and_then(|b| image::load_from_memory(&b).ok()).and_then(|img| {
                let img = img.to_rgba8();
                let (x, y) = cursor_tip(set.unwrap(), tip_of);
                cur_from_rgba(img.width(), img.height(), img.as_raw(), x, y)
            }).map(|c| fs::write(&cur, c).is_ok()).unwrap_or(false),
            _ => false,
        };
        if !done { let _ = fs::write(&cur, bytes); }
    }
    // (Windows' other cursors the set's scheme gives -- busy, help, resizing... --: as they are;
    // the ones it doesn't give: none here, Windows' own stay)
    for n in CURSOR_EXTRAS {
        let (cur, ani) = (out.join(format!("{n}.cur")), out.join(format!("{n}.ani")));
        let _ = fs::remove_file(&cur); let _ = fs::remove_file(&ani);
        let Some(p) = have.get(n).and_then(|v| v.as_str()).map(PathBuf::from) else { continue };
        let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        match ext.as_str() {
            "ani" => { let _ = fs::copy(&p, &ani); }
            "cur" => { let _ = fs::copy(&p, &cur); }
            "png" => { if let Some(c) = fs::read(&p).ok().and_then(|b| image::load_from_memory(&b).ok()).and_then(|img| { let img = img.to_rgba8(); cur_from_rgba(img.width(), img.height(), img.as_raw(), 0, 0) }) { let _ = fs::write(&cur, c); } }
            _ => {}
        }
    }
}

// ---- PS3 Overlays ------------------------------------------------------------
//
// A PS3 theme's overlay (its animated scene's moving effects), extracted into content\PS3
// Overlay\<name>: its scene (scene.json, script.vsmx) and its pictures, each a PNG in its
// Images folder, as listed in the .json with its name ({ "name", "textures": [file of each] }).
// A picture deleted there isn't drawn; one changed is drawn as it is now.

/// One PS3 Overlay's folder: { key, name, dir, scene, images: [path of each picture, or null], stamp }.
pub fn ps3_overlay_entry(d: &Path, key: &str, folder: &str) -> Value {
    let meta = pack_json(d).unwrap_or(Value::Null);
    let images: Vec<Value> = meta["textures"].as_array().into_iter().flatten().map(|f| {
        f.as_str().map(|f| d.join(f.replace(['\\', '/'], std::path::MAIN_SEPARATOR_STR))).filter(|p| p.is_file())
            .map(|p| Value::from(p.display().to_string())).unwrap_or(Value::Null)
    }).collect();
    // (its pictures as they are now: a changed one is drawn again)
    let mark: Vec<String> = images.iter().map(|p| p.as_str().and_then(|p| stamp(Path::new(p))).map(|(l, t)| format!("{l}-{t}")).unwrap_or_default()).collect();
    json!({ "key": key, "name": pack_name(d).unwrap_or_else(|| folder.to_string()), "dir": d.display().to_string(),
        "scene": true, "images": images, "stamp": mark.join("|") })
}
/// Every PS3 Overlay: { key, name, dir, images: [path of each picture, or null] }.
pub fn list_ps3_overlays(dir: &Path) -> Vec<Value> {
    let mut out = Vec::new();
    let Ok(rd) = fs::read_dir(dir) else { return out };
    let mut dirs: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.join("scene.json").is_file()).collect();
    dirs.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    for d in dirs {
        let folder = d.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        out.push(ps3_overlay_entry(&d, &format!("overlay:{folder}"), &folder));
    }
    crate::copies::number_listed(&mut out, "dir");
    out
}

/// A set's .json (the first one in its folder).
fn pack_json(d: &Path) -> Option<Value> {
    let mut files: Vec<PathBuf> = fs::read_dir(d).ok()?.flatten().map(|f| f.path())
        .filter(|p| p.extension().map(|x| x.to_string_lossy().eq_ignore_ascii_case("json")).unwrap_or(false))
        .filter(|p| !p.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("scene.json")).unwrap_or(false)).collect();
    files.sort();
    files.into_iter().find_map(|p| fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok()))
}

// ---- a PS3 theme's parts, each added to its own content folder ----------------

/// Where each part goes: Icon Sets, Sound Effect Sets, Photos (a background to choose),
/// the browser's cursor sets, PS3 Overlays.
pub struct PartRoots { pub icon: PathBuf, pub sound: PathBuf, pub photos: PathBuf, pub cursor: PathBuf, pub overlay: PathBuf }

/// A name as a file or folder can have it.
pub fn clean_name(name: &str) -> String {
    let c: String = name.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let c = c.split_whitespace().collect::<Vec<_>>().join(" ");
    let c = c.trim_end_matches('.').trim().to_string();
    if c.is_empty() { "Theme".into() } else { c }
}
/// A set's folder for a part of theme `id`: the one made from it before (taken again), or a new
/// one with the name ("Name (2)" when another set has it).
fn part_dir(root: &Path, name: &str, id: &str) -> PathBuf {
    let base = clean_name(name);
    let mut n = 1;
    loop {
        let d = root.join(if n == 1 { base.clone() } else { format!("{base} ({n})") });
        if !d.exists() { return d; }
        if pack_json(&d).map(|v| v["fromTheme"].as_str() == Some(id)).unwrap_or(false) { let _ = fs::remove_dir_all(&d); return d; }
        n += 1;
    }
}
fn write_pack_json(d: &Path, name: &str, extra: Value) -> Result<(), String> {
    let folder = d.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "set".into());
    let mut v = json!({ "name": name });
    if let (Some(m), Some(e)) = (v.as_object_mut(), extra.as_object()) { for (k, x) in e { m.insert(k.clone(), x.clone()); } }
    fs::write(d.join(format!("{folder}.json")), serde_json::to_vec_pretty(&v).unwrap_or_default()).map_err(|e| e.to_string())
}

/// The pictures a PS3 theme never replaces (themes.js P3T_KEEP): left out of its Icon Set, so
/// the set looks as the theme does -- but its album pictures (P3T_FOLDER_ONLY).
const P3T_KEEP: &[&str] = &["icon_music_album_default", "icon_photo_album_default", "icon_video_album_default", "icon_music_default", "icon_photo_default", "icon_video_default"];
/// A PS3 theme's album pictures: the Music, Photo and Video folders' own with Theme Folders on
/// (themes.js themeIcon `folder`), never the albums' -- in its Icon Set too, marked so in its .json
/// ("folderOnly"): left out before, an Icon Set made from a PS3 theme changed only the Game
/// column's folders, the Music and Video ones staying the system's.
const P3T_FOLDER_ONLY: &[&str] = &["icon_music_album_default", "icon_photo_album_default", "icon_video_album_default"];
/// A PS3 theme's sounds, by the system's names.
const P3T_SOUNDS: &[(&str, &str)] = &[("se_cursor", "cursor"), ("se_decide", "enter"), ("se_cancel", "back"), ("se_optionmenu", "options"), ("se_system_ok", "ok")];

/// One part of an unpacked PS3 theme (`part`: "icons", "sounds", "background", "pointers",
/// "overlay") added to its content folder, named `name`: the folder (or file) made.
pub fn extract_part(unpacked: &Path, part: &str, name: &str, roots: &PartRoots) -> Result<PathBuf, String> {
    let meta: Value = fs::read_to_string(unpacked.join("theme.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).ok_or("the theme can't be read")?;
    let id = meta["id"].as_str().unwrap_or("").to_string();
    let mk = |root: &Path| -> Result<PathBuf, String> { let d = part_dir(root, name, &id); fs::create_dir_all(&d).map_err(|e| e.to_string())?; Ok(d) };
    match part {
        "icons" => {
            let all: Vec<String> = meta["icons"].as_array().into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
            let ids: Vec<String> = all.iter().filter(|i| !P3T_KEEP.contains(&i.as_str()) || P3T_FOLDER_ONLY.contains(&i.as_str())).cloned().collect();
            if !ids.iter().any(|i| !P3T_FOLDER_ONLY.contains(&i.as_str())) { return Err("the theme has no icons".into()); }
            let d = mk(&roots.icon)?;
            for i in &ids { let _ = fs::copy(unpacked.join("icons").join(format!("{i}.png")), d.join(format!("{i}.png"))); }
            let folder_only: Vec<String> = ids.iter().filter(|i| P3T_FOLDER_ONLY.contains(&i.as_str())).map(|i| format!("{i}.png")).collect();
            write_pack_json(&d, name, json!({ "fromTheme": id, "folderOnly": folder_only }))?;
            Ok(d)
        }
        "sounds" => {
            let snd = meta["sounds"].as_object().cloned().unwrap_or_default();
            let have: Vec<(&str, String)> = P3T_SOUNDS.iter().filter_map(|(ps3, n)| snd.get(*ps3).and_then(|f| f.as_str()).map(|f| (*n, f.to_string()))).collect();
            if have.is_empty() { return Err("the theme has no sound effects".into()); }
            let d = mk(&roots.sound)?;
            for (n, f) in have { let _ = fs::copy(unpacked.join(&f), d.join(format!("{n}.wav"))); }
            write_pack_json(&d, name, json!({ "fromTheme": id }))?;
            Ok(d)
        }
        "background" => {
            let f = meta["background"].as_str().filter(|s| !s.is_empty()).ok_or("the theme has no background picture")?;
            let src = unpacked.join(f);
            let ext = src.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_else(|| "png".into());
            let data = fs::read(&src).map_err(|e| e.to_string())?;
            let _ = fs::create_dir_all(&roots.photos);
            let base = clean_name(name);
            let mut n = 1;
            loop {
                let p = roots.photos.join(if n == 1 { format!("{base}.{ext}") } else { format!("{base} ({n}).{ext}") });
                // (extracted before: the same picture, kept as it is)
                if p.exists() { if fs::read(&p).ok().as_deref() == Some(&data[..]) { return Ok(p); } n += 1; continue; }
                fs::write(&p, &data).map_err(|e| e.to_string())?;
                return Ok(p);
            }
        }
        "pointers" => {
            let ptr = meta["pointers"].as_object().cloned().unwrap_or_default();
            let mut made = Vec::new();
            for n in CURSOR_NAMES {
                let Some(p) = ptr.get(&format!("pointer_{n}")) else { continue };
                let Some(f) = p["file"].as_str() else { continue };
                let Some(img) = fs::read(unpacked.join(f)).ok().and_then(|b| image::load_from_memory(&b).ok()) else { continue };
                let img = img.to_rgba8();
                let (x, y) = (p["x"].as_i64().unwrap_or(0).clamp(0, 255) as u16, p["y"].as_i64().unwrap_or(0).clamp(0, 255) as u16);
                if let Some(c) = cur_from_rgba(img.width(), img.height(), img.as_raw(), x, y) { made.push((n, c)); }
            }
            if made.is_empty() { return Err("the theme has no mouse pointers".into()); }
            let d = mk(&roots.cursor)?;
            for (n, c) in made { fs::write(d.join(format!("{n}.cur")), c).map_err(|e| e.to_string())?; }
            write_pack_json(&d, name, json!({ "fromTheme": id }))?;
            Ok(d)
        }
        "overlay" => {
            if !unpacked.join("scene.json").is_file() { return Err("the theme has no animated scene".into()); }
            let scene: Value = fs::read_to_string(unpacked.join("scene.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
            let d = mk(&roots.overlay)?;
            fs::copy(unpacked.join("scene.json"), d.join("scene.json")).map_err(|e| e.to_string())?;
            let _ = fs::copy(unpacked.join("script.vsmx"), d.join("script.vsmx"));
            let img = d.join("Images");
            let _ = fs::create_dir_all(&img);
            let mut files = Vec::new();
            for (i, t) in scene["textures"].as_array().into_iter().flatten().enumerate() {
                let label = t["id"].as_str().filter(|s| !s.is_empty()).map(slug).unwrap_or_else(|| format!("texture{i}"));
                let file = format!("Images/{i:02}-{label}.png");
                let ok = (|| -> Option<()> {
                    let z = fs::read(unpacked.join(format!("tex{i}.z"))).ok()?;
                    let mut raw = Vec::new();
                    std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(&z[..]), &mut raw).ok()?;
                    let (w, h) = (t["width"].as_u64()? as usize, t["height"].as_u64()? as usize);
                    let rgba = crate::p3t::texture_rgba(t["format"].as_str().unwrap_or(""), w, h, &raw)?;
                    fs::write(d.join(&file), crate::p3t::encode_png(w as u32, h as u32, &rgba).ok()?).ok()
                })().is_some();
                files.push(if ok { Value::from(file) } else { Value::Null });
            }
            write_pack_json(&d, name, json!({ "fromTheme": id, "format": "ps3-overlay", "textures": files }))?;
            Ok(d)
        }
        _ => Err("unknown part".into()),
    }
}

// ---- a set's name changed, or the set deleted ---------------------------------

/// A set (Icon Set, Sound Effect Set, cursor set, PS3 Overlay) under `root` renamed: its folder
/// and its .json (the name in it, and its file when named after the folder). The new folder.
pub fn rename_set(dir: &Path, root: &Path, name: &str) -> Result<PathBuf, String> {
    let (d, r) = (dir.canonicalize().map_err(|e| e.to_string())?, root.canonicalize().map_err(|e| e.to_string())?);
    if !d.is_dir() || d.parent() != Some(r.as_path()) { return Err("only a set in its own folder can be renamed".into()); }
    let old = d.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let base = clean_name(name);
    let mut to = r.join(&base);
    let mut n = 2;
    while to.exists() && to != d && !to.to_string_lossy().eq_ignore_ascii_case(&d.to_string_lossy()) { to = r.join(format!("{base} ({n})")); n += 1; }
    if to != d { fs::rename(&d, &to).map_err(|e| e.to_string())?; }
    let newf = to.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    // its .json: the name in it (one made if it had none), its file named after the folder
    let jsons: Vec<PathBuf> = fs::read_dir(&to).into_iter().flatten().flatten().map(|f| f.path())
        .filter(|p| p.extension().map(|x| x.to_string_lossy().eq_ignore_ascii_case("json")).unwrap_or(false))
        .filter(|p| !p.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("scene.json")).unwrap_or(false)).collect();
    let j = jsons.iter().find(|p| fs::read_to_string(p).ok().and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok()).map(|v| v["name"].is_string()).unwrap_or(false))
        .or_else(|| jsons.first()).cloned();
    let mut v = j.as_ref().and_then(|p| fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok()).filter(|v| v.is_object()).unwrap_or_else(|| json!({}));
    v["name"] = Value::from(name.trim());
    let named_after = j.as_ref().map(|p| p.file_stem().map(|s| s.to_string_lossy().eq_ignore_ascii_case(&old)).unwrap_or(false)).unwrap_or(true);
    let target = if named_after { to.join(format!("{newf}.json")) } else { j.clone().unwrap() };
    fs::write(&target, serde_json::to_vec_pretty(&v).unwrap_or_default()).map_err(|e| e.to_string())?;
    if let Some(j) = j { let j = to.join(j.file_name().unwrap()); if j != target { let _ = fs::remove_file(j); } }
    Ok(to)
}

/// A set under `root` deleted (its whole folder).
pub fn delete_set(dir: &Path, root: &Path) -> Result<(), String> {
    let (d, r) = (dir.canonicalize().map_err(|e| e.to_string())?, root.canonicalize().map_err(|e| e.to_string())?);
    if !d.is_dir() || d.parent() != Some(r.as_path()) { return Err("only a set in its own folder can be deleted".into()); }
    fs::remove_dir_all(&d).map_err(|e| e.to_string())
}

/// A Custom Theme renamed: its .zip (named after it) and the name in its theme.json. The new .zip.
pub fn rename_custom(zip_path: &Path, themes_dir: &Path, name: &str) -> Result<PathBuf, String> {
    let (p, root) = (zip_path.canonicalize().map_err(|e| e.to_string())?, themes_dir.canonicalize().map_err(|e| e.to_string())?);
    if !p.is_file() || !p.starts_with(&root) { return Err("only a Custom Theme in the Themes folder can be renamed".into()); }
    let dir = p.parent().unwrap_or(&root).to_path_buf();
    let base = clean_name(name);
    let mut to = dir.join(format!("{base}.zip"));
    let mut n = 2;
    while to.exists() && !to.to_string_lossy().eq_ignore_ascii_case(&p.to_string_lossy()) { to = dir.join(format!("{base} ({n}).zip")); n += 1; }
    let tmp = dir.join(format!(".{base}.zip.part"));
    {
        let mut z = zip::ZipArchive::new(fs::File::open(&p).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        let mut w = zip::ZipWriter::new(fs::File::create(&tmp).map_err(|e| e.to_string())?);
        let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for i in 0..z.len() {
            let mut e = z.by_index(i).map_err(|e| e.to_string())?;
            let ename = e.name().to_string();
            if e.is_dir() { w.add_directory(ename, opts).map_err(|e| e.to_string())?; continue; }
            let mut data = Vec::new();
            std::io::Read::read_to_end(&mut e, &mut data).map_err(|e| e.to_string())?;
            if ename == "theme.json" {
                let mut v: Value = serde_json::from_slice(strip_bom(&data)).map_err(|e| e.to_string())?;
                v["name"] = Value::from(name.trim());
                data = serde_json::to_vec_pretty(&v).unwrap_or_default();
            }
            w.start_file(ename, opts).map_err(|e| e.to_string())?;
            std::io::Write::write_all(&mut w, &data).map_err(|e| e.to_string())?;
        }
        w.finish().map_err(|e| e.to_string())?;
    }
    if to != p { let _ = fs::remove_file(&to); }
    fs::rename(&tmp, &to).map_err(|e| { let _ = fs::remove_file(&tmp); e.to_string() })?;
    if to != p { let _ = fs::remove_file(&p); }
    Ok(to)
}
fn strip_bom(b: &[u8]) -> &[u8] { b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b) }

// ---- Custom Themes (.zip) ----------------------------------------------------
//
// A Custom Theme is a .zip in the Themes folder: theme.json
// ({ "format": "xmb-custom-theme", "name", "settings": {...} }) and the files
// its settings use (background, overlay, font, icons/...), referred to in the
// settings as "file:<path in the zip>". Each one is unpacked once, like a .p3t.

fn zip_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![(dir.to_path_buf(), 0)];
    while let Some((d, depth)) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { if depth < 3 { stack.push((p, depth + 1)); } continue; }
            if p.extension().map(|x| x.to_string_lossy().eq_ignore_ascii_case("zip")).unwrap_or(false) { out.push(p); }
        }
    }
    out.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    out
}

fn unzip_theme(zip_path: &Path, dest: &Path) -> Result<Value, String> {
    let f = fs::File::open(zip_path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| e.to_string())?;
    // theme.json first: a zip without one isn't a theme
    let meta: Value = {
        let mut entry = z.by_name("theme.json").map_err(|_| "no theme.json".to_string())?;
        let mut s = String::new();
        std::io::Read::read_to_string(&mut entry, &mut s).map_err(|e| e.to_string())?;
        serde_json::from_str(s.trim_start_matches('\u{feff}')).map_err(|e| e.to_string())?
    };
    if meta["settings"].is_null() { return Err("not a custom theme".into()); }
    let tmp = dest.with_extension("part");
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp).map_err(|e| e.to_string())?;
    for i in 0..z.len() {
        let mut entry = z.by_index(i).map_err(|e| e.to_string())?;
        let Some(rel) = entry.enclosed_name() else { continue };   // (nothing outside its folder)
        let out = tmp.join(rel);
        if entry.is_dir() { let _ = fs::create_dir_all(&out); continue; }
        if let Some(parent) = out.parent() { let _ = fs::create_dir_all(parent); }
        let mut w = fs::File::create(&out).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut w).map_err(|e| e.to_string())?;
    }
    let _ = fs::remove_dir_all(dest);
    fs::rename(&tmp, dest).map_err(|e| e.to_string())?;
    Ok(meta)
}

fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() { s.push(c) } else if !s.ends_with('-') { s.push('-') }
    }
    let s: String = s.trim_matches('-').chars().take(40).collect();
    if s.is_empty() { "theme".into() } else { s.trim_end_matches('-').to_string() }
}

/// Every Custom Theme (.zip) in the Themes folder, unpacked when needed.
pub fn list_custom(themes_dir: &Path, cache: &Path) -> Vec<Value> {
    static BUSY: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = BUSY.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = Vec::new();
    let mut keep = HashSet::new();
    for path in zip_files(themes_dir) {
        let Some((len, time)) = stamp(&path) else { continue };
        let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let id = format!("{}-{:x}-{:x}", slug(&stem), len, time);
        let dir = cache.join(&id);
        let meta = match fs::read_to_string(dir.join("theme.json")).ok().and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok()) {
            Some(m) => m,
            None => match unzip_theme(&path, &dir) { Ok(m) => m, Err(_) => continue },   // (other zips aren't themes)
        };
        keep.insert(id.clone());
        let icons = collect_icons(&dir.join("icons"));
        let sounds = collect_sounds(&dir.join("sounds"));
        let thumb = ["preview.png", "preview.jpg", "thumb.png"].iter().map(|f| dir.join(f)).find(|p| p.is_file()).map(|p| p.display().to_string());
        // a PS3 theme's background / overlay it was made with (its own copy, in p3t/)
        let p3t = custom_p3t(&dir, &path, &format!("custom:{id}|p3t"));
        // the PS3 Overlay it was made with (its own copy, in ps3overlay/)
        let ov = dir.join("ps3overlay");
        let ps3ov = if ov.join("scene.json").is_file() { ps3_overlay_entry(&ov, &format!("custom:{id}|ps3overlay"), "ps3overlay") } else { Value::Null };
        // the Browser Cursor set it was made with (its own copy, in cursor/)
        let cur = dir.join("cursor");
        let cursor = if collect_cursors(&cur).is_empty() { Value::Null } else { Value::from(cur.display().to_string()) };
        out.push(json!({
            "key": format!("custom:{id}"), "name": meta["name"].as_str().filter(|s| !s.is_empty()).unwrap_or(&stem),
            "author": meta["author"], "dir": dir.display().to_string(), "file": path.display().to_string(),
            "settings": meta["settings"], "icons": icons, "sounds": sounds, "thumb": thumb, "p3t": p3t, "ps3Overlay": ps3ov,
            "cursor": cursor,
        }));
    }
    if let Ok(rd) = fs::read_dir(cache) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if e.path().is_dir() && !keep.contains(&n) { let _ = fs::remove_dir_all(e.path()); }
        }
    }
    crate::copies::number_listed(&mut out, "file");
    out
}

/// A Custom Theme's own copy of the PS3 theme it was made over (its folder's
/// p3t/: the unpacked theme, as a PS3 theme is described), or null.
fn custom_p3t(dir: &Path, source: &Path, key: &str) -> Value {
    let d = dir.join("p3t");
    let Some(meta) = fs::read_to_string(d.join("theme.json")).ok().and_then(|s| serde_json::from_str::<Value>(s.trim_start_matches('\u{feff}')).ok()) else { return Value::Null };
    let mut v = describe(&d, &meta, source);
    v["key"] = Value::from(key);
    v
}

/// The files of an unpacked PS3 theme's folder, as (path in a Custom Theme's
/// zip under p3t/, file on disk).
pub fn p3t_folder_files(dir: &Path) -> Vec<(String, PathBuf)> { folder_files(dir, "p3t") }
/// A folder's files, all of it, for a Custom Theme's zip under `under`/ (path in the zip, file on disk).
pub fn folder_files(dir: &Path, under: &str) -> Vec<(String, PathBuf)> {
    fn walk(d: &Path, rel: &str, under: &str, out: &mut Vec<(String, PathBuf)>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        let mut es: Vec<_> = rd.flatten().collect();
        es.sort_by_key(|e| e.file_name());
        for e in es {
            let n = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { n.clone() } else { format!("{rel}/{n}") };
            let p = e.path();
            if p.is_dir() { walk(&p, &r, under, out); } else { out.push((format!("{under}/{r}"), p)); }
        }
    }
    let mut out = Vec::new();
    walk(dir, "", under, &mut out);
    out
}

/// Make a Custom Theme: `files` are (path in the zip, file on disk).
pub fn create_custom(themes_dir: &Path, name: &str, settings: &Value, files: &[(String, PathBuf)]) -> Result<PathBuf, String> {
    let clean: String = name.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let clean = clean.trim().trim_end_matches('.').to_string();
    let base = if clean.is_empty() { "Custom Theme".to_string() } else { clean };
    let mut path = themes_dir.join(format!("{base}.zip"));
    let mut n = 2;
    while path.exists() { path = themes_dir.join(format!("{base} ({n}).zip")); n += 1; }
    let f = fs::File::create(&path).map_err(|e| e.to_string())?;
    let mut z = zip::ZipWriter::new(f);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let meta = json!({ "format": "xmb-custom-theme", "version": 1, "name": name, "settings": settings });
    z.start_file("theme.json", opts).map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut z, &serde_json::to_vec_pretty(&meta).unwrap_or_default()).map_err(|e| e.to_string())?;
    let mut done = HashSet::new();
    for (rel, src) in files {
        if !done.insert(rel.clone()) { continue; }
        let Ok(mut r) = fs::File::open(src) else { continue };
        // pictures, videos and fonts are already compressed
        let ext = src.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        let o = if ["png", "jpg", "jpeg", "gif", "webp", "mp4", "webm", "mkv", "mov", "avi", "ogg", "mp3", "m4a", "aac", "opus", "flac", "woff", "woff2"].contains(&ext.as_str()) { stored } else { opts };
        z.start_file(rel.replace('\\', "/"), o).map_err(|e| e.to_string())?;
        std::io::copy(&mut r, &mut z).map_err(|e| e.to_string())?;
    }
    z.finish().map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
#[path = "themes_p3t_tests.rs"]
mod custom_p3t_tests;

// ---- Extracting a PS3 theme ----------------------------------------------------

/// Everything a PS3 theme has, as ordinary files, in `out_root/<theme name>`:
/// its icons, background, preview, own icon, sounds (WAV), mouse pointers,
/// notification box, animated scene (scene.json + script) and the scene's
/// textures as pictures.
pub fn extract_p3t(unpacked: &Path, out_root: &Path, name: &str) -> Result<PathBuf, String> {
    let clean: String = name.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let clean = clean.trim().trim_end_matches('.').to_string();
    let out = out_root.join(if clean.is_empty() { "Theme".to_string() } else { clean });
    let _ = fs::remove_dir_all(&out);
    fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    fn copy_dir(a: &Path, b: &Path) {
        let Ok(rd) = fs::read_dir(a) else { return };
        let _ = fs::create_dir_all(b);
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { copy_dir(&p, &b.join(e.file_name())); }
            else { let _ = fs::copy(&p, b.join(e.file_name())); }
        }
    }
    let rd = fs::read_dir(unpacked).map_err(|e| e.to_string())?;
    let mut textures = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        let n = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() { copy_dir(&p, &out.join(&n)); continue; }
        if n.ends_with(".z") { textures.push(p); continue; }
        let target = match n.as_str() { "theme.json" => "info.json".to_string(), "screenshot.png" => "preview.png".into(), "thumb.png" => "theme_icon.png".into(), _ => n.clone() };
        let _ = fs::copy(&p, out.join(target));
    }
    // the scene's textures, as pictures
    if !textures.is_empty() {
        let scene: Value = fs::read_to_string(unpacked.join("scene.json")).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null);
        let tdir = out.join("textures");
        let _ = fs::create_dir_all(&tdir);
        for (i, meta) in scene["textures"].as_array().into_iter().flatten().enumerate() {
            let Ok(z) = fs::read(unpacked.join(format!("tex{i}.z"))) else { continue };
            let mut raw = Vec::new();
            if std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(&z[..]), &mut raw).is_err() { continue; }
            let (w, h) = (meta["width"].as_u64().unwrap_or(0) as usize, meta["height"].as_u64().unwrap_or(0) as usize);
            let Some(rgba) = crate::p3t::texture_rgba(meta["format"].as_str().unwrap_or(""), w, h, &raw) else { continue };
            let label = meta["id"].as_str().filter(|s| !s.is_empty()).map(slug).unwrap_or_else(|| format!("texture{i}"));
            if let Ok(png) = crate::p3t::encode_png(w as u32, h as u32, &rgba) { let _ = fs::write(tdir.join(format!("{i:02}-{label}.png")), png); }
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "themes_tests.rs"]
mod tests;
