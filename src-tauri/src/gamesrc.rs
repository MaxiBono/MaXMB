//! Game recognition helpers.
//!
//! * Shortcut-only game folders: a folder in content/Games that holds just a
//!   `.lnk` / `.url` shortcut uses the shortcut's name as the game name and the
//!   shortcut's icon as the game icon.
//! * Game source folders ("Game Recognition: Source Folders"): every game found
//!   in the folders the user adds (for example Steam's `steamapps/common`) gets
//!   its own folder in content/Games with a `game.json` (name, version and
//!   company read from the exe) and an `icon.png` taken from the exe. The user
//!   can then add a background, preview, music or a different icon as usual.
//!   Games the user deletes (from the settings list or by hand) are remembered
//!   and not created again.

use serde::{Deserialize, Serialize};
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};

// The parts, each in gamesrc/: shortcuts (.lnk / .url and their icons), launchers (other
// launchers' games), sync (looking through the source folders), win (Windows glue).
mod shortcuts;
mod launchers;
mod sync;
mod discs;
pub use self::shortcuts::*;
pub use self::launchers::*;
pub use self::sync::*;

// ------------------------------------------------------- source folders ----

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub exe: String,
    pub folder: String,
    pub title: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Record {
    pub entries: Vec<Entry>,
    /// the RPCS3 program last found (starts PS3 games)
    pub rpcs3: String,
    /// the PCSX2, DuckStation and PPSSPP programs last found (start the PS2, PS1 and PSP games
    /// found by their own files, see gamesrc/discs.rs)
    pub pcsx2: String,
    pub duckstation: String,
    pub ppsspp: String,
    /// the ShadPS4, KytyPS5 and Xenia programs last found (start the PS4, PS5 and Xbox 360 games
    /// found by their own files, the same way)
    pub shadps4: String,
    pub kyty: String,
    pub xenia: String,
}

pub fn load_record(file: &Path) -> Record {
    fs::read_to_string(file).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}
/// A game's folder in content\Games given the name typed for the game: the characters a folder
/// can't have left out, numbered when another folder has that name ("Name (2)"), only the
/// capitals changed through a passing name (Windows sees the same folder). None: already so.
pub fn rename_game_folder(dir: &Path, title: &str) -> std::io::Result<Option<PathBuf>> {
    let Some(parent) = dir.parent() else { return Ok(None) };
    let base = safe_folder_name(title);
    let cur = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    if cur == base { return Ok(None); }
    let key = |p: &Path| path_key(&p.display().to_string());
    let mut target = parent.join(&base);
    let mut n = 2;
    while target.exists() && key(&target) != key(dir) { target = parent.join(format!("{base} ({n})")); n += 1; }
    if target.exists() {
        let tmp = parent.join(format!("{cur}.renaming"));
        fs::rename(dir, &tmp)?;
        if let Err(e) = fs::rename(&tmp, &target) { let _ = fs::rename(&tmp, dir); return Err(e); }
    } else { fs::rename(dir, &target)?; }
    Ok(Some(target))
}
/// A game's title as its game.json gives it ("" without one).
pub fn game_title(dir: &Path) -> String {
    fs::read_to_string(dir.join("game.json")).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v["title"].as_str().map(|s| s.trim().to_string())).unwrap_or_default()
}
/// The copies of a game in content\Games (the folders whose game.json has this title, any case)
/// named as they're numbered now, as the menus number them (copies.rs: the one there longest is
/// "Name", then "Name (2)", "Name (3)"...): a copy deleted, the others take its place. Each moved
/// first to a passing name, so none waits on another's; one whose name is taken by a folder that
/// isn't a copy keeps its own. Returns (old, new) of each folder renamed.
pub fn renumber_copies(games_dir: &Path, title: &str) -> Vec<(PathBuf, PathBuf)> {
    let key = title.trim().to_lowercase();
    if key.is_empty() { return Vec::new(); }
    let dirs: Vec<PathBuf> = fs::read_dir(games_dir).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.is_dir() && game_title(p).to_lowercase() == key).collect();
    let items: Vec<(String, u128, String)> = dirs.iter().map(|d| (key.clone(), crate::copies::born(d), d.display().to_string())).collect();
    let nums = crate::copies::number(&items);
    let pk = |p: &Path| path_key(&p.display().to_string());
    let mut moves: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (d, n) in dirs.iter().zip(nums) {
        let base = safe_folder_name(&game_title(d));
        let want = games_dir.join(crate::copies::with_number(&base, n));
        if pk(d) != pk(&want) { moves.push((d.clone(), want)); }
    }
    // (out of the way first, then each to its name)
    let mut passing: Vec<(PathBuf, PathBuf, PathBuf)> = Vec::new();
    for (from, to) in moves {
        let tmp = PathBuf::from(format!("{}.renumbering", from.display()));
        if fs::rename(&from, &tmp).is_ok() { passing.push((from, tmp, to)); }
    }
    let mut done = Vec::new();
    for (from, tmp, to) in passing {
        if !to.exists() && fs::rename(&tmp, &to).is_ok() { done.push((from, to)); } else { let _ = fs::rename(&tmp, &from); }
    }
    done
}
/// A game's folder in content\Games renamed (Game Settings > Title): the list of recognized
/// games follows it, so the game is never taken for one the user deleted (and made again).
pub fn folder_renamed(file: &Path, old: &str, new: &str) {
    let _one = SYNC.lock().unwrap_or_else(|e| e.into_inner());
    let mut rec = load_record(file);
    let mut n = 0;
    for e in rec.entries.iter_mut().filter(|e| path_key(&e.folder) == path_key(old)) { e.folder = new.to_string(); n += 1; }
    if n > 0 { save_record(file, &rec); }
}
pub fn save_record(file: &Path, r: &Record) {
    if let Ok(s) = serde_json::to_string_pretty(r) { let _ = crate::paths::write_whole(file, s); }
}

