// Games of the other consoles, found by their emulators' shortcuts: PCSX2 (PS2),
// DuckStation (PS1), PPSSPP (PSP), ShadPS4 (PS4), KytyPS5 (PS5) and Xenia (Xbox 360).
//
// The shortcuts each emulator makes, or one made by hand, start the emulator
// with the game's file as its last argument:
//   * PCSX2's "Create Shortcut": pcsx2-qt.exe [-fastboot] [-fullscreen] ... -- "<game>"
//   * PPSSPP's "Create Shortcut": PPSSPPWindows64.exe "<game>"
//   * DuckStation (no shortcuts of its own): duckstation-qt-x64-ReleaseLTCG.exe [-batch] [-fullscreen] [--] "<game>"
//   * ShadPS4's "Create Shortcut": shadPS4.exe -g "<game folder>\eboot.bin" (or the game alone)
//   * Xenia (Canary): xenia_canary.exe [--fullscreen] "<game: .iso, .xex, .zar, a Games on Demand file>"
//   * KytyPS5: kyty_emulator.exe "<game folder>\eboot.bin" (or "<game>.zar")
// A PSP game's own pictures, preview and music are used as a PS3 game's are
// (its image .iso / .cso, its EBOOT.PBP, or its folder): ICON0.PNG → icon,
// PIC1.PNG → background, ICON1.PMF → preview.mp4, SND0.AT3 → music.flac;
// its PARAM.SFO gives its name, Title ID and version. A PS1 game in an
// EBOOT.PBP (DuckStation reads those) has them too. A PS1 or PS2 disc has
// none: its name is the shortcut's, and its art comes from the game databases.
// A PS4 game's folder has its own too, in sce_sys: param.sfo (name, Title ID,
// version), icon0.png → icon, pic1.png → background, snd0.at9 → music; a PS5
// game's (its folder, or its .zar) its sce_sys\param.json (name, Title ID, version),
// icon0.png and pic0.png. An Xbox
// 360 game has none: its name is the shortcut's, its art the databases'.

use std::fs;
use std::path::{Path, PathBuf};

pub(crate) mod discs;
pub use discs::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Emu { Ps1, Ps2, Psp, Ps4, Ps5, X360 }

impl Emu {
    /// game.json's "console"
    pub fn console(self) -> &'static str { match self { Emu::Ps1 => "PS1", Emu::Ps2 => "PS2", Emu::Psp => "PSP", Emu::Ps4 => "PS4", Emu::Ps5 => "PS5", Emu::X360 => "Xbox 360" } }
}

/// The emulator a program is, by its file name (pcsx2-qt.exe, pcsx2.exe,
/// duckstation-qt-x64-ReleaseLTCG.exe, PPSSPPWindows64.exe, shadPS4.exe, xenia_canary.exe…).
pub fn emu_of(exe: &Path) -> Option<Emu> {
    // (a Windows path, however it's read)
    let name = exe.to_string_lossy().rsplit(['\\', '/']).next().unwrap_or("").to_lowercase();
    let n = name.strip_suffix(".exe")?;
    if n.starts_with("pcsx2") { Some(Emu::Ps2) }
    else if n.starts_with("duckstation") { Some(Emu::Ps1) }
    else if n.starts_with("ppsspp") { Some(Emu::Psp) }
    // (ShadPS4's emulator, not its separate launcher: shadPS4QtLauncher.exe starts the emulator itself)
    else if n.starts_with("shadps4") && !n.contains("launcher") { Some(Emu::Ps4) }
    // (Xenia's emulator, not Xenia Manager -- XeniaManager.exe, XeniaManager.BigScreen.exe --, which starts it)
    else if n.starts_with("xenia") && !n.contains("manager") && !n.contains("launcher") && !n.contains("updater") { Some(Emu::X360) }
    // (KytyPS5's emulator, not its launcher or its updater)
    else if n.starts_with("kyty") && !n.contains("launcher") && !n.contains("updater") { Some(Emu::Ps5) }
    else { None }
}

