// a folder of files (paths relative to `root`; "dir/" for an empty folder)
fn tree(root: &std::path::Path, files: &[&str]) {
    let _ = fs::remove_dir_all(root);
    fs::create_dir_all(root).unwrap();
    for f in files {
        let p = root.join(f.trim_end_matches('/'));
        if f.ends_with('/') { fs::create_dir_all(&p).unwrap(); continue; }
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, b"x").unwrap();
    }
}
fn names(root: &std::path::Path, dirs: Vec<PathBuf>) -> Vec<String> {
    let mut v: Vec<String> = dirs.iter().map(|d| if d == root { ".".to_string() } else { d.strip_prefix(root).unwrap().display().to_string() }).collect();
    v.sort(); v
}
// A PS3 game's path kept once with "\\" and once with "/" (two scans of the same RPCS3,
// from the folder above it and from its own): the same game, never added twice
#[test]
fn program_icons_are_centred() {
    // (a 32 px icon drawn in its lower right: moved to its middle, the picture as big)
    let mut im = image::RgbaImage::new(32, 32);
    for y in 20..30 { for x in 18..30 { im.put_pixel(x, y, image::Rgba([200, 30, 30, 255])); } }
    let mut b = std::io::Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(im).write_to(&mut b, image::ImageFormat::Png).unwrap();
    let out = image::load_from_memory(&center_png(b.into_inner())).unwrap().to_rgba8();
    assert_eq!(out.dimensions(), (32, 32));
    let (mut x0, mut y0, mut x1, mut y1) = (99, 99, 0, 0);
    for (x, y, p) in out.enumerate_pixels() { if p[3] > 8 { x0 = x0.min(x); y0 = y0.min(y); x1 = x1.max(x); y1 = y1.max(y); } }
    assert_eq!((x0, y0, x1, y1), (10, 11, 21, 20));
    // (already in the middle, or nothing drawn: as it was)
    let mut c = image::RgbaImage::new(8, 8); c.put_pixel(3, 3, image::Rgba([1, 2, 3, 255])); c.put_pixel(4, 4, image::Rgba([1, 2, 3, 255]));
    let mut cb = std::io::Cursor::new(Vec::new()); image::DynamicImage::ImageRgba8(c).write_to(&mut cb, image::ImageFormat::Png).unwrap();
    let cb = cb.into_inner(); assert_eq!(center_png(cb.clone()), cb);
    assert_eq!(center_png(b"not a picture".to_vec()), b"not a picture".to_vec());
}
#[test]
fn the_same_path_written_two_ways() {
    let a = r"G:\Small Drive\Games\Little Big Planet 2\dev_hdd0\game\NPUB31615\USRDIR\EBOOT.BIN";
    let b = "G:/Small Drive/Games/Little Big Planet 2/dev_hdd0/game/NPUB31615\\USRDIR\\EBOOT.BIN";
    assert_eq!(path_key(a), path_key(b));
    assert_eq!(path_key(r"G:\Games\"), path_key("g:/games"));
    assert_ne!(path_key(a), path_key(r"G:\Small Drive\Games\Uncharted 3\dev_hdd0\game\NPUB31615\USRDIR\EBOOT.BIN"));
    assert!(inside(a, &path_key("G:/Small Drive/Games/Little Big Planet 2")));
}
// A source folder added again: its games whose folders are gone are made again (the
// folder removed while a search was running had left them listed); others stay as they are
#[test]
fn a_source_added_again_brings_its_games_back() {
    let root = std::env::temp_dir().join(format!("maxmb_srcadd_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let games = root.join("Games"); fs::create_dir_all(games.join("Kept")).unwrap();
    let file = root.join("game_sources.json");
    let e = |exe: &str, folder: &Path, source: &str| Entry { exe: exe.into(), folder: folder.display().to_string(), title: "t".into(), source: source.into() };
    let rec = Record { entries: vec![
        e(r"G:\Games\A\a.exe", &games.join("Gone A"), r"G:\Games"),
        e("G:/Games/LBP2/dev_hdd0/game/NPUB31615\\USRDIR\\EBOOT.BIN", &games.join("Gone Jetpack"), r"G:\Games"),
        e(r"G:\Games\B\b.exe", &games.join("Kept"), r"G:\Games"),
        e(r"D:\Other\c.exe", &games.join("Gone C"), r"D:\Other"),
    ], rpcs3: String::new(), ..Default::default() };
    save_record(&file, &rec);
    // (the folder inside the source: only its own game)
    assert_eq!(source_added(&file, r"G:\Games\LBP2"), 1);
    assert_eq!(load_record(&file).entries.len(), 3);
    // (the source itself: its games whose folders are gone; the kept one and the other source's stay)
    assert_eq!(source_added(&file, "g:/games/"), 1);
    let left: Vec<String> = load_record(&file).entries.iter().map(|e| e.exe.clone()).collect();
    assert_eq!(left, vec![r"G:\Games\B\b.exe".to_string(), r"D:\Other\c.exe".to_string()]);
    let _ = fs::remove_dir_all(&root);
}
// A game's listed folder written another way than the folder found: the folder is never taken
// for a second copy of itself (deleted)
#[test]
fn repair_never_deletes_the_listed_folder() {
    let root = std::env::temp_dir().join(format!("maxmb_repair_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let games = root.join("Games"); let d = games.join("Game One"); fs::create_dir_all(&d).unwrap();
    let exe = root.join("src").join("one.exe"); fs::create_dir_all(exe.parent().unwrap()).unwrap(); fs::write(&exe, b"MZ").unwrap();
    fs::write(d.join("game.json"), serde_json::json!({ "title": "Game One", "sourceExe": exe.display().to_string() }).to_string()).unwrap();
    let listed = format!("{}/", d.display().to_string().to_uppercase());
    let mut rec = Record { entries: vec![Entry { exe: exe.display().to_string(), folder: listed, title: "Game One".into(), source: String::new() }], rpcs3: String::new(), ..Default::default() };
    repair(&games, &mut rec);
    assert!(d.join("game.json").is_file(), "the game's folder is still there");
    let _ = fs::remove_dir_all(&root);
}
#[test]
fn folders_of_games_with_programs_loose_in_them() {
    let base = std::env::temp_dir().join(format!("xmb_gdirs_{}", std::process::id()));
    let case = |name: &str, files: &[&str], want: &[&str]| {
        let r = base.join(name);
        tree(&r, files);
        let got = names(&r, game_dirs(&r));
        let mut want: Vec<String> = want.iter().map(|s| s.to_string()).collect(); want.sort();
        assert_eq!(got, want, "case {name}");
    };
    // ---- folders of games
    case("games_plain", &["Hades/Hades.exe", "Celeste/Celeste.exe", "Hollow Knight/hollow_knight.exe"], &["Celeste", "Hades", "Hollow Knight"]);
    case("games_setup", &["setup.exe", "Hades/Hades.exe", "Celeste/Celeste.exe", "Hollow Knight/hollow_knight.exe"], &["Celeste", "Hades", "Hollow Knight"]);
    case("games_installer_named", &["Setup_GameX_v1.2.exe", "Hades/Hades.exe", "Celeste/Celeste.exe"], &["Celeste", "Hades"]);
    case("games_stray_tool", &["DS4Windows.exe", "Hades/Hades.exe", "Celeste/Celeste.exe", "Hollow Knight/hollow_knight.exe"], &["Celeste", "Hades", "Hollow Knight"]);
    case("games_stray_tool_dll", &["SomeTool.exe", "SomeTool.dll", "Hades/Hades.exe", "Celeste/Celeste.exe"], &["Celeste", "Hades"]);
    case("games_deep", &["readme.txt", "Witcher 3/bin/x64/witcher3.exe", "Witcher 3/content/x.bundle", "Doom/DOOMEternalx64vk.exe"], &["Doom", "Witcher 3"]);
    case("games_one_with_installer", &["setup.exe", "Hades/Hades.exe"], &["Hades"]);
    case("games_and_empty", &["Hades/Hades.exe", "Celeste/Celeste.exe", "Notes/"], &["Celeste", "Hades", "Notes"]);
    // ---- one game's own folder
    case("one_plain", &["Hades.exe", "Content/x.pak", "unins000.exe"], &["."]);
    case("one_bin_uninstaller", &["unins000.exe", "unins000.dat", "bin/x64/game.exe", "DLC/ep1/x.pak", "Movies2/"], &["."]);
    case("one_uninstaller_only", &["unins000.exe", "goggame-1.ico", "DOSBOX/dosbox.exe", "cloud_saves/"], &["."]);
    case("one_unreal", &["Game.exe", "Engine/Binaries/ThirdParty/x.exe", "MyGame/Binaries/Win64/MyGame-Win64-Shipping.exe", "MyGame/Content/Paks/a.pak"], &["."]);
    case("one_helpers", &["Game.exe", "CrashReporter/CrashReporter.exe", "Redist/vc_redist.x64.exe", "Editor/Editor.exe", "Benchmark/benchmark.exe"], &["."]);
    case("one_inner_only", &["Launcher/Launcher.exe", "Game/Game.exe"], &["."]);
    case("one_data", &["Skyrim.exe", "Data/Skyrim.esm", "Mods/"], &["."]);
    case("one_valve", &["hl2.exe", "bin/vbsp.exe", "bin/vrad.exe", "hl2/x.vpk", "platform/x.vpk"], &["."]);
    case("one_inside_with_files", &["Binaries/Win64/x.exe", "game.pak"], &["."]);
    // ---- a Steam library still gives its games
    case("steam_lib", &["steamapps/common/Hades/Hades.exe", "steamapps/common/Celeste/Celeste.exe", "steamapps/common/Steamworks Shared/_CommonRedist/vcredist.exe"], &["steamapps/common/Celeste", "steamapps/common/Hades"]);
    let _ = fs::remove_dir_all(&base);
}
#[test]
fn folder_of_games_with_an_installer_end_to_end() {
    let root = std::env::temp_dir().join(format!("xmb_gdirs_e2e_{}", std::process::id()));
    let src = root.join("My Games");
    tree(&src, &["setup.exe", "DS4Windows.exe", "Hades/Hades.exe", "Hades/unins000.exe", "Celeste/Celeste.exe", "Celeste/Content/x.xnb",
        "Hollow Knight/hollow_knight.exe", "Hollow Knight/UnityCrashHandler64.exe"]);
    let games = root.join("Games"); fs::create_dir_all(&games).unwrap();
    let s = vec![src.display().to_string()];
    let made = sync_modes(&s, &[], &games, &root.join("rec.json"), None, &|_, _| {});
    let mut got: Vec<(String, String)> = made.iter().map(|d| {
        let j = gj(d);
        // (the launch is the app's own link to the game's program)
        let l = d.join(j["launch"].as_str().unwrap_or(""));
        let t = crate::medialib::read_link(&l).map(|p| p.display().to_string()).unwrap_or_default();
        (j["title"].as_str().unwrap_or("").to_string(), t)
    }).collect();
    got.sort();
    assert_eq!(got.len(), 3, "{got:?}");
    assert_eq!(got[0].0, "Celeste"); assert!(got[0].1.ends_with("Celeste.exe"), "{got:?}");
    assert_eq!(got[1].0, "Hades"); assert!(got[1].1.ends_with("Hades.exe"), "{got:?}");
    assert_eq!(got[2].0, "Hollow Knight"); assert!(got[2].1.ends_with("hollow_knight.exe"), "{got:?}");
    // (read again: nothing new)
    assert!(sync_modes(&s, &[], &games, &root.join("rec.json"), None, &|_, _| {}).is_empty());
    let _ = fs::remove_dir_all(&root);
}
#[test]
fn launchers_games_start_through_them() {
    let root = std::env::temp_dir().join("xmb_gsrc_stores");
    let _ = fs::remove_dir_all(&root);
    let (src, games, rec) = (root.join("Games src"), root.join("Games"), root.join("rec.json"));
    for d in ["Fortnite/.egstore", "Fortnite/FortniteGame/Binaries/Win64", "Quake/DOSBOX", "Amz/bin", "Overwatch/_retail_", "Battle.net", "Plain"] { fs::create_dir_all(src.join(d)).unwrap(); }
    fs::create_dir_all(&games).unwrap();
    fs::write(src.join("Fortnite/FortniteGame/Binaries/Win64/FortniteClient-Win64-Shipping.exe"), b"x").unwrap();
    fs::write(src.join("Fortnite/.egstore/ABC.mancpn"), r#"{"FormatVersion":0,"AppName":"Fortnite","CatalogItemId":"4fe7","CatalogNamespace":"fn"}"#).unwrap();
    fs::write(src.join("Quake/DOSBOX/dosbox.exe"), b"x").unwrap();
    fs::write(src.join("Quake/goggame-1.info"), "\u{feff}{\"gameId\":\"1\",\"name\":\"Quake\",\"playTasks\":[{\"isPrimary\":true,\"type\":\"FileTask\",\"path\":\"DOSBOX\\\\dosbox.exe\",\"arguments\":\"-conf \\\"..\\\\q.conf\\\" -noconsole\"}]}").unwrap();
    fs::write(src.join("Amz/bin/game.exe"), b"x").unwrap();
    fs::write(src.join("Amz/fuel.json"), r#"{"Main":{"Command":"bin/game.exe","Args":["-amazon"]}}"#).unwrap();
    fs::write(src.join("Overwatch/_retail_/Overwatch.exe"), b"x").unwrap();
    fs::write(src.join("Overwatch/.build.info"), b"x").unwrap();
    fs::write(src.join("Battle.net/Battle.net.exe"), b"x").unwrap();
    fs::write(src.join("Plain/Plain.exe"), b"x").unwrap();
    let made = sync(&[src.display().to_string()], &games, &rec, None, &|_, _| {});
    let j = |d: &Path| -> serde_json::Value { serde_json::from_str(&fs::read_to_string(d.join("game.json")).unwrap()).unwrap() };
    let by = |store: &str| made.iter().map(|d| j(d)).find(|v| v["store"] == store).unwrap_or_else(|| panic!("{store}"));
    assert_eq!(by("Epic Games")["launch"], "com.epicgames.launcher://apps/fn%3A4fe7%3AFortnite?action=launch&silent=true");
    let gog = by("GOG");
    assert_eq!(gog["title"], "Quake");
    assert_eq!(gog["args"], serde_json::json!(["-conf", "..\\q.conf", "-noconsole"]));
    assert_eq!(by("Amazon Games")["args"], serde_json::json!(["-amazon"]));
    assert_eq!(by("Battle.net")["args"], serde_json::json!(["--exec=launch Pro"]));
    assert!(made.iter().any(|d| j(d)["title"] == "Plain" && j(d).get("store").is_none()));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn steam_games_start_through_steam() {
    let root = std::env::temp_dir().join("xmb_gsrc_steam");
    let _ = fs::remove_dir_all(&root);
    let lib = root.join("SteamLibrary");
    let (games, rec) = (root.join("Games"), root.join("rec.json"));
    fs::create_dir_all(lib.join("steamapps/common/Hades")).unwrap();
    fs::create_dir_all(lib.join("steamapps/common/Steamworks Shared")).unwrap();
    fs::create_dir_all(lib.join("steamapps/common/Loose Game")).unwrap();
    fs::create_dir_all(&games).unwrap();
    fs::write(lib.join("steamapps/common/Hades/Hades.exe"), b"x").unwrap();
    fs::write(lib.join("steamapps/common/Loose Game/Loose.exe"), b"x").unwrap();
    fs::write(lib.join("steamapps/appmanifest_1145360.acf"), "\"AppState\"\n{\n\t\"appid\"\t\t\"1145360\"\n\t\"name\"\t\t\"Hades\"\n\t\"installdir\"\t\t\"Hades\"\n\t\"InstalledDepots\"\n\t{\n\t}\n}\n").unwrap();
    // (the library's root added: its games are found in steamapps\common)
    let made = sync(&[lib.display().to_string()], &games, &rec, None, &|_, _| {});
    assert_eq!(made.len(), 2);
    let j = |d: &Path| -> serde_json::Value { serde_json::from_str(&fs::read_to_string(d.join("game.json")).unwrap()).unwrap() };
    let hades = made.iter().find(|d| j(d)["title"] == "Hades").unwrap();
    assert_eq!(j(hades)["launch"], "steam://rungameid/1145360");
    // (no manifest: started from its exe, as before)
    let other = made.iter().find(|d| *d != hades).unwrap();
    assert!(j(other)["launch"].as_str().unwrap().ends_with(".xmbl"));
    // made again: not twice
    assert_eq!(sync(&[lib.display().to_string()], &games, &rec, None, &|_, _| {}).len(), 0);
    // a Steam game made by an older version (a shortcut to its exe) is started through Steam
    fs::remove_dir_all(hades).unwrap();
    let mut r = load_record(&rec);
    r.entries.retain(|e| !e.exe.ends_with("Hades.exe"));
    save_record(&rec, &r);
    let d = games.join("Old Hades"); fs::create_dir_all(&d).unwrap();
    let exe = lib.join("steamapps/common/Hades/Hades.exe");
    crate::medialib::write_link(&d.join("Hades.xmbl"), &exe).unwrap();
    fs::write(d.join("game.json"), r#"{"title":"Hades","launch":"Hades.xmbl"}"#).unwrap();
    let mut r = load_record(&rec);
    r.entries.push(Entry { exe: exe.display().to_string(), folder: d.display().to_string(), title: "Hades".into(), source: lib.display().to_string() });
    save_record(&rec, &r);
    sync(&[lib.display().to_string()], &games, &rec, None, &|_, _| {});
    assert_eq!(j(&d)["launch"], "steam://rungameid/1145360");
    assert!(!d.join("Hades.xmbl").exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn separate_apps_are_each_their_own_entry() {
    let root = std::env::temp_dir().join("xmb_gsrc_apps");
    let _ = fs::remove_dir_all(&root);
    let (src, games) = (root.join("Downloads"), root.join("Games"));
    fs::create_dir_all(src.join("Some Game")).unwrap(); fs::create_dir_all(&games).unwrap();
    for f in ["Tool.exe", "Other App.exe", "Site.url", "Thing.lnk", "setup.exe", "notes.txt", "Some Game/Game.exe"] { fs::write(src.join(f), b"x").unwrap(); }
    let rec = root.join("rec.json");
    let s = vec![src.display().to_string()];
    // Games in Folders: the folder is one game
    assert_eq!(sync_modes(&s, &[], &games, &rec, None, &|_, _| {}).len(), 1);
    assert_eq!(remove_source(&rec, &games, &s[0]), 1);
    // Separate Apps: each program, shortcut and web shortcut (not the installer)
    let made = sync_modes(&s, &s, &games, &rec, None, &|_, _| {});
    assert_eq!(made.len(), 4);
    assert_eq!(sync_modes(&s, &s, &games, &rec, None, &|_, _| {}).len(), 0);
    let _ = fs::remove_dir_all(&root);
}

use super::*;

fn acf(dir: &Path, id: &str, name: &str, installdir: &str) {
    fs::write(dir.join(format!("appmanifest_{id}.acf")), format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"{id}\"\n\t\"name\"\t\t\"{name}\"\n\t\"installdir\"\t\t\"{installdir}\"\n}}\n")).unwrap();
}
fn gj(d: &Path) -> serde_json::Value { serde_json::from_str(&fs::read_to_string(d.join("game.json")).unwrap()).unwrap() }
fn by_title<'a>(made: &'a [PathBuf], t: &str) -> &'a PathBuf { made.iter().find(|d| gj(d)["title"] == t).unwrap_or_else(|| panic!("no game {t}: {:?}", made.iter().map(|d| gj(d)["title"].clone()).collect::<Vec<_>>())) }

// Steam, every way it can be added, and local games put in Steam's folders
#[test]
fn steam_edge_cases() {
    let root = std::env::temp_dir().join(format!("xmb_steam_edges_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let steam = root.join("Steam");
    let sa = steam.join("steamapps");
    let c = sa.join("common");
    for d in ["Hades", "My Local Game/Binaries/Win64", "My Local Game/Content", "Hades (copy)", "Steamworks Shared/_CommonRedist", "ゲーム", "Removed Game Leftovers"] {
        fs::create_dir_all(c.join(d)).unwrap();
    }
    fs::write(c.join("Hades/Hades.exe"), b"x").unwrap();
    fs::write(c.join("Hades (copy)/Hades.exe"), b"x").unwrap();
    fs::write(c.join("My Local Game/Binaries/Win64/MyLocalGame.exe"), b"x").unwrap();
    fs::write(c.join("ゲーム/game.exe"), b"x").unwrap();
    fs::write(c.join("Steamworks Shared/_CommonRedist/vcredist.exe"), b"x").unwrap();
    acf(&sa, "1145360", "Hades", "hades");          // (installdir in another case)
    acf(&sa, "777", "ゲーム", "ゲーム");
    acf(&sa, "999", "Uninstalled", "Not Here");      // (a manifest without its folder)
    let check = |source: &Path, expect: &[(&str, Option<&str>)], tag: &str| {
        let (games, rec) = (root.join(format!("Games_{tag}")), root.join(format!("rec_{tag}.json")));
        let _ = fs::remove_dir_all(&games); fs::create_dir_all(&games).unwrap(); let _ = fs::remove_file(&rec);
        let made = sync(&[source.display().to_string()], &games, &rec, None, &|_, _| {});
        assert_eq!(made.len(), expect.len(), "{tag}: {:?}", made.iter().map(|d| gj(d)["title"].clone()).collect::<Vec<_>>());
        for (t, url) in expect {
            let g = gj(by_title(&made, t));
            match url {
                Some(u) => { assert_eq!(g["launch"], *u, "{tag} {t}"); assert_eq!(g["store"], "Steam"); }
                None => { assert!(g["launch"].as_str().unwrap().ends_with(".xmbl"), "{tag} {t}: {}", g["launch"]); assert!(g.get("store").is_none()); }
            }
        }
    };
    let all: &[(&str, Option<&str>)] = &[("Hades", Some("steam://rungameid/1145360")), ("Hades (copy)", None), ("My Local Game", None), ("ゲーム", Some("steam://rungameid/777"))];
    // Steam's own folder, its steamapps folder, its common folder: the same games
    check(&steam, all, "steam");
    check(&sa, all, "steamapps");
    check(&c, all, "common");
    // one game's folder added on its own: still Steam's
    check(&c.join("Hades"), &[("Hades", Some("steam://rungameid/1145360"))], "one");
    // a local game added on its own from Steam's folder: from its program
    check(&c.join("My Local Game"), &[("My Local Game", None)], "local");
    // the folder Steam is in (a drive, a "Games" folder): Steam's games, not one game called "Steam"
    check(&root, all, "parent");
    // the same games through two source folders: each once
    let (games, rec) = (root.join("Games_two"), root.join("rec_two.json"));
    fs::create_dir_all(&games).unwrap();
    let made = sync(&[steam.display().to_string(), c.display().to_string()], &games, &rec, None, &|_, _| {});
    assert_eq!(made.len(), 4);
    let _ = fs::remove_dir_all(&root);
}

// launchers' details missing, broken or pointing nowhere: the game still starts from its program
#[test]
fn launcher_edge_cases() {
    let root = std::env::temp_dir().join(format!("xmb_store_edges_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let src = root.join("Games src");
    for d in ["BadEpic/.egstore", "GogMissing", "GogUrl", "GogNoPrimary/bin", "AmzBroken", "NoBnet", "SteamAndGog", "EpicInSteam"] { fs::create_dir_all(src.join(d)).unwrap(); }
    for f in ["BadEpic/BadEpic.exe", "GogMissing/GogMissing.exe", "GogUrl/GogUrl.exe", "GogNoPrimary/GogNoPrimary.exe", "GogNoPrimary/bin/real.exe", "AmzBroken/AmzBroken.exe", "NoBnet/Wow.exe", "SteamAndGog/SteamAndGog.exe"] {
        fs::write(src.join(f), b"x").unwrap();
    }
    fs::write(src.join("BadEpic/.egstore/X.mancpn"), "{not json").unwrap();
    fs::write(src.join("GogMissing/goggame-2.info"), r#"{"gameId":"2","name":"Gog Missing","playTasks":[{"isPrimary":true,"type":"FileTask","path":"nothere.exe"}]}"#).unwrap();
    fs::write(src.join("GogUrl/goggame-3.info"), r#"{"gameId":"3","name":"Gog Url","playTasks":[{"isPrimary":true,"type":"URLTask","link":"goggalaxy://openGameView/3"}]}"#).unwrap();
    fs::write(src.join("GogNoPrimary/goggame-4.info"), r#"{"gameId":"4","name":"Gog Plain","playTasks":[{"type":"FileTask","path":"bin\\real.exe","arguments":""}]}"#).unwrap();
    fs::write(src.join("AmzBroken/fuel.json"), r#"{"Main":{"Command":"missing.exe"}}"#).unwrap();
    fs::write(src.join("NoBnet/.build.info"), b"x").unwrap();
    let games = root.join("Games"); fs::create_dir_all(&games).unwrap();
    let made = sync(&[src.display().to_string()], &games, &root.join("rec.json"), None, &|_, _| {});
    let titles: Vec<_> = made.iter().map(|d| gj(d)["title"].clone()).collect();
    let g = |t: &str| gj(by_title(&made, t));
    assert!(g("BadEpic").get("store").is_none(), "{titles:?}");
    assert!(g("GogMissing").get("store").is_none());
    assert_eq!(g("Gog Url")["launch"], "goggalaxy://openGameView/3");
    let plain = g("Gog Plain");
    assert_eq!(plain["store"], "GOG");
    assert!(plain.get("args").is_none());
    assert!(g("AmzBroken").get("store").is_none());
    // (Battle.net not installed: the game's program)
    if std::env::var("ProgramFiles(x86)").is_err() { assert!(g("NoBnet").get("store").is_none()); }
    let _ = fs::remove_dir_all(&root);
}

// Separate Apps: Steam's own shortcuts and programs, nothing inside folders
#[test]
fn separate_apps_edge_cases() {
    let root = std::env::temp_dir().join(format!("xmb_apps_edges_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let src = root.join("Desktop");
    fs::create_dir_all(src.join("Folder Game")).unwrap();
    fs::write(src.join("Hades.url"), "[InternetShortcut]\nURL=steam://rungameid/1145360\n").unwrap();
    fs::write(src.join("Game Setup.exe"), b"x").unwrap();
    fs::write(src.join("uninstall.exe"), b"x").unwrap();
    fs::write(src.join("Folder Game/Folder Game.exe"), b"x").unwrap();
    fs::write(src.join("readme.txt"), b"x").unwrap();
    let files = app_files(&src);
    assert_eq!(files.len(), 1, "{files:?}");
    let games = root.join("Games"); fs::create_dir_all(&games).unwrap();
    let s = vec![src.display().to_string()];
    let made = sync_modes(&s, &s, &games, &root.join("rec.json"), None, &|_, _| {});
    assert_eq!(made.len(), 1);
    assert_eq!(gj(&made[0])["title"], "Hades");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn titles_lose_install_words() {
    assert_eq!(clean_title("Hades Launcher"), "Hades");
    assert_eq!(clean_title("Portal 2 - Shortcut"), "Portal 2");
    assert_eq!(clean_title("Doom (DX12)"), "Doom");
    assert_eq!(clean_title("Hollow_Knight"), "Hollow Knight");
    assert_eq!(clean_title("SteamWorld Dig"), "SteamWorld Dig");
    assert_eq!(clean_title("Launcher"), "Launcher");
    assert_eq!(clean_title("Witcher3 Executable"), "Witcher3");
    assert_eq!(clean_title("The Witcher 3 Manager"), "The Witcher 3");
    assert_eq!(clean_title("Football Manager"), "Football Manager");
    assert_eq!(clean_title("Football Manager 2024"), "Football Manager 2024");
    assert_eq!(clean_title("Untitled Goose Game"), "Untitled Goose Game");
    assert_eq!(clean_title("My Local Game"), "My Local Game");
}
#[test]
fn one_game_folder_is_one_game() {
    let root = std::env::temp_dir().join(format!("xmb_gd_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    // a game whose exe is inside Binaries\Win64, with Content next to it
    let g = root.join("MyGame");
    fs::create_dir_all(g.join("Binaries").join("Win64")).unwrap();
    fs::create_dir_all(g.join("Content")).unwrap();
    fs::write(g.join("Binaries").join("Win64").join("MyGame.exe"), b"x").unwrap();
    assert_eq!(game_dirs(&g), vec![g.clone()]);
    // a library: one folder per game
    let lib = root.join("common");
    fs::create_dir_all(lib.join("A")).unwrap(); fs::create_dir_all(lib.join("B")).unwrap();
    assert_eq!(game_dirs(&lib).len(), 2);
    let _ = fs::remove_dir_all(&root);
}
#[test]
fn url_file_icon() {
    let i = parse_url_file("[InternetShortcut]\nURL=steam://rungameid/1\nIconIndex=0\nIconFile=C:\\Steam\\steam\\games\\abc.ico\n");
    assert_eq!(i.icon_file.as_deref(), Some("C:\\Steam\\steam\\games\\abc.ico"));
    assert_eq!(i.target.as_deref(), Some("steam://rungameid/1"));
}

/// Looking only where something changed (Sort By, Group Content): a new game folder, a game
/// installed into an RPCS3 found before, a disc image put loose in a source -- found; folders
/// that hold the same as before aren't searched again; the library's games read again only
/// where their folder changed.
#[test]
fn only_the_folders_that_changed_are_looked_through() {
    let _l = crate::ps3::ISO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("xmb_changed_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    crate::ps3::set_iso_cache(root.join("cache"));
    let (src, games) = (root.join("Src"), root.join("Games"));
    fs::create_dir_all(src.join("Alpha")).unwrap(); fs::create_dir_all(&games).unwrap();
    fs::write(src.join("Alpha").join("Alpha.exe"), b"MZ").unwrap();
    // an RPCS3 install in the source, with no games yet
    let rp = src.join("RPCS3");
    fs::create_dir_all(rp.join("dev_hdd0").join("game")).unwrap();
    fs::write(rp.join("rpcs3.exe"), b"MZ").unwrap();
    let rec = root.join("rec.json");
    let srcs = vec![src.display().to_string()];
    // (Alpha, and the RPCS3 folder itself as a program, as always)
    let first = sync_modes_ex(&srcs, &[], &games, &rec, None, &|_, _| {}, false);
    assert_eq!(first.len(), 2, "{first:?}");
    // nothing changed: nothing looked through, nothing new (a folder that changed without its
    // listing changing -- a file written over with the same size and date -- isn't seen: by design)
    assert!(sync_modes_ex(&srcs, &[], &games, &rec, None, &|_, _| {}, true).is_empty());
    // a new game folder; a game installed into the RPCS3 (only its dev_hdd0\game changes)
    fs::create_dir_all(src.join("Beta")).unwrap();
    fs::write(src.join("Beta").join("Beta.exe"), b"MZ").unwrap();
    let g = rp.join("dev_hdd0").join("game").join("NPUB30002");
    fs::create_dir_all(g.join("USRDIR")).unwrap();
    fs::write(g.join("PARAM.SFO"), crate::ps3::tests::sfo(&[("TITLE", "Installed"), ("TITLE_ID", "NPUB30002"), ("CATEGORY", "HG")])).unwrap();
    fs::write(g.join("USRDIR").join("EBOOT.BIN"), b"x").unwrap();
    let made = sync_modes_ex(&srcs, &[], &games, &rec, None, &|_, _| {}, true);
    let mut t: Vec<String> = made.iter().map(|d| gj(d)["title"].as_str().unwrap().to_string()).collect();
    t.sort();
    assert_eq!(t, vec!["Beta", "Installed"]);
    // a disc image put loose in the source
    fs::write(src.join("Disc.iso"), crate::iso::tests::make_iso(&[("PS3_GAME/PARAM.SFO", &crate::ps3::tests::sfo(&[("TITLE", "Disc"), ("TITLE_ID", "BLUS30443"), ("CATEGORY", "DG")]))])).unwrap();
    let made = sync_modes_ex(&srcs, &[], &games, &rec, None, &|_, _| {}, true);
    assert_eq!(made.iter().map(|d| gj(d)["title"].as_str().unwrap().to_string()).collect::<Vec<_>>(), vec!["Disc"]);
    // the library: read once; then only the folders that changed
    let paths = vec![games.display().to_string()];
    let all = crate::library::scan_ex(&paths, None, false);
    assert_eq!(all.len(), 5);
    let beta = all.iter().find(|g| g.title == "Beta").unwrap().folder.clone();
    let mut m = gj(Path::new(&beta)); m["title"] = "Beta Renamed".into();
    std::thread::sleep(std::time::Duration::from_millis(20));
    fs::write(Path::new(&beta).join("game.json"), serde_json::to_string(&m).unwrap()).unwrap();
    fs::remove_dir_all(by_title(&made, "Disc")).unwrap();
    let again = crate::library::scan_ex(&paths, None, true);
    let mut t: Vec<String> = again.iter().map(|g| g.title.clone()).collect();
    t.sort();
    assert_eq!(t, vec!["Alpha", "Beta Renamed", "Installed", "RPCS3"]);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn emulators_shortcuts_are_ps1_ps2_and_psp_games() {
    let _l = crate::ps3::ISO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("xmb_emu_sync_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    crate::ps3::set_iso_cache(root.join("cache"));
    let (src, apps, games, emus) = (root.join("Shortcuts"), root.join("Apps"), root.join("Games"), root.join("Emus"));
    for d in [&src, &apps, &games, &emus.join("PCSX2"), &emus.join("PPSSPP"), &emus.join("DuckStation"), &root.join("PSP"), &root.join("PS2")] { fs::create_dir_all(d).unwrap(); }
    let pcsx2 = emus.join("PCSX2").join("pcsx2-qt.exe");
    let ppsspp = emus.join("PPSSPP").join("PPSSPPWindows64.exe");
    let duck = emus.join("DuckStation").join("duckstation-qt-x64-ReleaseLTCG.exe");
    for e in [&pcsx2, &ppsspp, &duck] { fs::write(e, b"x").unwrap(); }
    // a PSP image with its own name, pictures; a PS2 image (nothing of its own)
    let icon = b"\x89PNG psp icon".to_vec();
    let iso = root.join("PSP").join("Patapon (USA).iso");
    fs::write(&iso, crate::iso::tests::make_iso(&[("PSP_GAME/PARAM.SFO", &crate::emu::tests::psp_sfo()), ("PSP_GAME/ICON0.PNG", &icon), ("PSP_GAME/PIC1.PNG", b"bg")])).unwrap();
    let ps2 = root.join("PS2").join("Okami.iso");
    fs::write(&ps2, crate::iso::tests::make_iso(&[("SYSTEM.CNF", b"BOOT2 = cdrom0:\\SLUS_215.15;1")])).unwrap();
    // PCSX2's and PPSSPP's own shortcuts loose in a source folder, a second shortcut to the
    // same PSP game, a DuckStation one in a "Separate Apps" folder, PCSX2 alone (no game)
    write_lnk(&src.join("Okami.lnk"), &pcsx2, &format!("-fastboot -- \"{}\"", ps2.display()), &emus.join("PCSX2"), None, "PlayStation 2 Emulator").unwrap();
    write_lnk(&src.join("Patapon.lnk"), &ppsspp, &format!("\"{}\"", iso.display()), Path::new(""), None, "Patapon").unwrap();
    write_lnk(&src.join("Patapon - Shortcut.lnk"), &ppsspp, &format!("\"{}\"", iso.display()), Path::new(""), None, "Patapon").unwrap();
    write_lnk(&src.join("PCSX2.lnk"), &pcsx2, "", &emus.join("PCSX2"), None, "PCSX2").unwrap();
    write_lnk(&apps.join("Crash Bandicoot - Shortcut.lnk"), &duck, "-batch -fullscreen \"F:\\PS1\\Crash Bandicoot.cue\"", &emus.join("DuckStation"), None, "x").unwrap();
    let rec = root.join("sources.json");
    let sources = vec![src.display().to_string(), apps.display().to_string()];
    let made = sync_modes(&sources, &[apps.display().to_string()], &games, &rec, None, &|_, _| {});
    let meta = |t: &str| gj(by_title(&made, t));
    let psp = meta("Patapon");
    assert_eq!((psp["console"].as_str(), psp["titleId"].as_str(), psp["version"].as_str()), (Some("PSP"), Some("UCUS98711"), Some("1.00")));
    assert_eq!(fs::read(by_title(&made, "Patapon").join("icon.png")).unwrap(), icon);
    assert!(by_title(&made, "Patapon").join("background.png").is_file());
    let p2 = meta("Okami");
    assert_eq!((p2["console"].as_str(), p2["version"].as_str()), (Some("PS2"), Some("")));
    assert!(p2.get("titleId").is_none(), "its art comes from the game databases: {p2}");
    assert_eq!(p2["sourceDir"].as_str(), Some(root.join("PS2").display().to_string().as_str()));
    assert_eq!(meta("Crash Bandicoot")["console"], "PS1");
    // one Patapon, no PCSX2 (not a game), no program for the DuckStation shortcut
    assert_eq!(made.len(), 3, "{:?}", made);
    // started by its emulator directly, through the copy of its shortcut
    let ok = by_title(&made, "Okami");
    match crate::launcher::plan(&ok.display().to_string(), p2["launch"].as_str().unwrap()) {
        crate::launcher::LaunchPlan::Raw { exe, args, .. } => { assert_eq!(exe, pcsx2); assert!(args.starts_with("-fastboot -- ")); }
        other => panic!("{other:?}"),
    }
    // found again: nothing new (by its game, and by a shortcut made as a program before)
    assert!(sync_modes(&sources, &[apps.display().to_string()], &games, &rec, None, &|_, _| {}).is_empty());
    // a shortcut put into the Games folder by hand: its console and name
    let hand = games.join("Some Folder");
    fs::create_dir_all(&hand).unwrap();
    write_lnk(&hand.join("psp game.lnk"), &ppsspp, &format!("\"{}\"", iso.display()), Path::new(""), None, "x").unwrap();
    fill_emu_folders(&games, None);
    let h = gj(&hand);
    assert_eq!((h["console"].as_str(), h["title"].as_str(), h["titleId"].as_str()), (Some("PSP"), Some("Patapon"), Some("UCUS98711")));
    assert!(hand.join("icon.png").is_file());
    let _ = fs::remove_dir_all(&root);
}

// PS1, PS2 and PSP games found by their own files, as RPCS3's: in the emulator's folder (a PPSSPP
// download with a game in it), a game folder, a source folder, the emulators' settings' lists
#[test]
fn ps1_ps2_and_psp_discs_get_shortcuts_to_their_emulators() {
    let _l = crate::ps3::ISO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("xmb_discs_sync_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    crate::ps3::set_iso_cache(root.join("cache"));
    let (tools, games) = (root.join("Tools"), root.join("Games"));
    let pp = tools.join("PPSSPP");
    let stick = pp.join("memstick").join("PSP");
    for d in [&games, &stick.join("SYSTEM"), &stick.join("GAME").join("NPUH10000"), &tools.join("PS2 Games"), &root.join("Elsewhere"), &root.join("PS2 Library").join("Ico")] { fs::create_dir_all(d).unwrap(); }
    for e in ["PPSSPPWindows64.exe", "PPSSPPWindows.exe"] { fs::write(pp.join(e), b"MZ").unwrap(); }
    let sfo = |t: &str, id: &str| crate::emu::tests::sfo_of(&[("CATEGORY", "UG"), ("DISC_ID", id), ("DISC_VERSION", "1.02"), ("TITLE", t)]);
    // the game in PPSSPP's folder, one PPSSPP played from elsewhere (its recent list), one on its memory stick
    let gta = pp.join("GTA VCS.iso");
    fs::write(&gta, crate::iso::tests::make_iso(&[("UMD_DATA.BIN", b"ULUS-10160|x"), ("PSP_GAME/PARAM.SFO", &sfo("Grand Theft Auto Vice City Stories", "ULUS10160"))])).unwrap();
    let dax = root.join("Elsewhere").join("Daxter.iso");
    fs::write(&dax, crate::iso::tests::make_iso(&[("PSP_GAME/PARAM.SFO", &sfo("Daxter", "UCUS98618"))])).unwrap();
    fs::write(stick.join("SYSTEM").join("ppsspp.ini"), format!("[General]\nCurrentDirectory = {}\n[Recent]\nFileName0 = {}\n", pp.display(), dax.display())).unwrap();
    let parts: [&[u8]; 6] = [&sfo("Patapon 3", "NPUH10000"), b"", b"", b"", b"", b""];
    let mut pbp = b"\0PBP".to_vec(); pbp.extend_from_slice(&0x10000u32.to_le_bytes());
    let mut at = 40u32;
    for x in parts { pbp.extend_from_slice(&at.to_le_bytes()); at += x.len() as u32; }
    pbp.extend_from_slice(&at.to_le_bytes()); pbp.extend_from_slice(&at.to_le_bytes());
    for x in parts { pbp.extend_from_slice(x); }
    let eboot = stick.join("GAME").join("NPUH10000").join("EBOOT.PBP");
    fs::write(&eboot, &pbp).unwrap();
    // a PS2 game in a game folder, a PS1 game loose in the source folder: no PCSX2 or DuckStation yet
    let okami = tools.join("PS2 Games").join("Okami.iso");
    fs::write(&okami, crate::iso::tests::make_iso(&[("SYSTEM.CNF", b"BOOT2 = cdrom0:\\SLUS_215.15;1")])).unwrap();
    fs::write(tools.join("Spyro.bin"), crate::emu::discs::tests::raw_cd(&crate::iso::tests::make_iso(&[("SYSTEM.CNF", b"BOOT = cdrom:\\SCUS_942.28;1")]), 2)).unwrap();
    fs::write(tools.join("Spyro.cue"), "FILE \"Spyro.bin\" BINARY\n  TRACK 01 MODE2/2352\n").unwrap();
    let rec = root.join("sources.json");
    let sources = vec![tools.display().to_string()];
    let made = sync_modes(&sources, &[], &games, &rec, None, &|_, _| {});
    let titles = |m: &[PathBuf]| { let mut t: Vec<String> = m.iter().map(|d| gj(d)["title"].as_str().unwrap_or("").to_string()).collect(); t.sort(); t };
    // PPSSPP itself stays a program; its three games are PSP games started by it
    assert_eq!(titles(&made), ["Daxter", "Grand Theft Auto Vice City Stories", "PPSSPP", "Patapon 3"]);
    let g = gj(by_title(&made, "Grand Theft Auto Vice City Stories"));
    assert_eq!((g["console"].as_str(), g["titleId"].as_str(), g["version"].as_str(), g["emuLnk"].as_bool()), (Some("PSP"), Some("ULUS10160"), Some("1.02"), Some(true)));
    assert_eq!(g["emuGame"].as_str(), Some(gta.display().to_string().as_str()));
    let plan = |t: &str| { let d = by_title(&made, t); crate::launcher::plan(&d.display().to_string(), gj(d)["launch"].as_str().unwrap()) };
    match plan("Grand Theft Auto Vice City Stories") {
        crate::launcher::LaunchPlan::Raw { exe, args, .. } => { assert_eq!(exe, pp.join("PPSSPPWindows64.exe")); assert_eq!(args, format!("\"{}\"", gta.display())); }
        other => panic!("{other:?}"),
    }
    assert_eq!(gj(by_title(&made, "Patapon 3"))["emuGame"].as_str(), Some(eboot.display().to_string().as_str()));
    assert_eq!(load_record(&rec).ppsspp, pp.join("PPSSPPWindows64.exe").display().to_string());
    // PCSX2 added (in the source folder), with a folder of its games in its settings: the PS2 games
    let pc = tools.join("PCSX2");
    fs::create_dir_all(pc.join("inis")).unwrap();
    fs::write(pc.join("pcsx2-qt.exe"), b"MZ").unwrap();
    let ico = root.join("PS2 Library").join("Ico").join("Ico.iso");
    fs::write(&ico, crate::iso::tests::make_iso(&[("SYSTEM.CNF", b"BOOT2 = cdrom0:\\SCUS_971.13;1")])).unwrap();
    fs::write(pc.join("inis").join("PCSX2.ini"), format!("[GameList]\nRecursivePaths = {}\n", root.join("PS2 Library").display())).unwrap();
    let made2 = sync_modes_ex(&sources, &[], &games, &rec, None, &|_, _| {}, true);
    assert_eq!(titles(&made2), ["Ico", "Okami", "PCSX2"]);
    match plan_in(&made2, "Okami") {
        crate::launcher::LaunchPlan::Raw { exe, args, .. } => { assert_eq!(exe, pc.join("pcsx2-qt.exe")); assert_eq!(args, format!("-batch -- \"{}\"", okami.display())); }
        other => panic!("{other:?}"),
    }
    assert_eq!(gj(by_title(&made2, "Ico"))["console"].as_str(), Some("PS2"));
    // found again: nothing new; a game the user deleted isn't made again
    assert!(sync_modes(&sources, &[], &games, &rec, None, &|_, _| {}).is_empty());
    fs::remove_dir_all(by_title(&made, "Daxter")).unwrap();
    assert!(sync_modes(&sources, &[], &games, &rec, None, &|_, _| {}).is_empty());
    // PCSX2 moved: its games' shortcuts made again for where it is now
    let okami_dir = by_title(&made2, "Okami").clone();
    fs::rename(&pc, tools.join("PCSX2 2.4")).unwrap();
    let _ = sync_modes(&sources, &[], &games, &rec, None, &|_, _| {});
    match crate::launcher::plan(&okami_dir.display().to_string(), gj(&okami_dir)["launch"].as_str().unwrap()) {
        crate::launcher::LaunchPlan::Raw { exe, .. } => assert_eq!(exe, tools.join("PCSX2 2.4").join("pcsx2-qt.exe")),
        other => panic!("{other:?}"),
    }
    // the PS1 game: still none to start it
    assert!(!fs::read_dir(&games).unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains("Spyro")));
    let _ = fs::remove_dir_all(&root);
}
fn plan_in(made: &[PathBuf], t: &str) -> crate::launcher::LaunchPlan {
    let d = by_title(made, t);
    crate::launcher::plan(&d.display().to_string(), gj(d)["launch"].as_str().unwrap())
}

// PS4, PS5 and Xbox 360 games found by their own files, as PS1 / PS2 / PSP games: ShadPS4's launcher
// (no ShadPS4 downloaded in it yet: its games wait), KytyPS5 (not its launcher or updater), Xenia (a
// disc image, an extracted game, a Games on Demand package); updates and patches left alone
#[test]
fn ps4_ps5_and_xbox_360_games_get_shortcuts_to_their_emulators() {
    let _l = crate::ps3::ISO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("xmb_next_sync_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    crate::ps3::set_iso_cache(root.join("cache"));
    let (tools, games) = (root.join("Trophy Testing"), root.join("Games"));
    let (shad, kyty, xen) = (tools.join("SHADPS4"), tools.join("KYTYPS5"), tools.join("Xenia"));
    for d in [&games, &shad, &kyty, &xen] { fs::create_dir_all(d).unwrap(); }
    fs::write(shad.join("shadPS4QtLauncher.exe"), b"MZ").unwrap();
    for e in ["kyty_emulator.exe", "kyty_launcher.exe", "kyty_updater.exe"] { fs::write(kyty.join(e), b"MZ").unwrap(); }
    fs::write(xen.join("xenia_canary.exe"), b"MZ").unwrap();
    // PS4: a game (CATEGORY gd), its update (gp)
    let ps4 = |dir: &Path, cat: &str, title: &str, id: &str| {
        fs::create_dir_all(dir.join("sce_sys")).unwrap();
        fs::write(dir.join("sce_sys").join("param.sfo"), crate::emu::tests::sfo_of(&[("APP_VER", "01.00"), ("CATEGORY", cat), ("TITLE", title), ("TITLE_ID", id)])).unwrap();
        fs::write(dir.join("sce_sys").join("icon0.png"), format!("\x7fPNG {title}")).unwrap();
        fs::write(dir.join("eboot.bin"), b"elf").unwrap();
    };
    let paw = shad.join("Games").join("Paw");
    ps4(&paw, "gd", "PAW Patrol World", "CUSA35472");
    ps4(&shad.join("Games").join("CUSA35472-UPDATE"), "gp", "PAW Patrol World", "CUSA35472");
    fs::write(shad.join("Games").join("game.pkg"), b"pkg").unwrap();
    // PS5: a game, a backport with no param.json
    let kitty = kyty.join("Games").join("PPSA13211-app");
    fs::create_dir_all(kitty.join("sce_sys")).unwrap();
    fs::write(kitty.join("sce_sys").join("param.json"), r#"{"titleId":"PPSA13211","contentVersion":"01.100.000","applicationCategoryType":0,"localizedParameters":{"defaultLanguage":"en-US","en-US":{"titleName":"Little Kitty, Big City"}}}"#).unwrap();
    fs::write(kitty.join("sce_sys").join("icon0.png"), b"\x89PNG kitty").unwrap();
    fs::write(kitty.join("eboot.bin"), b"elf").unwrap();
    fs::create_dir_all(kyty.join("Games").join("backport (4.xx to 8.xx)")).unwrap();
    fs::write(kyty.join("Games").join("backport (4.xx to 8.xx)").join("eboot.bin"), b"elf").unwrap();
    // Xbox 360: an Xbox disc image, an extracted game, a Games on Demand package
    let mut xiso = vec![0u8; 34 * 2048];
    xiso[32 * 2048..32 * 2048 + 20].copy_from_slice(b"MICROSOFT*XBOX*MEDIA");
    xiso[32 * 2048 + 20..32 * 2048 + 24].copy_from_slice(&33u32.to_le_bytes());
    xiso[32 * 2048 + 24..32 * 2048 + 28].copy_from_slice(&2048u32.to_le_bytes());
    let ent = 33 * 2048;
    xiso[ent + 13] = 11; xiso[ent + 14..ent + 25].copy_from_slice(b"default.xex");
    let banjo = xen.join("Games").join("Banjo.iso");
    fs::create_dir_all(banjo.parent().unwrap()).unwrap();
    fs::write(&banjo, &xiso).unwrap();
    let halo = xen.join("Games").join("Halo 3").join("default.xex");
    fs::create_dir_all(halo.parent().unwrap()).unwrap();
    fs::write(&halo, b"XEX2....").unwrap();
    fs::write(halo.parent().unwrap().join("other.xex"), b"XEX2....").unwrap();
    let mut god = vec![0u8; 0x2000];
    god[0..4].copy_from_slice(b"LIVE");
    god[0x344..0x348].copy_from_slice(&0x7000u32.to_be_bytes());
    god[0x360..0x364].copy_from_slice(&0x4D5307E6u32.to_be_bytes());
    for (i, u) in "Forza Motorsport 2".encode_utf16().enumerate() { god[0x411 + i * 2..0x413 + i * 2].copy_from_slice(&u.to_be_bytes()); }
    let png = b"\x89PNG forza thumb";
    god[0x1712..0x1716].copy_from_slice(&(png.len() as u32).to_be_bytes());
    god[0x171A..0x171A + png.len()].copy_from_slice(png);
    let forza = xen.join("Games").join("4D5307E6").join("00007000").join("0123456789ABCDEF");
    fs::create_dir_all(forza.parent().unwrap()).unwrap();
    fs::write(&forza, &god).unwrap();
    let rec = root.join("sources.json");
    let sources = vec![tools.display().to_string()];
    let made = sync_modes(&sources, &[], &games, &rec, None, &|_, _| {});
    // (the emulators stay programs, as PPSSPP: the games are the rest)
    let emu_made = |m: &[PathBuf]| { let mut t: Vec<String> = m.iter().map(|d| gj(d)).filter(|g| g["console"].as_str() != Some("PC")).map(|g| format!("{}|{}", g["console"].as_str().unwrap_or(""), g["title"].as_str().unwrap_or(""))).collect(); t.sort(); t };
    assert_eq!(emu_made(&made), ["PS5|Little Kitty, Big City", "Xbox 360|Banjo", "Xbox 360|Forza Motorsport 2", "Xbox 360|Halo 3"]);
    let k = gj(by_title(&made, "Little Kitty, Big City"));
    assert_eq!((k["titleId"].as_str(), k["version"].as_str(), k["emuLnk"].as_bool()), (Some("PPSA13211"), Some("1.100.000"), Some(true)));
    assert_eq!(k["emuGame"].as_str(), Some(kitty.join("eboot.bin").display().to_string().as_str()));
    assert_eq!(fs::read(by_title(&made, "Little Kitty, Big City").join("icon.png")).unwrap(), b"\x89PNG kitty");
    match plan_in(&made, "Little Kitty, Big City") {
        crate::launcher::LaunchPlan::Raw { exe, args, .. } => { assert_eq!(exe, kyty.join("kyty_emulator.exe")); assert_eq!(args, format!("\"{}\"", kitty.join("eboot.bin").display())); }
        other => panic!("{other:?}"),
    }
    match plan_in(&made, "Halo 3") {
        crate::launcher::LaunchPlan::Raw { exe, args, .. } => { assert_eq!(exe, xen.join("xenia_canary.exe")); assert_eq!(args, format!("\"{}\"", halo.display())); }
        other => panic!("{other:?}"),
    }
    let f = gj(by_title(&made, "Forza Motorsport 2"));
    assert_eq!(f["titleId"].as_str(), Some("4D5307E6"));
    assert_eq!(fs::read(by_title(&made, "Forza Motorsport 2").join("icon.png")).unwrap(), png);
    assert_eq!(load_record(&rec).kyty, kyty.join("kyty_emulator.exe").display().to_string());
    assert!(load_record(&rec).shadps4.is_empty());
    // a ShadPS4 downloaded in the launcher's version folder: its games made, started by it
    let shad_exe = shad.join("versions").join("Pre-release v0.12").join("shadPS4.exe");
    fs::create_dir_all(shad_exe.parent().unwrap()).unwrap();
    fs::write(&shad_exe, b"MZ").unwrap();
    let made2 = sync_modes_ex(&sources, &[], &games, &rec, None, &|_, _| {}, true);
    assert_eq!(emu_made(&made2), ["PS4|PAW Patrol World"]);
    let p = gj(by_title(&made2, "PAW Patrol World"));
    assert_eq!((p["titleId"].as_str(), p["version"].as_str()), (Some("CUSA35472"), Some("1.00")));
    match plan_in(&made2, "PAW Patrol World") {
        crate::launcher::LaunchPlan::Raw { exe, args, .. } => { assert_eq!(exe, shad_exe); assert_eq!(args, format!("\"{}\"", paw.join("eboot.bin").display())); }
        other => panic!("{other:?}"),
    }
    assert_eq!(load_record(&rec).shadps4, shad_exe.display().to_string());
    // found again: nothing new; one the user deleted stays deleted
    assert!(sync_modes(&sources, &[], &games, &rec, None, &|_, _| {}).is_empty());
    fs::remove_dir_all(by_title(&made, "Banjo")).unwrap();
    assert!(sync_modes(&sources, &[], &games, &rec, None, &|_, _| {}).is_empty());
    let _ = fs::remove_dir_all(&root);
}

// Xenia Manager's folder (Maxi's): its program (not Xenia), the Xenia it downloaded (Emulators\Xenia
// Canary), an old xenia.exe beside it, its games (whole Redump discs: a video part read as ISO 9660 first,
// the game's own file system further in) started by the Xenia of their version with their settings,
// named and pictured as Xenia Manager has them
#[test]
fn xenia_managers_games_are_xbox_360_games() {
    use std::io::{Seek, SeekFrom, Write};
    let _l = crate::ps3::ISO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("xmb_xenia_mgr_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    crate::ps3::set_iso_cache(root.join("cache"));
    let (xm, games) = (root.join("Trophy Testing").join("Xenia"), root.join("Games"));
    let canary = xm.join("Emulators").join("Xenia Canary");
    for d in [&games, &canary.join("config"), &xm.join("Config"), &xm.join("GameData").join("Caladrius").join("Artwork")] { fs::create_dir_all(d).unwrap(); }
    for e in ["XeniaManager.exe", "XeniaManager.BigScreen.exe", "xenia.exe"] { fs::write(xm.join(e), b"MZ").unwrap(); }
    fs::write(canary.join("xenia_canary.exe"), b"MZ").unwrap();
    fs::write(canary.join("config").join("Caladrius.config.toml"), b"[x]").unwrap();
    // a whole disc: its video part (ISO 9660), the game's file system at 0xFD90000 (XGD2)
    let disc = |p: &Path| {
        let mut f = fs::File::create(p).unwrap();
        f.write_all(&crate::iso::tests::make_iso(&[("VIDEO_TS/VIDEO_TS.IFO", b"DVDVIDEO")])).unwrap();
        let base = 0xFD90000u64;
        let mut sec = vec![0u8; 2048];
        sec[0..20].copy_from_slice(b"MICROSOFT*XBOX*MEDIA"); sec[20..24].copy_from_slice(&33u32.to_le_bytes()); sec[24..28].copy_from_slice(&2048u32.to_le_bytes());
        f.seek(SeekFrom::Start(base + 32 * 2048)).unwrap(); f.write_all(&sec).unwrap();
        let mut dir = vec![0u8; 2048]; dir[13] = 11; dir[14..25].copy_from_slice(b"default.xex");
        f.write_all(&dir).unwrap();
    };
    let (cal, gee, loose) = (xm.join("Caladrius (Japan).iso"), xm.join("Geesen Love. Plus Pengo! (Japan).iso"), root.join("Trophy Testing").join("Other (USA).iso"));
    disc(&cal); disc(&gee); disc(&loose);
    // (Xenia Manager's: 16, 32, 48 and 256 px pictures kept as RGB PNGs)
    let ico = {
        let png = |s: u32| { let mut b = std::io::Cursor::new(Vec::new()); image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(s, s, image::Rgb([10, 200, 30]))).write_to(&mut b, image::ImageFormat::Png).unwrap(); b.into_inner() };
        let pics: Vec<(u32, Vec<u8>)> = [16u32, 32, 48, 256].iter().map(|&s| (s, png(s))).collect();
        let mut out = vec![0u8, 0, 1, 0, pics.len() as u8, 0];
        let mut off = 6 + 16 * pics.len() as u32;
        for (s, d) in &pics { out.extend([(*s % 256) as u8, (*s % 256) as u8, 0, 0, 1, 0, 32, 0]); out.extend((d.len() as u32).to_le_bytes()); out.extend(off.to_le_bytes()); off += d.len() as u32; }
        for (_, d) in &pics { out.extend(d); }
        out
    };
    let art = xm.join("GameData").join("Caladrius").join("Artwork");
    fs::write(art.join("Icon.ico"), ico).unwrap();
    fs::write(art.join("Background.jpg"), b"\xff\xd8\xff jpeg").unwrap();
    fs::write(xm.join("Config").join("config.json"), r#"{"emulators": {"canary": {"emulator_location": "Emulators\\Xenia Canary", "executable_location": "Emulators\\Xenia Canary\\xenia_canary.exe"}, "mousehook": null, "netplay": null}}"#).unwrap();
    let g = |title: &str, id: &str, file: &Path, cfg: &str, art: &str| serde_json::json!({"game_id": id, "title": title, "xenia_version": "Canary",
        "artwork": {"background": format!("{art}\\Background.jpg"), "boxart": format!("{art}\\Boxart.png"), "icon": format!("{art}\\Icon.ico")},
        "file_locations": {"game": file.display().to_string(), "additional_discs": [], "patch": null, "config": cfg, "custom_emulator_executable": null}});
    fs::write(xm.join("Config").join("games.json"), serde_json::to_string_pretty(&serde_json::json!([
        g("Caladrius", "533007D0", &cal, "Emulators\\Xenia Canary\\config\\Caladrius.config.toml", "GameData\\Caladrius\\Artwork"),
        g("Geesen Love. Plus Pengo!", "334807D1", &gee, "Emulators\\Xenia Canary\\config\\Geesen Love. Plus Pengo!.config.toml", "GameData\\Geesen Love. Plus Pengo!\\Artwork")])).unwrap()).unwrap();
    // (the emulators: Xenia Manager isn't one)
    assert_eq!(crate::emu::emu_of(&xm.join("XeniaManager.BigScreen.exe")), None);
    assert_eq!(crate::emu::disc_console(&loose, None), Some(crate::emu::Emu::X360));
    let rec = root.join("sources.json");
    let made = sync_modes(&[root.join("Trophy Testing").display().to_string()], &[], &games, &rec, None, &|_, _| {});
    let x: Vec<String> = { let mut v: Vec<String> = made.iter().map(|d| gj(d)).filter(|g| g["console"] == "Xbox 360").map(|g| g["title"].as_str().unwrap().to_string()).collect(); v.sort(); v };
    assert_eq!(x, ["Caladrius", "Geesen Love. Plus Pengo!", "Other (USA)"], "{made:?}");
    let c = by_title(&made, "Caladrius");
    assert_eq!(gj(c)["titleId"].as_str(), Some("533007D0"));
    match crate::launcher::plan(&c.display().to_string(), gj(c)["launch"].as_str().unwrap()) {
        crate::launcher::LaunchPlan::Raw { exe, args, .. } => {
            assert_eq!(exe, canary.join("xenia_canary.exe"));
            assert_eq!(args, format!("--config \"{}\" \"{}\"", canary.join("config").join("Caladrius.config.toml").display(), cal.display()));
        }
        other => panic!("{other:?}"),
    }
    // (its game read back from the shortcut: the disc, not the settings)
    let lnk = c.join(gj(c)["launch"].as_str().unwrap());
    assert_eq!(crate::emu::read_link(&lnk).map(|l| l.game), Some(cal.clone()));
    let icon = image::open(c.join("icon.png")).unwrap();
    assert_eq!((icon.width(), icon.height()), (256, 256));
    assert_eq!(fs::read(c.join("background.jpg")).unwrap(), b"\xff\xd8\xff jpeg");
    // (no settings of its own there: the disc alone)
    match plan_in(&made, "Geesen Love. Plus Pengo!") {
        crate::launcher::LaunchPlan::Raw { exe, args, .. } => { assert_eq!(exe, canary.join("xenia_canary.exe")); assert_eq!(args, format!("\"{}\"", gee.display())); }
        other => panic!("{other:?}"),
    }
    assert!(sync_modes(&[root.join("Trophy Testing").display().to_string()], &[], &games, &rec, None, &|_, _| {}).is_empty());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn shadps4_and_xenia_shortcuts_are_ps4_and_xbox_360_games_with_their_trophies() {
    let _l = crate::ps3::ISO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = std::env::temp_dir().join(format!("xmb_emu_ps4_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    crate::ps3::set_iso_cache(root.join("cache"));
    let (src, games) = (root.join("Shortcuts"), root.join("Games"));
    let (shad, xen) = (root.join("shadPS4"), root.join("Xenia"));
    for d in [&src, &games, &shad.join("user"), &xen.join("content")] { fs::create_dir_all(d).unwrap(); }
    let (shad_exe, xen_exe) = (shad.join("shadPS4.exe"), xen.join("xenia_canary.exe"));
    fs::write(&shad_exe, b"x").unwrap(); fs::write(&xen_exe, b"x").unwrap();
    // a PS4 game's folder: its param.sfo, icon0.png, pic1.png, npbind.dat
    let g4 = root.join("PS4").join("CUSA00900");
    let sys = g4.join("sce_sys");
    fs::create_dir_all(&sys).unwrap();
    let sfo = crate::emu::tests::sfo_of(&[("APP_VER", "01.09"), ("CATEGORY", "gd"), ("TITLE", "Bloodborne"), ("TITLE_ID", "CUSA00900")]);
    fs::write(sys.join("param.sfo"), &sfo).unwrap();
    fs::write(sys.join("icon0.png"), b"\x89PNG ps4 icon").unwrap();
    fs::write(sys.join("pic1.png"), b"bg").unwrap();
    fs::write(sys.join("npbind.dat"), b"\xd2\x94\xa0\x18....NPWR12345_00....").unwrap();
    fs::write(g4.join("eboot.bin"), b"elf").unwrap();
    // ShadPS4's own shortcut (-g <eboot.bin>), Xenia's made by hand (--fullscreen, the image)
    write_lnk(&src.join("Bloodborne.lnk"), &shad_exe, &format!("-g \"{}\"", g4.join("eboot.bin").display()), &shad, None, "x").unwrap();
    let x = root.join("X360").join("Banjo.iso");
    fs::create_dir_all(x.parent().unwrap()).unwrap(); fs::write(&x, b"not read here").unwrap();
    write_lnk(&src.join("Banjo-Kazooie Nuts & Bolts.lnk"), &xen_exe, &format!("--fullscreen \"{}\"", x.display()), &xen, None, "x").unwrap();
    let made = sync_modes(&[src.display().to_string()], &[], &games, &root.join("sources.json"), None, &|_, _| {});
    assert_eq!(made.len(), 2, "{made:?}");
    let p4 = gj(by_title(&made, "Bloodborne"));
    assert_eq!((p4["console"].as_str(), p4["titleId"].as_str(), p4["version"].as_str()), (Some("PS4"), Some("CUSA00900"), Some("1.09")));
    assert_eq!(fs::read(by_title(&made, "Bloodborne").join("icon.png")).unwrap(), b"\x89PNG ps4 icon");
    let xb = gj(by_title(&made, "Banjo-Kazooie Nuts & Bolts"));
    assert_eq!(xb["console"].as_str(), Some("Xbox 360"));
    assert_eq!(xb["emuGame"].as_str(), Some(x.display().to_string().as_str()));
    // their trophies: in the emulators' own folders (portable: next to them), once played
    let f4 = by_title(&made, "Bloodborne");
    assert!(crate::trophies::local_source(f4, &serde_json::Value::Object(p4.as_object().unwrap().clone()), "Bloodborne").is_none(), "not started yet");
    let td = shad.join("user").join("trophy").join("NPWR12345_00").join("Xml");
    fs::create_dir_all(&td).unwrap();
    fs::write(td.join("TROP.XML"), "<trophyconf><title-name>Bloodborne</title-name><trophy id=\"000\" hidden=\"no\" ttype=\"P\" pid=\"000\"><name>P</name><detail>d</detail></trophy></trophyconf>").unwrap();
    let l = crate::trophies::local_source(f4, &serde_json::Value::Object(p4.as_object().unwrap().clone()), "Bloodborne").unwrap();
    assert_eq!((l.kind.as_str(), l.id.as_str()), ("shadps4", "NPWR12345_00"));
    let gpd = xen.join("content").join("E0000AB").join("FFFE07D1").join("00010000").join("E0000AB").join("4D5307ED.gpd");
    fs::create_dir_all(gpd.parent().unwrap()).unwrap();
    let mut name: Vec<u8> = "Banjo-Kazooie: Nuts & Bolts".encode_utf16().flat_map(|c| c.to_be_bytes()).collect(); name.extend([0, 0]);
    let mut b = b"XDBF".to_vec();
    for v in [0x10000u32, 1, 1, 0, 0] { b.extend(v.to_be_bytes()); }
    b.extend(5u16.to_be_bytes()); b.extend(0x8000u64.to_be_bytes()); b.extend(0u32.to_be_bytes()); b.extend((name.len() as u32).to_be_bytes());
    b.extend(name);
    fs::write(&gpd, b).unwrap();
    let fx = by_title(&made, "Banjo-Kazooie Nuts & Bolts");
    let l = crate::trophies::local_source(fx, &serde_json::Value::Object(xb.as_object().unwrap().clone()), "Banjo-Kazooie Nuts & Bolts").unwrap();
    assert_eq!((l.kind.as_str(), l.id.as_str()), ("xenia", "4D5307ED"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn lnk_written_reads_back() {
    let root = std::env::temp_dir().join(format!("xmb_lnkw_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root); fs::create_dir_all(&root).unwrap();
    let p = root.join("Demon's Souls.lnk");
    write_lnk(&p, Path::new("C:\\Emu\\RPCS3 ñ\\rpcs3.exe"), "--no-gui \"%RPCS3_GAMEID%:BLUS30443\"", Path::new("C:\\Emu\\RPCS3 ñ"), Some(Path::new("C:\\x\\icon.ico")), "Demon's Souls").unwrap();
    let i = parse_lnk(&fs::read(&p).unwrap()).unwrap();
    assert_eq!(i.target.as_deref(), Some("C:\\Emu\\RPCS3 ñ\\rpcs3.exe"));
    assert_eq!(i.args.as_deref(), Some("--no-gui \"%RPCS3_GAMEID%:BLUS30443\""));
    assert_eq!(i.work_dir.as_deref(), Some("C:\\Emu\\RPCS3 ñ"));
    assert_eq!(i.icon_file.as_deref(), Some("C:\\x\\icon.ico"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn lnk_minimal_with_icon_location() {
    // header + LinkInfo-less shortcut with relative path + icon location (unicode)
    let mut b = vec![0u8; 0x4C];
    b[0] = 0x4C;
    let flags: u32 = 0x08 | 0x40 | 0x80;
    b[0x14..0x18].copy_from_slice(&flags.to_le_bytes());
    b[0x38..0x3C].copy_from_slice(&3i32.to_le_bytes());
    for s in [".\\game.exe", "C:\\icons\\g.ico"] {
        let w: Vec<u16> = s.encode_utf16().collect();
        b.extend_from_slice(&(w.len() as u16).to_le_bytes());
        for c in w { b.extend_from_slice(&c.to_le_bytes()); }
    }
    b.extend_from_slice(&0u32.to_le_bytes());
    let i = parse_lnk(&b).unwrap();
    assert_eq!(i.target.as_deref(), Some(".\\game.exe"));
    assert_eq!(i.icon_file.as_deref(), Some("C:\\icons\\g.ico"));
    assert_eq!(i.icon_index, 3);
}

#[test]
fn picks_main_exe_and_syncs() {
    let root = std::env::temp_dir().join("xmb_gamesrc_test");
    let _ = fs::remove_dir_all(&root);
    let common = root.join("common");
    let g = common.join("Cool Game");
    fs::create_dir_all(g.join("_CommonRedist")).unwrap();
    fs::create_dir_all(g.join("bin")).unwrap();
    fs::write(g.join("CoolGame.exe"), b"x").unwrap();
    fs::write(g.join("unins000.exe"), b"x").unwrap();
    fs::write(g.join("bin").join("other.exe"), vec![0u8; 10]).unwrap();
    fs::write(g.join("_CommonRedist").join("vc.exe"), b"x").unwrap();
    fs::create_dir_all(common.join("Empty")).unwrap();
    assert_eq!(main_exe(&g).unwrap().file_name().unwrap(), "CoolGame.exe");

    let games = root.join("Games");
    fs::create_dir_all(&games).unwrap();
    let rec = root.join("rec.json");
    let srcs = vec![common.display().to_string()];
    assert_eq!(sync(&srcs, &games, &rec, None, &|_, _| {}).len(), 1);
    let made = games.join("Cool Game");
    assert!(made.join("game.json").exists());
    // second sync adds nothing; deleting keeps it deleted
    assert_eq!(sync(&srcs, &games, &rec, None, &|_, _| {}).len(), 0);
    assert_eq!(list_detected(&rec).len(), 1);
    delete_detected(&rec, &games, &made.display().to_string()).unwrap();
    assert!(!made.exists());
    assert_eq!(sync(&srcs, &games, &rec, None, &|_, _| {}).len(), 0);
    assert_eq!(list_detected(&rec).len(), 0);
    // its program changed (an update): still deleted
    fs::rename(g.join("CoolGame.exe"), g.join("CoolGame2.exe")).unwrap();
    assert_eq!(sync(&srcs, &games, &rec, None, &|_, _| {}).len(), 0);
    // the folder removed from the system and added again: the game is back
    let other_way = format!("{}/", srcs[0].to_uppercase());
    assert_eq!(remove_source(&rec, &games, if cfg!(windows) { &other_way } else { &srcs[0] }), 0);
    assert_eq!(load_record(&rec).entries.len(), 0);
    assert_eq!(sync(&srcs, &games, &rec, None, &|_, _| {}).len(), 1);
    assert_eq!(remove_source(&rec, &games, &srcs[0]), 1);
    fs::remove_dir_all(&g).unwrap();
    // removing the source deletes what it made and forgets it
    let g2 = common.join("Other Game");
    fs::create_dir_all(&g2).unwrap();
    fs::write(g2.join("Other.exe"), b"x").unwrap();
    assert_eq!(sync(&srcs, &games, &rec, None, &|_, _| {}).len(), 1);
    assert!(games.join("Other Game").exists());
    assert_eq!(remove_source(&rec, &games, &srcs[0]), 1);
    assert!(!games.join("Other Game").exists());
    assert_eq!(load_record(&rec).entries.len(), 0);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_copy_deleted_the_others_numbered_again() {
    let root = std::env::temp_dir().join(format!("xmb_renum_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let games = root.join("Games");
    let mk = |n: &str, title: &str| { let d = games.join(n); fs::create_dir_all(&d).unwrap(); fs::write(d.join("game.json"), format!("{{\"title\":\"{title}\"}}")).unwrap(); std::thread::sleep(std::time::Duration::from_millis(30)); d };
    let a = mk("Halo", "Halo"); mk("Halo (2)", "Halo"); mk("Halo (3)", "Halo"); mk("Other", "Other");
    // the first copy deleted: the second takes "Halo", the third "Halo (2)"
    fs::remove_dir_all(&a).unwrap();
    let names = |v: Vec<(PathBuf, PathBuf)>| v.into_iter().map(|(f, t)| (f.file_name().unwrap().to_string_lossy().to_string(), t.file_name().unwrap().to_string_lossy().to_string())).collect::<Vec<_>>();
    let mut m = names(renumber_copies(&games, "halo")); m.sort();
    assert_eq!(m, vec![("Halo (2)".into(), "Halo".into()), ("Halo (3)".into(), "Halo (2)".into())]);
    assert!(games.join("Halo").is_dir() && games.join("Halo (2)").is_dir() && !games.join("Halo (3)").exists());
    assert_eq!(game_title(&games.join("Halo (2)")), "Halo");
    // nothing to change: nothing done; another game: untouched
    assert!(renumber_copies(&games, "Halo").is_empty());
    assert!(games.join("Other").is_dir());
    let _ = fs::remove_dir_all(&root);
}

/// A game Epic Games installed whose .egstore holds only Epic's manifest (no .mancpn), in the folder
/// of its program, one folder down from the game's (Doki Doki Literature Club Plus!): started
/// through the Epic Games Launcher by its app name -- its overlay and achievements come with it --,
/// never its program by itself.
#[test]
fn epic_game_with_only_its_manifest_starts_through_epic() {
    use std::io::Write;
    let t = std::env::temp_dir().join(format!("maxmb_epicman_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t);
    // (Epic's binary manifest: its header, then its meta zlib-packed)
    let fstr = |s: &str| { let mut v = ((s.len() + 1) as i32).to_le_bytes().to_vec(); v.extend(s.as_bytes()); v.push(0); v };
    let mut meta = Vec::new();
    meta.extend(139u32.to_le_bytes()); meta.push(2); meta.extend(21u32.to_le_bytes()); meta.push(0); meta.extend(0u32.to_le_bytes());
    meta.extend(fstr("c5109bdceb3a453bb38c2fdc964ddee8")); meta.extend(fstr("WindowsBuild-29")); meta.extend(fstr("DDLC.exe")); meta.extend(fstr(""));
    let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default()); z.write_all(&meta).unwrap();
    let packed = z.finish().unwrap();
    let mut man = Vec::new();
    man.extend(0x44BE_C00Cu32.to_le_bytes()); man.extend(41u32.to_le_bytes()); man.extend((meta.len() as u32).to_le_bytes()); man.extend((packed.len() as u32).to_le_bytes());
    man.extend([0u8; 20]); man.push(1); man.extend(21u32.to_le_bytes());
    man.extend(&packed);
    let gd = t.join("Doki Doki Literature Club Plus!");
    let inner = gd.join("DokiDokiLitClubPlus");
    fs::create_dir_all(inner.join(".egstore")).unwrap();
    fs::write(inner.join(".egstore/97A1.manifest"), &man).unwrap();
    fs::write(inner.join("DDLC.exe"), b"MZ").unwrap();
    assert_eq!(launchers::epic_manifest_app(&inner.join(".egstore/97A1.manifest")), Some(("c5109bdceb3a453bb38c2fdc964ddee8".to_string(), "DDLC.exe".to_string())));
    let sl = launchers::store_launch(&gd, &inner.join("DDLC.exe")).expect("an Epic game");
    assert_eq!(sl.store, "Epic Games");
    assert_eq!(sl.url.as_deref(), Some("com.epicgames.launcher://apps/c5109bdceb3a453bb38c2fdc964ddee8?action=launch&silent=true"));
    // (the JSON kind of manifest too; a folder outside the game's never looked in)
    fs::write(inner.join(".egstore/97A1.manifest"), r#"{"AppNameString":"Sugar","LaunchExeString":"DDLC.exe"}"#).unwrap();
    assert_eq!(launchers::epic_manifest_app(&inner.join(".egstore/97A1.manifest")).map(|a| a.0), Some("Sugar".to_string()));
    let other = t.join("Other"); fs::create_dir_all(other.join("Game")).unwrap(); fs::write(other.join("Game/g.exe"), b"MZ").unwrap();
    fs::create_dir_all(t.join(".egstore")).unwrap(); fs::write(t.join(".egstore/x.manifest"), r#"{"AppNameString":"Nope"}"#).unwrap();
    assert!(launchers::store_launch(&other, &other.join("Game/g.exe")).is_none(), "not its own .egstore");
    let _ = fs::remove_dir_all(&t);
}
// Game Recognition after a restart: only what changed since it last looked (what each folder held is
// kept beside the recognized games' list); a game whose program is gone (broken): its folder looked
// at again
#[test]
fn game_recognition_after_a_restart_looks_only_at_what_changed() {
    let root = std::env::temp_dir().join(format!("xmb_seen_{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (src, games) = (root.join("Src"), root.join("Games"));
    for n in ["Alpha", "Gamma"] { fs::create_dir_all(src.join(n)).unwrap(); fs::write(src.join(n).join(format!("{n}.exe")), b"MZ").unwrap(); }
    fs::create_dir_all(&games).unwrap();
    let rec = root.join("rec.json");
    let srcs = vec![src.display().to_string()];
    let restart = || { let mut g = SEEN.lock().unwrap(); g.sigs.clear(); g.roots.clear(); g.loaded = false; };
    let looked = |only: bool| { let n = std::cell::Cell::new(0usize); let made = sync_modes_ex(&srcs, &[], &games, &rec, None, &|_, t| n.set(t), only); (made.len(), n.get()) };
    assert_eq!(looked(false), (2, 2), "the first time: every game");
    assert!(root.join("game_sources_seen.json").is_file(), "what it saw, kept");
    restart();
    assert_eq!(looked(true), (0, 0), "after a restart, nothing changed: nothing looked through");
    // a new game: only it
    fs::create_dir_all(src.join("Beta")).unwrap(); fs::write(src.join("Beta").join("Beta.exe"), b"MZ").unwrap();
    restart();
    assert_eq!(looked(true), (1, 1), "a new game: it alone");
    // a recognized game's program gone (its folder's listing the same: the program moved one folder
    // down by an update) -- broken --: its folder looked at again
    let r = load_record(&rec);
    let a = r.entries.iter().find(|e| e.title == "Alpha").unwrap().exe.clone();
    fs::remove_file(&a).unwrap();
    { let mut g = load_record(&rec); for e in g.entries.iter_mut() { if e.title == "Alpha" { e.exe = src.join("Alpha").join("Old.exe").display().to_string(); } } save_record(&rec, &g); }
    fs::write(&a, b"MZ").unwrap();
    restart();
    let (_, n) = looked(true);
    assert_eq!(n, 1, "the broken game's folder looked at again");
    let _ = fs::remove_dir_all(&root);
}

/// Fortnite after its update: its .egstore holds two manifests, an add-on's ("Save the World Content":
/// no program, first by name) and the game's. Its link: from Epic's record of the game (its .item, by
/// its manifest's name: the link Epic's shortcuts use, the app name as Epic knows it -- "Fortnite",
/// not the manifest's "FortniteReleaseBuilds"), the add-on's left out; with no record, the manifest
/// with a program. One recognized before with the add-on's link: made again at its start, and its
/// game.json written.
#[test]
fn epic_game_with_an_add_on_starts_the_game_not_the_add_on() {
    use std::io::Write;
    let t = std::env::temp_dir().join(format!("maxmb_epicaddon_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t);
    let man = |app: &str, exe: &str| -> Vec<u8> {
        let fstr = |s: &str| { let mut v = ((s.len() + 1) as i32).to_le_bytes().to_vec(); v.extend(s.as_bytes()); v.push(0); v };
        let mut meta = Vec::new();
        meta.extend(139u32.to_le_bytes()); meta.push(2); meta.extend(21u32.to_le_bytes()); meta.push(0); meta.extend(0u32.to_le_bytes());
        meta.extend(fstr(app)); meta.extend(fstr("++Fortnite+Release-44.10-CL-61568780-Windows")); meta.extend(fstr(exe)); meta.extend(fstr(""));
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default()); z.write_all(&meta).unwrap();
        let packed = z.finish().unwrap();
        let mut m = Vec::new();
        m.extend(0x44BE_C00Cu32.to_le_bytes()); m.extend(41u32.to_le_bytes()); m.extend((meta.len() as u32).to_le_bytes()); m.extend((packed.len() as u32).to_le_bytes());
        m.extend([0u8; 20]); m.push(1); m.extend(21u32.to_le_bytes()); m.extend(&packed); m
    };
    let gd = t.join("Games/Fortnite");
    fs::create_dir_all(gd.join(".egstore")).unwrap();
    fs::write(gd.join(".egstore/3C9D6FE9227AF7C1337FD5CAA9DDDCED.manifest"), man("92c300be291d4012bf8429d4f0b26f95", "")).unwrap();
    fs::write(gd.join(".egstore/65131E6F15DA7A3D7CC05ECEE7D8A2F9.manifest"), man("FortniteReleaseBuilds", "FortniteGame/Binaries/Win64/FortniteBootstrapper.exe")).unwrap();
    let exe = gd.join("FortniteGame/Binaries/Win64/FortniteClient-Win64-Shipping.exe");
    fs::create_dir_all(exe.parent().unwrap()).unwrap(); fs::write(&exe, b"MZ").unwrap();
    // (no record of Epic's: the manifest with a program, not the add-on's)
    let sl = launchers::epic_launch_with(&gd, &exe, None).unwrap();
    assert_eq!(sl.url.as_deref(), Some("com.epicgames.launcher://apps/FortniteReleaseBuilds?action=launch&silent=true"));
    // (Epic's record: the game's link as its shortcuts have it)
    let items = t.join("ProgramData/Epic/EpicGamesLauncher/Data/Manifests"); fs::create_dir_all(&items).unwrap();
    fs::write(items.join("3C9D6FE9227AF7C1337FD5CAA9DDDCED.item"), r#"{"DisplayName":"Fortnite Save the World Content","AppName":"aa31f9e94e844b299ca757d1d0b97a09","MainGameAppName":"Fortnite","CatalogNamespace":"fn","CatalogItemId":"0b41f0192f7f4f2691684581aedc0778","LaunchExecutable":"","bIsExecutable":false}"#).unwrap();
    fs::write(items.join("65131E6F15DA7A3D7CC05ECEE7D8A2F9.item"), "\u{feff}{\"DisplayName\":\"Fortnite\",\"AppName\":\"Fortnite\",\"MainGameAppName\":\"\",\"CatalogNamespace\":\"fn\",\"CatalogItemId\":\"4fe75bbc5a674f4f9b356b5c90567da5\",\"LaunchExecutable\":\"FortniteGame/Binaries/Win64/FortniteBootstrapper.exe\",\"bIsExecutable\":true}").unwrap();
    let sl = launchers::epic_launch_with(&gd, &exe, Some(&items)).unwrap();
    assert_eq!(sl.url.as_deref(), Some("com.epicgames.launcher://apps/fn%3A4fe75bbc5a674f4f9b356b5c90567da5%3AFortnite?action=launch&silent=true"));
    assert_eq!(sl.id, "Fortnite");
    // (the add-on's record alone: not taken; the manifests then)
    fs::remove_file(items.join("65131E6F15DA7A3D7CC05ECEE7D8A2F9.item")).unwrap();
    assert_eq!(launchers::epic_launch_with(&gd, &exe, Some(&items)).unwrap().url.as_deref(), Some("com.epicgames.launcher://apps/FortniteReleaseBuilds?action=launch&silent=true"));
    // (recognized before with the add-on's link: made again at its start, game.json written; another
    // game's link left alone)
    let lib = t.join("content/Games/Fortnite"); fs::create_dir_all(&lib).unwrap();
    fs::write(lib.join("game.json"), serde_json::json!({ "title": "Fortnite", "launch": "com.epicgames.launcher://apps/92c300be291d4012bf8429d4f0b26f95?action=launch&silent=true",
        "sourceDir": gd.display().to_string(), "sourceExe": exe.display().to_string(), "store": "Epic Games" }).to_string()).unwrap();
    let now = launchers::epic_relink(&lib).unwrap();
    assert!(!now.contains("92c300be"), "{now}");
    let m: serde_json::Value = serde_json::from_str(&fs::read_to_string(lib.join("game.json")).unwrap()).unwrap();
    assert_eq!(m["launch"].as_str(), Some(now.as_str()));
    assert_eq!(m["title"], "Fortnite", "the rest kept");
    fs::write(lib.join("game.json"), r#"{"title":"X","launch":"steam://rungameid/1","sourceDir":"."}"#).unwrap();
    assert!(launchers::epic_relink(&lib).is_none());
    let _ = fs::remove_dir_all(&t);
}
