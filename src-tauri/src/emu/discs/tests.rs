use super::*;
use crate::iso::tests::make_iso;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("xmb_discs_{name}_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// An image as a CD read whole (2352-byte sectors: sync, address, mode, the 2048 bytes, the rest).
pub(crate) fn raw_cd(iso: &[u8], mode: u8) -> Vec<u8> {
    let mut out = Vec::new();
    for s in iso.chunks(2048) {
        let mut sec = vec![0u8; 2352];
        sec[0] = 0; for b in &mut sec[1..11] { *b = 0xFF; } sec[11] = 0;
        sec[15] = mode;
        let at = if mode == 2 { 24 } else { 16 };
        sec[at..at + s.len()].copy_from_slice(s);
        out.extend(sec);
    }
    out
}

fn pbp(sfo: &[u8]) -> Vec<u8> {
    let parts: [&[u8]; 6] = [sfo, b"\x89PNG", b"", b"", b"", b""];
    let mut b = b"\0PBP".to_vec(); b.extend_from_slice(&0x10000u32.to_le_bytes());
    let mut at = 40u32;
    for p in parts { b.extend_from_slice(&at.to_le_bytes()); at += p.len() as u32; }
    b.extend_from_slice(&at.to_le_bytes()); b.extend_from_slice(&(at + 16).to_le_bytes());
    for p in parts { b.extend_from_slice(p); }
    b.extend_from_slice(b"DATA.PSP........");
    b.extend(std::iter::repeat_n(0u8, 4096));
    b
}

fn chd(meta: &[u8; 4]) -> Vec<u8> {
    let mut b = b"MComprHD".to_vec();
    b.extend_from_slice(&124u32.to_be_bytes()); b.extend_from_slice(&5u32.to_be_bytes());
    b.resize(124, 0);
    // (the metadata list at 200: one entry, then nothing after it)
    b[48..56].copy_from_slice(&200u64.to_be_bytes());
    b.resize(200, 0);
    b.extend_from_slice(meta); b.push(1); b.extend_from_slice(&[0, 0, 8]); b.extend_from_slice(&0u64.to_be_bytes()); b.extend_from_slice(&0u64.to_be_bytes());
    b.extend_from_slice(b"TRACK:1 ");
    b
}

#[test]
fn which_console_a_disc_is_for_read_from_inside_it() {
    let d = tmp("console");
    let put = |n: &str, b: Vec<u8>| { let p = d.join(n); fs::write(&p, b).unwrap(); p };
    let psp = put("GTA VCS.iso", make_iso(&[("UMD_DATA.BIN", b"ULUS-10160|x"), ("PSP_GAME/PARAM.SFO", &crate::emu::tests::psp_sfo())]));
    let ps2 = put("Okami.iso", make_iso(&[("SYSTEM.CNF", b"BOOT2 = cdrom0:\\SLUS_215.15;1\r\nVER = 1.00\r\nVMODE = NTSC")]));
    let ps1 = put("Spyro.iso", make_iso(&[("SYSTEM.CNF", b"BOOT = cdrom:\\SCUS_942.28;1\r\nTCB = 4\r\nEVENT = 10")]));
    let ps1_exe = put("Old.iso", make_iso(&[("PSX.EXE", b"PS-X EXE")]));
    let ps3 = put("Ps3.iso", make_iso(&[("PS3_GAME/PARAM.SFO", b"x"), ("SYSTEM.CNF", b"BOOT2 = x")]));
    let pc = put("Installer.iso", make_iso(&[("SETUP.EXE", b"MZ")]));
    let junk = put("data.bin", vec![7u8; 70000]);
    assert_eq!(disc_console(&psp, None), Some(Emu::Psp));
    assert_eq!(disc_console(&ps2, None), Some(Emu::Ps2));
    assert_eq!(disc_console(&ps1, None), Some(Emu::Ps1));
    assert_eq!(disc_console(&ps1_exe, None), Some(Emu::Ps1));
    assert_eq!(disc_console(&ps3, None), None, "a PS3 disc is RPCS3's");
    assert_eq!(disc_console(&pc, None), None);
    assert_eq!(disc_console(&junk, Some(Emu::Ps1)), None, "a file that isn't a disc, even in an emulator's list");
    // a PS1 CD read whole (.bin, mode 2 sectors) and its .cue; a PS2 CD (mode 1)
    let bin = put("Crash Bandicoot (USA).bin", raw_cd(&make_iso(&[("SYSTEM.CNF", b"BOOT=cdrom:\\SCUS_949.00;1")]), 2));
    fs::write(d.join("Crash Bandicoot (USA).cue"), "FILE \"crash bandicoot (usa).bin\" BINARY\r\n  TRACK 01 MODE2/2352\r\n    INDEX 01 00:00:00\r\n").unwrap();
    assert_eq!(disc_console(&bin, None), Some(Emu::Ps1));
    assert_eq!(cue_files(&d.join("Crash Bandicoot (USA).cue")), vec![bin.clone()], "its track, whatever the case of its name");
    assert_eq!(disc_console(&d.join("Crash Bandicoot (USA).cue"), None), Some(Emu::Ps1));
    let ps2cd = put("Ps2Cd.bin", raw_cd(&make_iso(&[("SYSTEM.CNF", b"BOOT2 = cdrom0:\\SLUS_200.02;1")]), 1));
    assert_eq!(disc_console(&ps2cd, None), Some(Emu::Ps2));
    // EBOOT.PBP: a PS1 Classic (ME) or a PSP game
    let me = put("me.pbp", pbp(&crate::emu::tests::sfo_of(&[("CATEGORY", "ME"), ("DISC_ID", "SLUS00594"), ("TITLE", "Metal Gear Solid")])));
    let ug = put("ug.pbp", pbp(&crate::emu::tests::psp_sfo()));
    assert_eq!(disc_console(&me, None), Some(Emu::Ps1));
    assert_eq!(disc_console(&ug, None), Some(Emu::Psp));
    assert!(pbp_head(&me).unwrap().len() < 1000, "never its game data");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_compressed_disc_by_what_it_holds_and_the_folders_its_in() {
    let d = tmp("chd");
    for f in ["PS1", "Sony - PlayStation 2", "PSP", "Saturn"] { fs::create_dir_all(d.join(f)).unwrap(); }
    let w = |p: PathBuf, b: Vec<u8>| { fs::write(&p, b).unwrap(); p };
    let cd = w(d.join("Game.chd"), chd(b"CHT2"));
    assert_eq!(chd_kind(&cd), Some(ChdKind::Cd));
    assert_eq!(disc_console(&cd, None), None, "a CD of any console");
    assert_eq!(disc_console(&cd, Some(Emu::Ps1)), Some(Emu::Ps1), "in DuckStation's list");
    assert_eq!(disc_console(&w(d.join("PS1").join("Spyro.chd"), chd(b"CHT2")), None), Some(Emu::Ps1));
    assert_eq!(disc_console(&w(d.join("Saturn").join("Nights.chd"), chd(b"CHT2")), None), None);
    assert_eq!(disc_console(&w(d.join("Okami.chd"), chd(b"DVD ")), None), Some(Emu::Ps2));
    assert_eq!(disc_console(&w(d.join("PSP").join("Gta.chd"), chd(b"DVD ")), None), Some(Emu::Psp));
    assert_eq!(disc_console(&w(d.join("Sony - PlayStation 2").join("Ico.chd"), chd(b"CHT2")), None), Some(Emu::Ps2));
    assert_eq!(disc_console(&w(d.join("PS1").join("Sonic.chd"), chd(b"CHGD")), None), None, "a Dreamcast disc");
    assert_eq!(folder_hint(Path::new("D:\\Roms\\psx games\\x.chd").to_path_buf().as_path()).or(folder_hint(&d.join("PS1").join("x.chd"))), Some(Emu::Ps1));
    assert_eq!(folder_hint(&d.join("Saturn").join("x.chd")), None);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_cues_tracks_and_a_m3us_discs_are_not_games_of_their_own() {
    let d = tmp("among");
    let img = raw_cd(&make_iso(&[("SYSTEM.CNF", b"BOOT=cdrom:\\SCUS_941.63;1")]), 2);
    for n in ["FF7 (Disc 1)", "FF7 (Disc 2)"] {
        fs::write(d.join(format!("{n} (Track 1).bin")), &img).unwrap();
        fs::write(d.join(format!("{n} (Track 2).bin")), b"audio").unwrap();
        fs::write(d.join(format!("{n}.cue")), format!("FILE \"{n} (Track 1).bin\" BINARY\n TRACK 01 MODE2/2352\nFILE \"{n} (Track 2).bin\" BINARY\n TRACK 02 AUDIO\n")).unwrap();
    }
    fs::write(d.join("FF7.m3u"), "# discs\nFF7 (Disc 1).cue\nFF7 (Disc 2).cue\n").unwrap();
    fs::create_dir_all(d.join("NPUH10000")).unwrap();
    fs::write(d.join("NPUH10000").join("EBOOT.PBP"), pbp(&crate::emu::tests::psp_sfo())).unwrap();
    fs::write(d.join("NPUH10000").join("PARAM.PBP"), b"x").unwrap();
    fs::write(d.join("Okami.iso"), b"x").unwrap();
    fs::write(d.join("readme.txt"), b"x").unwrap();
    let mut v = Vec::new();
    let mut budget = 1000;
    discs_under(&d, 1, &mut budget, &mut v);
    let games: Vec<String> = games_among(v).iter().map(|p| p.strip_prefix(&d).unwrap().display().to_string()).collect();
    assert_eq!(games, vec![Path::new("FF7.m3u").display().to_string(), Path::new("NPUH10000").join("EBOOT.PBP").display().to_string(), "Okami.iso".to_string()]);
    assert_eq!(disc_console(&d.join("FF7.m3u"), None), Some(Emu::Ps1));
    // (a folder looked into only as far down as asked, and only so many things)
    let mut v = Vec::new();
    discs_under(&d, 0, &mut 1000, &mut v);
    assert!(!v.iter().any(|p| p.ends_with("EBOOT.PBP")));
    let mut v = Vec::new();
    discs_under(&d, 1, &mut 2, &mut v);
    assert!(v.len() <= 2);
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn each_emulators_main_program_and_its_command_line() {
    let d = tmp("emus");
    for n in ["PPSSPPWindows.exe", "PPSSPPWindows64.exe", "PPSSPPWindowsARM64.exe", "pcsx2-qt.exe", "duckstation-qt-x64-ReleaseLTCG.exe", "updater.exe", "rpcs3.exe"] { fs::write(d.join(n), b"x").unwrap(); }
    let found: Vec<(Emu, String)> = emus_at(&d).into_iter().map(|(e, p)| (e, p.file_name().unwrap().to_string_lossy().to_string())).collect();
    assert_eq!(found, vec![(Emu::Ps1, "duckstation-qt-x64-ReleaseLTCG.exe".into()), (Emu::Ps2, "pcsx2-qt.exe".into()), (Emu::Psp, "PPSSPPWindows64.exe".into())]);
    let g = Path::new("G:\\PS2\\Okami (USA).iso");
    assert_eq!(disc_args(Emu::Ps2, Path::new("C:\\PCSX2\\pcsx2-qt.exe"), g), "-batch -- \"G:\\PS2\\Okami (USA).iso\"");
    assert_eq!(disc_args(Emu::Ps2, Path::new("C:\\PCSX2\\pcsx2.exe"), g), "--nogui \"G:\\PS2\\Okami (USA).iso\"");
    assert_eq!(disc_args(Emu::Ps1, Path::new("C:\\DS\\duckstation-qt-x64-ReleaseLTCG.exe"), Path::new("F:\\PS1\\Spyro.cue")), "-batch -- \"F:\\PS1\\Spyro.cue\"");
    assert_eq!(disc_args(Emu::Psp, Path::new("C:\\PPSSPP\\PPSSPPWindows64.exe"), Path::new("E:\\GTA VCS.iso")), "\"E:\\GTA VCS.iso\"");
    // (the game read back from it as from the emulators' own shortcuts)
    for (e, x) in [(Emu::Ps2, "pcsx2-qt.exe"), (Emu::Ps2, "pcsx2.exe"), (Emu::Ps1, "duckstation-qt.exe"), (Emu::Psp, "PPSSPPWindows64.exe")] {
        assert_eq!(crate::emu::game_arg(&disc_args(e, Path::new(x), g)).as_deref(), Some("G:\\PS2\\Okami (USA).iso"));
    }
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn the_folders_each_emulators_settings_list() {
    let d = tmp("looks");
    let (games, more) = (d.join("PS2 Games"), d.join("More"));
    for f in [&games, &more, &d.join("PCSX2").join("inis"), &d.join("DuckStation"), &d.join("PPSSPP").join("memstick").join("PSP").join("SYSTEM")] { fs::create_dir_all(f).unwrap(); }
    // PCSX2 (portable): one folder with its folders, one without; a setting of another section
    fs::write(d.join("PCSX2").join("inis").join("PCSX2.ini"), format!("[UI]\nRecursivePaths = C:\\nothere\n\n[GameList]\nRecursivePaths = {}\nPaths = {}\n", games.display(), more.display())).unwrap();
    let l = emu_looks(Emu::Ps2, &d.join("PCSX2").join("pcsx2-qt.exe"));
    assert_eq!(l.ini, Some(d.join("PCSX2").join("inis").join("PCSX2.ini")));
    assert_eq!(l.folders, vec![(d.join("PCSX2"), OWN_DEPTH), (games.clone(), RECURSIVE_DEPTH), (more.clone(), 0)]);
    // DuckStation (portable): the same names in its settings.ini; a folder written relative to it
    fs::write(d.join("DuckStation").join("settings.ini"), "[GameList]\r\nRecursivePaths = roms\r\n").unwrap();
    let l = emu_looks(Emu::Ps1, &d.join("DuckStation").join("duckstation-qt-x64-ReleaseLTCG.exe"));
    assert_eq!(l.folders, vec![(d.join("DuckStation"), OWN_DEPTH), (d.join("DuckStation").join("roms"), RECURSIVE_DEPTH)]);
    // PPSSPP (its memory stick next to it): the folder it last showed, the pinned ones, its recent games
    let ini = d.join("PPSSPP").join("memstick").join("PSP").join("SYSTEM").join("ppsspp.ini");
    fs::write(&ini, format!("[General]\nCurrentDirectory = {}/\n[Recent]\nMaxRecent = 60\nFileName0 = {}\nFileName1 = \n[PinnedPaths]\nPath0 = {}\n", games.display(), games.join("GTA VCS.iso").display(), more.display())).unwrap();
    let l = emu_looks(Emu::Psp, &d.join("PPSSPP").join("PPSSPPWindows64.exe"));
    assert_eq!(l.ini, Some(ini));
    let stick_games = d.join("PPSSPP").join("memstick").join("PSP").join("GAME");
    assert_eq!(l.folders.iter().map(|(f, _)| f.clone()).collect::<Vec<_>>(), vec![d.join("PPSSPP"), stick_games, PathBuf::from(format!("{}/", games.display())), more.clone()]);
    assert_eq!(l.files, vec![games.join("GTA VCS.iso")]);
    // no settings file: its own folder only
    let l = emu_looks(Emu::Ps2, &d.join("More").join("pcsx2-qt.exe"));
    assert_eq!((l.ini, l.folders), (None, vec![(more, OWN_DEPTH)]));
    let _ = fs::remove_dir_all(&d);
}

// ShadPS4's game folders (config.json; an older config.toml), its launcher's version folder
// (qt_ui.ini, written with Qt's doubled backslashes), and the newest ShadPS4 downloaded there
#[test]
fn shadps4_settings_and_its_launchers_versions() {
    let json = r#"{"General": {"install_dirs": [{"enabled": true, "path": "D:\\MaXMB\\Trophy Testing\\SHADPS4\\Games"}, {"enabled": false, "path": "E:\\Off"}], "neo_mode": false}}"#;
    assert_eq!(shadps4_install_dirs(json), ["D:\\MaXMB\\Trophy Testing\\SHADPS4\\Games"]);
    let toml = "[GUI]\ninstallDirs = [\n    \"D:\\\\PS4\\\\Games\",\n    \"E:\\\\More\",\n]\naddonInstallDir = \"D:\\\\PS4\\\\addcont\"\n";
    assert_eq!(shadps4_install_dirs(toml), ["D:\\PS4\\Games", "E:\\More"]);
    assert_eq!(shadps4_install_dirs("[GUI]\ninstallDir = \"C:/Games/PS4\"\n"), ["C:/Games/PS4"]);
    let root = std::env::temp_dir().join(format!("xmb_shad_launcher_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (app, vers) = (root.join("SHADPS4"), root.join("Roaming").join("versions"));
    fs::create_dir_all(app.join("user")).unwrap();
    fs::write(app.join("shadPS4QtLauncher.exe"), b"MZ").unwrap();
    fs::write(app.join("user").join("qt_ui.ini"), format!("[main_window]\ngeometry=@ByteArray(\\x1)\n\n[version_manager]\nversionPath={}\n", vers.display().to_string().replace('\\', "\\\\"))).unwrap();
    assert_eq!(shadps4_launcher_at(&app).map(|(l, x)| (l.file_name().unwrap().to_string_lossy().to_string(), x)), Some(("shadPS4QtLauncher.exe".into(), None)));
    assert!(shadps4_version_dirs(&app.join("shadPS4QtLauncher.exe")).contains(&vers));
    // (two versions: the newest one)
    for (v, age) in [("v0.11.0", 100u64), ("Pre-release-abc", 10)] {
        let d = vers.join(v);
        fs::create_dir_all(&d).unwrap();
        let f = fs::File::create(d.join("shadPS4.exe")).unwrap();
        f.set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(age)).unwrap();
    }
    assert_eq!(shadps4_launcher_at(&app).and_then(|(_, x)| x), Some(vers.join("Pre-release-abc").join("shadPS4.exe")));
    // (the launcher and KytyPS5's launcher and updater aren't emulators)
    assert!(emus_at(&app).is_empty());
    let _ = fs::remove_dir_all(&root);
}