/// An emulator's shortcut to a game.
#[derive(Debug, Clone)]
pub struct EmuLink {
    pub emu: Emu,
    /// the game's file (or folder) the shortcut starts
    pub game: PathBuf,
    /// the picture the shortcut shows (not the emulator's own)
    pub icon: Option<(PathBuf, i32)>,
    /// the emulator the shortcut starts (where its own files are: ShadPS4's, Xenia's trophies)
    pub exe: PathBuf,
}

/// The options of these emulators that take a value of their own (the game is never it).
/// (Xenia's --config <its settings>, as Xenia Manager starts a game with its own; ShadPS4's: -p / --patch, -f / --fullscreen true|false, --override-root, --add-game-folder,
/// --set-addon-folder; its game is -g / --game's own value)
const VALUE_OPTS: &[&str] = &["-elf", "-gameargs", "-state", "-statefile", "-exe", "-settings", "-logfile",
    "-p", "--patch", "--override-root", "--add-game-folder", "--set-addon-folder", "--config"];
/// (ShadPS4's -f / --fullscreen take true or false after them; Xenia's --fullscreen nothing)
const BOOL_OPTS: &[&str] = &["-f", "--fullscreen"];
/// The options whose value is the game itself (ShadPS4's).
const GAME_OPTS: &[&str] = &["-g", "--game"];

/// The game in an emulator's command line: the one after "--", or the last
/// argument that isn't an option (nor an option's value).
pub fn game_arg(args: &str) -> Option<String> {
    let a = crate::gamesrc::split_args(args);
    if let Some(i) = a.iter().position(|x| GAME_OPTS.contains(&x.to_lowercase().as_str())) { return a.get(i + 1).cloned().filter(|s| !s.trim().is_empty() && !s.starts_with('-')); }
    // (--game=<game>)
    if let Some(g) = a.iter().find_map(|x| x.strip_prefix("--game=").map(str::to_string)) { return Some(g).filter(|s| !s.trim().is_empty()); }
    if let Some(i) = a.iter().position(|x| x == "--") { return a.get(i + 1).cloned().filter(|s| !s.trim().is_empty()); }
    let mut last = None;
    let mut i = 0;
    while i < a.len() {
        let x = &a[i];
        if x.starts_with('-') {
            let k = x.to_lowercase();
            let bool_next = BOOL_OPTS.contains(&k.as_str()) && a.get(i + 1).map(|v| matches!(v.to_lowercase().as_str(), "true" | "false")).unwrap_or(false);
            i += if VALUE_OPTS.contains(&k.as_str()) || bool_next { 2 } else { 1 };
            continue;
        }
        if !x.trim().is_empty() { last = Some(x.clone()); }
        i += 1;
    }
    last
}

/// A shortcut (.lnk) that starts one of the emulators with a game.
pub fn read_link(lnk: &Path) -> Option<EmuLink> {
    if !lnk.extension().map(|x| x.eq_ignore_ascii_case("lnk")).unwrap_or(false) { return None; }
    let info = crate::gamesrc::parse_lnk(&fs::read(lnk).ok()?)?;
    let exe = PathBuf::from(info.target.as_deref()?.trim().trim_matches('"'));
    let emu = emu_of(&exe)?;
    let game = game_arg(info.args.as_deref().unwrap_or(""))?;
    let game = PathBuf::from(game.trim());
    // (a game named from the emulator's folder: from where the shortcut starts it)
    let t = game.to_string_lossy();
    let absolute = game.is_absolute() || t.as_bytes().get(1) == Some(&b':') || t.starts_with("\\\\");
    let game = if absolute { game } else {
        info.work_dir.as_deref().filter(|d| !d.trim().is_empty()).map(PathBuf::from)
            .or_else(|| exe.parent().map(Path::to_path_buf)).unwrap_or_default().join(game)
    };
    // (the shortcut's own picture, unless it's the emulator's: PCSX2 puts its own in when none is chosen)
    let emu_dir = exe.parent().map(|p| p.to_string_lossy().to_lowercase().replace('/', "\\")).unwrap_or_default();
    let icon = crate::gamesrc::shortcut_icon_source(lnk).filter(|(p, _)| {
        let k = p.to_string_lossy().to_lowercase().replace('/', "\\");
        p.is_file() && !(emu_dir.len() > 3 && k.starts_with(&format!("{}\\", emu_dir.trim_end_matches('\\'))) && (k.ends_with(".exe") || k.contains("\\resources\\")))
    });
    Some(EmuLink { emu, game, icon, exe })
}

