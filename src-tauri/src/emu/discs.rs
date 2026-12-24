// PS1, PS2 and PSP games found by their own files, the way RPCS3's are: disc images and game
// files lying in the source folders (and their game folders), in the emulators' own folders, and
// in the folders each emulator's settings tell it to look in. Each one gets a shortcut to the
// emulator that plays it (see gamesrc/discs.rs), made the way the emulators' own are (emu.rs):
//   * PCSX2 (PS2):       pcsx2-qt.exe -batch -- "<game>"   (closes with the game, as RPCS3's --no-gui;
//                        an older PCSX2 1.x, pcsx2.exe: --nogui "<game>")
//   * DuckStation (PS1): duckstation-qt-x64-ReleaseLTCG.exe -batch -- "<game>"
//   * PPSSPP (PSP):      PPSSPPWindows64.exe "<game>"
// Which console a file is for is read from inside it:
//   * .iso / .cso / .bin / .img (and the .bin a .cue names): PSP_GAME or UMD_DATA.BIN → PSP;
//     SYSTEM.CNF with BOOT2 → PS2, with BOOT (or a PSX.EXE) → PS1; anything else (a PS3 disc,
//     a PC disc, another console's) is left alone
//   * .pbp (EBOOT.PBP): its PARAM.SFO's CATEGORY: ME → PS1 (a PS1 Classic), otherwise PSP
//   * .m3u (a game on several discs): as its first disc (the discs it lists aren't games of their own)
//   * .chd (compressed whole, its files not read): a DVD → PS2 (PSP in a PSP folder); a CD → by the
//     folders it's in (PS1, PSX, PS2…) or the emulator list it's in, otherwise left alone (other
//     consoles' CDs are .chd too)
// The emulators' own lists:
//   * PPSSPP: memstick\PSP\SYSTEM\ppsspp.ini next to it (or the folder its installed.txt names, or
//     Documents\PPSSPP): [General] CurrentDirectory, [PinnedPaths] Path<n> (each with the folders in
//     it), [Recent] FileName<n>; and its memstick's PSP\GAME (EBOOT.PBP games)
//   * PCSX2: inis\PCSX2.ini next to it (or Documents\PCSX2\inis): [GameList] Paths, RecursivePaths
//   * DuckStation: settings.ini next to it (or %LOCALAPPDATA%\DuckStation, Documents\DuckStation):
//     [GameList] Paths, RecursivePaths
//   * ShadPS4: user\config.json / config.toml next to it, or %APPDATA%\shadPS4's: General.install_dirs
//     ([{enabled, path}]), [GUI] installDirs / installDir in older ones (each with the folders in it)
// PS4, PS5 and Xbox 360 games, the same way (started as their emulators' own shortcuts start them):
//   * PS4 (ShadPS4):       shadPS4.exe "<game folder>\eboot.bin" -- a folder with eboot.bin and
//                          sce_sys\param.sfo (CATEGORY gd: a game; gp, an update, and the rest left alone)
//   * PS5 (KytyPS5):       kyty_emulator.exe "<game folder>\eboot.bin" (or "<game>.zar") -- sce_sys\param.json
//   * Xbox 360 (Xenia):    xenia_canary.exe "<game>" -- a disc image (.iso, Xbox's own file system holding a
//                          default.xex: trimmed, or a whole disc -- a Redump copy -- with its video part first), an
//                          extracted game's default.xex, a .zar, or a Games on Demand file
//                          (in a 00007000 folder: an STFS package whose content type is 0x7000)
// ShadPS4's launcher (shadPS4QtLauncher.exe) isn't the emulator: it downloads the emulator's versions into
// its folder (%APPDATA%\shadPS4QtLauncher\qt_ui.ini [version_manager] versionPath); the newest one
// there starts the games, and the launcher's own folder is looked through for them too.

use super::{emu_of, pbp_files, pbp_head, Emu};
use std::fs;
use std::path::{Path, PathBuf};

/// The files a PS1 / PS2 / PSP game can be.
pub const DISC_EXT: &[&str] = &["iso", "cso", "chd", "cue", "bin", "img", "m3u", "pbp", "zar", "xex"];

fn ext_of(p: &Path) -> String { p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default() }
pub fn is_disc_file(p: &Path) -> bool { DISC_EXT.contains(&ext_of(p).as_str()) }

/// The emulator's name, for the log and the shortcut's description.
pub fn emu_name(e: Emu) -> &'static str {
    match e { Emu::Ps1 => "DuckStation", Emu::Ps2 => "PCSX2", Emu::Psp => "PPSSPP", Emu::Ps4 => "ShadPS4", Emu::Ps5 => "KytyPS5", Emu::X360 => "Xenia" }
}

