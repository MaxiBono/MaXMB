//! Tests of game recognition's parts that the older tests (tests.rs) didn't reach.

use super::*;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("xmb-gamesrc-parts-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}
fn put(p: &Path, b: &[u8]) { fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, b).unwrap(); }

#[test]
fn bytes_read_from_shortcuts() {
    let b = [1u8, 2, 3, 4, 5, b'A', b'B', 0, b'C', 0, 0];
    assert_eq!(u16_at(&b, 0), Some(0x0201));
    assert_eq!(u32_at(&b, 1), Some(0x0504_0302));
    assert_eq!((u16_at(&b, 10), u32_at(&b, 8)), (None, None)); // past the end
    assert_eq!(cstr_at(&b, 5), Some("AB".into()));
    assert_eq!(cstr_at(&b, 7), Some(String::new()));
    assert_eq!(cstr_at(&[b'x', b'y'], 0), None); // never ended
    assert_eq!(cstr_at(&b, 99), None);
    let w: Vec<u8> = "Hé".encode_utf16().chain([0]).flat_map(|c| c.to_le_bytes()).collect();
    assert_eq!(wstr_at(&w, 0), Some("Hé".into()));
}

/// A shortcut as older programs write them: ANSI strings, its target in the LinkInfo's base path
/// and suffix, or only in the environment-variable block.
fn ansi_lnk(base: &str, suffix: &str, args: &str, env_target: Option<&str>) -> Vec<u8> {
    let mut b = vec![0u8; 0x4C];
    b[0..4].copy_from_slice(&0x4Cu32.to_le_bytes());
    let mut flags = 0x20u32; // HasArguments (no IsUnicode)
    if !base.is_empty() { flags |= 0x02; } // HasLinkInfo
    b[0x14..0x18].copy_from_slice(&flags.to_le_bytes());
    b[0x38..0x3C].copy_from_slice(&3u32.to_le_bytes()); // icon index
    if !base.is_empty() {
        let hsize = 0x1Cu32;
        let base_off = hsize;
        let suffix_off = base_off + base.len() as u32 + 1;
        let size = suffix_off + suffix.len() as u32 + 1;
        for v in [size, hsize, 1, 0, base_off, 0, suffix_off] { b.extend_from_slice(&v.to_le_bytes()); }
        b.extend_from_slice(base.as_bytes()); b.push(0);
        b.extend_from_slice(suffix.as_bytes()); b.push(0);
    }
    b.extend_from_slice(&(args.len() as u16).to_le_bytes());
    b.extend_from_slice(args.as_bytes());
    if let Some(t) = env_target {
        b.extend_from_slice(&0x314u32.to_le_bytes());
        b.extend_from_slice(&0xA000_0001u32.to_le_bytes());
        let mut ansi = t.as_bytes().to_vec(); ansi.resize(260, 0);
        b.extend_from_slice(&ansi);
        b.extend_from_slice(&[0u8; 520]); // its Unicode copy empty: the ANSI one is read
    }
    b.extend_from_slice(&0u32.to_le_bytes());
    b
}

#[test]
fn ansi_shortcuts_read() {
    let s = parse_lnk(&ansi_lnk("C:\\Games\\Game.exe", "", "-windowed", None)).unwrap();
    assert_eq!(s.target.as_deref(), Some("C:\\Games\\Game.exe"));
    assert_eq!(s.args.as_deref(), Some("-windowed"));
    assert_eq!(s.icon_index, 3);
    let s = parse_lnk(&ansi_lnk("C:\\Games", "Game.exe", "", None)).unwrap();
    assert_eq!(s.target.as_deref(), Some("C:\\Games\\Game.exe"));
    let s = parse_lnk(&ansi_lnk("C:\\Games\\", "Game.exe", "", None)).unwrap();
    assert_eq!(s.target.as_deref(), Some("C:\\Games\\Game.exe"));
    let s = parse_lnk(&ansi_lnk("", "", "", Some("%ProgramFiles%\\X\\x.exe"))).unwrap();
    assert_eq!(s.target.as_deref(), Some("%ProgramFiles%\\X\\x.exe"));
    assert!(parse_lnk(b"not a shortcut at all, but long enough to be read as one........................").is_none());
    assert!(parse_lnk(&[0x4C, 0, 0]).is_none());
}