/// A detected game shown in the settings list.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detected {
    pub title: String,
    pub exe: String,
    pub folder: String,
    pub source: String,
}

/// Games created from source folders whose folder still exists.
pub fn list_detected(file: &Path) -> Vec<Detected> {
    let v: Vec<Detected> = load_record(file)
        .entries
        .into_iter()
        .filter(|e| Path::new(&e.folder).is_dir())
        .map(|e| Detected { title: e.title, exe: e.exe, folder: e.folder, source: e.source })
        .collect();
    // the same title twice: numbered like the games themselves, "Title (2)"
    let keys: Vec<(String, u128, String)> = v.iter()
        .map(|d| (d.title.trim().to_lowercase(), crate::copies::born(Path::new(&d.folder)), d.folder.clone())).collect();
    let mut v: Vec<(Detected, u32)> = v.into_iter().zip(crate::copies::number(&keys)).collect();
    v.sort_by(|a, b| a.0.title.to_lowercase().cmp(&b.0.title.to_lowercase()).then(a.1.cmp(&b.1)));
    v.into_iter().map(|(mut d, n)| { d.title = crate::copies::with_number(&d.title, n); d }).collect()
}

/// Delete a game created from a source folder. Only folders this module made
/// (and that sit inside content/Games) can be removed; the exe is remembered
/// so the game isn't created again.
pub fn delete_detected(file: &Path, games_dir: &Path, folder: &str) -> Result<(), String> {
    let _one = SYNC.lock().unwrap_or_else(|e| e.into_inner());
    let rec = load_record(file);
    if !rec.entries.iter().any(|e| e.folder == folder) { return Err("not a detected game".into()); }
    let target = PathBuf::from(folder);
    let (Ok(t), Ok(g)) = (target.canonicalize(), games_dir.canonicalize()) else {
        return Ok(()); // already gone
    };
    if !t.starts_with(&g) || t == g { return Err("outside the Games folder".into()); }
    fs::remove_dir_all(&t).map_err(|e| e.to_string())
}

/// A source folder was removed: delete every game folder made from it (only
/// folders inside content/Games) and forget them, so adding the folder again
/// finds those games again. Returns how many were deleted.
pub fn remove_source(file: &Path, games_dir: &Path, source: &str) -> usize {
    let _one = SYNC.lock().unwrap_or_else(|e| e.into_inner());
    let mut rec = load_record(file);
    let g = games_dir.canonicalize().ok();
    let mut n = 0;
    let want = path_key(source);
    rec.entries.retain(|e| {
        // (its games: the ones found through it, and the ones with no folder
        // noted, an older list's, whose program is inside it)
        let its = path_key(&e.source) == want || (e.source.is_empty() && inside(&e.exe, &want));
        if !its { return true; }
        if let (Ok(t), Some(g)) = (Path::new(&e.folder).canonicalize(), g.as_ref()) {
            if t.starts_with(g) && &t != g && fs::remove_dir_all(&t).is_ok() { n += 1; }
        }
        false
    });
    save_record(file, &rec);
    n
}