/// The console a disc image read as ISO 9660 is for (see the top of this file); an .iso that isn't
/// one: an Xbox 360 disc's (see xiso_is_360).
fn image_console(file: &Path) -> Option<Emu> {
    let Some(mut img) = crate::iso::Iso::open(file) else {
        return (ext_of(file) == "iso" && xiso_is_360(file)).then_some(Emu::X360);
    };
    // (a whole Xbox 360 disc -- a Redump copy --: its video part first, read as ISO 9660 too, its game further in)
    let x360 = |file: &Path| (ext_of(file) == "iso" && xiso_is_360(file)).then_some(Emu::X360);
    if img.find("PS3_GAME").is_some() { return None; }
    if img.find("PSP_GAME").map(|e| e.dir).unwrap_or(false) || img.find("UMD_DATA.BIN").is_some() { return Some(Emu::Psp); }
    if let Some(e) = img.find("SYSTEM.CNF").filter(|e| !e.dir) {
        let t = String::from_utf8_lossy(&img.read(&e, 64 << 10).unwrap_or_default()).to_uppercase();
        if t.lines().any(|l| l.trim_start().starts_with("BOOT2")) { return Some(Emu::Ps2); }
        if t.lines().any(|l| l.trim_start().starts_with("BOOT")) { return Some(Emu::Ps1); }
    }
    img.find("PSX.EXE").filter(|e| !e.dir).map(|_| Emu::Ps1).or_else(|| x360(file))
}

/// An EBOOT.PBP's console: a PS1 Classic (CATEGORY ME) or a PSP game.
fn pbp_console(file: &Path) -> Option<Emu> {
    let b = pbp_head(file)?;
    let sfo = pbp_files(&b).into_iter().find(|(n, _)| *n == "PARAM.SFO")?.1;
    let m = crate::ps3::parse_sfo(sfo)?;
    let cat = m.get("CATEGORY").map(|c| c.trim().to_uppercase()).unwrap_or_default();
    Some(if cat == "ME" { Emu::Ps1 } else { Emu::Psp })
}

