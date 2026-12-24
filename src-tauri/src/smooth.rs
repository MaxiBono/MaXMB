//! The media pictures' smoothed copies (Display Settings > Antialiasing), saved.
//!
//! The page makes a media picture's copy at the size it's shown at chosen, its edges smoothed
//! (prescale.js). Made once, it's kept here, so the next time the picture is shown -- the next
//! start too -- its copy is read as it is, never the picture shown first and its copy put in
//! after. One copy a picture and size: made again at another level, the new one replaces it
//! (the pictures themselves are never written).
//!
//! The page asks smooth://…/?src=<the picture's address>&w=&h=&lv=<level × 100>&scr=<its screen>:
//! GET, the copy (404: none at that level); POST with the copy's PNG, saves it. And ?keep=<its
//! screen> once its screen has settled (at start, after it changes size): the copies made for
//! another screen size, and not shown since, are deleted -- their sizes are another screen's.
//!
//! Where they're kept: as the small copies of photos (thumbs.rs): Windows' Temp folder
//! (%TEMP%/MaXMB/smooth), or with "Save Cache in System Directory" data/cache/smooth. Each
//! folder has an index (index.tsv: copy, size, screen, picture) so the copies of pictures that are
//! gone (or changed since) are deleted at the next start.

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use crate::thumbs::Dirs;

/// How copies are named: a change here makes them all again (2: the game icons' outline softened at
/// the higher levels).
const VERSION: u32 = 2;
/// The level a copy was made at: after the PNG's end, "MXAA" and the level × 100 (u32, little
/// end first) -- not sent with it.
const TAIL: &[u8; 4] = b"MXAA";
/// A copy bigger than this isn't kept (a chosen picture is a few hundred pixels across).
const MAX_BYTES: usize = 32 << 20;

static INDEX: Mutex<()> = Mutex::new(());
/// The copies read or saved since the start, and the screen they were last shown on.
static USED: Mutex<Option<std::collections::HashMap<String, String>>> = Mutex::new(None);

fn used(key: &str, scr: &str) {
    let mut g = USED.lock().unwrap_or_else(|e| e.into_inner());
    g.get_or_insert_with(Default::default).insert(key.to_string(), scr.to_string());
}

/// A screen as the page tells it ("1920x1080@100": its size and pixel ratio × 100): only digits,
/// "x", "@" and ".", at most 32 of them; anything else, none.
pub fn screen_of(s: &str) -> String {
    if s.len() <= 32 && s.chars().all(|c| c.is_ascii_digit() || matches!(c, 'x' | '@' | '.')) { s.to_string() } else { String::new() }
}

/// A picture's address in the page → its file, when it's one of the app's own file addresses
/// (media://, asset://, thumb://; on Windows http://media.localhost/… and so on).
pub fn file_of(url: &str) -> Option<PathBuf> {
    let (scheme, rest) = url.split_once("://")?;
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let name = if scheme == "http" || scheme == "https" { host.strip_suffix(".localhost")? } else if host == "localhost" { scheme } else { return None };
    if !matches!(name, "media" | "asset" | "thumb") { return None; }
    let path = path.split(['?', '#']).next().unwrap_or("");
    if path.is_empty() { return None; }
    Some(PathBuf::from(crate::thumbs::percent_decode(path)))
}

/// A copy's name: the picture's address and its size shown (and, a file, its date and size);
/// None: nothing to keep (a picture made in the page, or a file not there).
fn key_of(url: &str, w: u32, h: u32) -> Option<String> { key_at(url, w, h, VERSION) }
fn key_at(url: &str, w: u32, h: u32, version: u32) -> Option<String> {
    let mut hs = DefaultHasher::new();
    (url, w, h, version).hash(&mut hs);
    if let Some(p) = file_of(url) {
        let md = fs::metadata(&p).ok()?;
        let m = md.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        (m, md.len()).hash(&mut hs);
    } else if !(url.starts_with("http://") || url.starts_with("https://")) { return None; }
    Some(format!("{:016x}", hs.finish()))
}