/// A source folder added: the games found in it before whose folders aren't in content\Games
/// any more (deleted from Recognized Games, or the folder removed while a search was still
/// running) are forgotten, so they're made again. Returns how many.
pub fn source_added(file: &Path, source: &str) -> usize {
    let _one = SYNC.lock().unwrap_or_else(|e| e.into_inner());
    let mut rec = load_record(file);
    let want = path_key(source);
    let before = rec.entries.len();
    rec.entries.retain(|e| Path::new(&e.folder).is_dir() || !(path_key(&e.source) == want || inside(&e.exe, &want)));
    let n = before - rec.entries.len();
    if n > 0 { save_record(file, &rec); }
    n
}

/// One change to the list of recognized games at a time: a search (`sync_modes`), a folder
/// removed, a game deleted (one saving the list it read before another's change would undo it:
/// a folder removed during a search left its games listed, their folders gone).
static SYNC: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// A path as written, for comparing: lower case, one kind of separator, none at its end.
fn path_key(p: &str) -> String { p.trim().replace('/', "\\").trim_end_matches('\\').to_lowercase() }
/// Is this file inside that folder (a `path_key`)?
fn inside(file: &str, dir_key: &str) -> bool {
    let f = path_key(file);
    !dir_key.is_empty() && f.len() > dir_key.len() && f.starts_with(dir_key) && f.as_bytes()[dir_key.len()] == b'\\'
}

const SKIP_DIRS: &[&str] = &[
    "_commonredist", "commonredist", "redist", "redistributables", "redistributable", "directx", "vcredist",
    "dotnet", "__installer", "installer", "installers", "support", "engine", "easyanticheat", "battleye",
    "tools", "prerequisites", "prereqs", "crashreporter", "crashpad", "steamworks shared", "steam controller configs",
    "mono", "monobleedingedge", "jre", "java", "python", "_redist", "dxsetup", "physx", "uninstall",
];
const SKIP_EXE: &[&str] = &[
    "unins", "setup", "install", "crash", "report", "redist", "vcredist", "directx", "dxsetup", "dotnet",
    "prereq", "easyanticheat", "eac_", "battleye", "beservice", "be_service", "helper", "update", "patch",
    "cefprocess", "webhelper", "dedicated", "server", "benchmark", "editor", "sdk", "7z", "python", "pythonw",
    "notification", "overlay", "touchup", "cleanup", "uploader", "register", "activation", "dxwebsetup",
    "quicksfv", "subprocess", "zfgamebrowser", "unitycrashhandler", "vc_redist", "oalinst", "physx",
];

fn norm(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect() }

fn collect_exes(dir: &Path, depth: usize, out: &mut Vec<(PathBuf, usize, u64)>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_lowercase();
        if p.is_dir() {
            if depth < 3 && !SKIP_DIRS.contains(&name.as_str()) { collect_exes(&p, depth + 1, out); }
        } else if name.ends_with(".exe") {
            let stem = name.trim_end_matches(".exe");
            if SKIP_EXE.iter().any(|k| stem.contains(k)) { continue; }
            let size = e.metadata().map(|m| m.len()).unwrap_or(0);
            out.push((p, depth, size));
        }
    }
}

/// The exe that most likely starts the game in `dir`.
pub fn main_exe(dir: &Path) -> Option<PathBuf> {
    let mut exes = Vec::new();
    collect_exes(dir, 0, &mut exes);
    let folder = norm(&dir.file_name()?.to_string_lossy());
    exes.into_iter()
        .map(|(p, depth, size)| {
            let stem = norm(&p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default());
            let named = !stem.is_empty() && !folder.is_empty() && (folder.contains(&stem) || stem.contains(&folder));
            let score = if named { 1000 } else { 0 }
                + match depth { 0 => 500, 1 => 200, 2 => 50, _ => 0 }
                + (size / 1_000_000).min(300) as i64;
            (score, p)
        })
        .max_by_key(|(s, _)| *s)
        .map(|(_, p)| p)
}