/// A file named in a .cue / .m3u, from the folder it's in (whatever the case of its name).
fn named_file(list: &Path, name: &str) -> Option<PathBuf> {
    let name = name.trim().trim_matches('"').trim();
    if name.is_empty() { return None; }
    let p = PathBuf::from(name);
    let t = name.as_bytes();
    let p = if p.is_absolute() || t.get(1) == Some(&b':') || name.starts_with("\\\\") { p } else { list.parent()?.join(name.replace('\\', std::path::MAIN_SEPARATOR_STR)) };
    if p.is_file() { return Some(p); }
    crate::ps3::child_ci(p.parent()?, &p.file_name()?.to_string_lossy()).filter(|f| f.is_file())
}
fn small_text(f: &Path) -> String {
    fs::metadata(f).ok().filter(|m| m.len() <= 256 << 10).and_then(|_| fs::read(f).ok()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default()
}
/// The files a .cue names (its tracks: FILE "<name>" BINARY).
pub fn cue_files(cue: &Path) -> Vec<PathBuf> {
    small_text(cue).lines().filter_map(|l| {
        let l = l.trim();
        if !l.get(..5).map(|h| h.eq_ignore_ascii_case("FILE ")).unwrap_or(false) { return None; }
        let rest = l[5..].trim();
        let name = if let Some(q) = rest.strip_prefix('"') { q.split('"').next()? } else { rest.rsplit_once(' ').map(|(n, _)| n).unwrap_or(rest) };
        named_file(cue, name)
    }).collect()
}
/// The discs a .m3u lists (one per line; # lines are notes).
pub fn m3u_files(m3u: &Path) -> Vec<PathBuf> {
    small_text(m3u).lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(|l| named_file(m3u, l)).collect()
}

/// What a .chd holds: a CD, a DVD, or something else (a Dreamcast GD-ROM, a hard disk).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChdKind { Cd, Dvd, Other }
/// Its header's metadata (MAME's CHD, versions 3 to 5): CHT2 / CHTR / CHCD a CD's tracks, "DVD " a DVD.
pub fn chd_kind(file: &Path) -> Option<ChdKind> {
    use std::io::{Read, Seek, SeekFrom};
    let mut f = fs::File::open(file).ok()?;
    let mut h = [0u8; 64];
    f.read_exact(&mut h).ok()?;
    if &h[0..8] != b"MComprHD" { return None; }
    let ver = u32::from_be_bytes(h[12..16].try_into().ok()?);
    let at = match ver { 3 | 4 => 36, 5 => 48, _ => return None };
    let mut next = u64::from_be_bytes(h[at..at + 8].try_into().ok()?);
    for _ in 0..64 {
        if next == 0 { break; }
        let mut m = [0u8; 16];
        f.seek(SeekFrom::Start(next)).ok()?;
        f.read_exact(&mut m).ok()?;
        match &m[0..4] {
            b"CHT2" | b"CHTR" | b"CHCD" => return Some(ChdKind::Cd),
            b"DVD " => return Some(ChdKind::Dvd),
            b"CHGD" => return Some(ChdKind::Other),
            _ => {}
        }
        next = u64::from_be_bytes(m[8..16].try_into().ok()?);
    }
    Some(ChdKind::Other)
}

/// The console the folders a file is in are named for ("PS2", "PlayStation 2", "Sony - PlayStation",
/// "PSX Games", "PPSSPP"…), the nearest one.
pub fn folder_hint(file: &Path) -> Option<Emu> {
    for anc in file.ancestors().skip(1).take(4) {
        let name = anc.file_name()?.to_string_lossy().to_lowercase();
        let flat: String = name.chars().filter(|c| c.is_alphanumeric()).collect();
        let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
        let has = |w: &[&str]| words.iter().any(|x| w.contains(x));
        if flat.contains("playstation2") || has(&["ps2", "pcsx2"]) { return Some(Emu::Ps2); }
        if flat.contains("playstationportable") || has(&["psp", "ppsspp"]) { return Some(Emu::Psp); }
        if flat.contains("playstation3") || flat.contains("playstation4") || flat.contains("playstationvita") || has(&["ps3", "ps4", "ps5", "psvita", "vita", "rpcs3"]) { return None; }
        if flat.contains("playstation1") || flat.ends_with("playstation") || has(&["ps1", "psx", "psone", "duckstation"]) { return Some(Emu::Ps1); }
    }
    None
}

/// The console a PS1 / PS2 / PSP game's file is for (see the top of this file); `listed`: the console
/// of the emulator whose list it was found in. None: not one of theirs, or it can't be told.
pub fn disc_console(file: &Path, listed: Option<Emu>) -> Option<Emu> {
    disc_console_in(file, listed, 0)
}
fn disc_console_in(file: &Path, listed: Option<Emu>, depth: u8) -> Option<Emu> {
    let name = file.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    if name == "eboot.bin" { return sce_console(file.parent()?); }
    if in_god_folder(file) { return god_info(file).map(|_| Emu::X360); }
    match ext_of(file).as_str() {
        // (a PS5 game's archive (KytyPS5), or an Xbox 360 game's (Xenia))
        "zar" => Some(if crate::trophies::ps5_identity(file).is_some() { Emu::Ps5 } else { Emu::X360 }),
        "xex" => (name == "default.xex" && fs::File::open(file).ok().and_then(|mut f| { use std::io::Read; let mut m = [0u8; 4]; f.read_exact(&mut m).ok().map(|_| m) }) == Some(*b"XEX2")).then_some(Emu::X360),
        "pbp" => pbp_console(file),
        "iso" | "cso" | "bin" | "img" => image_console(file),
        "cue" => cue_files(file).first().and_then(|b| image_console(b)),
        "m3u" if depth == 0 => m3u_files(file).first().and_then(|d| disc_console_in(d, listed, 1)),
        "chd" => {
            let hint = folder_hint(file).or(listed);
            match chd_kind(file)? {
                ChdKind::Dvd => Some(if hint == Some(Emu::Psp) { Emu::Psp } else { Emu::Ps2 }),
                ChdKind::Cd => hint.filter(|e| matches!(e, Emu::Ps1 | Emu::Ps2)),
                ChdKind::Other => None,
            }
        }
        _ => None,
    }
}

/// How likely a program is the emulator's main one (PPSSPPWindows64 over PPSSPPWindows and its ARM
/// one, the Qt one of PCSX2 / DuckStation over the others).
fn exe_rank(name: &str) -> i32 {
    let n = name.to_lowercase();
    let mut r = 0;
    if n.contains("64") { r += 2; }
    if n.contains("qt") { r += 2; }
    if n.contains("arm64") { r -= 5; }
    if n.contains("nogui") || n.contains("debug") || n.contains("dbg") { r -= 3; }
    r
}

/// The emulators lying directly in a folder (PCSX2, DuckStation, PPSSPP, ShadPS4, KytyPS5, Xenia):
/// each one's main program.
pub fn emus_at(dir: &Path) -> Vec<(Emu, PathBuf)> {
    let mut best: Vec<(Emu, i32, PathBuf)> = Vec::new();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let Some(emu) = emu_of(&p) else { continue };
        if !p.is_file() { continue; }
        let r = exe_rank(&e.file_name().to_string_lossy());
        match best.iter_mut().find(|b| b.0 == emu) {
            Some(b) if r > b.1 || (r == b.1 && p < b.2) => { b.1 = r; b.2 = p; }
            Some(_) => {}
            None => best.push((emu, r, p)),
        }
    }
    best.sort_by_key(|b| b.0.console());
    best.into_iter().map(|(e, _, p)| (e, p)).collect()
}