/// What a PSP game (or a PS1 game in an EBOOT.PBP) tells about itself.
#[derive(Debug, Clone, Default)]
pub struct OwnInfo {
    pub title: String,
    pub title_id: String,
    pub version: String,
    /// where its ICON0.PNG, PIC1.PNG, ICON1.PMF, SND0.AT3 were put
    pub content: PathBuf,
}

/// The files a game's own media are read from.
const OWN_FILES: [&str; 6] = ["PARAM.SFO", "ICON0.PNG", "ICON1.PMF", "PIC0.PNG", "PIC1.PNG", "SND0.AT3"];

/// An EBOOT.PBP's files: its header lists where each one starts, in the order of OWN_FILES
/// (then DATA.PSP, DATA.PSAR).
pub fn pbp_files(b: &[u8]) -> Vec<(&'static str, &[u8])> {
    if b.len() < 40 || &b[0..4] != b"\0PBP" { return Vec::new(); }
    let off: Vec<usize> = (0..8).map(|i| u32::from_le_bytes([b[8 + i * 4], b[9 + i * 4], b[10 + i * 4], b[11 + i * 4]]) as usize).collect();
    let mut out = Vec::new();
    for (i, name) in OWN_FILES.iter().enumerate() {
        let (a, z) = (off[i], off[i + 1].min(b.len()));
        if a >= 40 && a < z { out.push((*name, &b[a..z])); }
    }
    out
}

/// The start of an EBOOT.PBP: its header and the files before its game data (DATA.PSP), read
/// alone (a PS1 game's is hundreds of MB).
pub fn pbp_head(file: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut f = fs::File::open(file).ok()?;
    let mut h = [0u8; 40];
    f.read_exact(&mut h).ok()?;
    if &h[0..4] != b"\0PBP" { return None; }
    let data = u32::from_le_bytes([h[32], h[33], h[34], h[35]]) as u64;
    let mut b = h.to_vec();
    f.take(data.clamp(40, 64 << 20) - 40).read_to_end(&mut b).ok()?;
    Some(b)
}

/// The game's own files copied out of it (once: the same file, the same size and date, the same copy),
/// and what its PARAM.SFO says. None for a game without them (a PS1 / PS2 disc).
pub fn own_info(game: &Path) -> Option<OwnInfo> {
    if let Some(i) = ps4_info(game) { return Some(i); }
    if let Some(i) = ps5_info(game) { return Some(i); }
    if let Some(i) = god_own_info(game) { return Some(i); }
    let root = crate::ps3::iso_content(game)?;
    let content = root.join("PSP_GAME");
    if !content.join("PARAM.SFO").is_file() {
        let files = read_own(game)?;
        let _ = fs::create_dir_all(&content);
        for (n, b) in files { let _ = fs::write(content.join(n), b); }
    }
    let sfo = crate::ps3::parse_sfo(&fs::read(content.join("PARAM.SFO")).ok()?)?;
    let get = |k: &str| sfo.get(k).map(|v| v.trim().to_string()).unwrap_or_default();
    let title = get("TITLE").split_whitespace().collect::<Vec<_>>().join(" ");
    let title_id = get("DISC_ID").replace(['-', '_'], "");
    let v = get("APP_VER");
    let v = if v.is_empty() { get("DISC_VERSION") } else { v };
    let v = v.trim_start_matches('0').to_string();
    let version = if v.starts_with('.') { format!("0{v}") } else { v };
    Some(OwnInfo { title, title_id, version, content })
}