/// A saved copy's PNG, if it was made at `lv`.
fn at_level(mut b: Vec<u8>, lv: u32) -> Option<Vec<u8>> {
    let n = b.len();
    if n < 16 || &b[n - 8..n - 4] != TAIL { return None; }
    let mut l = [0u8; 4]; l.copy_from_slice(&b[n - 4..]);
    if u32::from_le_bytes(l) != lv { return None; }
    b.truncate(n - 8);
    Some(b)
}

/// The copy of the picture at `url` shown at `w` × `h`, made at level `lv`: its PNG, or None.
/// (`scr`: the screen it's shown on.)
pub fn get(dirs: &Dirs, url: &str, w: u32, h: u32, lv: u32, scr: &str) -> Option<Vec<u8>> {
    let key = key_of(url, w, h)?;
    let (main, other) = dirs.order();
    let f = main.join(format!("{key}.png"));
    let b = match fs::read(&f) {
        Ok(b) => b,
        Err(_) => {
            // made while the other place was in use: moved here
            let o = other.join(format!("{key}.png"));
            let b = fs::read(&o).ok()?;
            let _ = fs::create_dir_all(main);
            if fs::rename(&o, &f).is_ok() { note(main, &key, w, h, scr, url); }
            b
        }
    };
    let b = at_level(b, lv)?;
    used(&key, scr);
    Some(b)
}

/// Saves `png`, the copy of the picture at `url` shown at `w` × `h` made at level `lv`, in the
/// place of the one before (any level), made for the screen `scr`. Whether it was saved.
pub fn save(dirs: &Dirs, url: &str, w: u32, h: u32, lv: u32, scr: &str, png: &[u8]) -> bool {
    if png.len() < 8 || &png[..8] != b"\x89PNG\r\n\x1a\n" || png.len() > MAX_BYTES || w == 0 || h == 0 { return false; }
    let Some(key) = key_of(url, w, h) else { return false };
    let (main, other) = dirs.order();
    if fs::create_dir_all(main).is_err() { return false; }
    let out = main.join(format!("{key}.png"));
    let new = !out.exists();
    let mut body = Vec::with_capacity(png.len() + 8);
    body.extend_from_slice(png); body.extend_from_slice(TAIL); body.extend_from_slice(&lv.to_le_bytes());
    // written whole, then put in place (a half-written copy is never read)
    let tmp = out.with_extension(format!("tmp{}", std::process::id()));
    if fs::write(&tmp, &body).is_err() { let _ = fs::remove_file(&tmp); return false; }
    if fs::rename(&tmp, &out).is_err() { let _ = fs::remove_file(&tmp); return false; }
    if new { note(main, &key, w, h, scr, url); }
    used(&key, scr);
    // (the one before, in the other place: replaced too)
    let _ = fs::remove_file(other.join(format!("{key}.png")));
    true
}

/// Notes in `dir`'s index which picture (its size, the screen it was made for) a copy belongs to.
fn note(dir: &Path, key: &str, w: u32, h: u32, scr: &str, url: &str) {
    use std::io::Write;
    let _g = INDEX.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(dir.join("index.tsv")) {
        let _ = writeln!(f, "{key}\t{w}x{h}\t{scr}\t{url}");
    }
}

/// An index line: (copy, w, h, screen, picture) -- a line from before screens were noted, no screen.
fn line_of(line: &str) -> Option<(&str, u32, u32, &str, &str)> {
    let mut it = line.splitn(4, '\t');
    let (k, sz, a) = (it.next()?, it.next()?, it.next()?);
    let (w, h) = crate::thumbs::parse_box(sz)?;
    Some(match it.next() { Some(url) => (k, w, h, a, url), None => (k, w, h, "", a) })
}

/// The page's screen has settled at `scr`: the copies made for another screen size and not shown
/// on this one since the start are deleted (both places); the ones shown on it noted as its.
/// Returns how many went.
pub fn keep(dirs: &Dirs, scr: &str) -> usize {
    if scr.is_empty() { return 0; }
    let used = USED.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default();
    let mut gone = 0;
    for dir in [&dirs.temp, &dirs.app] {
        let _g = INDEX.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(text) = fs::read_to_string(dir.join("index.tsv")) else { continue };
        let mut out = String::new();
        for line in text.lines() {
            let Some((k, w, h, s, url)) = line_of(line) else { continue };
            let s = used.get(k).map(|x| x.as_str()).unwrap_or(s);
            if s == scr { out.push_str(&format!("{k}\t{w}x{h}\t{scr}\t{url}\n")); }
            else if fs::remove_file(dir.join(format!("{k}.png"))).is_ok() { gone += 1; }
        }
        if out.is_empty() { let _ = fs::remove_file(dir.join("index.tsv")); } else if out != text { let _ = fs::write(dir.join("index.tsv"), out); }
    }
    gone
}