/// The command line a game's shortcut starts its emulator with (see the top of this file).
pub fn disc_args(emu: Emu, exe: &Path, game: &Path) -> String {
    let g = format!("\"{}\"", game.display());
    let name = exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    match emu {
        Emu::Ps2 if !name.contains("qt") => format!("--nogui {g}"),
        Emu::Ps2 | Emu::Ps1 => format!("-batch -- {g}"),
        // (a Xenia Manager game: with the settings it keeps for it, as Xenia Manager starts it)
        Emu::X360 => match xenia_manager_game(exe, game).and_then(|x| x.config) { Some(c) => format!("--config \"{}\" {g}", c.display()), None => g },
        _ => g,
    }
}

/// An .ini's values in one section ([GameList]), each key as often as it's there (PCSX2 and
/// DuckStation write one line per folder: RecursivePaths = D:\PS2 …).
pub fn ini_values(text: &str, section: &str) -> Vec<(String, String)> {
    let mut inside = false;
    let mut out = Vec::new();
    for l in text.lines() {
        let l = l.trim();
        if l.starts_with('[') { inside = l.trim_start_matches('[').trim_end_matches(']').trim().eq_ignore_ascii_case(section); continue; }
        if !inside || l.starts_with(';') || l.starts_with('#') { continue; }
        if let Some((k, v)) = l.split_once('=') { out.push((k.trim().to_string(), v.trim().trim_matches('"').trim().to_string())); }
    }
    out
}

/// Where an emulator looks for its games: the folders (and how far down in them), the files
/// (PPSSPP's recent games), and the settings file they were read from.
#[derive(Debug, Default, Clone)]
pub struct EmuLooks {
    pub ini: Option<PathBuf>,
    pub folders: Vec<(PathBuf, usize)>,
    pub files: Vec<PathBuf>,
}

/// How far down the emulators' own folders and their recursive game folders are looked through.
pub const OWN_DEPTH: usize = 4;
pub const RECURSIVE_DEPTH: usize = 6;
/// How far down ShadPS4's game folders are looked through (its own setting's default: 2).
pub const PS4_DEPTH: usize = 2;

/// The Documents folder (where it really is: moved to OneDrive, another drive) and %LOCALAPPDATA%.
fn user_dirs() -> (Vec<PathBuf>, Option<PathBuf>) {
    let mut docs: Vec<PathBuf> = crate::trophies::documents_dir().into_iter().collect();
    if let Ok(h) = std::env::var("USERPROFILE") { let d = PathBuf::from(h).join("Documents"); if !docs.contains(&d) { docs.push(d); } }
    (docs, std::env::var("LOCALAPPDATA").ok().map(PathBuf::from))
}

/// Where an emulator looks for its games (see the top of this file).
pub fn emu_looks(emu: Emu, exe: &Path) -> EmuLooks {
    let root = exe.parent().map(Path::to_path_buf).unwrap_or_default();
    let (docs, local) = user_dirs();
    let mut l = EmuLooks::default();
    l.folders.push((root.clone(), OWN_DEPTH));
    let resolve = |v: &str| -> Option<PathBuf> {
        let v = v.trim().trim_matches('"').trim();
        if v.is_empty() || v.contains("://") { return None; }
        let p = PathBuf::from(v);
        let abs = p.is_absolute() || v.as_bytes().get(1) == Some(&b':') || v.starts_with("\\\\") || v.starts_with('/');
        Some(if abs { p } else { root.join(v) })
    };
    match emu {
        Emu::Psp => {
            let mut sticks = vec![root.join("memstick")];
            if let Some(p) = Some(small_text(&root.join("installed.txt"))).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).and_then(|t| resolve(&t)) { sticks.push(p); }
            sticks.extend(docs.iter().map(|d| d.join("PPSSPP")));
            let ini = sticks.iter().map(|s| s.join("PSP").join("SYSTEM").join("ppsspp.ini")).find(|p| p.is_file());
            if let Some(ini) = &ini {
                let stick = ini.parent().and_then(Path::parent).and_then(Path::parent).map(Path::to_path_buf).unwrap_or_default();
                // (its EBOOT.PBP games: in its own folder's look too when the stick is next to it, and on their own, for knowing when one is added)
                l.folders.push((stick.join("PSP").join("GAME"), 1));
                let t = small_text(ini);
                for (k, v) in ini_values(&t, "General") { if k.eq_ignore_ascii_case("CurrentDirectory") { if let Some(p) = resolve(&v) { l.folders.push((p, 1)); } } }
                for (_, v) in ini_values(&t, "PinnedPaths") { if let Some(p) = resolve(&v) { l.folders.push((p, 1)); } }
                for (k, v) in ini_values(&t, "Recent") { if k.to_lowercase().starts_with("filename") { if let Some(p) = resolve(&v) { l.files.push(p); } } }
            }
            l.ini = ini;
        }
        Emu::Ps2 | Emu::Ps1 => {
            let places: Vec<PathBuf> = if emu == Emu::Ps2 {
                std::iter::once(root.join("inis").join("PCSX2.ini")).chain(docs.iter().map(|d| d.join("PCSX2").join("inis").join("PCSX2.ini"))).collect()
            } else {
                std::iter::once(root.join("settings.ini")).chain(local.iter().map(|d| d.join("DuckStation").join("settings.ini")))
                    .chain(docs.iter().map(|d| d.join("DuckStation").join("settings.ini"))).collect()
            };
            if let Some(ini) = places.into_iter().find(|p| p.is_file()) {
                for (k, v) in ini_values(&small_text(&ini), "GameList") {
                    let depth = if k.eq_ignore_ascii_case("RecursivePaths") { RECURSIVE_DEPTH } else if k.eq_ignore_ascii_case("Paths") { 0 } else { continue };
                    if let Some(p) = resolve(&v) { l.folders.push((p, depth)); }
                }
                l.ini = Some(ini);
            }
        }
        Emu::X360 => {
            // (Xenia Manager's: its games, and its own folder)
            if let Some(m) = xenia_manager_of(exe) {
                l.folders.push((m.clone(), 0));
                l.files.extend(xenia_manager_games(&m).into_iter().filter(|g| g.exe.as_path() == exe).map(|g| g.file));
                l.ini = crate::ps3::child_ci(&m, "Config").and_then(|c| crate::ps3::child_ci(&c, "games.json"));
            }
        }
        Emu::Ps4 => {
            let mut places = vec![root.join("user").join("config.json"), root.join("user").join("config.toml")];
            if let Ok(a) = std::env::var("APPDATA") { let d = PathBuf::from(a).join("shadPS4"); places.push(d.join("config.json")); places.push(d.join("config.toml")); }
            if let Some(cfg) = places.into_iter().find(|p| p.is_file()) {
                for d in shadps4_install_dirs(&small_text(&cfg)) { if let Some(p) = resolve(&d) { l.folders.push((p, PS4_DEPTH)); } }
                l.ini = Some(cfg);
            }
        }
        _ => {}
    }
    // (each folder once, the furthest look kept)
    let mut out: Vec<(PathBuf, usize)> = Vec::new();
    for (p, d) in l.folders {
        let k = p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
        match out.iter_mut().find(|(q, _)| q.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase() == k) {
            Some(x) => x.1 = x.1.max(d),
            None => out.push((p, d)),
        }
    }
    l.folders = out;
    l
}