/// A PS4 game's folder (the folder, or its eboot.bin): its sce_sys files, copied out with the
/// names a PS3 game's have (see the top of this file), and what its param.sfo says.
fn ps4_info(game: &Path) -> Option<OwnInfo> {
    let dir = if game.is_dir() { game.to_path_buf() } else if game.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("eboot.bin")).unwrap_or(false) { game.parent()?.to_path_buf() } else { return None };
    let sys = crate::ps3::child_ci(&dir, "sce_sys").filter(|p| p.is_dir())?;
    let sfo_file = crate::ps3::child_ci(&sys, "param.sfo")?;
    let content = crate::ps3::iso_content(&sfo_file)?.join("PS4_GAME");
    if !content.join("PARAM.SFO").is_file() {
        let _ = fs::create_dir_all(&content);
        for (from, to) in [("param.sfo", "PARAM.SFO"), ("icon0.png", "ICON0.PNG"), ("pic1.png", "PIC1.PNG"), ("pic0.png", "PIC0.PNG"), ("snd0.at9", "SND0.AT3")] {
            if let Some(f) = crate::ps3::child_ci(&sys, from) { let _ = fs::copy(f, content.join(to)); }
        }
    }
    let sfo = crate::ps3::parse_sfo(&fs::read(content.join("PARAM.SFO")).ok()?)?;
    let get = |k: &str| sfo.get(k).map(|v| v.trim().to_string()).unwrap_or_default();
    let title = get("TITLE").split_whitespace().collect::<Vec<_>>().join(" ");
    let v = get("APP_VER").trim_start_matches('0').to_string();
    let version = if v.starts_with('.') { format!("0{v}") } else { v };
    Some(OwnInfo { title, title_id: get("TITLE_ID"), version, content })
}

/// A PS5 game (its folder, its eboot.bin, or its .zar): its sce_sys files and param.json.
fn ps5_info(game: &Path) -> Option<OwnInfo> {
    let (tid, title) = crate::trophies::ps5_identity(game)?;
    let key = if game.is_file() && !game.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("eboot.bin")).unwrap_or(false) { game.to_path_buf() } else {
        let dir = if game.is_dir() { game.to_path_buf() } else { game.parent()?.to_path_buf() };
        crate::ps3::child_ci(&crate::ps3::child_ci(&dir, "sce_sys")?, "param.json")?
    };
    let content = crate::ps3::iso_content(&key)?.join("PS5_GAME");
    if !content.join("ICON0.PNG").is_file() {
        let _ = fs::create_dir_all(&content);
        for (from, to) in [("sce_sys/icon0.png", "ICON0.PNG"), ("sce_sys/pic0.png", "PIC0.PNG"), ("sce_sys/pic1.png", "PIC1.PNG")] {
            if let Some(b) = crate::trophies::ps5_file(game, from, 32 << 20) { let _ = fs::write(content.join(to), b); }
        }
    }
    let version = crate::trophies::ps5_file(game, "sce_sys/param.json", 1 << 20).and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["contentVersion"].as_str().map(|s| s.trim_start_matches('0').to_string())).map(|v| if v.starts_with('.') { format!("0{v}") } else { v }).unwrap_or_default();
    Some(OwnInfo { title, title_id: tid, version, content })
}

/// An Xbox 360 game installed as Games on Demand (<Title ID>\\00007000\\<its file>): its name, its
/// Title ID and its picture (as ICON0.PNG), from the file's own header.
fn god_own_info(game: &Path) -> Option<OwnInfo> {
    if game.parent().and_then(Path::file_name).map(|n| n.to_string_lossy() != "00007000").unwrap_or(true) { return None; }
    let g = discs::god_info(game)?;
    let content = crate::ps3::iso_content(game)?.join("X360_GAME");
    if let Some(t) = &g.thumb { if !content.join("ICON0.PNG").is_file() { let _ = fs::create_dir_all(&content); let _ = fs::write(content.join("ICON0.PNG"), t); } }
    if !content.is_dir() { let _ = fs::create_dir_all(&content); }
    Some(OwnInfo { title: g.title, title_id: g.title_id, version: String::new(), content })
}

