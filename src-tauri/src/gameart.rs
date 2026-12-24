//! A game's own media (Game Settings) and the game databases.
//!
//! * `set_media`: a game's icon / background / video / music / Trophy Collection banner is a
//!   file named icon.*, background.*, preview.*, music.* or trophy.* in its folder. Choosing one
//!   copies the file there and deletes the one it replaces.
//! * `scrape`: the art and full name of a game from SteamGridDB, then
//!   TheGamesDB, then RAWG (each one only for what the ones before
//!   didn't have): an icon (the site's own, square or 16:9), a 16:9
//!   background, a 16:9 video or
//!   GIF (at most a minute) and the name. The closest match to the game's name
//!   (without words like "Launcher" or "Shortcut") is used. Needs the internet
//!   and each site's API key (Settings); downloads use Windows' own curl.exe.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const KINDS: &[(&str, &[&str])] = &[
    ("icon", &["png", "jpg", "jpeg", "webp", "gif"]),
    ("background", &["png", "jpg", "jpeg", "webp"]),
    ("preview", &["mp4", "webm", "mov", "gif"]),
    ("music", &["flac", "wav", "ogg", "mp3", "opus", "m4a", "aac"]),
    // (the game's banner in Trophy Collection)
    ("trophy", &["png", "jpg", "jpeg", "webp"]),
];
fn exts_for(kind: &str) -> Option<&'static [&'static str]> { KINDS.iter().find(|(k, _)| *k == kind).map(|(_, e)| *e) }
fn ext_of(p: &Path) -> String { p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default() }

/// The files in `dir` that are the game's `kind` (icon.png, ICON0.PNG…).
fn current(dir: &Path, kind: &str) -> Vec<PathBuf> {
    let console = match kind { "icon" => Some("icon0"), "background" => Some("pic1"), _ => None };
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            let stem = p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default();
            stem == kind || Some(stem.as_str()) == console
        }).collect()
}

/// Steam's own pictures as the stand-in of a game recognized as a Steam game
/// (by its store, its Steam app ID next to it, a Steam emulator's files, its
/// name...), never a PS3 game: the game's logo (its name, the picture Steam's
/// library shows over its banner) as its icon and the library's banner (hero) as
/// its background, at full size (a game with no hero: its store header, zoomed in
/// as the hero is). Each takes the place of what the game has
/// unless that was chosen by you or is a PS3 game's own (SRC_STEAM). Once per
/// game (`done`: the games it was done for): a picture removed afterwards isn't
/// put back. Only games in the system's own folder (`root`). True when a
/// picture was put in.
pub fn steam_standin(root: &Path, done: &Path, folder: &Path, appid: &str) -> bool {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    if appid.is_empty() || !appid.chars().all(|c| c.is_ascii_digit()) || !folder.is_dir() { return false; }
    let norm = |p: &Path| fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().replace('\\', "/").to_lowercase();
    let key = norm(folder);
    if !key.starts_with(&format!("{}/", norm(root).trim_end_matches('/'))) { return false; }
    let meta: serde_json::Value = fs::read_to_string(folder.join("game.json")).ok().and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or(serde_json::Value::Null);
    if meta["console"].as_str().map(|c| c.to_uppercase().contains("PS3")).unwrap_or(false) || meta["ps3Key"].is_string() || meta["titleId"].is_string() { return false; }
    let pics_done = {
        let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let list: Vec<String> = fs::read_to_string(done).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        list.contains(&key)
    };
    // (the Trophy Collection banner: looked for on its own, also for a game whose other pictures
    // were looked for before there were banners)
    let banner = banner_due(folder);
    if pics_done && !banner { return false; }
    let name = folder.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let _ctx = crate::net::context(&format!("Steam pictures for {name} (app {appid})"));
    let mut kinds: Vec<(&str, &str)> = Vec::new();
    if !pics_done { kinds.extend([("icon", "logo.png"), ("background", "library_hero.jpg")]); }
    if banner { kinds.push(("trophy", STEAM_BANNER)); }
    let mut added = false;
    // (each picture: put in, kept -- yours, a PS3 game's, put in before -- or Steam has none; written in the log)
    let mut said: Vec<String> = Vec::new();
    let mut answered = true;
    for (kind, file) in kinds {
        if !may_fill(folder, kind, SRC_STEAM) {
            let src = art_source(folder, kind).unwrap_or_default();
            // (Steam's logo put in by an older version: its see-through border cut off now)
            let cut = kind == "icon" && src == SRC_STEAM && current(folder, "icon").iter().any(|f| f.extension().map(|e| e.eq_ignore_ascii_case("png")).unwrap_or(false) && trim_transparent(f));
            if cut { added = true; }
            said.push(format!("{kind} kept ({src}){}", if cut { ", its border cut" } else { "" })); continue;
        }
        // (at full size, as Steam has it; the game's own one stays when Steam has none)
        let ext = if file.ends_with(".png") { "png" } else { "jpg" };
        let tmp = folder.join(format!(".{kind}.steam.{ext}"));
        // (a game without a library hero -- the older ones Steam never made one for --: its
        // store header as the background, shown zoomed in as the hero is; the icon stays its own)
        let mut got = steam_pic_got(appid, file, &tmp);
        let mut what = "";
        if kind == "background" && got == Some(false) { got = steam_pic_got(appid, "header.jpg", &tmp); what = " (Steam's header: no library hero)"; }
        match got {
            Some(true) => {
                if kind == "icon" { trim_transparent(&tmp); }
                retire(folder, kind);
                if fs::rename(&tmp, folder.join(format!("{kind}.{ext}"))).is_ok() { mark_source(folder, kind, SRC_STEAM); added = true; said.push(format!("{kind} put in{what}")); }
            }
            Some(false) => said.push(format!("{kind}: Steam has none")),
            None => { answered = false; said.push(format!("{kind}: Steam didn't answer")); }
        }
        // (the banner: Steam answered, so it isn't looked for again -- one removed stays removed)
        if kind == "trophy" && got.is_some() { banner_looked(folder); }
        let _ = fs::remove_file(&tmp);
    }
    crate::log::line("INFO", "gameart", &format!("Steam pictures for {name} (app {appid}): {}", said.join(", ")));
    // (Steam not answering: tried again the next time the game is recognized)
    if added || (answered && crate::net::online()) {
        let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut list: Vec<String> = fs::read_to_string(done).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        if !list.contains(&key) { list.push(key); }
        if let Some(d) = done.parent() { let _ = fs::create_dir_all(d); }
        let _ = fs::write(done, serde_json::to_string(&list).unwrap_or_default());
    }
    added
}
/// The Steam picture a game's Trophy Collection banner is: its main capsule (shown whole in
/// Trophy Collection, never stretched).
pub const STEAM_BANNER: &str = "capsule_616x353.jpg";
/// The game has no Trophy Collection banner (trophy.* in its folder) and Steam's can be put in:
/// by itself, once (not looked for yet, and none you removed); with Steam Game Art Scraping, whenever
/// it has none -- one you removed too, as its icon and background are --. A banner there --
/// yours, dropped in, or put in before -- is never looked for.
pub fn banner_due(folder: &Path) -> bool { banner_due_with(folder, filling()) }
fn banner_due_with(folder: &Path, filling: bool) -> bool {
    if !folder.is_dir() || is_home(folder) || !missing(folder, "trophy") { return false; }
    let m = meta_of(folder);
    if m["console"].as_str().map(|c| c.to_uppercase().contains("PS3")).unwrap_or(false) || m["ps3Key"].is_string() || m["titleId"].is_string() { return false; }
    filling || (may_replace(folder, "trophy", SRC_STEAM) && m["trophyLooked"].as_bool() != Some(true))
}
/// Steam was asked for the game's banner (it answered, with one or without): not asked again by itself.
pub fn banner_looked(folder: &Path) {
    if meta_of(folder)["trophyLooked"].as_bool() == Some(true) { return; }
    let _ = crate::library::patch_meta(folder, &[("trophyLooked", serde_json::Value::Bool(true))]);
}
/// Whether a game in the Games folder gets its Steam pictures looked for: never a PS3 game or
/// PlayStation®Home; `again` (Steam Game Art Scraping, lib.rs game_art_steam): when it has no icon,
/// background or Trophy Collection banner, or Steam's could take the place of its icon or
/// background (its program's own, the databases'); otherwise once (`done`), when it's new or
/// still has no icon or no background.
pub fn steam_art_wanted(d: &Path, again: bool, done: &std::collections::HashSet<String>, new: &std::collections::HashSet<PathBuf>) -> bool {
    if !d.is_dir() || is_home(d) { return false; }
    let Some(m) = fs::read_to_string(crate::library::meta_path(d)).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(t.trim_start_matches('\u{feff}')).ok()) else { return false };
    if m["console"].as_str().map(|c| c.to_uppercase().contains("PS3")).unwrap_or(false) || m["ps3Key"].is_string() || m["titleId"].is_string() { return false; }
    // (Steam Game Art Scraping chosen: a missing icon or background looked for again, and what Steam's
    // pictures could still take the place of)
    if again { return missing(d, "icon") || missing(d, "background") || may_replace(d, "icon", SRC_STEAM) || may_replace(d, "background", SRC_STEAM) || banner_due(d); }
    let key = fs::canonicalize(d).unwrap_or_else(|_| d.to_path_buf()).to_string_lossy().replace('\\', "/").to_lowercase();
    if done.contains(&key) { return banner_due(d); }
    new.contains(d) || art_source(d, "icon").is_none() || art_source(d, "background").is_none() || banner_due(d)
}
// ---- Steam Game Art Scraping and Game Art Database Scraping: a game unchanged since its art and details were last looked up
// online isn't looked up again (content\Data\game_lookups.json). What tells a change: its
// game.json (what it holds), every file in its folder (name, size, date: a picture put in,
// changed or removed, its shortcut), and the program it starts (size, date: the game updated).
// The game databases are also asked again when the ones set up change (a key added).