// ---------------------------------------------------------------- Steam ----
//
// A game installed by Steam has to be started through Steam: started from its
// .exe, Steam (and its overlay, DRM, cloud saves and launch options) isn't
// there, and many games won't start or restart through Steam themselves.
// Steam's own shortcuts are .url files with "steam://rungameid/<app id>": a
// game found in a Steam library (steamapps\common\<folder>) is started the
// same way. Its app id (and name) come from Steam's appmanifest_<id>.acf in
// steamapps, the one whose "installdir" is the game's folder.

/// A value of Steam's .acf / .vdf text ("key" "value"), the first one found.
pub fn acf_value(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let parts: Vec<&str> = line.split('"').collect();
        // [ "", key, ws, value, "" ]
        if parts.len() >= 5 && parts[1].eq_ignore_ascii_case(key) { return Some(parts[3].to_string()); }
    }
    None
}

/// A game folder in a Steam library: (app id, name) from Steam's manifest.
pub fn steam_app(game_dir: &Path) -> Option<(String, String)> {
    let common = game_dir.parent()?;
    if !common.file_name()?.to_string_lossy().eq_ignore_ascii_case("common") { return None; }
    let steamapps = common.parent()?;
    if !steamapps.file_name()?.to_string_lossy().eq_ignore_ascii_case("steamapps") { return None; }
    let folder = game_dir.file_name()?.to_string_lossy().to_string();
    for e in fs::read_dir(steamapps).ok()?.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if !(n.starts_with("appmanifest_") && n.ends_with(".acf")) { continue; }
        let Ok(t) = fs::read_to_string(e.path()) else { continue };
        if !acf_value(&t, "installdir").map(|d| d.eq_ignore_ascii_case(&folder)).unwrap_or(false) { continue; }
        let id = acf_value(&t, "appid").filter(|v| v.chars().all(|c| c.is_ascii_digit()) && !v.is_empty())
            .or_else(|| Some(n.trim_start_matches("appmanifest_").trim_end_matches(".acf").to_string()).filter(|v| v.chars().all(|c| c.is_ascii_digit()) && !v.is_empty()))?;
        return Some((id, acf_value(&t, "name").unwrap_or_default()));
    }
    None
}
pub fn steam_url(id: &str) -> String { format!("steam://rungameid/{id}") }

/// Folder names found inside one game's own folder (not separate games).
const GAME_INNER_DIRS: &[&str] = &[
    "bin", "bin32", "bin64", "binaries", "win64", "win32", "x64", "x86", "data", "content", "assets", "resources",
    "game", "launcher", "plugins", "mods", "saves", "save", "config", "configs", "cfg", "logs", "localization",
    "movies", "videos", "music", "sound", "sounds", "audio", "shaders", "paks", "maps", "levels", "lib", "libs",
    "managed", "streamingassets", "_data", "docs", "manual", "extras", "soundtrack", "artbook",
];