/// Folders never looked into for games: the emulators' own data (saves, shaders, BIOS…) and
/// programs' parts.
const SKIP_DIRS: &[&str] = &["savedata", "textures", "shaders", "cache", "shadercache", "screenshots", "snaps", "memcards",
    "sstates", "savestates", "covers", "resources", "translations", "bios", "cheats", "cheats_ws", "logs", "inputprofiles",
    "gamesettings", "videos", "patches", "assets", "lang", "flash0", "system", "ppsspp_state", "dumps", "textures_replacements",
    "$recycle.bin", "system volume information", "windows", "program files", "program files (x86)", "programdata", "appdata"];

/// The files a PS1 / PS2 / PSP game can be, in a folder and `depth` folders down (at most `budget`
/// files and folders looked at: a whole drive in an emulator's list never stalls a search).
pub fn discs_under(dir: &Path, depth: usize, budget: &mut usize, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if *budget == 0 { return; }
        *budget -= 1;
        if p.is_dir() {
            let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            // (a PS4 / PS5 game's folder: its eboot.bin is the game, nothing in it looked through)
            if let Some(eb) = sce_game_eboot(&p) { out.push(eb); continue; }
            // (an Xbox 360 game installed as Games on Demand: <Title ID>\00007000\<its file>)
            if n == "00007000" {
                for f in fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()).filter(|f| f.is_file()) { out.push(f); }
                continue;
            }
            if depth > 0 && !n.starts_with('.') && !SKIP_DIRS.contains(&n.as_str()) { discs_under(&p, depth - 1, budget, out); }
        } else if is_disc_file(&p) && !matches!((ext_of(&p).as_str(), p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default().as_str()), ("bin", "eboot.bin") | ("xex", _)) {
            out.push(p);
        } else if p.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("default.xex")).unwrap_or(false) {
            // (an extracted Xbox 360 game: its default.xex, not the other .xex files in it)
            out.push(p);
        }
    }
}

/// Of the files found, the games: not the tracks a .cue names, nor the discs a .m3u lists (nor a
/// PS1 Classic's or a PSP game's other .pbp files: only EBOOT.PBP is the game).
pub fn games_among(files: Vec<PathBuf>) -> Vec<PathBuf> {
    let key = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    let mut parts = std::collections::HashSet::new();
    for f in &files {
        match ext_of(f).as_str() {
            "cue" => { for b in cue_files(f) { parts.insert(key(&b)); } }
            "m3u" => { for d in m3u_files(f) { parts.insert(key(&d)); for b in cue_files(&d) { parts.insert(key(&b)); } } }
            _ => {}
        }
    }
    let mut seen = std::collections::HashSet::new();
    files.into_iter()
        .filter(|f| ext_of(f) != "pbp" || f.file_stem().map(|s| s.to_string_lossy().eq_ignore_ascii_case("EBOOT")).unwrap_or(false))
        .filter(|f| !parts.contains(&key(f)) && seen.insert(key(f)))
        .collect()
}