/// Deletes the copies of pictures that are gone or have changed since (and any file the index
/// doesn't know), in both places. Returns how many files went.
pub fn sweep(dirs: &Dirs) -> usize {
    let mut gone = 0;
    for dir in [&dirs.temp, &dirs.app] {
        if !dir.is_dir() { continue; }
        let _g = INDEX.lock().unwrap_or_else(|e| e.into_inner());
        let text = fs::read_to_string(dir.join("index.tsv")).unwrap_or_default();
        let mut keep: std::collections::HashMap<String, String> = std::collections::HashMap::new();
        for line in text.lines() {
            let Some((k, w, h, _, url)) = line_of(line) else { continue };
            // still the same picture: the copy stays
            if dir.join(format!("{k}.png")).is_file() && key_of(url, w, h).as_deref() == Some(k) { keep.insert(k.to_string(), line.to_string()); }
        }
        let Ok(rd) = fs::read_dir(dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            if name == "index.tsv" { continue; }
            let stem = name.split('.').next().unwrap_or("");
            if !(name.ends_with(".png") && keep.contains_key(stem)) { let _ = fs::remove_file(e.path()); gone += 1; }
        }
        let mut lines: Vec<&String> = keep.values().collect(); lines.sort();
        let body: String = lines.iter().map(|l| format!("{l}\n")).collect();
        if body.is_empty() { let _ = fs::remove_file(dir.join("index.tsv")); } else { let _ = fs::write(dir.join("index.tsv"), body); }
    }
    gone
}

/// What a smooth:// request asks.
#[derive(Debug, PartialEq)]
pub enum Ask {
    /// a picture's copy: its address, w, h, level × 100, the screen it's shown on
    Copy(String, u32, u32, u32, String),
    /// the screen has settled: the copies made for another one go
    Keep(String),
}
pub fn parse_query(q: &str) -> Option<Ask> {
    let (mut src, mut w, mut h, mut lv, mut scr, mut keep) = (None, None, None, None, String::new(), None);
    for kv in q.split('&') {
        let Some((k, v)) = kv.split_once('=') else { continue };
        match k {
            "src" => src = Some(crate::thumbs::percent_decode(v)),
            "w" => w = v.parse().ok(),
            "h" => h = v.parse().ok(),
            "lv" => lv = v.parse().ok(),
            "scr" => scr = screen_of(&crate::thumbs::percent_decode(v)),
            "keep" => keep = Some(screen_of(&crate::thumbs::percent_decode(v))),
            _ => {}
        }
    }
    if let Some(k) = keep { return (!k.is_empty()).then_some(Ask::Keep(k)); }
    Some(Ask::Copy(src.filter(|s| !s.is_empty())?, w?, h?, lv?, scr))
}

#[cfg(test)]
mod tests {
    use super::*;
    const SCR: &str = "1920x1080@100";

    fn png() -> Vec<u8> {
        let mut b = Vec::new();
        image::DynamicImage::ImageRgba8(image::RgbaImage::new(4, 4)).write_to(&mut std::io::Cursor::new(&mut b), image::ImageFormat::Png).unwrap();
        b
    }