/// Game folders inside a source folder: the folder itself when it is one
/// game (its program in it, or the inside of a game such as "Binaries" /
/// "Data" next to the game's own files), otherwise each of its subfolders.
/// Two or more subfolders with a game's program each: a folder of games, even
/// with a program loose next to them (a stray tool or an installer).
fn game_dirs(source: &Path) -> Vec<PathBuf> {
    // a Steam folder or Steam library (or its steamapps folder): its games,
    // in steamapps\common (not Steam itself, nor its downloads and caches)
    let lname0 = source.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let steam_common = if source.join("steamapps").join("common").is_dir() { Some(source.join("steamapps").join("common")) }
        else if lname0 == "steamapps" && source.join("common").is_dir() { Some(source.join("common")) } else { None };
    if let Some(c) = steam_common { return game_dirs(&c); }
    let Ok(rd) = fs::read_dir(source) else { return vec![] };
    let entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
    let lname = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let inner_name = |p: &PathBuf| { let n = lname(p); GAME_INNER_DIRS.contains(&n.as_str()) || SKIP_DIRS.contains(&n.as_str()) };
    // the programs loose in it: a game's own, or only installers, uninstallers
    // and helpers (an installer left in a folder of games isn't a game)
    let root_exes: Vec<String> = entries.iter()
        .filter(|p| p.is_file() && p.extension().map(|x| x.eq_ignore_ascii_case("exe")).unwrap_or(false))
        .map(|p| p.file_stem().map(|s| s.to_string_lossy().to_lowercase()).unwrap_or_default()).collect();
    let real_exe = root_exes.iter().any(|stem| !SKIP_EXE.iter().any(|k| stem.contains(k)));
    // (an uninstaller is put in a game's own folder when it's installed)
    let uninstaller = root_exes.iter().any(|stem| stem.starts_with("unins"));
    let inner = entries.iter().filter(|p| p.is_dir() && inner_name(p)).count();
    let game_files = entries.iter().any(|p| p.is_file() && {
        let e = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        matches!(e.as_str(), "pak" | "dll" | "uproject" | "assets" | "resource" | "bin" | "dat" | "ini")
    });
    // two or more subfolders that are games of their own (a game's program in
    // each): a folder of games, whatever else is loose in it (a tool, an installer)
    let game_subs = entries.iter().filter(|p| p.is_dir() && !inner_name(p) && main_exe(p).is_some()).count();
    let one_game = game_subs < 2
        && (real_exe || (inner > 0 && game_files) || (!root_exes.is_empty() && (uninstaller || inner > 0 || game_files)));
    if one_game { return vec![source.to_path_buf()]; }
    let dirs: Vec<PathBuf> = entries.into_iter()
        .filter(|p| p.is_dir())
        .filter(|p| !SKIP_DIRS.contains(&lname(p).as_str()))
        .collect();
    // only a game's inner folders here (Binaries, Content…): it's one game
    if !dirs.is_empty() && dirs.iter().all(|p| GAME_INNER_DIRS.contains(&lname(p).as_str())) { return vec![source.to_path_buf()]; }
    // (a Steam folder or library among them (the drive or folder Steam is in
    // added): its games, not one game called "Steam")
    dirs.into_iter().flat_map(|d| {
        let steam = d.join("steamapps").join("common").is_dir() || (lname(&d) == "steamapps" && d.join("common").is_dir());
        if steam { game_dirs(&d) } else { vec![d] }
    }).collect()
}

const GENERIC_NAMES: &[&str] = &[
    "", "game", "application", "launcher", "ue4game", "ue5game", "unrealgame", "unrealengine", "unityplayer",
    "bootstrappackagedgame", "nwjs", "electron", "love", "godotengine", "gamemakerstudio", "renpy",
];

/// Words that are part of how a game is installed, not of its name ("Hades
/// Launcher", "Portal 2 - Shortcut", "Game x64", "Doom (DX12)"): taken out of
/// recognised names and of the names looked up online.
const NOISE_WORDS: &[&str] = &[
    "launcher", "shortcut", "executable", "exe", "x64", "x86", "x86_64", "amd64", "win64", "win32", "64bit", "32bit",
    "64-bit", "32-bit", "dx9", "dx10", "dx11", "dx12", "d3d9", "d3d11", "d3d12", "vulkan", "opengl", "shipping",
    "retail", "portable", "binaries", "bootstrap", "bootstrapper", "loader", "stub", "drm-free", "drmfree",
    "nosteam", "no-steam", "steamless",
];
/// Words taken out only at the very end of a name, and only when at least two
/// words are left ("Witcher 3 Manager" → "Witcher 3", but "Football Manager"
/// stays as it is): they're also part of real game names.
const TAIL_WORDS: &[&str] = &[
    // (not "game" or "run": "Untitled Goose Game", "Dead Man's Run")
    "manager", "app", "application", "client", "start", "starter", "runner", "play", "main",
    "release", "final", "debug", "win", "windows", "pc", "steam", "gog", "epic", "standalone", "setup", "tool",
];
pub fn clean_title(s: &str) -> String {
    // separators used instead of spaces in file names
    let spaced: String = if s.contains(' ') { s.to_string() } else { s.replace(['_', '.'], " ") };
    let mut words: Vec<String> = Vec::new();
    for w in spaced.split_whitespace() {
        let bare: String = w.trim_matches(|c: char| "()[]{}-–—:,".contains(c)).to_lowercase();
        if NOISE_WORDS.contains(&bare.as_str()) { continue; }
        words.push(w.to_string());
    }
    while words.len() > 2 {
        let last = words.last().map(|w| w.trim_matches(|c: char| "()[]{}-–—:,".contains(c)).to_lowercase()).unwrap_or_default();
        if TAIL_WORDS.contains(&last.as_str()) { words.pop(); } else { break; }
    }
    let mut t = words.join(" ");
    // brackets / dashes left empty or dangling by what was taken out
    for e in ["()", "[]", "{}", "( )", "[ ]"] { t = t.replace(e, ""); }
    let t = t.trim().trim_end_matches(|c: char| " -–—:,".contains(c)).trim_start_matches(|c: char| " -–—:,".contains(c)).trim();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.is_empty() { s.trim().to_string() } else { t }
}