#[cfg(test)]
pub(crate) mod tests;

// ------------------------------------------------------------ PS4, PS5, Xbox 360

/// A PS4 / PS5 game's folder: its eboot.bin, when its sce_sys has a param.sfo or param.json.
pub fn sce_game_eboot(dir: &Path) -> Option<PathBuf> {
    let eb = crate::ps3::child_ci(dir, "eboot.bin").filter(|p| p.is_file())?;
    let sys = crate::ps3::child_ci(dir, "sce_sys").filter(|p| p.is_dir())?;
    (crate::ps3::child_ci(&sys, "param.sfo").is_some() || crate::ps3::child_ci(&sys, "param.json").is_some()).then_some(eb)
}

/// A PS4 / PS5 game folder's console: PS4 by its param.sfo (CATEGORY gd: a game; an update -- gp --,
/// an add-on -- ac -- not), PS5 by its param.json (a game's Title ID, PPSA). None: neither.
pub fn sce_console(dir: &Path) -> Option<Emu> {
    let sys = crate::ps3::child_ci(dir, "sce_sys").filter(|p| p.is_dir())?;
    if let Some(sfo) = crate::ps3::child_ci(&sys, "param.sfo") {
        let m = crate::ps3::parse_sfo(&fs::read(sfo).ok()?)?;
        let cat = m.get("CATEGORY").map(|c| c.trim().to_lowercase()).unwrap_or_default();
        return cat.starts_with("gd").then_some(Emu::Ps4);
    }
    let v: serde_json::Value = serde_json::from_slice(&fs::read(crate::ps3::child_ci(&sys, "param.json")?).ok()?).ok()?;
    let tid = v["titleId"].as_str().unwrap_or("").trim().to_uppercase();
    // (applicationCategoryType 0: a game; an add-on or a patch isn't one)
    let cat = v["applicationCategoryType"].as_i64().unwrap_or(0);
    (tid.starts_with("PPSA") && cat == 0).then_some(Emu::Ps5)
}

/// ShadPS4's game folders in its settings: config.json's General.install_dirs ([{enabled, path}],
/// the ones on), or an older config.toml's [GUI] installDirs = ["…", …] / installDir = "…".
pub fn shadps4_install_dirs(text: &str) -> Vec<String> {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(text) {
        return v["General"]["install_dirs"].as_array().into_iter().flatten()
            .filter(|d| d["enabled"].as_bool().unwrap_or(true))
            .filter_map(|d| d["path"].as_str().or_else(|| d.as_str()).map(str::to_string)).collect();
    }
    // (TOML: the values after installDirs = [ … ] (on one line or several), or installDir = "…")
    let mut out = Vec::new();
    let lower = text.to_lowercase();
    for key in ["installdirs", "installdir"] {
        let mut from = 0;
        while let Some(i) = lower[from..].find(key).map(|i| i + from) {
            from = i + key.len();
            let rest = text[from..].trim_start();
            let Some(rest) = rest.strip_prefix('=') else { continue };
            let rest = rest.trim_start();
            let part = if rest.starts_with('[') { rest[1..].split(']').next().unwrap_or("") } else { rest.lines().next().unwrap_or("") };
            for q in part.split(',') {
                let v = q.trim().trim_matches(|c| c == '"' || c == '\'' ).trim();
                if !v.is_empty() && !out.iter().any(|x: &String| x.eq_ignore_ascii_case(v)) { out.push(v.replace("\\\\", "\\")); }
            }
        }
        if !out.is_empty() { break; }
    }
    out
}

/// ShadPS4's launcher in a folder (shadPS4QtLauncher.exe: not the emulator itself), and the emulator
/// it downloaded (the newest version in its version folder), when there is one.
pub fn shadps4_launcher_at(dir: &Path) -> Option<(PathBuf, Option<PathBuf>)> {
    let launcher = fs::read_dir(dir).ok()?.flatten().map(|e| e.path())
        .find(|p| p.is_file() && p.file_name().map(|n| { let n = n.to_string_lossy().to_lowercase(); n.starts_with("shadps4") && n.contains("launcher") && n.ends_with(".exe") }).unwrap_or(false))?;
    Some((launcher.clone(), shadps4_downloaded(&launcher)))
}