    #[test]
    fn the_apps_file_addresses_are_read() {
        assert_eq!(file_of("http://media.localhost/C%3A%5CGames%5Cicon.png"), Some(PathBuf::from("C:\\Games\\icon.png")));
        assert_eq!(file_of("thumb://localhost/%2Fhome%2Fa.jpg?still=1"), Some(PathBuf::from("/home/a.jpg")));
        assert_eq!(file_of("asset://localhost/%2Fx.png"), Some(PathBuf::from("/x.png")));
        assert_eq!(file_of("https://example.com/a.png"), None);
        assert_eq!(file_of("http://ipc.localhost/a"), None);
        assert_eq!(parse_query("src=thumb%3A%2F%2Flocalhost%2Fa.png&w=120&h=90&lv=50&scr=1920x1080%40100"), Some(Ask::Copy("thumb://localhost/a.png".into(), 120, 90, 50, SCR.into())));
        assert_eq!(parse_query("src=a.png&w=1&h=1&lv=0&scr=%3Cbad%3E"), Some(Ask::Copy("a.png".into(), 1, 1, 0, String::new())));
        assert_eq!(parse_query("keep=2560x1440%40125"), Some(Ask::Keep("2560x1440@125".into())));
        assert_eq!(parse_query("keep=..%2F..%2Fx"), None);
        assert_eq!(parse_query("w=1&h=1&lv=0"), None);
    }