/// What the game is now, as a lookup sees it.
pub fn lookup_print(folder: &Path) -> Option<String> {
    if !folder.is_dir() { return None; }
    let mut parts: Vec<String> = Vec::new();
    let meta: serde_json::Value = fs::read_to_string(crate::library::meta_path(folder)).ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()).unwrap_or(serde_json::Value::Null);
    parts.push(serde_json::to_string(&meta).unwrap_or_default());
    let stamp = |p: &Path| fs::metadata(p).ok().map(|m| format!("{}|{}", m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0)));
    let mut files: Vec<(String, String)> = fs::read_dir(folder).into_iter().flatten().flatten()
        .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
        .map(|e| (e.file_name().to_string_lossy().to_lowercase(), e.path()))
        .filter(|(n, _)| !n.starts_with('.') && n != "game.json")
        .filter_map(|(n, p)| Some((n, stamp(&p)?))).collect();
    files.sort();
    for (n, st) in files { parts.push(format!("{n}={st}")); }
    // (the program it starts: through the app's own shortcut, a Windows shortcut, or the exe it was found by)
    let mut targets: Vec<PathBuf> = Vec::new();
    if let Some(l) = meta["launch"].as_str().filter(|l| !l.contains("://")) {
        let lp = folder.join(l);
        let ext = lp.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ext == crate::medialib::LINK_EXT { if let Some(t) = crate::medialib::read_link(&lp) { targets.push(t); } }
        else if ext == "lnk" { if let Some(t) = fs::read(&lp).ok().and_then(|b| crate::gamesrc::parse_lnk(&b)).and_then(|i| i.target) { targets.push(PathBuf::from(t)); } }
    }
    if let Some(x) = meta["sourceExe"].as_str() { targets.push(PathBuf::from(x)); }
    for t in targets { parts.push(format!("> {}={}", t.display().to_string().to_lowercase(), stamp(&t).unwrap_or_else(|| "-".into()))); }
    // (FNV-1a, 64 bits: a short mark is enough to tell a change)
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in parts.join("\n").bytes() { h ^= b as u64; h = h.wrapping_mul(0x0100_0000_01b3); }
    Some(format!("{h:016x}"))
}
/// The game databases set up (which ones): a change, and they're asked again. (The first mark
/// stood for the Automatic Scraping there was, On: kept, so the games looked up then stay so.)
pub fn lookup_setup(s: &ScrapeSettings) -> String {
    let k = |x: &str| if x.trim().is_empty() { '0' } else { '1' };
    format!("1{}{}{}", k(&s.sgdb_key), k(&s.tgdb_key), k(&s.rawg_key))
}
fn lookup_key(folder: &Path) -> String { plain_key(fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf()).to_string_lossy().to_string()) }
/// (Windows' long-path prefix left out: the same folder however it was reached, one key)
pub(crate) fn plain_key(p: String) -> String {
    let p = p.strip_prefix(r"\\?\UNC\").map(|r| format!(r"\\{r}")).or_else(|| p.strip_prefix(r"\\?\").map(str::to_string)).unwrap_or(p);
    p.replace('\\', "/").trim_end_matches('/').to_lowercase()
}
fn lookups_read(file: &Path) -> serde_json::Map<String, serde_json::Value> {
    fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}
static LOOKUPS: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Unchanged since its last lookup: Steam's pictures (`setup` None) or the game databases
/// (`setup` Some: and the same databases set up as then).
pub fn lookup_unchanged(file: &Path, folder: &Path, setup: Option<&str>) -> bool {
    let _l = LOOKUPS.lock().unwrap_or_else(|e| e.into_inner());
    let m = lookups_read(file);
    let Some(e) = m.get(&lookup_key(folder)) else { return false };
    let Some(now) = lookup_print(folder) else { return false };
    if e["print"].as_str() != Some(now.as_str()) { return false; }
    match setup { None => e["steam"].as_bool() == Some(true), Some(st) => e["db"].as_str() == Some(st) }
}
/// These games were just looked up (Steam's pictures: `steam`; the game databases: `db`, with
/// the ones set up): kept as they are now, after what was put in. A game that changed after its
/// other lookup (its pictures put in by this one) keeps only this one's.
pub fn lookup_done(file: &Path, steam: &[PathBuf], db: &[PathBuf], setup: &str) {
    if steam.is_empty() && db.is_empty() { return; }
    let _l = LOOKUPS.lock().unwrap_or_else(|e| e.into_inner());
    let mut m = lookups_read(file);
    let mut all: Vec<&PathBuf> = steam.iter().chain(db.iter()).collect();
    all.sort(); all.dedup();
    for f in all {
        let Some(print) = lookup_print(f) else { continue };
        let k = lookup_key(f);
        let old = m.get(&k).filter(|e| e["print"].as_str() == Some(print.as_str())).cloned().unwrap_or(serde_json::Value::Null);
        let mut e = serde_json::json!({ "print": print, "path": f.display().to_string() });
        if steam.contains(f) || old["steam"].as_bool() == Some(true) { e["steam"] = true.into(); }
        if db.contains(f) { e["db"] = setup.into(); } else if let Some(d) = old["db"].as_str() { e["db"] = d.into(); }
        m.insert(k, e);
    }
    // (games no longer there: dropped)
    m.retain(|_, e| e["path"].as_str().map(|p| Path::new(p).is_dir()).unwrap_or(false));
    if let Some(d) = file.parent() { let _ = fs::create_dir_all(d); }
    let _ = fs::write(file, serde_json::to_string(&m).unwrap_or_default());
}

/// A game looked for again (Steam Game Art Scraping).
pub fn standin_unmark(done: &Path, folder: &Path) {
    let key = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf()).to_string_lossy().replace('\\', "/").to_lowercase();
    let mut list: Vec<String> = fs::read_to_string(done).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let n = list.len();
    list.retain(|k| k != &key);
    if list.len() != n { let _ = fs::write(done, serde_json::to_string(&list).unwrap_or_default()); }
}
/// A game folder Steam's pictures were looked for once already (`done`, steam_standin).
pub fn standin_mark_done(done: &Path, folder: &Path) {
    let key = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf()).to_string_lossy().replace('\\', "/").to_lowercase();
    let mut list: Vec<String> = fs::read_to_string(done).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    if !list.contains(&key) { list.push(key); }
    if let Some(d) = done.parent() { let _ = fs::create_dir_all(d); }
    let _ = fs::write(done, serde_json::to_string(&list).unwrap_or_default());
}