#[test]
fn blank_pictures() {
    assert!(blank_rgba(&[]));
    assert!(blank_rgba(&[0, 0, 0, 255, 5, 5, 5, 255])); // all black
    assert!(blank_rgba(&[255, 255, 255, 0, 200, 10, 10, 7])); // nothing visible
    assert!(blank_rgba(&[255, 255, 255])); // a cut pixel isn't one
    assert!(!blank_rgba(&[0, 0, 0, 255, 6, 0, 0, 255])); // one pixel a little lit
    assert!(!blank_rgba(&[0, 0, 200, 8]));
    // a blank icon.png is deleted, one that shows something stays, a big file isn't looked at
    let d = tmp("blank");
    let png = |rgba: &[u8], w: u32, h: u32| encode_png(w, h, rgba).unwrap();
    put(&d.join("a/icon.png"), &png(&[0, 0, 0, 255].repeat(16), 4, 4));
    put(&d.join("b/icon.png"), &png(&[0, 0, 0, 255, 255, 0, 0, 255].repeat(8), 4, 4));
    put(&d.join("c/icon.png"), b"not a png");
    for s in ["a", "b", "c", "missing"] { drop_blank_icon(&d.join(s)); }
    assert!(!d.join("a/icon.png").exists() && d.join("b/icon.png").exists() && d.join("c/icon.png").exists());
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn pngs_made() {
    let rgba: Vec<u8> = (0..3 * 2).flat_map(|i| [i as u8 * 40, 0, 255 - i as u8 * 40, 128]).collect();
    let png = encode_png(3, 2, &rgba).unwrap();
    let img = image::load_from_memory(&png).unwrap().to_rgba8();
    assert_eq!((img.width(), img.height()), (3, 2));
    assert_eq!(img.as_raw(), &rgba);
    assert!(encode_png(3, 2, &rgba[..10]).is_none()); // not enough pixels
}

#[test]
fn programs_good_names() {
    for bad in ["Game", "launcher", "UE4Game", "Unity Player", "BootstrapPackagedGame-Win64-Shipping", "Game Bootstrapper",
                "Microsoft® Windows® Operating System", "game.exe", "", "Ren'Py"] {
        assert!(!good_name(bad), "{bad}");
    }
    for good in ["Hollow Knight", "Portal 2", "DOOM Eternal", "Gamer's Quest"] {
        assert!(good_name(good), "{good}");
    }
}

#[test]
fn only_what_the_app_made() {
    let d = tmp("appfiles");
    assert!(only_app_files(&d)); // empty
    for f in ["game.json", "icon.png", "background.jpg", "preview.mp4", "music.flac", "Game.xmbl", "unused", ".download", "ICON.PNG"] {
        put(&d.join(f), b"x");
    }
    assert!(only_app_files(&d));
    put(&d.join("save.dat"), b"x");
    assert!(!only_app_files(&d));
    fs::remove_file(d.join("save.dat")).unwrap();
    fs::create_dir_all(d.join("Saves")).unwrap();
    assert!(!only_app_files(&d));
    assert!(only_app_files(&d.join("missing")));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn ps3_games_put_in_by_hand() {
    let d = tmp("ps3hand");
    let (games, rec_file) = (d.join("Games"), d.join("game_sources.json"));
    let sfo = |t: &str, id: &str| crate::ps3::tests::sfo(&[("TITLE", t), ("TITLE_ID", id), ("CATEGORY", "DG"), ("APP_VER", "01.02")]);
    let icon = encode_png(2, 2, &[255u8; 16]).unwrap();
    // a disc copy put straight in, one inside a folder of its own, one already named, game data
    put(&games.join("Disc A/PS3_GAME/PARAM.SFO"), &sfo("Disc  A", "BLUS00001"));
    put(&games.join("Disc A/PS3_GAME/USRDIR/EBOOT.BIN"), b"SCE");
    put(&games.join("Disc A/PS3_GAME/ICON0.PNG"), &icon);
    put(&games.join("Mine/Disc B/PS3_GAME/PARAM.SFO"), &sfo("Disc B", "BLES00002"));
    put(&games.join("Mine/Disc B/PS3_GAME/USRDIR/EBOOT.BIN"), b"SCE");
    put(&games.join("Named/PS3_GAME/PARAM.SFO"), &sfo("Official", "BCUS00003"));
    put(&games.join("Named/PS3_GAME/USRDIR/EBOOT.BIN"), b"SCE");
    put(&games.join("Named/game.json"), br#"{"title":"My Own Name"}"#);
    put(&games.join("Update/PARAM.SFO"), &crate::ps3::tests::sfo(&[("TITLE", "Patch"), ("TITLE_ID", "BLUS00001"), ("CATEGORY", "GD")]));
    put(&games.join("Update/USRDIR/EBOOT.BIN"), b"SCE");
    put(&games.join("loose.txt"), b"x");

    // no RPCS3 found yet: their details and pictures, nothing to start them with
    fill_ps3_folders(&games, &rec_file, None);
    let meta = |p: &str| -> serde_json::Value { serde_json::from_str(&fs::read_to_string(games.join(p).join("game.json")).unwrap()).unwrap() };
    let a = meta("Disc A");
    assert_eq!((a["title"].as_str(), a["version"].as_str(), a["console"].as_str(), a["titleId"].as_str()),
        (Some("Disc A"), Some("1.02"), Some("PS3"), Some("BLUS00001")));
    assert!(a.get("launch").is_none());
    assert!(games.join("Disc A/icon.png").is_file());
    assert_eq!(meta("Mine/Disc B")["titleId"], "BLES00002");
    assert_eq!(meta("Named")["title"], "My Own Name"); // what's there stays
    assert!(meta("Named").get("titleId").is_none());
    assert!(!games.join("Update/game.json").exists());

    // RPCS3 found: each one started by it (its shortcut), the title kept
    put(&d.join("RPCS3/rpcs3.exe"), b"MZ");
    let rec = Record { rpcs3: d.join("RPCS3/rpcs3.exe").display().to_string(), ..Default::default() };
    save_record(&rec_file, &rec);
    fill_ps3_folders(&games, &rec_file, None);
    for (p, title) in [("Disc A", "Disc A"), ("Mine/Disc B", "Disc B"), ("Named", "My Own Name")] {
        let m = meta(p);
        let launch = m["launch"].as_str().unwrap().to_string();
        assert_eq!(launch, format!("{title}.lnk"), "{p}");
        let lnk = parse_lnk(&fs::read(games.join(p).join(&launch)).unwrap()).unwrap();
        assert!(lnk.target.unwrap().ends_with("rpcs3.exe"), "{p}");
        assert!(lnk.args.unwrap().contains("EBOOT.BIN"), "{p}");
        assert!(m["ps3Key"].as_str().map(|k| !k.is_empty()).unwrap_or(false), "{p}");
    }
    assert!(games.join("Disc A/icon.ico").is_file()); // the shortcut's icon from ICON0.PNG
    // once set, a launch isn't made again
    let before = fs::read_to_string(games.join("Disc A/game.json")).unwrap();
    fill_ps3_folders(&games, &rec_file, None);
    assert_eq!(fs::read_to_string(games.join("Disc A/game.json")).unwrap(), before);
    // an RPCS3 that's gone isn't used
    fs::remove_file(d.join("RPCS3/rpcs3.exe")).unwrap();
    fs::remove_file(games.join("Mine/Disc B/game.json")).unwrap();
    fill_ps3_folders(&games, &rec_file, None);
    assert!(meta("Mine/Disc B").get("launch").is_none());
    fill_ps3_folders(&d.join("nothing here"), &rec_file, None);
    let _ = fs::remove_dir_all(&d);
}