fn good_name(s: &str) -> bool {
    let n = norm(s);
    !GENERIC_NAMES.contains(&n.as_str()) && !n.contains("bootstrap") && !n.contains("microsoftwindows")
        && !n.ends_with("exe")
}

pub(crate) fn safe_folder_name(s: &str) -> String {
    let c: String = s.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { ' ' } else { c }).collect();
    let c = c.split_whitespace().collect::<Vec<_>>().join(" ");
    let c = c.trim_end_matches('.').trim().to_string();
    if c.is_empty() { "Game".into() } else { c }
}

// ---------------------------------------------------- exe icon / version ----

#[derive(Debug, Default, Clone)]
pub struct VersionInfo {
    pub product_name: Option<String>,
    pub file_description: Option<String>,
    pub product_version: Option<String>,
    pub file_version: Option<String>,
}

#[cfg(not(windows))]
fn icon_png_raw(_file: &Path, _index: i32) -> Option<Vec<u8>> { None }
#[cfg(not(windows))]
pub fn version_info(_exe: &Path) -> VersionInfo { VersionInfo::default() }

#[cfg(windows)]
use win::icon_png as icon_png_raw;
#[cfg(windows)]
pub use win::version_info;

/// The icon at `index` of an exe / dll / ico file, as a PNG, with what's drawn in it centred.
pub fn icon_png(file: &Path, index: i32) -> Option<Vec<u8>> { icon_png_raw(file, index).map(center_png) }

/// A program's icon with what's drawn in it in the middle of its picture: many programs' icons
/// are drawn to one side or low in their square (their see-through border wider on one side
/// than the other), so they sat off-centre in their frame. The picture keeps its size; what's
/// drawn in it (its pixels that show) is moved to its middle. A picture already centred, or not
/// read, is kept as it was.
pub fn center_png(png: Vec<u8>) -> Vec<u8> {
    let Ok(img) = image::load_from_memory(&png) else { return png };
    let img = img.to_rgba8();
    let (w, h) = img.dimensions();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0u32, 0u32);
    for (x, y, p) in img.enumerate_pixels() {
        if p[3] > 8 { x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y); }
    }
    if x1 < x0 || y1 < y0 { return png; }
    let (cw, ch) = (x1 - x0 + 1, y1 - y0 + 1);
    let (nx, ny) = ((w - cw) / 2, (h - ch) / 2);
    // (off by a pixel at most: as it is)
    if (nx as i64 - x0 as i64).abs() <= 1 && (ny as i64 - y0 as i64).abs() <= 1 { return png; }
    let part = image::imageops::crop_imm(&img, x0, y0, cw, ch).to_image();
    let mut out = image::RgbaImage::new(w, h);
    image::imageops::replace(&mut out, &part, nx as i64, ny as i64);
    let mut buf = std::io::Cursor::new(Vec::new());
    if image::DynamicImage::ImageRgba8(out).write_to(&mut buf, image::ImageFormat::Png).is_err() { return png; }
    buf.into_inner()
}

#[cfg_attr(not(windows), allow(dead_code))]
fn encode_png(w: u32, h: u32, rgba: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().ok()?;
        wr.write_image_data(rgba).ok()?;
    }
    Some(out)
}

#[cfg(windows)]
#[allow(non_snake_case, clippy::upper_case_acronyms)]
mod win;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod part_tests;