/// One of a Steam game's pictures (header.jpg, library_hero.jpg...): where Steam
/// keeps it (its older address, then the newer one of the games added lately).
pub fn steam_pic_url(appid: &str, file: &str) -> String { format!("https://cdn.akamai.steamstatic.com/steam/apps/{appid}/{file}") }
pub fn steam_pic(appid: &str, file: &str, to: &Path) -> bool { steam_pic_got(appid, file, to) == Some(true) }
/// The same, telling apart Some(false): Steam answered and has no such picture,
/// and None: it couldn't be asked. The games of the last years keep theirs only
/// under an address with a code of their own in it (.../apps/<id>/<code>/library_hero.jpg):
/// Steam's store tells it (IStoreBrowseService/GetItems' assets).
pub fn steam_pic_got(appid: &str, file: &str, to: &Path) -> Option<bool> {
    if appid.is_empty() || !appid.chars().all(|c| c.is_ascii_digit()) { return Some(false); }
    let try_one = |url: &str| crate::net::download(url, to) && is_picture(to);
    if try_one(&steam_pic_url(appid, file)) || try_one(&format!("{STEAM_ASSETS}steam/apps/{appid}/{file}")) { return Some(true); }
    let (fmt, assets) = steam_assets(appid)?;
    if !fmt.contains("${FILENAME}") { let _ = fs::remove_file(to); return Some(false); }
    // (its name in Steam's list -- the logo isn't listed: it's kept beside the others)
    let key = file.rsplit_once('.').map(|(n, _)| n).unwrap_or(file);
    let mut names: Vec<String> = Vec::new();
    for k in [format!("{key}_2x"), key.to_string()] { if let Some(n) = assets[k.as_str()].as_str() { if !n.is_empty() { names.push(n.to_string()); } } }
    if names.is_empty() { names.push(file.to_string()); if key == "logo" { names.insert(0, "logo_2x.png".into()); } }
    for n in names {
        if try_one(&format!("{STEAM_ASSETS}{}", fmt.replace("${FILENAME}", &n))) { return Some(true); }
    }
    let _ = fs::remove_file(to);
    Some(false)
}
const STEAM_ASSETS: &str = "https://shared.akamai.steamstatic.com/store_item_assets/";
/// A Steam game's store pictures as its store lists them: the address's shape
/// ("steam/apps/<id>/<code>/${FILENAME}?t=...") and the pictures' names. Kept
/// for the session. None: Steam's store didn't answer.
fn steam_assets(appid: &str) -> Option<(String, serde_json::Value)> {
    static KEPT: std::sync::Mutex<Option<std::collections::HashMap<String, (String, serde_json::Value)>>> = std::sync::Mutex::new(None);
    if let Some(v) = KEPT.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(appid).cloned()) { return Some(v); }
    let input = serde_json::json!({ "ids": [{ "appid": appid.parse::<u64>().ok()? }], "context": { "language": "english", "country_code": "US" }, "data_request": { "include_assets": true } });
    let v = crate::net::get_json(&format!("https://api.steampowered.com/IStoreBrowseService/GetItems/v1/?input_json={}", crate::net::enc(&input.to_string())), &[])?;
    let item = v["response"]["store_items"].as_array().and_then(|a| a.first()).cloned().unwrap_or(serde_json::Value::Null);
    let assets = item["assets"].clone();
    let fmt = assets["asset_url_format"].as_str().unwrap_or("").to_string();
    let got = (fmt, assets);
    { let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner()); let m = k.get_or_insert_with(Default::default); if m.len() >= 500 { m.clear(); } m.insert(appid.to_string(), got.clone()); }
    Some(got)
}
/// A logo's see-through border cut off (Steam's logos often have some, more on one
/// side than the other, which puts the logo off-centre in its frame): the PNG
/// saved again as tight as what's drawn in it. True when it was cut.
pub fn trim_transparent(f: &Path) -> bool {
    let Ok(img) = image::open(f) else { return false };
    let img = img.to_rgba8();
    let (w, h) = img.dimensions();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    for (x, y, p) in img.enumerate_pixels() {
        if p[3] > 8 { x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y); }
    }
    // (nothing drawn, or nothing to cut)
    if x1 < x0 || y1 < y0 || (x0 == 0 && y0 == 0 && x1 + 1 == w && y1 + 1 == h) { return false; }
    let cut = image::imageops::crop_imm(&img, x0, y0, x1 - x0 + 1, y1 - y0 + 1).to_image();
    let tmp = f.with_extension("trim.png");
    if cut.save_with_format(&tmp, image::ImageFormat::Png).is_err() { let _ = fs::remove_file(&tmp); return false; }
    fs::rename(&tmp, f).is_ok()
}
/// Whether a file saved as a picture is one (PNG, JPEG, WebP), not a page sent in its place.
fn is_picture(f: &Path) -> bool {
    let mut b = [0u8; 12];
    let n = fs::File::open(f).and_then(|mut h| { use std::io::Read; h.read(&mut b) }).unwrap_or(0);
    let ok = n >= 4 && (b.starts_with(&[0x89, b'P', b'N', b'G']) || b.starts_with(&[0xFF, 0xD8, 0xFF]) || (n >= 12 && &b[0..4] == b"RIFF" && &b[8..12] == b"WEBP"));
    if !ok { let _ = fs::remove_file(f); }
    ok
}
/// Whether the stand-in was already looked for for this game.
#[cfg(test)]
pub fn standin_done(done: &Path, folder: &Path) -> bool {
    let key = fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf()).to_string_lossy().replace('\\', "/").to_lowercase();
    fs::read_to_string(done).ok().and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok()).map(|l| l.contains(&key)).unwrap_or(false)
}

/// Delete the game's current `kind` file(s) (it's being replaced or removed).
fn retire(dir: &Path, kind: &str) -> usize {
    current(dir, kind).into_iter().filter(|f| fs::remove_file(f).is_ok()).count()
}

/// Game Settings: use `src` as the game's `kind` (None: remove it).
pub fn set_media(folder: &Path, kind: &str, src: Option<&Path>) -> Result<(), String> {
    let exts = exts_for(kind).ok_or("unknown kind")?;
    if !folder.is_dir() { return Err("game folder not found".into()); }
    let src = match src {
        None => { retire(folder, kind); return Ok(()); }
        Some(s) => s,
    };
    // a shortcut made by the app: the file it points at
    let real = if ext_of(src) == crate::medialib::LINK_EXT { crate::medialib::read_link(src).ok_or("broken shortcut")? } else { src.to_path_buf() };
    let ext = ext_of(&real);
    if !exts.contains(&ext.as_str()) { return Err(format!("A {kind} can't be a .{ext} file.")); }
    if !real.is_file() { return Err("file not found".into()); }
    // copied first (so a file chosen from the game's own folder isn't lost)
    let tmp = folder.join(format!(".{kind}.new"));
    fs::copy(&real, &tmp).map_err(|e| e.to_string())?;
    retire(folder, kind);
    fs::rename(&tmp, folder.join(format!("{kind}.{ext}"))).map_err(|e| e.to_string())
}

// ------------------------------------------------------ where art came from ----
//
// game.json "artSource" keeps where each of a game's pictures / videos /
// music came from, from the least to the most important:
//   "local" (the program's own icon, taken from its .exe), "db" (the game
//   databases, found by themselves), "ps3" (a PS3 game's own ICON0 / PIC1 /
//   ICON1 / SND0), "user" (chosen, changed or removed in Game Settings).
// Something found later only takes the place of something less important;
// Get Art Online (asked for on that game) replaces everything but a PS3
// game's own art, and counts as the databases' from then on.

pub const SRC_LOCAL: &str = "local";
pub const SRC_DB: &str = "db";
/// Steam's own pictures of a game recognized as a Steam game (steam_standin): in the place of
/// anything found by itself (the program's icon, the databases'), never of a PS3 game's own or yours
pub const SRC_STEAM: &str = "steam";
pub const SRC_PS3: &str = "ps3";
pub const SRC_USER: &str = "user";
fn src_rank(s: &str) -> i32 { match s { SRC_LOCAL => 0, SRC_DB => 1, SRC_STEAM => 2, SRC_PS3 => 3, SRC_USER => 4, _ => 4 } }