/// The game's own files: from its image (.iso / .cso: PSP_GAME), its EBOOT.PBP, or its folder.
fn read_own(game: &Path) -> Option<Vec<(String, Vec<u8>)>> {
    // (a folder: PSP\GAME\<game>, with its EBOOT.PBP)
    let game = if game.is_dir() { crate::ps3::child_ci(game, "EBOOT.PBP")? } else { game.to_path_buf() };
    let ext = game.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut out = Vec::new();
    if ext == "pbp" {
        // (only its header and first files: never its game data)
        let b = pbp_head(&game)?;
        for (n, d) in pbp_files(&b) { out.push((n.to_string(), d.to_vec())); }
    } else if matches!(ext.as_str(), "iso" | "cso") {
        let mut img = crate::iso::Iso::open(&game)?;
        let dir = img.find("PSP_GAME").filter(|e| e.dir)?;
        for e in img.list(&dir) {
            let n = e.name.to_uppercase();
            if !e.dir && OWN_FILES.contains(&n.as_str()) {
                if let Some(b) = img.read(&e, 64 << 20) { out.push((n, b)); }
            }
        }
    }
    out.iter().any(|(n, _)| n == "PARAM.SFO").then_some(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn emulators_by_their_file_names() {
        assert_eq!(emu_of(Path::new("C:\\Emu\\PCSX2\\pcsx2-qt.exe")), Some(Emu::Ps2));
        assert_eq!(emu_of(Path::new("C:\\Emu\\PCSX2\\pcsx2-qtx64-avx2.exe")), Some(Emu::Ps2));
        assert_eq!(emu_of(Path::new("D:\\DuckStation\\duckstation-qt-x64-ReleaseLTCG.exe")), Some(Emu::Ps1));
        assert_eq!(emu_of(Path::new("D:\\PPSSPP\\PPSSPPWindows64.exe")), Some(Emu::Psp));
        assert_eq!(emu_of(Path::new("D:\\PPSSPP\\PPSSPPWindows.exe")), Some(Emu::Psp));
        assert_eq!(emu_of(Path::new("D:\\shadPS4\\shadPS4.exe")), Some(Emu::Ps4));
        assert_eq!(emu_of(Path::new("D:\\shadPS4\\shadPS4QtLauncher.exe")), None);
        assert_eq!(emu_of(Path::new("D:\\Xenia\\xenia_canary.exe")), Some(Emu::X360));
        assert_eq!(emu_of(Path::new("D:\\Xenia\\xenia.exe")), Some(Emu::X360));
        assert_eq!(emu_of(Path::new("D:\\RPCS3\\rpcs3.exe")), None);
        assert_eq!(emu_of(Path::new("D:\\PPSSPP\\ppsspp.ini")), None);
    }

    #[test]
    fn the_game_in_each_emulators_command_line() {
        // PCSX2's own shortcut (its options, then the game after "--")
        assert_eq!(game_arg("-fastboot -fullscreen -- \"G:\\PS2\\Okami (USA).iso\"").as_deref(), Some("G:\\PS2\\Okami (USA).iso"));
        assert_eq!(game_arg("-portable -state 3 -- G:\\PS2\\Game.chd").as_deref(), Some("G:\\PS2\\Game.chd"));
        // PPSSPP's own shortcut: the game alone
        assert_eq!(game_arg("\"E:\\PSP\\Patapon.cso\"").as_deref(), Some("E:\\PSP\\Patapon.cso"));
        assert_eq!(game_arg("--fullscreen --graphics=vulkan \"E:\\PSP\\GAME\\NPUH10000\\EBOOT.PBP\"").as_deref(), Some("E:\\PSP\\GAME\\NPUH10000\\EBOOT.PBP"));
        // DuckStation made by hand
        assert_eq!(game_arg("-batch -fullscreen \"F:\\PS1\\Crash Bandicoot.cue\"").as_deref(), Some("F:\\PS1\\Crash Bandicoot.cue"));
        assert_eq!(game_arg("-statefile \"F:\\s.sav\" \"F:\\PS1\\Spyro.chd\"").as_deref(), Some("F:\\PS1\\Spyro.chd"));
        assert_eq!(game_arg("-bios -fastboot \"F:\\PS1\\Spyro.chd\"").as_deref(), Some("F:\\PS1\\Spyro.chd"));
        // ShadPS4's shortcut (-g / --game: the game itself; -f takes true or false), Xenia's
        assert_eq!(game_arg("-g \"D:\\PS4\\CUSA00900\\eboot.bin\"").as_deref(), Some("D:\\PS4\\CUSA00900\\eboot.bin"));
        assert_eq!(game_arg("-f true --game \"D:\\PS4\\CUSA00900\"").as_deref(), Some("D:\\PS4\\CUSA00900"));
        assert_eq!(game_arg("-f true \"D:\\PS4\\CUSA00900\\eboot.bin\"").as_deref(), Some("D:\\PS4\\CUSA00900\\eboot.bin"));
        assert_eq!(game_arg("--fullscreen \"E:\\X360\\Banjo.iso\"").as_deref(), Some("E:\\X360\\Banjo.iso"));
        assert_eq!(game_arg("--game=E:\\x.iso").as_deref(), Some("E:\\x.iso"));
        // the emulator alone (its BIOS, its own window): no game
        assert_eq!(game_arg("-bios"), None);
        assert_eq!(game_arg("-fullscreen -bigpicture"), None);
        assert_eq!(game_arg(""), None);
    }

    pub(crate) fn sfo_of(entries: &[(&str, &str)]) -> Vec<u8> { sfo(entries) }
    fn sfo(entries: &[(&str, &str)]) -> Vec<u8> {
        // (a PARAM.SFO: header, index, keys, then the texts)
        let mut keys = Vec::new(); let mut data = Vec::new(); let mut idx = Vec::new();
        for (k, v) in entries {
            let (ko, dof) = (keys.len() as u16, data.len() as u32);
            keys.extend_from_slice(k.as_bytes()); keys.push(0);
            let mut d = v.as_bytes().to_vec(); d.push(0);
            while d.len() % 4 != 0 { d.push(0); }
            idx.extend_from_slice(&ko.to_le_bytes()); idx.extend_from_slice(&0x0204u16.to_le_bytes());
            idx.extend_from_slice(&(v.len() as u32 + 1).to_le_bytes()); idx.extend_from_slice(&(d.len() as u32).to_le_bytes());
            idx.extend_from_slice(&dof.to_le_bytes());
            data.extend(d);
        }
        while keys.len() % 4 != 0 { keys.push(0); }
        let kt = 20 + idx.len() as u32; let dt = kt + keys.len() as u32;
        let mut b = b"\0PSF".to_vec(); b.extend_from_slice(&0x0101u32.to_le_bytes());
        b.extend_from_slice(&kt.to_le_bytes()); b.extend_from_slice(&dt.to_le_bytes()); b.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        b.extend(idx); b.extend(keys); b.extend(data);
        b
    }
    pub(crate) fn psp_sfo() -> Vec<u8> { sfo(&[("CATEGORY", "UG"), ("DISC_ID", "UCUS98711"), ("DISC_VERSION", "1.00"), ("TITLE", "Patapon")]) }

    #[test]
    fn a_psp_games_own_files_from_its_image_its_compressed_image_and_its_eboot() {
        let _l = crate::ps3::ISO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let root = std::env::temp_dir().join(format!("xmb_emu_own_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        crate::ps3::set_iso_cache(root.join("cache"));
        let sfo = psp_sfo();
        let png = b"\x89PNG icon".to_vec();
        let img = crate::iso::tests::make_iso(&[("UMD_DATA.BIN", b"UCUS-98711|x"), ("PSP_GAME/PARAM.SFO", &sfo), ("PSP_GAME/ICON0.PNG", &png), ("PSP_GAME/PIC1.PNG", b"bg"), ("PSP_GAME/SYSDIR/EBOOT.BIN", b"code")]);
        // the image
        fs::write(root.join("Patapon.iso"), &img).unwrap();
        let i = own_info(&root.join("Patapon.iso")).unwrap();
        assert_eq!((i.title.as_str(), i.title_id.as_str(), i.version.as_str()), ("Patapon", "UCUS98711", "1.00"));
        assert_eq!(fs::read(i.content.join("ICON0.PNG")).unwrap(), png);
        assert!(i.content.join("PIC1.PNG").is_file() && !i.content.join("EBOOT.BIN").exists());
        // the same image compressed (.cso: blocks of 2048, some deflated, some stored)
        let mut cso = b"CISO".to_vec();
        cso.extend_from_slice(&24u32.to_le_bytes()); cso.extend_from_slice(&(img.len() as u64).to_le_bytes());
        cso.extend_from_slice(&2048u32.to_le_bytes()); cso.extend_from_slice(&[1, 0, 0, 0]);
        let n = img.len() / 2048;
        let mut blocks = Vec::new(); let mut index = Vec::new();
        let base = 24 + (n + 1) * 4;
        for (k, blk) in img.chunks(2048).enumerate() {
            index.push((base + blocks.len()) as u32 | if k % 3 == 0 { 0x8000_0000 } else { 0 });
            if k % 3 == 0 { blocks.extend_from_slice(blk); } else {
                use std::io::Write;
                let mut e = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::default());
                e.write_all(blk).unwrap(); blocks.extend(e.finish().unwrap());
            }
        }
        index.push((base + blocks.len()) as u32);
        for x in index { cso.extend_from_slice(&x.to_le_bytes()); }
        cso.extend(blocks);
        fs::write(root.join("Patapon.cso"), &cso).unwrap();
        let c = own_info(&root.join("Patapon.cso")).unwrap();
        assert_eq!(c.title_id, "UCUS98711");
        assert_eq!(fs::read(c.content.join("ICON0.PNG")).unwrap(), png);
        // an EBOOT.PBP (a PSN game in its folder)
        let parts: [&[u8]; 6] = [&sfo, &png, b"", b"", b"pic1", b""];
        let mut pbp = b"\0PBP".to_vec(); pbp.extend_from_slice(&0x10000u32.to_le_bytes());
        let mut at = 40u32;
        for p in parts { pbp.extend_from_slice(&at.to_le_bytes()); at += p.len() as u32; }
        pbp.extend_from_slice(&at.to_le_bytes()); pbp.extend_from_slice(&at.to_le_bytes());
        for p in parts { pbp.extend_from_slice(p); }
        pbp.extend_from_slice(b"DATA.PSP...");
        let gd = root.join("PSP").join("GAME").join("NPUG80000");
        fs::create_dir_all(&gd).unwrap();
        fs::write(gd.join("EBOOT.PBP"), &pbp).unwrap();
        let p = own_info(&gd).unwrap();
        assert_eq!(p.title, "Patapon");
        assert_eq!(fs::read(p.content.join("PIC1.PNG")).unwrap(), b"pic1");
        assert!(!p.content.join("ICON1.PMF").exists());
        // a PS2 disc: none of its own
        fs::write(root.join("Okami.iso"), crate::iso::tests::make_iso(&[("SYSTEM.CNF", b"BOOT2 = cdrom0:\\SLUS_215.15;1")])).unwrap();
        assert!(own_info(&root.join("Okami.iso")).is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_emulators_shortcut_to_a_game() {
        let root = std::env::temp_dir().join(format!("xmb_emu_lnk_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let emu = root.join("PCSX2");
        fs::create_dir_all(emu.join("resources").join("icons")).unwrap();
        fs::write(emu.join("pcsx2-qt.exe"), b"x").unwrap();
        fs::write(emu.join("resources").join("icons").join("AppIconLarge.ico"), b"x").unwrap();
        let exe = emu.join("pcsx2-qt.exe");
        // (made as PCSX2 makes them: its own icon when none is chosen)
        let l = root.join("Okami.lnk");
        crate::gamesrc::write_lnk(&l, &exe, "-fastboot -- \"G:\\PS2\\Okami.iso\"", &emu, Some(&emu.join("resources").join("icons").join("AppIconLarge.ico")), "PlayStation 2 Emulator").unwrap();
        let r = read_link(&l).unwrap();
        assert_eq!(r.emu, Emu::Ps2);
        assert_eq!(r.game, PathBuf::from("G:\\PS2\\Okami.iso"));
        assert!(r.icon.is_none(), "{:?}", r.icon);
        // (a picture of its own chosen for it)
        fs::write(root.join("okami.ico"), b"x").unwrap();
        crate::gamesrc::write_lnk(&l, &exe, "-- \"G:\\PS2\\Okami.iso\"", &emu, Some(&root.join("okami.ico")), "x").unwrap();
        assert_eq!(read_link(&l).unwrap().icon.map(|i| i.0), Some(root.join("okami.ico")));
        // the emulator alone, and another program: not a game
        crate::gamesrc::write_lnk(&l, &exe, "-bigpicture", &emu, None, "x").unwrap();
        assert!(read_link(&l).is_none());
        crate::gamesrc::write_lnk(&l, &root.join("game.exe"), "\"G:\\x.iso\"", &root, None, "x").unwrap();
        assert!(read_link(&l).is_none());
        let _ = fs::remove_dir_all(&root);
    }
}