    #[test]
    fn a_copy_is_kept_at_its_level_and_replaced_by_a_new_one() {
        let t = std::env::temp_dir().join(format!("maxmb_smooth_{}", std::process::id()));
        let _ = fs::remove_dir_all(&t);
        fs::create_dir_all(&t).unwrap();
        let pic = t.join("icon.png"); fs::write(&pic, png()).unwrap();
        let url = format!("media://localhost/{}", pic.display().to_string().replace('/', "%2F"));
        let dirs = Dirs { temp: t.join("temp_smooth"), app: t.join("app_smooth") };
        let copy = png();
        assert!(get(&dirs, &url, 64, 64, 50, SCR).is_none());
        assert!(save(&dirs, &url, 64, 64, 50, SCR, &copy));
        assert_eq!(get(&dirs, &url, 64, 64, 50, SCR).as_deref(), Some(&copy[..]));
        // (another level: not that one; saved, it replaces it -- one file)
        assert!(get(&dirs, &url, 64, 64, 120, SCR).is_none());
        assert!(save(&dirs, &url, 64, 64, 120, SCR, &copy));
        assert!(get(&dirs, &url, 64, 64, 50, SCR).is_none());
        assert_eq!(get(&dirs, &url, 64, 64, 120, SCR).as_deref(), Some(&copy[..]));
        let files = |d: &Path| fs::read_dir(d).map(|r| r.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".png")).count()).unwrap_or(0);
        assert_eq!(files(&dirs.temp), 1);
        // (not a PNG: not saved)
        assert!(!save(&dirs, &url, 32, 32, 50, SCR, b"nope"));
        // the picture changed: its copy goes at the sweep
        assert_eq!(sweep(&dirs), 0);
        std::thread::sleep(std::time::Duration::from_millis(1100));
        fs::write(&pic, [png(), vec![0]].concat()).unwrap();
        assert!(get(&dirs, &url, 64, 64, 120, SCR).is_none());
        assert_eq!(sweep(&dirs), 1);
        assert_eq!(files(&dirs.temp), 0);
        let _ = fs::remove_dir_all(&t);
    }

    // (a test folder with a picture in it, and the copies' two places)
    fn place(name: &str) -> (PathBuf, Dirs) {
        let t = std::env::temp_dir().join(format!("maxmb_smooth_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&t);
        fs::create_dir_all(&t).unwrap();
        let dirs = Dirs { temp: t.join("temp_smooth"), app: t.join("app_smooth") };
        (t, dirs)
    }
    fn url_of(p: &Path) -> String { format!("media://localhost/{}", p.display().to_string().replace('/', "%2F")) }
    fn pngs(d: &Path) -> usize { fs::read_dir(d).map(|r| r.flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".png")).count()).unwrap_or(0) }

    // Lifetime: the copies stay from one start to the next while their pictures stay as they are
    // (also a picture from the web); a picture deleted or changed loses its copy at the next start,
    // and so do the leftovers (a copy half-written when the System closed, a file nobody noted),
    // with the index kept to one line a copy
    #[test]
    fn copies_last_from_one_start_to_the_next_until_their_picture_changes_or_goes() {
        let (t, dirs) = place("life");
        let (a, b) = (t.join("a.png"), t.join("b.png"));
        fs::write(&a, png()).unwrap(); fs::write(&b, png()).unwrap();
        let web = "https://images.example.com/avatar.png";
        let copy = png();
        for u in [url_of(&a), url_of(&b), web.to_string()] { assert!(save(&dirs, &u, 96, 96, 50, SCR, &copy)); }
        // (saved again at the same level, and once more at another: still one copy, one line)
        assert!(save(&dirs, &url_of(&a), 96, 96, 50, SCR, &copy));
        assert!(save(&dirs, &url_of(&a), 96, 96, 75, SCR, &copy));
        assert!(save(&dirs, &url_of(&a), 96, 96, 50, SCR, &copy));
        assert_eq!(pngs(&dirs.temp), 3);
        // starts: nothing deleted, every copy read
        for _ in 0..3 { assert_eq!(sweep(&dirs), 0); }
        for u in [url_of(&a), url_of(&b), web.to_string()] { assert!(get(&dirs, &u, 96, 96, 50, SCR).is_some(), "{u}"); }
        assert_eq!(fs::read_to_string(dirs.temp.join("index.tsv")).unwrap().lines().count(), 3);
        // the System closed while a copy was written, a file nobody noted, an index line with no copy
        fs::write(dirs.temp.join("0123456789abcdef.tmp4242"), b"half").unwrap();
        fs::write(dirs.temp.join("stray.png"), png()).unwrap();
        use std::io::Write;
        writeln!(fs::OpenOptions::new().append(true).open(dirs.temp.join("index.tsv")).unwrap(), "ffffffffffffffff\t96x96\t{}", url_of(&a)).unwrap();
        assert_eq!(sweep(&dirs), 2);
        assert_eq!(pngs(&dirs.temp), 3);
        assert_eq!(fs::read_to_string(dirs.temp.join("index.tsv")).unwrap().lines().count(), 3);
        // b.png deleted: its copy goes at the next start; a's and the web picture's stay
        fs::remove_file(&b).unwrap();
        assert_eq!(sweep(&dirs), 1);
        assert!(get(&dirs, &url_of(&a), 96, 96, 50, SCR).is_some() && get(&dirs, web, 96, 96, 50, SCR).is_some());
        assert_eq!(pngs(&dirs.temp), 2);
        // b.png back as it was (a new file): a new copy is made for it, never the old one read
        fs::write(&b, png()).unwrap();
        assert!(get(&dirs, &url_of(&b), 96, 96, 50, SCR).is_none());
        // every picture gone: the folder left empty, no index
        fs::remove_file(&a).unwrap(); fs::remove_file(&b).unwrap();
        assert_eq!(sweep(&dirs), 1);
        assert_eq!(pngs(&dirs.temp), 1, "the web picture's");
        let _ = fs::remove_dir_all(&t);
    }

    // "Save Cache in System Directory" turned on and off: a copy saved in one place is read from the
    // other (and moved there), and a new level's saved in the other place takes the old one's place
    // in both -- never two copies of one picture. (The option's two places swapped stand for it.)
    #[test]
    fn copies_follow_save_cache_in_system_directory() {
        let (t, temp_first) = place("move");
        let app_first = Dirs { temp: temp_first.app.clone(), app: temp_first.temp.clone() };
        let pic = t.join("icon.png"); fs::write(&pic, png()).unwrap();
        let (u, copy) = (url_of(&pic), png());
        assert!(save(&temp_first, &u, 120, 120, 50, SCR, &copy));
        assert_eq!((pngs(&temp_first.temp), pngs(&temp_first.app)), (1, 0));
        // turned on: read from the Temp folder and moved to the System's
        assert_eq!(get(&app_first, &u, 120, 120, 50, SCR).as_deref(), Some(&copy[..]));
        assert_eq!((pngs(&temp_first.temp), pngs(&temp_first.app)), (0, 1));
        assert!(get(&app_first, &u, 120, 120, 50, SCR).is_some());
        // turned off again and the level changed: saved in the Temp folder, the System's one gone
        assert!(save(&temp_first, &u, 120, 120, 90, SCR, &copy));
        assert_eq!((pngs(&temp_first.temp), pngs(&temp_first.app)), (1, 0));
        assert!(get(&app_first, &u, 120, 120, 50, SCR).is_none(), "the old level's isn't read anywhere");
        assert!(get(&temp_first, &u, 120, 120, 90, SCR).is_some());
        // both places swept at a start
        assert_eq!(sweep(&temp_first), 0);
        fs::remove_file(&pic).unwrap();
        assert_eq!(sweep(&temp_first), 1);
        assert_eq!((pngs(&temp_first.temp), pngs(&temp_first.app)), (0, 0));
        let _ = fs::remove_dir_all(&t);
    }

    // One copy a picture and size: two sizes (another resolution, another place it's shown) are two
    // copies, a level change of one leaves the other as it was
    #[test]
    fn each_size_has_its_own_copy() {
        let (t, dirs) = place("sizes");
        let pic = t.join("icon.png"); fs::write(&pic, png()).unwrap();
        let (u, copy) = (url_of(&pic), png());
        assert!(save(&dirs, &u, 96, 96, 50, SCR, &copy));
        assert!(save(&dirs, &u, 128, 128, 50, SCR, &copy));
        assert_eq!(pngs(&dirs.temp), 2);
        assert!(save(&dirs, &u, 96, 96, 150, SCR, &copy));
        assert!(get(&dirs, &u, 128, 128, 50, SCR).is_some() && get(&dirs, &u, 96, 96, 150, SCR).is_some());
        assert!(get(&dirs, &u, 96, 96, 50, SCR).is_none() && get(&dirs, &u, 128, 128, 150, SCR).is_none());
        assert_eq!(pngs(&dirs.temp), 2);
        let _ = fs::remove_dir_all(&t);
    }

    // Another screen size (a new resolution, the window resized): once the page's screen settles,
    // the copies made for another size and not shown on this one since the start go; the ones shown
    // on it stay (noted as its), as do the ones made for it; a line from before screens were noted goes
    #[test]
    fn copies_made_for_another_screen_size_go() {
        let (t, dirs) = place("screen");
        fs::create_dir_all(&dirs.temp).unwrap();
        let pics: Vec<PathBuf> = (0..4).map(|i| { let p = t.join(format!("p{i}.png")); fs::write(&p, png()).unwrap(); p }).collect();
        // (copies saved at an earlier start: written as save() does, not shown since)
        let old = |p: &Path, scr: &str, with_scr: bool| {
            let u = url_of(p); let k = key_of(&u, 96, 96).unwrap();
            let mut b = png(); b.extend_from_slice(TAIL); b.extend_from_slice(&50u32.to_le_bytes());
            fs::write(dirs.temp.join(format!("{k}.png")), b).unwrap();
            if with_scr { note(&dirs.temp, &k, 96, 96, scr, &u); }
            else { use std::io::Write; writeln!(fs::OpenOptions::new().create(true).append(true).open(dirs.temp.join("index.tsv")).unwrap(), "{k}\t96x96\t{u}").unwrap(); }
        };
        old(&pics[0], "1280x720@100", true);   // shown again now, on the new screen
        old(&pics[1], "1280x720@100", true);   // not shown since: another screen's
        old(&pics[2], SCR, true);              // made for this screen
        old(&pics[3], "", false);              // from before screens were noted
        assert_eq!(sweep(&dirs), 0, "the start's sweep keeps them all: their pictures are as they were");
        assert!(get(&dirs, &url_of(&pics[0]), 96, 96, 50, SCR).is_some());
        assert_eq!(keep(&dirs, SCR), 2);
        assert!(get(&dirs, &url_of(&pics[0]), 96, 96, 50, SCR).is_some());
        assert!(get(&dirs, &url_of(&pics[1]), 96, 96, 50, SCR).is_none());
        assert!(get(&dirs, &url_of(&pics[2]), 96, 96, 50, SCR).is_some());
        assert!(get(&dirs, &url_of(&pics[3]), 96, 96, 50, SCR).is_none());
        let idx = fs::read_to_string(dirs.temp.join("index.tsv")).unwrap();
        assert_eq!(idx.lines().count(), 2);
        assert!(idx.lines().all(|l| l.contains(&format!("\t{SCR}\t"))), "{idx}");
        // settled again on the same screen: nothing goes; no screen told: nothing either
        assert_eq!(keep(&dirs, SCR), 0);
        assert_eq!(keep(&dirs, ""), 0);
        // the window made smaller and settled there: the copies shown before (on the old one) go
        assert_eq!(keep(&dirs, "800x600@100"), 2);
        assert_eq!(pngs(&dirs.temp), 0);
        let _ = fs::remove_dir_all(&t);
    }

    // The copies made the way before (VERSION 1: the outline sharp at every level) are never read
    // again -- each picture gets a new one, its outline softened at the higher levels -- and they're
    // deleted at the next start; the new ones stay
    #[test]
    fn copies_made_the_way_before_are_made_again() {
        assert_eq!(VERSION, 2);
        let (t, dirs) = place("version");
        fs::create_dir_all(&dirs.temp).unwrap();
        let pic = t.join("icon.png"); fs::write(&pic, png()).unwrap();
        let u = url_of(&pic);
        let old = key_at(&u, 96, 54, 1).unwrap();
        assert_ne!(Some(old.clone()), key_of(&u, 96, 54));
        let mut b = png(); b.extend_from_slice(TAIL); b.extend_from_slice(&200u32.to_le_bytes());
        fs::write(dirs.temp.join(format!("{old}.png")), b).unwrap();
        note(&dirs.temp, &old, 96, 54, SCR, &u);
        assert!(get(&dirs, &u, 96, 54, 200, SCR).is_none(), "the old copy isn't read");
        assert!(save(&dirs, &u, 96, 54, 200, SCR, &png()));
        assert_eq!(pngs(&dirs.temp), 2);
        assert_eq!(sweep(&dirs), 1);
        assert_eq!(pngs(&dirs.temp), 1);
        assert!(get(&dirs, &u, 96, 54, 200, SCR).is_some());
        assert!(!dirs.temp.join(format!("{old}.png")).exists());
        let _ = fs::remove_dir_all(&t);
    }

    // What isn't kept or read: a picture made in the page (blob:, data:), a file that isn't there,
    // something that isn't a PNG, no size, too big; a saved file cut short or without its level
    #[test]
    fn what_isnt_kept() {
        let (t, dirs) = place("not");
        let pic = t.join("icon.png"); fs::write(&pic, png()).unwrap();
        let (u, copy) = (url_of(&pic), png());
        assert!(!save(&dirs, "blob:http://tauri.localhost/1234", 96, 96, 50, SCR, &copy));
        assert!(!save(&dirs, "data:image/png;base64,AAAA", 96, 96, 50, SCR, &copy));
        assert!(!save(&dirs, &url_of(&t.join("nothere.png")), 96, 96, 50, SCR, &copy));
        assert!(!save(&dirs, &u, 96, 96, 50, SCR, b"GIF89a not a png"));
        assert!(!save(&dirs, &u, 0, 96, 50, SCR, &copy));
        let mut huge = copy.clone(); huge.resize(MAX_BYTES + 1, 0);
        assert!(!save(&dirs, &u, 96, 96, 50, SCR, &huge));
        assert_eq!(pngs(&dirs.temp), 0);
        assert!(get(&dirs, "blob:x", 96, 96, 50, SCR).is_none());
        // a saved copy cut short (its level lost): not read, made again
        assert!(save(&dirs, &u, 96, 96, 50, SCR, &copy));
        let f = fs::read_dir(&dirs.temp).unwrap().flatten().find(|e| e.file_name().to_string_lossy().ends_with(".png")).unwrap().path();
        let b = fs::read(&f).unwrap(); fs::write(&f, &b[..b.len() - 3]).unwrap();
        assert!(get(&dirs, &u, 96, 96, 50, SCR).is_none());
        fs::write(&f, b"tiny").unwrap();
        assert!(get(&dirs, &u, 96, 96, 50, SCR).is_none());
        // (and a request missing a part)
        assert_eq!(parse_query("src=a&w=1&h=x&lv=0"), None);
        assert_eq!(parse_query(""), None);
        let _ = fs::remove_dir_all(&t);
    }
}