/// Where the game's `kind` came from: as recorded, else for a file made by
/// an older version: its icon counts as the program's own, anything else as
/// chosen by you (it was never replaced before either). None: it has none.
pub fn art_source(folder: &Path, kind: &str) -> Option<String> {
    let rec = fs::read_to_string(crate::library::meta_path(folder)).ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["artSource"][kind].as_str().map(str::to_string));
    if let Some(r) = rec { return Some(r); }
    if current(folder, kind).is_empty() { return None; }
    Some(if kind == "icon" { SRC_LOCAL } else { SRC_USER }.to_string())
}
/// Whether something from `src` may take the place of the game's `kind`.
pub fn may_replace(folder: &Path, kind: &str, src: &str) -> bool {
    match art_source(folder, kind) { None => true, Some(cur) => src_rank(&cur) < src_rank(src) }
}
/// Steam Game Art Scraping or Game Art Database Scraping chosen (lib.rs game_art_steam /
/// game_art_db): a game's missing icon (only the program's own), background or Trophy Collection
/// banner is looked for again, even one removed before; a picture there is still only replaced as
/// may_replace says (never yours).
static FILL_MISSING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn set_fill_missing(on: bool) { FILL_MISSING.store(on, std::sync::atomic::Ordering::SeqCst); }
fn filling() -> bool { FILL_MISSING.load(std::sync::atomic::Ordering::SeqCst) }
/// The game has no file of this kind in its folder (an icon: only its program's own).
pub fn missing(folder: &Path, kind: &str) -> bool { current(folder, kind).is_empty() }
/// may_replace, or (Steam Game Art Scraping, Game Art Database Scraping) nothing there to replace.
fn may_fill(folder: &Path, kind: &str, src: &str) -> bool { may_fill_with(folder, kind, src, filling()) }
fn may_fill_with(folder: &Path, kind: &str, src: &str, filling: bool) -> bool { may_replace(folder, kind, src) || (filling && (kind == "icon" || kind == "background" || kind == "trophy") && missing(folder, kind)) }
/// PlayStation®Home (it starts from PSN > PlayStation®Home, with the system's
/// own look): no art is ever put in its folder by itself.
/// (its name however written: PlayStation®Home, playstation_home, PS3 Home,
/// "PlayStation Home (Beta)", "PlayStation Home 1.86", a shortcut's
/// "PlayStation®Home.lnk"...)
pub fn is_home_title(t: &str) -> bool {
    let t = t.trim();
    let t = ["lnk", "xmbl", "url", "exe"].iter().find_map(|e| t.to_lowercase().strip_suffix(&format!(".{e}")).map(|_| &t[..t.len() - e.len() - 1])).unwrap_or(t);
    let mut n: String = t.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase();
    let Some(rest) = ["playstation3home", "playstationhome", "ps3home", "pshome"].iter().find_map(|p| n.strip_prefix(p).map(str::to_string)) else { return false };
    n = rest;
    // (what may follow: a version, beta / online / offline)
    for w in ["closedbeta", "openbeta", "beta", "online", "offline", "hen", "v"] { n = n.replace(w, ""); }
    n.chars().all(|c| c.is_ascii_digit())
}
/// PlayStation®Home's Title ID (RPCS3 / PSN)
pub const HOME_TITLE_IDS: &[&str] = &["NPIA00010"];
fn meta_of(folder: &Path) -> serde_json::Value {
    fs::read_to_string(crate::library::meta_path(folder)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::Value::Null)
}
pub fn is_home(folder: &Path) -> bool {
    let v = meta_of(folder);
    v["titleId"].as_str().map(|id| HOME_TITLE_IDS.contains(&id.trim().to_uppercase().as_str())).unwrap_or(false)
        || is_home_title(v["title"].as_str().unwrap_or_else(|| folder.file_name().and_then(|n| n.to_str()).unwrap_or("")))
}
/// A game Game Art Database Scraping looks up (Game Settings > Game Art Databases): one with no
/// icon, or only its program's own (as recorded when it was put in -- Steam's own icon for a game
/// started through Steam, say), or with no background, whatever was found or removed before. A
/// game with an icon not its program's and a background is skipped (its video, name and console
/// too). Never a PS3 game or PlayStation®Home.
pub fn needs_db_art(folder: &Path, ffmpeg_now: bool) -> bool {
    if is_home(folder) || is_ps3(folder) { return false; }
    // (art that was put in whole, uncut, because FFmpeg wasn't there: made
    // again now that it is)
    if ffmpeg_now && !uncut_kinds(folder).is_empty() { return true; }
    missing(folder, "icon") || missing(folder, "background") || meta_of(folder)["artSource"]["icon"].as_str() == Some(SRC_LOCAL)
}
/// A PS3 game (its console, its Title ID or its key): its own art and details are kept.
pub fn is_ps3(folder: &Path) -> bool {
    let m = meta_of(folder);
    m["console"].as_str().map(|c| c.to_uppercase().contains("PS3")).unwrap_or(false) || m["ps3Key"].is_string() || m["titleId"].is_string()
}

/// The game's database art that needed FFmpeg (to be cut to its shape, or
/// made into a video) and was put in as it came because FFmpeg wasn't there.
fn uncut_kinds(folder: &Path) -> Vec<String> {
    meta_of(folder)["artNeedsFfmpeg"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// Record where the game's `kind` came from now.
pub fn mark_source(folder: &Path, kind: &str, src: &str) {
    let path = crate::library::meta_path(folder);
    let mut v: serde_json::Value = fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_else(|| serde_json::json!({}));
    if !v.is_object() { return; }
    if !v["artSource"].is_object() { v["artSource"] = serde_json::json!({}); }
    v["artSource"][kind] = serde_json::Value::String(src.to_string());
    let a = v["artSource"].clone();
    let _ = crate::library::patch_meta(folder, &[("artSource", a)]);
}

// ------------------------------------------------------------- scraping ----

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ScrapeSettings {
    pub sgdb_key: String,
    pub tgdb_key: String,
    pub rawg_key: String,
}
impl ScrapeSettings {
    pub fn any_key(&self) -> bool { [&self.sgdb_key, &self.tgdb_key, &self.rawg_key].iter().any(|k| !k.trim().is_empty()) }
}

#[derive(Debug, Default, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScrapeResult {
    pub name: Option<String>,
    pub icon: bool,
    pub background: bool,
    pub preview: bool,
    pub console: Option<String>,
    pub message: String,
}

fn curl() -> Command {
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);   // CREATE_NO_WINDOW
    }
    c.args(["-sSfL", "-A", "MaXMB/1.0"]);
    c
}
fn get(url: &str, headers: &[String]) -> Option<serde_json::Value> {
    let mut c = curl();
    c.args(["--max-time", "25", "-w", "\n%{http_code}"]);
    for h in headers { c.args(["-H", h]); }
    let t0 = std::time::Instant::now();
    let res = c.arg(url).output();
    let trouble = crate::net::curl_trouble(&res);
    let out = res.ok();
    // (in the log: what was asked and what was answered -- a failed one with what it was for, what
    // curl said and how long it took)
    let mut body = out.as_ref().map(|o| o.stdout.clone()).unwrap_or_default();
    let cut = body.iter().rposition(|b| *b == b'\n');
    let status = cut.and_then(|c| String::from_utf8_lossy(&body[c + 1..]).trim().parse::<u16>().ok()).unwrap_or(0);
    if let Some(c) = cut { body.truncate(c); }
    crate::net::noted_with(url, status, trouble.as_deref(), Some(t0.elapsed()));
    if !out?.status.success() { return None; }
    serde_json::from_slice(&body).ok()
}
fn download(url: &str, to: &Path, headers: &[String]) -> bool {
    let mut c = curl();
    c.args(["--max-time", "180", "--max-filesize", "200000000", "-w", "%{http_code}", "-o"]).arg(to);
    for h in headers { c.args(["-H", h]); }
    let t0 = std::time::Instant::now();
    let out = c.arg(url).output();
    crate::net::noted_with(url, out.as_ref().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u16>().ok()).unwrap_or(0),
        crate::net::curl_trouble(&out).as_deref(), Some(t0.elapsed()));
    matches!(out, Ok(o) if o.status.success()) && fs::metadata(to).map(|m| m.len() > 0).unwrap_or(false)
}
/// Is the internet there? (one quick request)
pub fn online() -> bool {
    let mut c = curl();
    c.args(["--max-time", "6", "-w", "%{http_code}", "-o"]).arg(if cfg!(windows) { "NUL" } else { "/dev/null" }).arg("https://www.steamgriddb.com/");
    let t0 = std::time::Instant::now();
    let out = c.stdin(std::process::Stdio::null()).output();
    let ok = matches!(&out, Ok(o) if o.status.success());
    // (not there: in the log with what curl said, so "No internet connection." can be told apart
    // from a site or a program refusing)
    if !ok {
        let status = out.as_ref().ok().and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u16>().ok()).unwrap_or(0);
        crate::net::noted_with("https://www.steamgriddb.com/", status, crate::net::curl_trouble(&out).as_deref(), Some(t0.elapsed()));
    }
    ok
}
fn enc(s: &str) -> String {
    s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    }).collect()
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| w.to_string()).collect()
}
/// How alike two names are, 0..1 (shared words, with a bonus for the same text).
pub fn likeness(a: &str, b: &str) -> f32 {
    let (wa, wb) = (words(a), words(b));
    if wa.is_empty() || wb.is_empty() { return 0.0; }
    if wa == wb { return 1.0; }
    let common = wa.iter().filter(|w| wb.contains(w)).count() as f32;
    let base = 2.0 * common / (wa.len() + wb.len()) as f32;
    let joined = |w: &Vec<String>| w.join("");
    if joined(&wa) == joined(&wb) { 0.98 } else { base * 0.95 }
}
fn norm_name(s: &str) -> String { words(s).join(" ") }
fn best<'a, T>(term: &str, items: &'a [T], name: impl Fn(&T) -> Option<String>) -> Option<(&'a T, String)> {
    items.iter().filter_map(|it| name(it).map(|n| (likeness(term, &n), it, n)))
        .filter(|(s, _, _)| *s >= 0.5)
        .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
        .map(|(_, it, n)| (it, n))
}
fn url_ext(u: &str) -> String {
    let p = u.split(['?', '#']).next().unwrap_or(u);
    p.rsplit('/').next().and_then(|f| f.rsplit_once('.')).map(|(_, e)| e.to_lowercase()).unwrap_or_default()
}