/// The version folders ShadPS4's launcher keeps: its qt_ui.ini's [version_manager] versionPath
/// (next to it in a "user" folder, or %APPDATA%\shadPS4QtLauncher's), or the usual one.
pub fn shadps4_version_dirs(launcher: &Path) -> Vec<PathBuf> {
    let root = launcher.parent().map(Path::to_path_buf).unwrap_or_default();
    let appdata = std::env::var("APPDATA").ok().map(|a| PathBuf::from(a).join("shadPS4QtLauncher"));
    let mut inis = vec![root.join("user").join("qt_ui.ini"), root.join("qt_ui.ini")];
    if let Some(a) = &appdata { inis.push(a.join("qt_ui.ini")); }
    let mut out: Vec<PathBuf> = Vec::new();
    for ini in inis.iter().filter(|p| p.is_file()) {
        for (k, v) in ini_values(&small_text(ini), "version_manager") {
            if k.eq_ignore_ascii_case("versionPath") && !v.trim().is_empty() { out.push(PathBuf::from(v.replace("\\\\", "\\"))); }
        }
    }
    out.push(root.join("versions"));
    if let Some(a) = appdata { out.push(a.join("versions")); }
    out
}

/// The newest ShadPS4 the launcher downloaded (shadPS4.exe in its version folders, two folders down).
pub fn shadps4_downloaded(launcher: &Path) -> Option<PathBuf> {
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    let look = |d: &Path, best: &mut Option<(std::time::SystemTime, PathBuf)>| {
        for p in fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()) {
            if p.is_file() && emu_of(&p) == Some(Emu::Ps4) {
                let t = fs::metadata(&p).and_then(|m| m.modified()).unwrap_or(std::time::UNIX_EPOCH);
                if best.as_ref().map(|(bt, _)| t > *bt).unwrap_or(true) { *best = Some((t, p)); }
            }
        }
    };
    for vd in shadps4_version_dirs(launcher).into_iter().filter(|d| d.is_dir()) {
        for v in fs::read_dir(&vd).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            look(&v, &mut best);
            for sub in fs::read_dir(&v).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()) { look(&sub, &mut best); }
        }
    }
    best.map(|(_, p)| p)
}

/// A file in a Games on Demand folder (<Title ID>\00007000\<file>).
fn in_god_folder(file: &Path) -> bool {
    file.parent().and_then(Path::file_name).map(|n| n.to_string_lossy() == "00007000").unwrap_or(false) && file.extension().is_none()
}

/// What an Xbox 360 Games on Demand file (an STFS package: CON / LIVE / PIRS, content type 0x7000)
/// tells about itself: its name, its Title ID and its picture (a PNG).
pub struct GodInfo { pub title: String, pub title_id: String, pub thumb: Option<Vec<u8>> }
pub fn god_info(file: &Path) -> Option<GodInfo> {
    use std::io::Read;
    let mut h = vec![0u8; 0x971A + 0x4000];
    let mut f = fs::File::open(file).ok()?;
    let n = f.read(&mut h).ok()?;
    h.truncate(n);
    if h.len() < 0x1712 + 8 || !matches!(&h[0..4], b"CON " | b"LIVE" | b"PIRS") { return None; }
    let be32 = |o: usize| u32::from_be_bytes([h[o], h[o + 1], h[o + 2], h[o + 3]]);
    if be32(0x344) != 0x7000 { return None; }
    let title_id = format!("{:08X}", be32(0x360));
    // (its name: UTF-16BE at 0x411, 128 bytes)
    let units: Vec<u16> = h[0x411..0x411 + 128].chunks(2).map(|c| u16::from_be_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
    let title = String::from_utf16_lossy(&units).trim().to_string();
    let tl = be32(0x1712) as usize;
    let thumb = (tl > 8 && 0x171A + tl <= h.len()).then(|| h[0x171A..0x171A + tl].to_vec()).filter(|b| b.starts_with(b"\x89PNG"));
    Some(GodInfo { title, title_id, thumb })
}

/// An Xbox disc image (Xbox's own file system, XDVDFS) that's an Xbox 360 game's: its root holds a
/// default.xex (an original Xbox game's a default.xbe). Looked for where each kind of image keeps it:
/// a trimmed one at its start, a whole disc's game partition further in.
pub fn xiso_is_360(file: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(file) else { return false };
    for base in [0u64, 0xFD90000, 0x2080000, 0x18300000] {
        let mut sec = [0u8; 2048];
        if f.seek(SeekFrom::Start(base + 32 * 2048)).is_err() || f.read_exact(&mut sec).is_err() { continue; }
        if &sec[0..20] != b"MICROSOFT*XBOX*MEDIA" { continue; }
        let root = u32::from_le_bytes([sec[20], sec[21], sec[22], sec[23]]) as u64;
        let size = (u32::from_le_bytes([sec[24], sec[25], sec[26], sec[27]]) as usize).min(256 << 10);
        let mut dir = vec![0u8; size];
        if f.seek(SeekFrom::Start(base + root * 2048)).is_err() || f.read_exact(&mut dir).is_err() { return false; }
        let low = dir.to_ascii_lowercase();
        return low.windows(11).any(|w| w == b"default.xex");
    }
    false
}

// ------------------------------------------------------------ Xenia Manager

// Xenia Manager (XeniaManager.exe, XeniaManager.BigScreen.exe) keeps its Xenia versions in its own
// folder (Config\config.json: emulators.<canary | mousehook | netplay>.executable_location) and its
// games in Config\games.json (file_locations.game, xenia_version, title, game_id, its artwork in
// GameData\<game>\Artwork: Icon.ico, Boxart.png, Background.jpg, and its settings for the game,
// file_locations.config). Its games are started as it starts them: by the game's Xenia version,
// with the game's settings.

/// One of Xenia Manager's games.
#[derive(Debug, Clone, Default)]
pub struct XmGame {
    pub file: PathBuf,
    pub exe: PathBuf,
    pub config: Option<PathBuf>,
    pub title: String,
    pub title_id: String,
    pub icon: Option<PathBuf>,
    pub background: Option<PathBuf>,
}

/// Xenia Manager's folder, when `dir` is it (its program and its Config\config.json).
pub fn xenia_manager_at(dir: &Path) -> Option<PathBuf> {
    let has_exe = fs::read_dir(dir).ok()?.flatten().any(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        n.starts_with("xeniamanager") && n.ends_with(".exe")
    });
    let cfg = crate::ps3::child_ci(dir, "Config").and_then(|c| crate::ps3::child_ci(&c, "config.json"))?;
    (has_exe && cfg.is_file()).then(|| dir.to_path_buf())
}
/// The Xenia Manager a Xenia it downloaded belongs to (its folder, two or three folders up).
pub fn xenia_manager_of(exe: &Path) -> Option<PathBuf> { exe.ancestors().skip(1).take(4).find_map(xenia_manager_at) }