// Every picture / video the databases have for the game is a candidate; the
// app then picks, for each kind, the biggest one already in the right shape
// (icon 1:1 or 16:9, background 16:9, video 16:9). When none is, the biggest
// one there is gets zoomed in (cut to the shape from its middle).
#[derive(Clone, Debug)]
struct Cand { url: String, w: u64, h: u64, logo: bool }
impl Cand {
    fn new(url: &str, w: u64, h: u64) -> Self { Cand { url: url.to_string(), w, h, logo: false } }
    fn logo(url: &str, w: u64, h: u64) -> Self { Cand { url: url.to_string(), w, h, logo: true } }
    fn ratio(&self) -> Option<f64> { (self.w > 0 && self.h > 0).then(|| self.w as f64 / self.h as f64) }
}
const R169: f64 = 16.0 / 9.0;
fn fits(r: f64, shapes: &[f64]) -> bool { shapes.iter().any(|t| (r / t - 1.0).abs() < 0.035) }

#[derive(Default)]
struct Found {
    name: Option<String>,
    /// the game's platforms, as the databases name them
    platforms: Vec<String>,
    /// the sites' own icons (SteamGridDB icons and grid pictures)
    icons: Vec<Cand>,
    /// big pictures of the game (backgrounds; also the icon when no site has one)
    backgrounds: Vec<Cand>,
    videos: Vec<Cand>,
}

fn steamgriddb(term: &str, key: &str, f: &mut Found) {
    let h = [format!("Authorization: Bearer {}", key.trim())];
    let base = "https://www.steamgriddb.com/api/v2";
    let Some(r) = get(&format!("{base}/search/autocomplete/{}", enc(term)), &h) else { return };
    let list = r["data"].as_array().cloned().unwrap_or_default();
    let Some((g, name)) = best(term, &list, |x| x["name"].as_str().map(str::to_string)) else { return };
    let Some(id) = g["id"].as_u64() else { return };
    if f.name.is_none() { f.name = Some(name); }
    let pic = |u: &str| matches!(url_ext(u).as_str(), "png" | "jpg" | "jpeg" | "webp");
    let vid = |u: &str| matches!(url_ext(u).as_str(), "webm" | "gif" | "mp4");
    // every result, in the site's own order (its first result first)
    let all = |path: &str, ok: &dyn Fn(&str) -> bool, logo: bool, out: &mut Vec<Cand>| {
        if let Some(r) = get(&format!("{base}/{path}"), &h) {
            for x in r["data"].as_array().cloned().unwrap_or_default() {
                if let Some(u) = x["url"].as_str().filter(|u| ok(u)) {
                    let (w, hh) = (x["width"].as_u64().unwrap_or(0), x["height"].as_u64().unwrap_or(0));
                    out.push(if logo { Cand::logo(u, w, hh) } else { Cand::new(u, w, hh) });
                }
            }
        }
    };
    // the icon: the Logos section; the background: the Grids section
    all(&format!("logos/game/{id}?types=static"), &pic, true, &mut f.icons);
    all(&format!("grids/game/{id}?types=static"), &pic, false, &mut f.backgrounds);
    all(&format!("grids/game/{id}?types=animated"), &vid, false, &mut f.videos);
    // (SteamGridDB doesn't say which platforms a game is on)
}

fn thegamesdb(term: &str, key: &str, f: &mut Found) {
    let k = enc(key.trim());
    // every platform in the database
    let Some(r) = get(&format!("https://api.thegamesdb.net/v1.1/Games/ByGameName?apikey={k}&name={}", enc(term)), &[]) else { return };
    let list = r["data"]["games"].as_array().cloned().unwrap_or_default();
    let Some((g, name)) = best(term, &list, |x| x["game_title"].as_str().map(str::to_string)) else { return };
    let Some(id) = g["id"].as_u64() else { return };
    if f.name.is_none() { f.name = Some(name.clone()); }
    // the platforms this game is on: every entry with the same name (one per
    // platform), named through the database's own platform list
    let ids: Vec<u64> = list.iter()
        .filter(|x| x["game_title"].as_str().map(|t| norm_name(t) == norm_name(&name)).unwrap_or(false))
        .filter_map(|x| x["platform"].as_u64()).collect();
    if !ids.is_empty() {
        if let Some(pl) = get(&format!("https://api.thegamesdb.net/v1/Platforms?apikey={k}"), &[]) {
            for pid in ids {
                if let Some(n) = pl["data"]["platforms"][pid.to_string()]["name"].as_str() { f.platforms.push(n.to_string()); }
            }
        }
    }
    let Some(im) = get(&format!("https://api.thegamesdb.net/v1/Games/Images?apikey={k}&games_id={id}&filter%5Btype%5D=fanart,clearlogo"), &[]) else { return };
    let base = im["data"]["base_url"]["original"].as_str().unwrap_or("https://cdn.thegamesdb.net/images/original/").to_string();
    for x in im["data"]["images"][id.to_string()].as_array().cloned().unwrap_or_default() {
        let Some(fname) = x["filename"].as_str() else { continue };
        let (w, hh) = x["resolution"].as_str().and_then(|r| r.split_once('x'))
            .map(|(a, b)| (a.trim().parse().unwrap_or(0), b.trim().parse().unwrap_or(0))).unwrap_or((0, 0));
        match x["type"].as_str() {
            Some("fanart") => f.backgrounds.push(Cand::new(&format!("{base}{fname}"), w, hh)),
            Some("clearlogo") => f.icons.push(Cand::logo(&format!("{base}{fname}"), w, hh)),
            _ => {}
        }
    }
}

/// RAWG (rawg.io): name, platforms, background, screenshots' sizes unknown
/// (read from the pictures themselves) and the trailers (.mp4).
fn rawg(term: &str, key: &str, f: &mut Found) {
    let k = enc(key.trim());
    let Some(r) = get(&format!("https://api.rawg.io/api/games?key={k}&search={}&page_size=10", enc(term)), &[]) else { return };
    let list = r["results"].as_array().cloned().unwrap_or_default();
    let Some((g, name)) = best(term, &list, |x| x["name"].as_str().map(str::to_string)) else { return };
    if f.name.is_none() { f.name = Some(name); }
    for p in g["platforms"].as_array().cloned().unwrap_or_default() {
        if let Some(n) = p["platform"]["name"].as_str() { f.platforms.push(n.to_string()); }
    }
    if let Some(u) = g["background_image"].as_str().filter(|u| !u.is_empty()) { f.backgrounds.push(Cand::new(u, 0, 0)); }
    if let Some(id) = g["id"].as_u64() {
        if let Some(m) = get(&format!("https://api.rawg.io/api/games/{id}/movies?key={k}"), &[]) {
            for mv in m["results"].as_array().cloned().unwrap_or_default() {
                let d = &mv["data"];
                // "max": the biggest version of the trailer
                if let Some(u) = d["max"].as_str().or(d["480"].as_str()) {
                    let big = d["max"].as_str().is_some();
                    f.videos.push(Cand::new(u, if big { 1920 } else { 854 }, if big { 1080 } else { 480 }));
                }
            }
        }
    }
}

/// A picture's size from the first bytes of the file online (no full download).
fn probe_size(url: &str) -> Option<(u64, u64)> {
    let mut c = curl();
    c.args(["--max-time", "20", "-r", "0-262143"]);
    let t0 = std::time::Instant::now();
    let res = c.arg(url).output();
    // (failed: in the log with what curl said)
    if let Some(t) = crate::net::curl_trouble(&res) { crate::net::noted_with(url, 0, Some(&t), Some(t0.elapsed())); }
    let out = res.ok()?;
    let sz = imagesize::blob_size(&out.stdout).ok()?;
    Some((sz.width as u64, sz.height as u64))
}
fn fill_sizes(list: &mut [Cand]) {
    for c in list.iter_mut().filter(|c| c.w == 0 || c.h == 0) {
        if let Some((w, h)) = probe_size(&c.url) { c.w = w; c.h = h; }
    }
}
/// The first candidate (SteamGridDB's results, then TheGamesDB's, then
/// RAWG's, each in the site's own order) already in a fitting shape; else the
/// very first one (to be fitted to the shape). `true` = it needs fitting.
fn choose(list: &[Cand], fit: &dyn Fn(f64) -> bool) -> Option<(Cand, bool)> {
    if let Some(c) = list.iter().find(|c| c.ratio().map(|r| fit(r)).unwrap_or(false)) { return Some((c.clone(), false)); }
    list.first().map(|c| (c.clone(), true))
}
/// The icon frame takes any shape from 1:1 to 16:9.
fn icon_fits(r: f64) -> bool { r >= 0.965 && r <= R169 * 1.035 }

/// The console a game belongs to, from what the databases say (PC when it's
/// on PC: a recognized game is a program on this computer; a console that
/// isn't in the app's list keeps its own name).
pub fn console_for(platforms: &[String]) -> Option<String> {
    let map = |p: &str| -> Option<&'static str> {
        let p = p.to_lowercase();
        Some(match p.as_str() {
            "pc" | "windows" | "pc (microsoft windows)" | "linux" | "macos" | "mac os" => "PC",
            "playstation" | "sony playstation" => "PS1", "playstation 2" | "sony playstation 2" => "PS2",
            "playstation 3" | "sony playstation 3" => "PS3", "playstation 4" | "sony playstation 4" => "PS4",
            "playstation 5" | "sony playstation 5" => "PS5", "psp" | "sony psp" | "sony playstation portable" => "PSP", "ps vita" | "sony playstation vita" => "PS Vita",
            "xbox" | "microsoft xbox" => "Xbox", "xbox 360" | "microsoft xbox 360" => "Xbox 360",
            "xbox one" | "microsoft xbox one" => "Xbox One", "xbox series s/x" | "microsoft xbox series s/x" => "Xbox Series X|S",
            "nintendo switch" => "Switch", "nintendo switch 2" => "Switch 2", "wii" | "nintendo wii" => "Wii", "wii u" | "nintendo wii u" => "Wii U",
            "gamecube" | "nintendo gamecube" => "GameCube", "nintendo 64" => "N64", "snes" | "super nintendo (snes)" => "SNES",
            "nes" | "nintendo entertainment system (nes)" => "NES", "game boy" => "Game Boy", "game boy color" => "Game Boy Color",
            "game boy advance" => "GBA", "nintendo ds" => "DS", "nintendo 3ds" => "3DS", "genesis" | "sega genesis" => "Genesis",
            "sega mega drive" => "Genesis", "sega saturn" => "Saturn", "dreamcast" | "sega dreamcast" => "Dreamcast", "game gear" | "sega game gear" => "Game Gear",
            "neo geo" | "neogeo" => "Neo Geo", "turbografx-16" | "pc engine" => "PC Engine",
            _ => return None,
        })
    };
    let all: Vec<&str> = platforms.iter().filter_map(|p| map(p)).collect();
    // a program on this computer: PC when the game is on PC at all
    if all.contains(&"PC") { return Some("PC".into()); }
    // a console that isn't in the app's list: its own name (a custom console)
    all.first().map(|c| c.to_string()).or_else(|| platforms.iter().map(|p| p.trim()).find(|p| !p.is_empty()).map(str::to_string))
}
/// The names a game's art is looked up by: the title its trophy list was changed to (Game Settings
/// > Change Trophy List, game.json "trophyTitle") first, then its own title.
pub fn art_names(folder: &Path, title: &str) -> Vec<String> {
    let meta: serde_json::Value = fs::read_to_string(crate::library::meta_path(folder)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let mut out: Vec<String> = meta["trophyTitle"].as_str().map(str::trim).filter(|t| !t.is_empty()).map(str::to_string).into_iter().collect();
    if !title.trim().is_empty() && !out.iter().any(|t| t.eq_ignore_ascii_case(title.trim())) { out.push(title.trim().to_string()); }
    out
}
/// Look the game up by each of its names (art_names) until one finds something, and put what was
/// found in its folder. `replace`: also replace the art it already has (`renamed`: only what the
/// databases put in, as after a rename). `screen`: the shape (width / height) of the app's
/// picture, which the background is made to fit. Found by the
/// trophy list's title, the game keeps its own name and console (they're its title's, not that one's).
pub fn scrape_named(folder: &Path, title: &str, s: &ScrapeSettings, ffmpeg: Option<&Path>, replace: bool, screen: f64, renamed: bool) -> ScrapeResult {
    let mut names = art_names(folder, title);
    // (no name at all: told so, as before)
    if names.is_empty() { names.push(title.to_string()); }
    let mut res = ScrapeResult::default();
    for (i, n) in names.iter().enumerate() {
        let other = !n.eq_ignore_ascii_case(title.trim());
        res = scrape_with(folder, n, s, ffmpeg, replace, screen, renamed, other);
        if res.message != "Nothing was found for this game." { break; }
        if i + 1 < names.len() { crate::log::line("INFO", "gameart", &format!("nothing found as \"{n}\" (the title its trophy list was changed to): looked up by its own title")); }
    }
    res
}
/// The game renamed by hand: looked up again under its new name. What the databases find
/// replaces what they (or nothing but the program's own icon) had given it; art chosen by
/// hand and a PS3 game's own stay, the name just typed stays, and with nothing found the
/// game keeps everything it had.
#[cfg(test)]
pub fn scrape_renamed(folder: &Path, term: &str, s: &ScrapeSettings, ffmpeg: Option<&Path>, screen: f64) -> ScrapeResult {
    scrape_with(folder, term, s, ffmpeg, false, screen, true, false)
}
/// Whether a kind of art may be replaced after a rename: none yet, the program's own icon or the databases'.
pub fn renamed_may_replace(folder: &Path, kind: &str) -> bool {
    match art_source(folder, kind) { None => true, Some(cur) => src_rank(&cur) <= src_rank(SRC_DB) }
}
#[allow(clippy::too_many_arguments)]
fn scrape_with(folder: &Path, term: &str, s: &ScrapeSettings, ffmpeg: Option<&Path>, replace: bool, screen: f64, renamed: bool, keep_name: bool) -> ScrapeResult {
    let name = folder.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let _ctx = crate::net::context(&format!("game art: {name}"));
    let res = scrape_with_(folder, term, s, ffmpeg, replace, screen, renamed, keep_name);
    // (in the log: each game's art, what was put in, and why not)
    let what = |on: bool, k: &str| if on { format!("{k} put in") } else if !art_source(folder, k).map(|_| true).unwrap_or(false) { format!("{k}: none found") } else { format!("{k} kept ({})", art_source(folder, k).unwrap_or_default()) };
    crate::log::line("INFO", "gameart", &format!("game art databases for {name} (looked up as \"{}\"{}): {}{}{}", crate::gamesrc::clean_title(term),
        [(!s.sgdb_key.trim().is_empty(), "SteamGridDB"), (!s.tgdb_key.trim().is_empty(), "TheGamesDB"), (!s.rawg_key.trim().is_empty(), "RAWG")].iter().filter(|(on, _)| *on).map(|(_, n)| format!(", {n}")).collect::<String>(),
        [what(res.icon, "icon"), what(res.background, "background"), what(res.preview, "video")].join(", "),
        res.name.as_ref().map(|n| format!(", named \"{n}\"")).unwrap_or_default(),
        if res.message.is_empty() { String::new() } else { format!(" -- {}", res.message) }));
    res
}
#[allow(clippy::too_many_arguments)]
fn scrape_with_(folder: &Path, term: &str, s: &ScrapeSettings, ffmpeg: Option<&Path>, replace: bool, screen: f64, renamed: bool, keep_name: bool) -> ScrapeResult {
    let mut res = ScrapeResult::default();
    let term = crate::gamesrc::clean_title(term);
    if term.trim().is_empty() { res.message = "No name to look for.".into(); return res; }
    if !s.any_key() { res.message = "No game database is set up (Game Settings > Game Art Databases).".into(); return res; }
    if !online() { res.message = "No internet connection.".into(); return res; }
    // (PlayStation®Home keeps the system's own look: found by itself, no art)
    if !replace && is_home(folder) { return res; }
    // found by itself (replace off): only where the game has nothing, or
    // only the program's own icon; Get Art Online (replace on): everything
    // (a PS3 game's own art always stays over the databases', even with Get
    // Art Online; only Game Settings changes it)
    let uncut = if ffmpeg.is_some() { uncut_kinds(folder) } else { Vec::new() };
    let can = |k: &str| if renamed { renamed_may_replace(folder, k) } else if replace { art_source(folder, k).as_deref() != Some(SRC_PS3) }
        else { may_fill(folder, k, SRC_DB) || (uncut.iter().any(|u| u == k) && art_source(folder, k).as_deref() == Some(SRC_DB)) };
    // (what's put in as it came, for want of FFmpeg: made again once it's there)
    let mut needs_ff: Vec<&str> = Vec::new();
    // (a kind that's no longer set by the databases isn't waiting for FFmpeg)
    let keep_uncut = |k: &str| uncut_kinds(folder).iter().any(|u| u == k) && art_source(folder, k).as_deref() == Some(SRC_DB);
    let ps3_game = fs::read_to_string(crate::library::meta_path(folder)).ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .map(|v| v["titleId"].as_str().map(|t| !t.is_empty()).unwrap_or(false)).unwrap_or(false);
    // every database with a key is asked (the best picture may be on any);
    // the name comes from the first one that knows the game
    let mut f = Found::default();
    if !s.sgdb_key.trim().is_empty() { steamgriddb(&term, &s.sgdb_key, &mut f); }
    if !s.tgdb_key.trim().is_empty() { thegamesdb(&term, &s.tgdb_key, &mut f); }
    if !s.rawg_key.trim().is_empty() { rawg(&term, &s.rawg_key, &mut f); }
    fill_sizes(&mut f.icons);
    fill_sizes(&mut f.backgrounds);

    let tmpdir = folder.join(".download");
    let _ = fs::create_dir_all(&tmpdir);
    let fetch = |c: &Cand, kind: &str| -> Option<PathBuf> {
        let ext = { let e = url_ext(&c.url); if e.is_empty() { "bin".to_string() } else { e } };
        let raw = tmpdir.join(format!("{kind}.raw.{ext}"));
        download(&c.url, &raw, &[]).then_some(raw)
    };
    // cut a picture / video to a shape from its middle (no smaller than it is)
    let crop = |shape: f64| if (shape - 1.0).abs() < 0.01 { "crop='min(iw,ih)':'min(iw,ih)'".to_string() }
        else if (shape - R169).abs() < 0.001 { "crop='min(iw,ih*16/9)':'min(ih,iw*9/16)'".to_string() }
        else { format!("crop='trunc(min(iw,ih*{shape:.5})/2)*2':'trunc(min(ih,iw/{shape:.5})/2)*2'") };
    let screen = if screen.is_finite() && screen > 0.5 && screen < 5.0 { screen } else { R169 };

    // icon: the first logo (SteamGridDB's Logos, TheGamesDB's clear logos)
    // whose shape the icon frame takes (1:1 to 16:9); else the first logo,
    // put on a see-through 16:9 (or square) canvas, whole: a logo cut down
    // would lose its letters. With no logo anywhere, the first background
    // picture, cut to 16:9
    let icon_pick = if !f.icons.is_empty() { choose(&f.icons, &icon_fits) } else { choose(&f.backgrounds, &|r| fits(r, &[R169])) };
    if let Some((c, fix)) = icon_pick.filter(|_| can("icon")) {
        if let Some(raw) = fetch(&c, "icon") {
            let mut file = raw.clone();
            if fix {
                let r = c.ratio().unwrap_or(R169);
                let out = tmpdir.join("icon.png");
                let vf = if c.logo {
                    if r > R169 { "format=rgba,pad=iw:trunc(iw*9/16/2)*2:0:(oh-ih)/2:color=black@0".to_string() }
                    else { "format=rgba,pad='trunc(max(iw,ih)/2)*2':'trunc(max(iw,ih)/2)*2':(ow-iw)/2:(oh-ih)/2:color=black@0".to_string() }
                } else { crop(if r > 1.33 { R169 } else { 1.0 }) };
                if ffmpeg.map(|ff| ffmpeg_run(ff, &raw, &out, &["-vf", &vf, "-frames:v", "1"])).unwrap_or(false) { file = out; }
                if ffmpeg.is_none() { needs_ff.push("icon"); }
            }
            res.icon = set_media(folder, "icon", Some(&file)).is_ok();
            if res.icon { mark_source(folder, "icon", SRC_DB); }
        }
    }
    // background: the first picture in the shape of the app's picture (its
    // Resolution: 16:9 for 3840x2160, or the screen's own, 21:9 or 16:10, with
    // Native): SteamGridDB's Grids, TheGamesDB's fanart, RAWG's background, in
    // that order; else the first one zoomed in to that shape
    if can("background") {
        if let Some((c, zoom)) = choose(&f.backgrounds, &|r| fits(r, &[screen])) {
            if let Some(raw) = fetch(&c, "background") {
                let mut file = raw.clone();
                if zoom {
                    let out = tmpdir.join("background.jpg");
                    if ffmpeg.map(|ff| ffmpeg_run(ff, &raw, &out, &["-vf", &crop(screen), "-frames:v", "1", "-q:v", "2"])).unwrap_or(false) { file = out; }
                    if ffmpeg.is_none() { needs_ff.push("background"); }
                }
                res.background = set_media(folder, "background", Some(&file)).is_ok();
                if res.background { mark_source(folder, "background", SRC_DB); }
            }
        }
    }
    // video / GIF: the first 16:9 one (SteamGridDB's animated Grids, then
    // RAWG's trailers); else the first one zoomed in to 16:9; at most a minute
    if can("preview") {
        let mut vids = f.videos.clone();
        vids.sort_by_key(|c| !c.ratio().map(|r| fits(r, &[R169])).unwrap_or(false));   // (stable: the sites' order stays)
        for c in vids.iter().take(3) {
            let Some(raw) = fetch(c, "preview") else { continue };
            let mut file = raw.clone();
            if let Some(ff) = ffmpeg {
                // its real size, from the file itself
                let real = video_dims(ff, &raw).map(|(w, h)| w as f64 / h as f64).or(c.ratio()).unwrap_or(R169);
                let gif = ext_of(&raw) == "gif";
                let out = tmpdir.join(if gif { "preview.gif" } else { "preview.mp4" });
                let ok = if fits(real, &[R169]) {
                    ffmpeg_run(ff, &raw, &out, &["-t", "60", "-c", "copy", "-an"]) || ffmpeg_run(ff, &raw, &out, &["-t", "60", "-an"])
                } else if gif {
                    ffmpeg_run(ff, &raw, &out, &["-t", "60", "-vf", &crop(R169)])
                } else {
                    ffmpeg_run(ff, &raw, &out, &["-t", "60", "-vf", &format!("{},scale=trunc(iw/2)*2:trunc(ih/2)*2", crop(R169)), "-an", "-c:v", "libx264", "-preset", "veryfast", "-crf", "20", "-pix_fmt", "yuv420p"])
                };
                if ok { file = out; }
            } else { needs_ff.push("preview"); }
            res.preview = set_media(folder, "preview", Some(&file)).is_ok();
            if res.preview { mark_source(folder, "preview", SRC_DB); break; }
        }
    }
    let _ = fs::remove_dir_all(&tmpdir);
    let mut patch: Vec<(&str, serde_json::Value)> = Vec::new();
    // (renamed by hand: the name typed stays, and so does its console; looked up by the title its
    // trophy list was changed to: its own name and console stay)
    if let Some(n) = f.name.as_ref().filter(|n| !renamed && !keep_name && !n.trim().is_empty()) {
        patch.push(("title", serde_json::Value::String(n.trim().to_string())));
        res.name = Some(n.trim().to_string());
    }
    // the console it belongs to (a PS3 game found by itself stays PS3)
    if let Some(c) = console_for(&f.platforms).filter(|_| !renamed && !keep_name && (replace || !ps3_game)) {
        patch.push(("console", serde_json::Value::String(c.clone())));
        res.console = Some(c);
    }
    // (asked: Game Art Database Scraping doesn't ask about it again; only what was put
    // in uncut for want of FFmpeg is made again, once FFmpeg is there)
    patch.push(("dbScraped", serde_json::Value::Bool(true)));
    let mut waiting: Vec<String> = needs_ff.iter().filter(|k| match **k { "icon" => res.icon, "background" => res.background, _ => res.preview }).map(|k| k.to_string()).collect();
    if ffmpeg.is_none() {
        for k in ["icon", "background", "preview"] { if !waiting.iter().any(|w| w == k) && keep_uncut(k) && !(match k { "icon" => res.icon, "background" => res.background, _ => res.preview }) { waiting.push(k.into()); } }
    }
    if !waiting.is_empty() { patch.push(("artNeedsFfmpeg", serde_json::json!(waiting))); }
    if !patch.is_empty() { let _ = crate::library::patch_meta(folder, &patch); }
    if waiting.is_empty() && meta_of(folder).get("artNeedsFfmpeg").is_some() {
        if let Some(mut m) = crate::library::read_meta(folder) { m.remove("artNeedsFfmpeg"); let _ = crate::library::write_meta(folder, &m); }
    }
    res.message = if res.name.is_none() && !res.icon && !res.background && !res.preview { "Nothing was found for this game.".into() } else { String::new() };
    res
}

/// A video's width / height, from what ffmpeg says about it.
fn video_dims(ff: &Path, p: &Path) -> Option<(u64, u64)> {
    let mut c = Command::new(ff);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    let out = c.arg("-hide_banner").arg("-i").arg(p).output().ok()?;
    let text = String::from_utf8_lossy(&out.stderr);
    let line = text.lines().find(|l| l.contains("Video:"))?;
    line.split(|c: char| c == ',' || c == ' ').find_map(|tok| {
        let (w, h) = tok.split_once('x')?;
        let (w, h) = (w.parse::<u64>().ok()?, h.parse::<u64>().ok()?);
        (w >= 16 && h >= 16).then_some((w, h))
    })
}

fn ffmpeg_run(ff: &Path, input: &Path, out: &Path, args: &[&str]) -> bool {
    let mut c = Command::new(ff);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.args(["-y", "-v", "error", "-i"]).arg(input).args(args).arg(out);
    matches!(c.status(), Ok(s) if s.success()) && fs::metadata(out).map(|m| m.len() > 0).unwrap_or(false)
}

#[cfg(test)]
#[path = "gameart_tests.rs"]
mod tests;

#[cfg(test)]
mod home_tests {
    use super::*;
    #[test]
    fn playstation_home_is_found_however_named() {
        for t in ["PlayStation®Home", "PlayStation Home", "playstation_home", "PS3 Home", "PSHome", "PlayStation®Home.lnk",
                  "PlayStation Home.xmbl", "PlayStation Home (Beta)", "PlayStation®Home Open Beta", "PlayStation Home 1.86", "PlayStation Home v1.86 Offline"] {
            assert!(is_home_title(t), "{t}");
        }
        for t in ["Home Alone", "PlayStation", "Homefront", "PlayStation Home Theater Party", "Little Big Planet"] { assert!(!is_home_title(t), "{t}"); }
    }
    #[test]
    fn a_ps3_home_folder_with_its_rpcs3_shortcut_is_home() {
        let d = std::env::temp_dir().join(format!("xmb-home-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap();
        // made by Game Recognition: the PARAM.SFO's title, its .lnk to RPCS3
        fs::write(d.join("game.json"), r#"{"title":"PlayStation®Home","console":"PS3","titleId":"NPIA00010","launch":"PlayStation®Home.lnk","ps3Lnk":["--no-gui","%RPCS3_GAMEID%:NPIA00010"]}"#).unwrap();
        assert!(is_home(&d));
        // the Title ID alone (a renamed folder and title)
        fs::write(d.join("game.json"), r#"{"title":"My Social Space","titleId":"npia00010","launch":"x.lnk"}"#).unwrap();
        assert!(is_home(&d));
        fs::write(d.join("game.json"), r#"{"title":"Some Game","titleId":"BLES00002","launch":"x.lnk"}"#).unwrap();
        assert!(!is_home(&d));
        let _ = fs::remove_dir_all(&d);
    }
    #[test]
    fn steam_standin_only_where_it_belongs() {
        let root = std::env::temp_dir().join(format!("mx_standin_{}", std::process::id()));
        let games = root.join("Games"); let done = root.join("data").join("steam_art.json");
        let _ = fs::create_dir_all(&games);
        // (a PS3 game, a game with its own pictures, a game outside the system's folder, a bad ID: nothing)
        let ps3 = games.join("ps3"); fs::create_dir_all(&ps3).unwrap(); fs::write(ps3.join("game.json"), r#"{"console":"PS3"}"#).unwrap();
        assert!(!steam_standin(&root, &done, &ps3, "10"));
        let own = games.join("own"); fs::create_dir_all(&own).unwrap(); fs::write(own.join("icon.png"), b"x").unwrap(); fs::write(own.join("background.jpg"), b"x").unwrap();
        assert!(!steam_standin(&root, &done, &own, "10"));
        assert!(fs::read(own.join("icon.png")).unwrap() == b"x");
        let out = std::env::temp_dir().join(format!("mx_standin_out_{}", std::process::id())); fs::create_dir_all(&out).unwrap();
        assert!(!steam_standin(&root, &done, &out, "10"));
        assert!(!steam_standin(&root, &done, &own, "1a"));
        // (done once for a game: not again, a picture removed afterwards isn't put back)
        fs::create_dir_all(done.parent().unwrap()).unwrap();
        let key = fs::canonicalize(&own).unwrap().to_string_lossy().replace('\\', "/").to_lowercase();
        fs::write(&done, serde_json::to_string(&vec![key]).unwrap()).unwrap();
        assert!(standin_done(&done, &own) && !standin_done(&done, &ps3));
        fs::remove_file(own.join("icon.png")).unwrap();
        assert!(!steam_standin(&root, &done, &own, "10"));
        assert!(current(&own, "icon").is_empty());
        // (a game marked as looked for by Game Recognition; a page saved in a picture's place isn't one)
        let other = games.join("other"); fs::create_dir_all(&other).unwrap();
        assert!(!standin_done(&done, &other)); standin_mark_done(&done, &other); assert!(standin_done(&done, &other) && standin_done(&done, &own));
        let f = root.join("p.png");
        fs::write(&f, [0x89, b'P', b'N', b'G', 13, 10, 26, 10]).unwrap(); assert!(is_picture(&f));
        fs::write(&f, [0xFF, 0xD8, 0xFF, 0xE0]).unwrap(); assert!(is_picture(&f));
        fs::write(&f, b"<!DOCTYPE html><html>").unwrap(); assert!(!is_picture(&f) && !f.exists());
        // (a logo with a see-through border, more on the left and the top: cut to what's drawn)
        let mut im = image::RgbaImage::new(40, 20);
        for y in 8..18 { for x in 20..36 { im.put_pixel(x, y, image::Rgba([255, 0, 0, 255])); } }
        im.save(&f).unwrap();
        assert!(trim_transparent(&f));
        let back = image::open(&f).unwrap();
        assert_eq!((back.width(), back.height()), (16, 10));
        assert!(!trim_transparent(&f));
        // (which games get Steam's pictures looked for: new or missing one; again, when Steam's could still replace one)
        let none: std::collections::HashSet<String> = Default::default();
        let mut new: std::collections::HashSet<PathBuf> = Default::default();
        let full = games.join("full"); fs::create_dir_all(&full).unwrap();
        fs::write(full.join("game.json"), r#"{"title":"Full","artSource":{"icon":"local","background":"db"},"trophyLooked":true}"#).unwrap();
        fs::write(full.join("icon.png"), b"x").unwrap(); fs::write(full.join("background.jpg"), b"x").unwrap();
        let mine = games.join("mine"); fs::create_dir_all(&mine).unwrap();
        fs::write(mine.join("game.json"), r#"{"title":"Mine","artSource":{"icon":"user"},"trophyLooked":true}"#).unwrap(); fs::write(mine.join("icon.png"), b"x").unwrap();
        let done_steam = games.join("steamed"); fs::create_dir_all(&done_steam).unwrap();
        fs::write(done_steam.join("game.json"), r#"{"title":"S","artSource":{"icon":"steam","background":"steam"},"trophyLooked":true}"#).unwrap();
        fs::write(done_steam.join("icon.png"), b"x").unwrap(); fs::write(done_steam.join("background.jpg"), b"x").unwrap();
        assert!(!steam_art_wanted(&full, false, &none, &new), "complete art: not looked for by itself");
        assert!(steam_art_wanted(&mine, false, &none, &new), "only an icon of yours: its background looked for");
        assert!(!steam_art_wanted(&ps3, false, &none, &new) && !steam_art_wanted(&ps3, true, &none, &new), "never a PS3 game");
        new.insert(full.clone()); assert!(steam_art_wanted(&full, false, &none, &new), "a game just recognized: looked for");
        let key = fs::canonicalize(&mine).unwrap().to_string_lossy().replace('\\', "/").to_lowercase();
        let done_mine: std::collections::HashSet<String> = [key].into_iter().collect();
        assert!(!steam_art_wanted(&mine, false, &done_mine, &new), "looked for once already: not again by itself");
        assert!(steam_art_wanted(&mine, true, &done_mine, &new) && steam_art_wanted(&full, true, &none, &Default::default()), "Game Recognition, no game database: again");
        assert!(!steam_art_wanted(&done_steam, true, &none, &new), "Steam's pictures in already: nothing to look for");
        // (its Trophy Collection banner not looked for yet -- a game looked for before there were
        // banners --: looked for, though its other pictures were; one there: not)
        fs::write(done_steam.join("game.json"), r#"{"title":"S","artSource":{"icon":"steam","background":"steam"}}"#).unwrap();
        assert!(steam_art_wanted(&done_steam, false, &done_mine, &new) && steam_art_wanted(&mine, false, &done_mine, &new) == false);
        fs::write(done_steam.join("trophy.jpg"), b"x").unwrap();
        assert!(!steam_art_wanted(&done_steam, true, &none, &new), "a banner there: not looked for");
        let _ = fs::remove_dir_all(&root); let _ = fs::remove_dir_all(&out);
    }

    #[test]
    fn art_looked_up_by_the_trophy_lists_title_first() {
        let d = std::env::temp_dir().join(format!("xmb_artnames_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap();
        fs::write(d.join("game.json"), r#"{"title":"My Name"}"#).unwrap();
        assert_eq!(art_names(&d, "My Name"), vec!["My Name".to_string()]);
        fs::write(d.join("game.json"), r#"{"title":"My Name","trophyTitle":"Celeste"}"#).unwrap();
        assert_eq!(art_names(&d, "My Name"), vec!["Celeste".to_string(), "My Name".to_string()]);
        // (the same name once)
        fs::write(d.join("game.json"), r#"{"title":"celeste","trophyTitle":"Celeste"}"#).unwrap();
        assert_eq!(art_names(&d, "celeste"), vec!["Celeste".to_string()]);
        // (no name at all: nothing asked, told so)
        fs::write(d.join("game.json"), r#"{"title":""}"#).unwrap();
        assert_eq!(scrape_named(&d, "", &Default::default(), None, false, 16.0 / 9.0, false).message, "No name to look for.");
        let _ = fs::remove_dir_all(&d);
    }
}