fn xm_json(root: &Path, name: &str) -> serde_json::Value {
    crate::ps3::child_ci(root, "Config").and_then(|c| crate::ps3::child_ci(&c, name))
        .and_then(|f| fs::read(f).ok()).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}
/// A path Xenia Manager wrote (its own folder's, or a whole one).
fn xm_path(root: &Path, v: &str) -> Option<PathBuf> {
    let v = v.trim();
    if v.is_empty() { return None; }
    let abs = v.as_bytes().get(1) == Some(&b':') || v.starts_with("\\\\") || v.starts_with('/');
    Some(if abs { PathBuf::from(v) } else { root.join(v.replace('\\', std::path::MAIN_SEPARATOR_STR)) })
}
/// Xenia Manager's Xenia versions there: (its name -- canary, mousehook, netplay --, its program).
pub fn xenia_manager_emus(root: &Path) -> Vec<(String, PathBuf)> {
    let cfg = xm_json(root, "config.json");
    let mut out = Vec::new();
    for (k, v) in cfg["emulators"].as_object().into_iter().flatten() {
        if let Some(exe) = v["executable_location"].as_str().and_then(|p| xm_path(root, p)).filter(|p| p.is_file()) { out.push((k.to_lowercase(), exe)); }
    }
    out
}
/// Xenia Manager's games (the ones whose Xenia version is there).
pub fn xenia_manager_games(root: &Path) -> Vec<XmGame> {
    let emus = xenia_manager_emus(root);
    let list = xm_json(root, "games.json");
    let mut out = Vec::new();
    for g in list.as_array().into_iter().flatten() {
        let Some(file) = g["file_locations"]["game"].as_str().and_then(|p| xm_path(root, p)) else { continue };
        let ver = g["xenia_version"].as_str().unwrap_or("Canary").to_lowercase();
        // (a game with its own Xenia, or the one of its version)
        let exe = g["file_locations"]["custom_emulator_executable"].as_str().and_then(|p| xm_path(root, p)).filter(|p| p.is_file())
            .or_else(|| emus.iter().find(|(k, _)| *k == ver).map(|(_, p)| p.clone()));
        let Some(exe) = exe else { continue };
        let art = |k: &str| g["artwork"][k].as_str().and_then(|p| xm_path(root, p)).filter(|p| p.is_file());
        out.push(XmGame {
            file, exe,
            config: g["file_locations"]["config"].as_str().and_then(|p| xm_path(root, p)).filter(|p| p.is_file()),
            title: g["title"].as_str().unwrap_or("").trim().to_string(),
            title_id: g["game_id"].as_str().unwrap_or("").trim().to_uppercase(),
            icon: art("icon"),
            background: art("background"),
        });
    }
    out
}
/// The Xenia Manager game a Xenia of it starts `game` as.
pub fn xenia_manager_game(exe: &Path, game: &Path) -> Option<XmGame> {
    let root = xenia_manager_of(exe)?;
    let k = |p: &Path| p.to_string_lossy().replace('/', "\\").to_lowercase();
    xenia_manager_games(&root).into_iter().find(|g| k(&g.file) == k(game))
}
