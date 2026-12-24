//! Trophies: every way a game gets into the system (Game Recognition from
//! each store / RPCS3, added by hand with each kind of shortcut, offline
//! copies) against every account state (none, Steam ID / key, RetroAchievements),
//! and what each one shows offline. (Part of trophies.rs's tests.)

use super::*;
use std::fs;
use std::path::{Path, PathBuf};

fn kv(b: &mut Vec<u8>, t: u8, n: &str) { b.push(t); b.extend_from_slice(n.as_bytes()); b.push(0); }
/// UserGameStatsSchema: achievements ACH_0..ACH_{n-1} as bits of stat 1
fn steam_schema_bin(appid: &str, n: usize) -> Vec<u8> {
    let mut b = Vec::new();
    kv(&mut b, 0, appid); kv(&mut b, 0, "stats"); kv(&mut b, 0, "1"); kv(&mut b, 0, "bits");
    for i in 0..n {
        kv(&mut b, 0, &i.to_string());
        kv(&mut b, 1, "name"); b.extend_from_slice(format!("ACH_{i}\0").as_bytes());
        kv(&mut b, 0, "display"); kv(&mut b, 0, "name"); kv(&mut b, 1, "english"); b.extend_from_slice(format!("Ach {i}\0").as_bytes()); b.push(8);
        kv(&mut b, 1, "hidden"); b.extend_from_slice(if i == n - 1 { b"1\0" } else { b"0\0" }); b.push(8);
        b.push(8);
    }
    b.extend_from_slice(&[8, 8, 8, 8, 8]);
    b
}
/// UserGameStats: these bits of stat 1 won at 1,700,000,000 + bit
fn steam_user_bin(bits: &[i64]) -> Vec<u8> {
    let mut b = Vec::new();
    let mask: i32 = bits.iter().map(|x| 1i32 << x).sum();
    kv(&mut b, 0, "cache"); kv(&mut b, 0, "1"); kv(&mut b, 2, "data"); b.extend_from_slice(&mask.to_le_bytes());
    kv(&mut b, 0, "AchievementTimes");
    for x in bits { kv(&mut b, 2, &x.to_string()); b.extend_from_slice(&((1_700_000_000 + x) as i32).to_le_bytes()); }
    b.extend_from_slice(&[8, 8, 8, 8]);
    b
}
fn tropusr(won: &[(u32, i64)], total: u32) -> Vec<u8> {
    let mut b = vec![0u8; 80];
    b[0..4].copy_from_slice(&0x818F54ADu32.to_be_bytes()); b[8..12].copy_from_slice(&1u32.to_be_bytes());
    b[48..52].copy_from_slice(&6u32.to_be_bytes()); b[52..56].copy_from_slice(&0x60u32.to_be_bytes());
    b[60..64].copy_from_slice(&total.to_be_bytes()); b[64..72].copy_from_slice(&80u64.to_be_bytes());
    for id in 0..total {
        let mut e = vec![0u8; 0x70];
        e[16..20].copy_from_slice(&id.to_be_bytes());
        if let Some((_, t)) = won.iter().find(|(i, _)| *i == id) {
            e[20..24].copy_from_slice(&1u32.to_be_bytes());
            e[32..40].copy_from_slice(&((t * 1_000_000 + 62_135_596_800_000_000) as u64).to_be_bytes());
        }
        b.extend_from_slice(&e);
    }
    b
}
fn w(p: &Path, data: impl AsRef<[u8]>) { fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, data).unwrap(); }
fn game(root: &Path, name: &str, meta: Option<serde_json::Value>) -> PathBuf {
    let d = root.join("Games").join(name); fs::create_dir_all(&d).unwrap();
    if let Some(m) = meta { fs::write(d.join("game.json"), m.to_string()).unwrap(); }
    d
}
fn off_probe(root: &Path) -> PathBuf { game(root, "OffProbe", Some(serde_json::json!({ "title": "Nothing Like It", "trophies": false }))) }
fn gref(d: &Path, title: &str, launch: &str) -> GameRef { GameRef { folder: d.display().to_string(), title: title.into(), launch: launch.into(), stamp: String::new() } }
fn link(at: &Path, target: &Path) { crate::medialib::write_link(at, target).unwrap(); }

/// (the tests here set the same folders of the "computer": one at a time)
static ENV_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[test]
fn permutations() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = std::env::temp_dir().join(format!("maxmb_tperm_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t);
    let p = |s: &str| t.join(s);
    // ---- the computer: Steam (appcache), the emulators' folders, RPCS3
    let steam = p("Steam");
    *STEAM_ROOT.lock().unwrap() = Some(Some(steam.clone()));
    for (k, v) in [("APPDATA", "AppData"), ("PUBLIC", "Public"), ("LOCALAPPDATA", "Local"), ("USERPROFILE", "User"), ("ProgramData", "ProgramData")] {
        std::env::set_var(k, p(v));
    }
    let me = "76561197960265829"; // account 101
    w(&steam.join("config/loginusers.vdf"), format!("\"users\"\n{{\n\"{me}\"\n{{\n\"MostRecent\"\t\t\"1\"\n}}\n}}\n"));
    let stats = steam.join("appcache/stats");
    // app 100: Steam's own files (3 achievements, the last hidden); won: bits 0 and 2
    w(&stats.join("UserGameStatsSchema_100.bin"), steam_schema_bin("100", 3));
    w(&stats.join("UserGameStats_101_100.bin"), steam_user_bin(&[0, 2]));
    // (another Steam account on this computer won only bit 1)
    w(&stats.join("UserGameStats_999_100.bin"), steam_user_bin(&[1]));
    let ctx = Ctx { tdir: p("cache"), sources: p("game_sources.json") };
    // app 200: only Steam's public list, kept (rarity for the grades)
    w(&ctx.tdir.join("schemas/steam_200.json"), serde_json::json!({ "response": { "achievements": [
        { "internal_name": "A_COMMON", "localized_name": "Common", "localized_desc": "d", "hidden": false, "icon": "c.jpg", "player_percent_unlocked": "55.0" },
        { "internal_name": "A_SILVER", "localized_name": "Uncommon", "localized_desc": "d", "hidden": false, "icon": "s.jpg", "player_percent_unlocked": "12.5" },
        { "internal_name": "A_GOLD", "localized_name": "Rare", "localized_desc": "d", "hidden": true, "icon": "g.jpg", "player_percent_unlocked": "3.1" } ] } }).to_string());

    let none = Accounts::default();
    let with_id = Accounts { steam_id: me.into(), ..Default::default() };
    let with_ra = Accounts { ra_user: "u".into(), ra_key: "k".into(), ..Default::default() };
    // (the stores' name lookups: RetroAchievements knows "Battlefield" and "Other",
    // Steam's store knows "Celeste" as app 504230)
    let ra_has = |t: &str, _: &RaHint| (t == "Battlefield" || t == "Other").then_some(77u64);
    let steam_find = |t: &str| (clean_title(t).to_lowercase() == "celeste").then(|| "504230".to_string());
    let nl = Lookups { ra_has: &ra_has, steam_find: &steam_find, steam_list: &|_| None };
    let all = Lookups { ra_has: &|_, _| Some(77), steam_find: &|_| Some("1".into()), steam_list: &|_| None };
    let src = |g: &GameRef, a: &Accounts| source_in(&ctx, a, g, &nl);
    let list = |g: &GameRef, a: &Accounts| source_in(&ctx, a, g, &nl).and_then(|s| local_list(&ctx.tdir, a, &g.title, &s, false)).map(|(_, l)| l);
    let earned = |l: &Vec<Trophy>| { let mut v: Vec<String> = l.iter().filter(|t| t.earned.is_some()).map(|t| t.id.clone()).collect(); v.sort(); v };
    let mut r: Vec<String> = Vec::new();
    let mut ok = |name: &str, c: bool, info: String| { if !c { r.push(format!("FAIL {name}: {info}")); } };

    // ---- 1. Game Recognition: a Steam library game (Steam's own files)
    let lib = p("Lib/steamapps/common/Game100"); fs::create_dir_all(&lib).unwrap();
    let g1 = gref(&game(&t, "G100", Some(serde_json::json!({ "title": "Game One", "store": "Steam", "steamAppId": "100", "launch": "steam://rungameid/100", "sourceDir": lib }))), "Game One", "steam://rungameid/100");
    ok("recognized Steam game: Steam source", src(&g1, &none) == Some(Src::Steam("100".into(), vec![lib.clone()])), format!("{:?}", src(&g1, &none)));
    let l = list(&g1, &with_id).unwrap();
    ok("Steam's own files: the list, hidden one, earned by this account", l.len() == 4 && l.iter().any(|t| t.id == "ACH_2" && t.hidden)
        && earned(&l) == vec!["ACH_0", "ACH_2"], format!("{:?}", earned(&l)));
    ok("no rarity known: Bronze, and the added Platinum (not earned)", l.iter().filter(|t| !t.auto_plat).all(|t| t.grade == "B")
        && l[0].auto_plat && l[0].name == "Game One Platinum Trophy" && l[0].earned.is_none(), String::new());
    // (a Steam account given with no file of its own here: never another account's; none given: the newest)
    let other = Accounts { steam_id: "76561197960265730".into(), ..Default::default() };
    let l2 = list(&g1, &other).unwrap();
    ok("an account given without its own file: not another account's", earned(&l2).is_empty(), format!("{:?}", earned(&l2)));
    let l3 = list(&g1, &Accounts::default()).unwrap();
    ok("no account given: the newest one on the computer", !earned(&l3).is_empty(), format!("{:?}", earned(&l3)));

    // ---- 2. Recognized Steam game Steam never ran here, nothing kept: no trophies (offline)
    let g2 = gref(&game(&t, "G300", Some(serde_json::json!({ "title": "Never Ran", "store": "Steam", "steamAppId": "300" }))), "Never Ran", "");
    ok("Steam game without any list (offline): not shown", src(&g2, &none).is_some() && list(&g2, &none).is_none(), String::new());

    // ---- 3. Recognized Steam game with only the kept public list + an emulator file (GSE)
    w(&p("AppData/GSE Saves/200/achievements.json"), r#"{"A_SILVER":{"earned":true,"earned_time":1700000100}}"#);
    // (an emulated copy: its app ID beside it, outside Steam's libraries)
    let ec = p("Copies/G200"); w(&ec.join("two.exe"), b"MZ"); w(&ec.join("steam_appid.txt"), "200\n");
    let g3 = gref(&game(&t, "G200", Some(serde_json::json!({ "title": "Two", "store": "Steam", "steamAppId": "200", "sourceDir": ec }))), "Two", "");
    let l = list(&g3, &none).unwrap();
    let grade = |id: &str| l.iter().find(|t| t.id == id).map(|t| t.grade.clone()).unwrap_or_default();
    ok("grades from rarity: 55% Bronze, 12.5% Silver, 3.1% Gold", grade("A_COMMON") == "B" && grade("A_SILVER") == "S" && grade("A_GOLD") == "G", String::new());
    ok("an emulated copy: its emulator's file read without any account", earned(&l) == vec!["A_SILVER"], format!("{:?}", earned(&l)));
    // (Steam's own copy of the same game: never the emulators' -- each copy its own)
    let lib2 = p("Lib/steamapps/common/Game200"); fs::create_dir_all(&lib2).unwrap();
    let g3s = gref(&game(&t, "G200s", Some(serde_json::json!({ "title": "Two", "store": "Steam", "steamAppId": "200", "sourceDir": lib2 }))), "Two", "");
    ok("Steam's copy: not the emulated copy's trophies", earned(&list(&g3s, &none).unwrap()).is_empty(), format!("{:?}", earned(&list(&g3s, &none).unwrap())));
    ok("copies told apart: Steam's, emulated, another store's", steam_copy(&[lib2.clone()]) == SteamCopy::Steam && steam_copy(&[ec.clone()]) == SteamCopy::Emu
        && steam_copy(&[p("Celeste")]) == SteamCopy::Other && steam_copy(&[]) == SteamCopy::Steam, String::new());

    // ---- 4. Added by hand: an offline copy (shortcut to its program; steam_appid.txt next to it)
    let cp = p("Copies/Two"); w(&cp.join("two.exe"), b"MZ"); w(&cp.join("steam_appid.txt"), "200\n");
    let d4 = game(&t, "Two (copy)", None); link(&d4.join("Two.xmbl"), &cp.join("two.exe"));
    let g4 = gref(&d4, "Two", "Two.xmbl");
    ok("hand-added offline copy: Steam app 200 found next to its program", matches!(src(&g4, &none), Some(Src::Steam(ref i, _)) if i == "200"), format!("{:?}", src(&g4, &none)));
    let l = list(&g4, &none).unwrap();
    ok("an emulated copy: the emulators' files kept by its app ID", earned(&l) == vec!["A_SILVER"], String::new());
    // (also with steam_emu.ini in a subfolder)
    let cp2 = p("Copies/Emu"); w(&cp2.join("bin/game.exe"), b"MZ"); w(&cp2.join("bin/steam_emu.ini"), "[Settings]\nAppId=100\n");
    let d4b = game(&t, "Emu", None); link(&d4b.join("Emu.xmbl"), &cp2.join("bin/game.exe"));
    ok("hand-added copy with steam_emu.ini", matches!(src(&gref(&d4b, "Emu", "Emu.xmbl"), &none), Some(Src::Steam(ref i, _)) if i == "100"), String::new());

    // ---- 5. An offline copy whose list is only its own steam_settings (no Steam, nothing kept)
    let cp3 = p("Copies/Four"); w(&cp3.join("four.exe"), b"MZ"); w(&cp3.join("steam_appid.txt"), "400");
    w(&cp3.join("steam_settings/achievements.json"), r#"[{"name":"F_ONE","displayName":"First","description":"d","hidden":0,"icon":"img/a.png"},{"name":"F_TWO","displayName":{"english":"Second"},"description":"d","hidden":"1","icon":"../../../secret.txt"}]"#);
    w(&cp3.join("steam_settings/img/a.png"), b"png");
    w(&p("AppData/Goldberg SteamEmu Saves/400/achievements.json"), r#"{"F_ONE":{"earned":true,"earned_time":"1700000200"}}"#);
    let d5 = game(&t, "Four", None); link(&d5.join("Four.xmbl"), &cp3.join("four.exe"));
    let l = list(&gref(&d5, "Four", "Four.xmbl"), &none).unwrap();
    ok("steam_settings list + Goldberg file", l.len() == 3 && earned(&l) == vec!["F_ONE"] && l.iter().any(|t| t.id == "F_TWO" && t.hidden && t.name == "Second"), format!("{l:?}"));
    ok("a picture outside steam_settings is never used", l.iter().find(|t| t.id == "F_TWO").map(|t| t.src.is_empty()).unwrap_or(false)
        && l.iter().find(|t| t.id == "F_ONE").map(|t| t.src.ends_with("a.png")).unwrap_or(false), String::new());

    // ---- 6. Added by hand with Steam's own .url shortcut
    let d6 = game(&t, "Url100", None); w(&d6.join("Game One.url"), "[InternetShortcut]\nURL=steam://rungameid/100\n");
    let g6 = gref(&d6, "Game One", "Game One.url");
    ok("hand-added Steam shortcut (.url): Steam app 100", matches!(src(&g6, &none), Some(Src::Steam(ref i, _)) if i == "100"), format!("{:?}", src(&g6, &none)));
    ok("…with the same trophies as the recognized one", list(&g6, &with_id).map(|l| earned(&l)) == Some(vec!["ACH_0".into(), "ACH_2".into()]), String::new());

    // ---- 7. Epic: recognized (its link) and by hand (.url); offline nothing is read
    let g7 = gref(&game(&t, "Fort", Some(serde_json::json!({ "title": "Fort", "store": "Epic Games", "launch": "com.epicgames.launcher://apps/fn%3A4fe7%3AFortnite?action=launch&silent=true" }))), "Fort", "");
    ok("recognized Epic game: Epic namespace", src(&g7, &none) == Some(Src::Epic("fn".into())), format!("{:?}", src(&g7, &none)));
    let d7 = game(&t, "Fort2", None); w(&d7.join("Fort.url"), "[InternetShortcut]\nURL=com.epicgames.launcher://apps/ns2%3Aitem%3AApp?action=launch\n");
    ok("hand-added Epic shortcut: Epic namespace", src(&gref(&d7, "Fort", "Fort.url"), &none) == Some(Src::Epic("ns2".into())), String::new());
    ok("Epic offline: nothing read (kept list shown instead)", list(&g7, &none).is_none(), String::new());

    // ---- 8. GOG: recognized, and by hand (goggame file next to its program)
    let gd = p("GOG/Quake"); w(&gd.join("goggame-1.info"), "\u{feff}{\"gameId\":\"1\",\"clientId\":\"c1\",\"name\":\"Quake\"}"); w(&gd.join("q.exe"), b"MZ");
    let g8 = gref(&game(&t, "Quake", Some(serde_json::json!({ "title": "Quake", "store": "GOG", "sourceDir": gd }))), "Quake", "");
    ok("recognized GOG game: product 1", matches!(src(&g8, &none), Some(Src::Gog(ref i, _)) if i == "1"), format!("{:?}", src(&g8, &none)));
    let d8 = game(&t, "Quake2", None); link(&d8.join("Quake.xmbl"), &gd.join("q.exe"));
    ok("hand-added GOG game: product 1", matches!(src(&gref(&d8, "Quake", "Quake.xmbl"), &none), Some(Src::Gog(ref i, _)) if i == "1"), String::new());

    // ---- 9. PS3 (RPCS3): installed in RPCS3, a disc copy elsewhere (Game Recognition's RPCS3), no trophies yet
    let rp = p("RPCS3"); w(&rp.join("rpcs3.exe"), b"MZ");
    let inst = rp.join("dev_hdd0/game/BLUS00001");
    w(&inst.join("USRDIR/EBOOT.BIN"), b"x"); fs::create_dir_all(inst.join("TROPDIR/NPWR00001_00")).unwrap();
    let tro = rp.join("dev_hdd0/home/00000001/trophy/NPWR00001_00");
    w(&tro.join("TROPCONF.SFM"), r#"<trophyconf><trophy id="000" hidden="no" ttype="P"><name>All</name><detail>d</detail></trophy><trophy id="001" hidden="no" ttype="G"><name>Big</name><detail>d</detail></trophy><trophy id="002" hidden="yes" ttype="B"><name>Sec</name><detail>d</detail></trophy></trophyconf>"#);
    w(&tro.join("TROPUSR.DAT"), tropusr(&[(1, 1_400_000_000)], 3));
    let g9 = gref(&game(&t, "PS3a", Some(serde_json::json!({ "title": "PS3 A", "titleId": "BLUS00001", "ps3Key": inst.join("USRDIR/EBOOT.BIN") }))), "PS3 A", "");
    ok("RPCS3-installed game: its trophy folder", src(&g9, &none) == Some(Src::Rpcs3(tro.clone())), format!("{:?}", src(&g9, &none)));
    let l = list(&g9, &none).unwrap();
    ok("PS3: own grades, own Platinum (none added), earned from TROPUSR", l.len() == 3 && l[0].grade == "P" && !l.iter().any(|t| t.auto_plat)
        && earned(&l) == vec!["1"] && l[2].hidden, format!("{l:?}"));
    let disc = p("Discs/BLUS00002");
    w(&disc.join("PS3_GAME/USRDIR/EBOOT.BIN"), b"x"); fs::create_dir_all(disc.join("PS3_GAME/TROPDIR/NPWR00001_00")).unwrap();
    let g9b = gref(&game(&t, "PS3b", Some(serde_json::json!({ "title": "PS3 B", "titleId": "BLUS00002", "ps3Key": disc.join("PS3_GAME/USRDIR/EBOOT.BIN") }))), "PS3 B", "");
    ok("disc copy outside RPCS3, RPCS3 unknown: no trophies", src(&g9b, &none).is_none(), String::new());
    w(&ctx.sources, serde_json::json!({ "records": [{ "rpcs3": rp.join("rpcs3.exe") }] }).to_string());
    ok("…found once Game Recognition knows RPCS3", src(&g9b, &none) == Some(Src::Rpcs3(tro.clone())), format!("{:?}", src(&g9b, &none)));
    let inst3 = rp.join("dev_hdd0/game/BLUS00003"); w(&inst3.join("USRDIR/EBOOT.BIN"), b"x"); fs::create_dir_all(inst3.join("TROPDIR/NPWR00003_00")).unwrap();
    let g9c = gref(&game(&t, "PS3c", Some(serde_json::json!({ "title": "PS3 C", "titleId": "BLUS00003", "ps3Key": inst3.join("USRDIR/EBOOT.BIN") }))), "PS3 C", "");
    ok("PS3 game never started (no trophy folder yet): none", src(&g9c, &with_ra).is_none(), String::new());

    // ---- 10. A plain game added by hand (no store, no Steam ID next to it): the accounts decide
    let pd = p("Plain"); w(&pd.join("x.exe"), b"MZ");
    let d10 = game(&t, "Battlefield", None); link(&d10.join("bf.xmbl"), &pd.join("x.exe"));
    let g10 = gref(&d10, "Battlefield", "bf.xmbl");
    ok("plain game, no accounts: no trophies", src(&g10, &none).is_none(), String::new());
    ok("plain game, Steam account only: no trophies", src(&g10, &with_id).is_none(), String::new());
    ok("plain game, RetroAchievements linked: RetroAchievements", src(&g10, &with_ra) == Some(Src::RaGame(77)), String::new());
    ok("plain game on RetroAchievements: RetroAchievements", source_in(&ctx, &with_ra, &gref(&d10, "Other", "bf.xmbl"), &nl) == Some(Src::RaGame(77)), String::new());
    // (a store game never falls to RetroAchievements)
    ok("recognized Steam game with RA linked: still Steam", matches!(source_in(&ctx, &with_ra, &g1, &all), Some(Src::Steam(..))), String::new());

    ok("plain game RetroAchievements doesn't know: no trophies", src(&gref(&d10, "Unknown Thing", "bf.xmbl"), &with_ra).is_none(), String::new());

    // ---- 10b. A copy Epic Games installed (its .egstore, no .mancpn, as Goat Simulator 3) shipping a
    // Steam app ID too: its game not known (nor to the Epic account): Steam's list by its name, as
    // another store's copy (never an emulated one by its steam_appid.txt); with its .mancpn, Epic's
    let ed = p("Epic/Celeste"); w(&ed.join("Celeste.exe"), b"MZ"); w(&ed.join("steam_appid.txt"), b"504230");
    w(&ed.join(".egstore/99D8.manifest"), b"x");
    let de = game(&t, "CelesteEpic", None); link(&de.join("c.xmbl"), &ed.join("Celeste.exe"));
    let ge = gref(&de, "Celeste", "c.xmbl");
    ok("Epic copy without its .mancpn: Steam's list by its name, another store's copy", matches!(src(&ge, &with_id), Some(Src::Steam(ref i, ref d)) if i == "504230" && steam_copy(d) == SteamCopy::Other), format!("{:?}", src(&ge, &with_id)));
    w(&ed.join(".egstore/AB.mancpn"), br#"{"CatalogNamespace":"celns","AppName":"Celeste"}"#);
    ok("Epic copy with its .mancpn: Epic's", src(&ge, &with_id) == Some(Src::Epic("celns".into())), format!("{:?}", src(&ge, &with_id)));

    // ---- 12. Games with no list of their own: the official game's by name
    // (an unofficial PS3 version: RPCS3's trophy folder of the game with its name, so it can be won)
    let uo = p("Mods/Big Game [Unofficial]"); w(&uo.join("USRDIR/EBOOT.BIN"), b"x");
    w(&tro.join("TROPCONF.SFM"), r#"<trophyconf><title-name>Big Game&#8482;</title-name><trophy id="000" hidden="no" ttype="P"><name>All</name><detail>d</detail></trophy><trophy id="001" hidden="no" ttype="G"><name>Big</name><detail>d</detail></trophy><trophy id="002" hidden="yes" ttype="B"><name>Sec</name><detail>d</detail></trophy></trophyconf>"#);
    let g12 = gref(&game(&t, "BigUnofficial", Some(serde_json::json!({ "title": "Big Game (Unofficial Port)", "titleId": "BLUS99999", "ps3Key": uo.join("USRDIR/EBOOT.BIN") }))), "Big Game (Unofficial Port)", "");
    ok("unofficial PS3 version (no TROPDIR): the official game's RPCS3 trophies by name", src(&g12, &none) == Some(Src::Rpcs3(tro.clone())), format!("{:?}", src(&g12, &none)));
    ok("…earned in RPCS3 count", list(&g12, &none).map(|l| earned(&l)) == Some(vec!["1".into()]), String::new());
    // (a PC recompilation named like a PS3 game played in RPCS3)
    let rc = p("Recomp"); w(&rc.join("big.exe"), b"MZ");
    let d12 = game(&t, "Big Recomp", None); link(&d12.join("Big.xmbl"), &rc.join("big.exe"));
    // (its list alone, its own: never what the RPCS3 copy won -- each copy its own)
    let rs = src(&gref(&d12, "Big Game - Recompiled v1.2", "Big.xmbl"), &none);
    ok("hand-added recompilation: the RPCS3 game's list with its name, its own", matches!(&rs, Some(Src::Local(l)) if l.kind == "ps3name" && l.list == tro && l.won.is_empty()), format!("{rs:?}"));
    if let Some(Src::Local(l)) = &rs {
        let ls = local_set(&p("cache"), l, false).unwrap_or_default();
        ok("its list, nothing won from the RPCS3 copy", !ls.is_empty() && ls.iter().all(|t| t.earned.is_none()), format!("{}", ls.len()));
    }
    // (a game named like a Steam game: Steam's list, won through its emulator files / the account)
    let ce = p("Celeste"); w(&ce.join("celeste.exe"), b"MZ");
    let d12b = game(&t, "Celeste", None); link(&d12b.join("c.xmbl"), &ce.join("celeste.exe"));
    ok("hand-added game known on Steam by name: Steam app", matches!(src(&gref(&d12b, "Celeste (Decrypted)", "c.xmbl"), &none), Some(Src::Steam(ref i, _)) if i == "504230"), String::new());
    // (the log: how it was told -- By Name, which name, where --, and the source as it's written)
    let _ = src_how_take();
    let cs = src(&gref(&d12b, "Celeste (Decrypted)", "c.xmbl"), &none);
    let how = src_how_take();
    ok("the log: a game found by its name is told so", how.starts_with("By Name (Steam: \"Celeste"), how.clone());
    ok("the log: its source as written", cs.as_ref().map(|s| src_desc(s, &gref(&d12b, "Celeste", "c.xmbl"))).unwrap_or_default().starts_with("Steam (app 504230)"),
        cs.as_ref().map(|s| src_desc(s, &gref(&d12b, "Celeste", "c.xmbl"))).unwrap_or_default());
    let _ = src_how_take(); let _ = src_why_take();
    let _ = src(&gref(&off_probe(&t), "Nothing Like It", ""), &none);
    ok("the log: why a game has none", src_why_take().contains("Trophies are Off"), String::new());
    let lp = log_path(Path::new("/Steam/appcache/stats/UserGameStats_40071_504230.bin"));
    ok("the log: a Steam account's file named as it is (Steam IDs are public)", lp.ends_with("UserGameStats_40071_504230.bin"), lp.clone());
    let lg = log_path(Path::new("/Galaxy/Applications/5318/Gameplay/46988000000000/gameplay.db"));
    ok("the log: no GOG user's ID", !lg.contains("46988") && lg.ends_with("gameplay.db"), lg.clone());
    // (an emulated console's game: RetroAchievements' list alone -- none until its account is given --,
    // never Steam's of its name)
    let snes = game(&t, "CelesteSnes", Some(serde_json::json!({ "title": "Celeste", "console": "SNES", "emuGame": "x.sfc" })));
    ok("an emulated console's game without RetroAchievements: none, not Steam's by name", src(&gref(&snes, "Celeste", ""), &none).is_none(), String::new());
    ok("titles cleaned for matching", clean_title("Big Game - Recompiled v1.2 [PC]") == "Big Game" && clean_title("Celeste (Decrypted)") == "Celeste", clean_title("Big Game - Recompiled v1.2 [PC]"));

    // ---- 13. Game Settings > Trophies Off: no trophies, whatever the source
    let off = game(&t, "Off100", Some(serde_json::json!({ "title": "Game One", "store": "Steam", "steamAppId": "100", "trophies": false })));
    ok("Trophies Off: none", src(&gref(&off, "Game One", ""), &with_id).is_none() && !enabled(&gref(&off, "Game One", "")), String::new());
    ok("Trophies On (or not set): listed", enabled(&g1), String::new());

    // ---- 11. Winning while the game runs: the files change, the new ones (and the Platinum last)
    let before = TrophySet { trophies: list(&g3, &none).unwrap(), ..Default::default() };
    w(&p("AppData/GSE Saves/200/achievements.json"), r#"{"A_SILVER":{"earned":true,"earned_time":1700000100},"A_COMMON":{"earned":true,"earned_time":1700000300},"A_GOLD":{"earned":true,"earned_time":1700000400}}"#);
    let after = TrophySet { trophies: list(&g3, &none).unwrap(), ..Default::default() };
    let won: Vec<String> = newly_won(&before, &after).iter().map(|t| t.id.clone()).collect();
    ok("new trophies in order, the added Platinum last", won == vec!["A_COMMON", "A_GOLD", "__platinum"], format!("{won:?}"));
    let st = stamp_of_files(&with_id, &Src::Steam("200".into(), vec![ec.clone()]));
    ok("the watched files include the emulator file", st.iter().any(|f| f.ends_with("GSE Saves/200/achievements.json") || f.ends_with("GSE Saves\\200\\achievements.json")), format!("{st:?}"));
    ok("PS3: TROPUSR.DAT is watched", stamp_of_files(&none, &Src::Rpcs3(tro.clone())) == vec![tro.join("TROPUSR.DAT")], String::new());

    *STEAM_ROOT.lock().unwrap() = None;
    let _ = fs::remove_dir_all(&t);
    assert!(r.is_empty(), "\n{}", r.join("\n"));
}

/// Sudden changes while the System runs: Steam's and the emulators' trophy
/// files deleted or damaged, the kept lists deleted, a game deleted outside
/// the System, Trophies turned off, and trophies won in several ways.
#[test]
fn sudden_changes_and_winning() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = std::env::temp_dir().join(format!("maxmb_tsud_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t);
    let p = |s: &str| t.join(s);
    let steam = p("Steam");
    *STEAM_ROOT.lock().unwrap() = Some(Some(steam.clone()));
    for (k, v) in [("APPDATA", "AppData"), ("PUBLIC", "Public"), ("LOCALAPPDATA", "Local"), ("USERPROFILE", "User"), ("ProgramData", "ProgramData")] { std::env::set_var(k, p(v)); }
    let me = "76561197960265829";
    w(&steam.join("config/loginusers.vdf"), format!("\"users\"\n{{\n\"{me}\"\n{{\n\"MostRecent\"\t\t\"1\"\n}}\n}}\n"));
    let stats = steam.join("appcache/stats");
    w(&stats.join("UserGameStatsSchema_100.bin"), steam_schema_bin("100", 4));
    w(&stats.join("UserGameStats_101_100.bin"), steam_user_bin(&[0]));
    let ctx = Ctx { tdir: p("cache"), sources: p("game_sources.json") };
    let acc = Accounts { steam_id: me.into(), ..Default::default() };
    let nl = Lookups { ra_has: &|_, _| None, steam_find: &|_| None, steam_list: &|_| None };
    let lib = p("Lib/steamapps/common/Game100"); fs::create_dir_all(&lib).unwrap();
    let gdir = game(&t, "G100", Some(serde_json::json!({ "title": "Game One", "store": "Steam", "steamAppId": "100", "sourceDir": lib })));
    let g = gref(&gdir, "Game One", "steam://rungameid/100");
    let read = || source_in(&ctx, &acc, &g, &nl).and_then(|s| local_list(&ctx.tdir, &acc, &g.title, &s, false)).map(|(_, l)| l);
    let won = |l: &Vec<Trophy>| { let mut v: Vec<String> = l.iter().filter(|t| t.earned.is_some()).map(|t| t.id.clone()).collect(); v.sort(); v };
    let mut rec = Record::default();
    let none: HashSet<String> = HashSet::new();

    // ---- winning: one at first, then two more, then all (the Platinum comes with the last)
    let mut l = read().unwrap(); record_apply(&mut rec, &acc, "steam", &none, &mut l);
    assert_eq!(won(&l), vec!["ACH_0"], "one trophy won");
    let t0 = l.iter().find(|t| t.id == "ACH_0").unwrap().earned;
    w(&stats.join("UserGameStats_101_100.bin"), steam_user_bin(&[0, 1, 2]));
    let mut l = read().unwrap(); record_apply(&mut rec, &acc, "steam", &none, &mut l);
    assert_eq!(won(&l), vec!["ACH_0", "ACH_1", "ACH_2"], "two more won");
    assert_eq!(l.iter().find(|t| t.id == "ACH_0").unwrap().earned, t0, "the first one keeps its time");
    assert!(l.iter().find(|t| t.auto_plat).unwrap().earned.is_none(), "no Platinum before the last one");
    w(&stats.join("UserGameStats_101_100.bin"), steam_user_bin(&[0, 1, 2, 3]));
    let mut l = read().unwrap(); record_apply(&mut rec, &acc, "steam", &none, &mut l);
    assert!(l.iter().all(|t| t.earned.is_some()), "all won: the Platinum too ({:?})", won(&l));

    // ---- Steam's file with the won trophies deleted: nothing in the files, the record keeps them
    fs::remove_file(stats.join("UserGameStats_101_100.bin")).unwrap();
    let mut l = read().expect("the list is still there");
    assert!(l.iter().filter(|t| !t.auto_plat).all(|t| t.earned.is_none()), "the files show nothing won");
    record_apply(&mut rec, &acc, "steam", &none, &mut l);
    assert_eq!(l.iter().filter(|t| !t.auto_plat && t.earned.is_some()).count(), 4, "the record keeps them won");

    // ---- the same file damaged (cut short, rubbish): nothing breaks
    for bad in [&b""[..], &b"\x00\x01\x02"[..], &[0xffu8; 300][..]] {
        w(&stats.join("UserGameStats_101_100.bin"), bad);
        let _ = read();
    }
    let _ = fs::remove_file(stats.join("UserGameStats_101_100.bin"));
    // ---- Steam's list of the game's trophies deleted / damaged: no list, nothing breaks
    let schema = fs::read(stats.join("UserGameStatsSchema_100.bin")).unwrap();
    w(&stats.join("UserGameStatsSchema_100.bin"), &schema[..schema.len() / 3]);
    let _ = read();
    fs::remove_file(stats.join("UserGameStatsSchema_100.bin")).unwrap();
    assert!(read().is_none(), "no list without Steam's file (and no kept one)");
    // (back again: read again as before)
    w(&stats.join("UserGameStatsSchema_100.bin"), &schema);
    assert_eq!(read().unwrap().iter().filter(|t| !t.auto_plat).count(), 4);

    // ---- a kept public list damaged or deleted
    w(&ctx.tdir.join("schemas/steam_200.json"), "{ not json");
    let ec = p("Copies/G200"); w(&ec.join("two.exe"), b"MZ"); w(&ec.join("steam_appid.txt"), "200\n");
    let g2 = gref(&game(&t, "G200", Some(serde_json::json!({ "title": "Two", "store": "Steam", "steamAppId": "200", "sourceDir": ec }))), "Two", "");
    let read2 = || source_in(&ctx, &acc, &g2, &nl).and_then(|s| local_list(&ctx.tdir, &acc, &g2.title, &s, false)).map(|(_, l)| l);
    assert!(read2().is_none(), "a damaged kept list is no list");
    w(&ctx.tdir.join("schemas/steam_200.json"), serde_json::json!({ "response": { "achievements": [
        { "internal_name": "A", "localized_name": "A", "localized_desc": "d", "hidden": false, "icon": "a.jpg", "player_percent_unlocked": "50.0" },
        { "internal_name": "B", "localized_name": "B", "localized_desc": "d", "hidden": false, "icon": "b.jpg", "player_percent_unlocked": "2.0" } ] } }).to_string());
    // ---- an emulator's file: won, then the file damaged, then deleted
    let emu = p("AppData/GSE Saves/200/achievements.json");
    w(&emu, r#"{"A":{"earned":true,"earned_time":1700000100},"B":{"earned":false,"earned_time":0}}"#);
    let mut rec2 = Record::default();
    let mut l = read2().unwrap(); record_apply(&mut rec2, &acc, "steam", &none, &mut l);
    assert_eq!(won(&l), vec!["A"]);
    w(&emu, "{\"A\":{\"earned\":tr");
    let mut l = read2().unwrap(); record_apply(&mut rec2, &acc, "steam", &none, &mut l);
    assert_eq!(won(&l), vec!["A"], "a damaged emulator file: the record keeps what was won");
    fs::remove_file(&emu).unwrap();
    let mut l = read2().unwrap(); record_apply(&mut rec2, &acc, "steam", &none, &mut l);
    assert_eq!(won(&l), vec!["A"], "the emulator file deleted: still won");
    // (won again on another emulator, with another time: the first time stays)
    w(&p("Public/Documents/Steam/CODEX/200/achievements.ini"), "[A]\nAchieved=1\nUnlockTime=1800000000\n[B]\nAchieved=1\nUnlockTime=1800000001\n");
    let mut l = read2().unwrap(); record_apply(&mut rec2, &acc, "steam", &none, &mut l);
    assert!(won(&l).contains(&"B".to_string()), "another emulator's file read too ({:?})", won(&l));
    assert_eq!(rec2.won["A"].t, 1700000100, "the time first seen stays");

    // ---- Trophies turned off for the game, then on
    assert!(enabled(&g));
    crate::library::patch_meta(&gdir, &[("trophies", serde_json::json!(false))]).unwrap();
    assert!(!enabled(&g), "Trophies Off: the game isn't read");
    crate::library::patch_meta(&gdir, &[("trophies", serde_json::json!(true))]).unwrap();
    assert!(enabled(&g));
    // ---- its game.json damaged, then the whole game folder deleted outside the System
    w(&gdir.join("game.json"), "{{{{");
    let _ = source_in(&ctx, &acc, &g, &nl); let _ = enabled(&g);
    fs::remove_dir_all(&gdir).unwrap();
    let _ = enabled(&g);
    assert!(source_in(&ctx, &acc, &g, &nl).and_then(|s| local_list(&ctx.tdir, &acc, &g.title, &s, false)).map(|(_, l)| l.len()).unwrap_or(0) <= 5, "a deleted game: nothing breaks");
    // ---- the record's file: written, read back, damaged, deleted
    let rf = p("cache/earned/u/x.json");
    fs::create_dir_all(rf.parent().unwrap()).unwrap();
    record_save(&rf, &rec);
    assert_eq!(record_load(&rf).unwrap().won.len(), rec.won.len());
    w(&rf, "nope"); assert!(record_load(&rf).is_none(), "a damaged record is read as none");
    fs::remove_file(&rf).unwrap(); assert!(record_load(&rf).is_none());
    let _ = fs::remove_dir_all(&t);
}

/// Every kind of Steam emulator: its game found to be its Steam game (the app ID from
/// its own files), its file of trophies won found and read, Steam never asked for it,
/// and a trophy won while it runs seen (the file watched, read again).
#[test]
fn every_steam_emulator() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = std::env::temp_dir().join(format!("maxmb_temu_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t);
    let p = |s: &str| t.join(s);
    *STEAM_ROOT.lock().unwrap() = Some(Some(p("Steam")));
    for (k, v) in [("APPDATA", "AppData"), ("PUBLIC", "Public"), ("LOCALAPPDATA", "Local"), ("USERPROFILE", "User"), ("ProgramData", "ProgramData")] { std::env::set_var(k, p(v)); }
    let ctx = Ctx { tdir: p("cache"), sources: p("game_sources.json") };
    // (a Steam ID and a key: Steam could be asked, but isn't for these)
    let acc = Accounts { steam_id: "76561197960265829".into(), steam_key: "k".into(), ..Default::default() };
    let nl = Lookups { ra_has: &|_, _| None, steam_find: &|_| None, steam_list: &|_| None };
    let (t1, t2) = (1_700_000_001i64, 1_700_000_002i64);
    let json = |b: bool| format!(r#"{{"A":{{"earned":true,"earned_time":{t1}}},"B":{{"earned":{b},"earned_time":{}}}}}"#, if b { t2 } else { 0 });
    let sect = |b: bool| format!("[A]\nAchieved=1\nUnlockTime={t1}\n[B]\nAchieved={}\nUnlockTime={}\n", b as u8, if b { t2 } else { 0 });
    let hex = |x: i64| (x as u32).to_le_bytes().iter().map(|b| format!("{b:02X}")).collect::<String>();
    let sse = |b: bool| { let mut v = Vec::new(); let n = if b { 2 } else { 1 }; v.extend_from_slice(&(n as i32).to_le_bytes());
        for (name, tm) in [("A", t1), ("B", t2)].into_iter().take(n) { let mut e = [0u8; 24]; e[0..4].copy_from_slice(&crc32(name).to_le_bytes()); e[8..12].copy_from_slice(&(tm as i32).to_le_bytes()); e[20..24].copy_from_slice(&1i32.to_le_bytes()); v.extend_from_slice(&e); } v };
    struct Emu { name: &'static str, id: &'static str, game: Vec<(String, String)>, save: String, one: Vec<u8>, two: Vec<u8> }
    let e = |name, id: &'static str, game: &[(&str, String)], save: String, one: Vec<u8>, two: Vec<u8>| Emu { name, id, game: game.iter().map(|(a, b)| (a.to_string(), b.clone())).collect(), save, one, two };
    let emus = vec![
        e("Goldberg", "301", &[("steam_appid.txt", "301".into())], "AppData/Goldberg SteamEmu Saves/301/achievements.json".into(), json(false).into(), json(true).into()),
        e("Goldberg (GSE)", "302", &[("steam_settings/steam_appid.txt", "302".into())], "AppData/GSE Saves/302/achievements.json".into(), json(false).into(), json(true).into()),
        e("Goldberg (saves in the game's folder)", "303", &[("steam_appid.txt", "303".into()), ("steam_settings/local_save.txt", "saves".into())], "GAME/saves/303/achievements.json".into(), json(false).into(), json(true).into()),
        e("CODEX", "304", &[("steam_emu.ini", "[Settings]\nAppId=304\n".into())], "Public/Documents/Steam/CODEX/304/achievements.ini".into(), sect(false).into(), sect(true).into()),
        e("CODEX (AppData)", "305", &[("steam_emu.ini", "[Settings]\nAppId=305\n".into())], "AppData/Steam/CODEX/305/achievements.ini".into(), sect(false).into(), sect(true).into()),
        e("RUNE", "306", &[("steam_emu.ini", "[Settings]\nAppId=306\n".into())], "Public/Documents/Steam/RUNE/306/achievements.ini".into(), sect(false).into(), sect(true).into()),
        e("EMPRESS", "307", &[("steam_emu.ini", "[Settings]\nAppId=307\n".into())], "AppData/EMPRESS/307/remote/307/achievements.json".into(), json(false).into(), json(true).into()),
        e("EMPRESS (Public)", "308", &[("steam_appid.txt", "308".into())], "Public/Documents/EMPRESS/308/remote/308/achievements.json".into(), json(false).into(), json(true).into()),
        e("OnlineFix", "309", &[("OnlineFix.ini", "[Main]\nRealAppId=309\nFakeAppId=480\n".into())], "Public/Documents/OnlineFix/309/Stats/Achievements.ini".into(),
            format!("[A]\nachieved=true\ntimestamp={t1}\n").into(), format!("[A]\nachieved=true\ntimestamp={t1}\n[B]\nachieved=true\ntimestamp={t2}\n").into()),
        e("SKIDROW", "310", &[("steam_api.ini", "[Settings]\nAppId=310\n".into())], "Local/SKIDROW/310/Stats/achiev.ini".into(),
            format!("[SteamAchievements]\nCount=2\n[A]\nAchieved=1\nUnlockTime={}\n", hex(t1)).into(), format!("[SteamAchievements]\nCount=2\n[A]\nAchieved=1\nUnlockTime={}\n[B]\nAchieved=1\nUnlockTime={}\n", hex(t1), hex(t2)).into()),
        e("SKIDROW (Documents)", "311", &[("steam_api.ini", "[Settings]\nAppId=311\n".into())], "User/Documents/SKIDROW/311/SteamEmu/UserStats/achiev.ini".into(), sect(false).into(), sect(true).into()),
        e("CreamAPI", "312", &[("cream_api.ini", "[config]\nappid = 312\n".into())], "AppData/CreamAPI/312/stats/CreamAPI.Achievements.cfg".into(),
            format!("[A]\nachieved=true\nunlocktime={t1}\n").into(), format!("[A]\nachieved=true\nunlocktime={t1}\n[B]\nachieved=true\nunlocktime={t2}\n").into()),
        e("SmartSteamEmu", "313", &[("SmartSteamEmu.ini", "[Launcher]\nAppId = 313\n".into())], "AppData/SmartSteamEmu/313/stats.bin".into(), sse(false), sse(true)),
        e("ALI213", "314", &[("ALI213.ini", "[Settings]\nAppID = 314\nSaveType = 0\nPlayerName = Maxi\n".into())], "GAME/Profile/Maxi/Stats/achievements.ini".into(), sect(false).into(), sect(true).into()),
        e("Hoodlum", "315", &[("hlm.ini", "[GameSettings]\nAppId=315\nUserDataFolder=.\n".into())], "GAME/SteamEmu/UserStats/achiev.ini".into(),
            format!("[Achievements]\nA=1\nB=0\n[AchievementsUnlockTimes]\nA={t1}\nB=0\n").into(), format!("[Achievements]\nA=1\nB=1\n[AchievementsUnlockTimes]\nA={t1}\nB={t2}\n").into()),
        e("DARKSiDERS", "316", &[("ds.ini", "[GameSettings]\nAppId=316\nUserDataFolder=mydocs\nUserName=Maxi\n".into())], "User/Documents/Maxi/316/SteamEmu/achiev.ini".into(),
            format!("[Achievements]\nA=1\n[AchievementsUnlockTimes]\nA={t1}\n").into(), format!("[Achievements]\nA=1\nB=1\n[AchievementsUnlockTimes]\nA={t1}\nB={t2}\n").into()),
        e("RLD! / 3DM", "317", &[("steam_appid.txt", "317".into())], "ProgramData/Steam/RLD!/317/Stats/achievements.ini".into(),
            format!("[State]\nA=0101\nB=0000\n[Time]\nA={}\n", hex(t1)).into(), format!("[State]\nA=0101\nB=0101\n[Time]\nA={}\nB={}\n", hex(t1), hex(t2)).into()),
        e("TENOKE", "318", &[("Game_Data/Plugins/x86_64/tenoke.ini", "[TENOKE]\nid = 318\n".into())], "GAME/SteamData/user_stats.ini".into(),
            format!("[ACHIEVEMENTS]\n\"A\" = {{unlocked = true, time = {t1}}}\n").into(), format!("[ACHIEVEMENTS]\n\"A\" = {{unlocked = true, time = {t1}}}\n\"B\" = {{unlocked = true, time = {t2}}}\n").into()),
        e("TENOKE (AppData)", "319", &[("tenoke.ini", "id = 319\n".into())], "AppData/TENOKE/319/achievements.toml".into(),
            format!("\"A\" = {{unlocked = true, time = {t1}}}\n").into(), format!("\"A\" = {{unlocked = true, time = {t1}}}\n\"B\" = {{unlocked = true, time = {t2}}}\n").into()),
    ];
    let mut fails: Vec<String> = Vec::new();
    for em in &emus {
        // (Steam's public list of the game's trophies, kept: A, B, C)
        let achs: Vec<serde_json::Value> = ["A", "B", "C"].iter().map(|n|
            serde_json::json!({ "internal_name": n, "localized_name": n, "localized_desc": "d", "hidden": false, "icon": "", "player_percent_unlocked": "50.0" })).collect();
        w(&ctx.tdir.join(format!("schemas/steam_{}.json", em.id)), serde_json::json!({ "response": { "achievements": achs } }).to_string());
        let gd = p(&format!("Games/{}", em.id));
        w(&gd.join("Game.exe"), b"MZ");
        for (rel, c) in &em.game { w(&gd.join(rel), c); }
        let save = if let Some(r) = em.save.strip_prefix("GAME/") { gd.join(r) } else { p(&em.save) };
        w(&save, &em.one);
        let g = gref(&game(&t, &format!("E{}", em.id), Some(serde_json::json!({ "title": em.name, "sourceDir": gd, "sourceExe": gd.join("Game.exe") }))), em.name, "");
        let src = source_in(&ctx, &acc, &g, &nl);
        let Some(Src::Steam(id, dirs)) = src.clone() else { fails.push(format!("{}: not found to be a Steam game ({src:?})", em.name)); continue };
        if id != em.id { fails.push(format!("{}: app ID {id}, not {}", em.name, em.id)); continue; }
        let files = steam_stamp_files(&acc, &id, &dirs);
        if !files.iter().any(|f| f == &save) { fails.push(format!("{}: its file isn't found ({files:?})", em.name)); continue; }
        if asks_stores(&acc, &g, src.as_ref().unwrap()) { fails.push(format!("{}: Steam would be asked", em.name)); }
        let won = || { let l = local_list(&ctx.tdir, &acc, em.name, src.as_ref().unwrap(), false).map(|(_, l)| l).unwrap_or_default();
            let mut v: Vec<(String, Option<i64>)> = l.iter().filter(|t| t.earned.is_some() && !t.auto_plat).map(|t| (t.id.clone(), t.earned)).collect(); v.sort(); v };
        let a = won();
        if a != vec![("A".to_string(), Some(t1))] { fails.push(format!("{}: won at first {a:?}", em.name)); continue; }
        // (B won while the game runs: the file changes, read again)
        w(&save, &em.two);
        let b = won();
        if b != vec![("A".to_string(), Some(t1)), ("B".to_string(), Some(t2))] { fails.push(format!("{}: won after {b:?}", em.name)); }
    }
    let _ = fs::remove_dir_all(&t);
    assert!(fails.is_empty(), "{} of {} emulators failed:\n{}", fails.len(), emus.len(), fails.join("\n"));
}

/// A PS3 disc image Game Recognition found in one RPCS3's game list, its shortcut starting
/// that RPCS3 (Minecraft, with "Little Big Planet 2"'s), while the RPCS3 Game Recognition
/// keeps is another one: its trophies are in the first one's dev_hdd0, found by the game's NP ID.
#[test]
fn a_disc_image_played_in_another_rpcs3() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _iso = crate::ps3::ISO_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = std::env::temp_dir().join(format!("maxmb_tiso_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t);
    let p = |s: &str| t.join(s);
    crate::ps3::set_iso_cache(p("cache/ps3iso"));
    // the RPCS3 the game is played in (its trophies there, under a name of RPCS3's own), and the one kept
    let used = p("Little Big Planet 2"); w(&used.join("rpcs3.exe"), b"MZ");
    let tro = used.join("dev_hdd0/home/00000001/trophy/NPWR05636_00");
    w(&tro.join("TROPCONF.SFM"), "<trophyconf><title-name>MC PS3 Ed.</title-name><trophy id=\"000\" ttype=\"B\"><name>Taking Inventory</name></trophy></trophyconf>");
    w(&tro.join("TROPUSR.DAT"), tropusr(&[(0, 1_700_000_000)], 1));
    let kept = p("Uncharted 3"); w(&kept.join("rpcs3.exe"), b"MZ"); fs::create_dir_all(kept.join("dev_hdd0/home/00000001/trophy")).unwrap();
    let ctx = Ctx { tdir: p("cache/trophies"), sources: p("game_sources.json") };
    w(&ctx.sources, serde_json::json!({ "entries": [], "rpcs3": kept.join("rpcs3.exe").display().to_string() }).to_string());
    // the image (its files copied once, as Game Recognition does)
    let iso = p("Minecraft (USA).dec.iso");
    w(&iso, crate::iso::tests::make_iso(&[("PS3_GAME/PARAM.SFO", b"sfo"), ("PS3_GAME/TROPDIR/NPWR05636_00/TROPHY.TRP", b"trp")]));
    let _ = crate::ps3::iso_game(&iso);
    let gd = game(&t, "Minecraft", Some(serde_json::json!({ "title": "Minecraft: PlayStation®3 Edition", "console": "PS3", "titleId": "BLUS31426",
        "ps3Key": iso.display().to_string().replace('\\', "/"), "sourceDir": iso.display().to_string(), "launch": "Minecraft.xmbl" })));
    link(&gd.join("Minecraft.xmbl"), &used.join("rpcs3.exe"));
    let g = gref(&gd, "Minecraft: PlayStation®3 Edition", "Minecraft.xmbl");
    let nl = Lookups { ra_has: &|_, _| None, steam_find: &|_| None, steam_list: &|_| None };
    let src = source_in(&ctx, &Accounts::default(), &g, &nl);
    assert_eq!(src, Some(Src::Rpcs3(tro.clone())), "the shortcut's RPCS3's trophy folder");
    let l = local_list(&ctx.tdir, &Accounts::default(), &g.title, src.as_ref().unwrap(), false).map(|(_, l)| l).unwrap();
    assert!(l.iter().any(|t| t.name == "Taking Inventory" && t.earned.is_some()));
    let _ = fs::remove_dir_all(&t);
}

#[test]
fn each_copy_its_own_trophies() {
    let t = std::env::temp_dir().join(format!("maxmb_tcopies_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t);
    // ---- the stores' emulators in a copy's folders (or just under them)
    let d = |n: &str| t.join(n);
    w(&d("Goldberg/steam_settings/steam_appid.txt"), "10");
    w(&d("Codex/bin/steam_emu.ini"), "[Settings]\nAppId=10\n");
    w(&d("Cream/cream_api.ini"), "[config]\nappid=10\n");
    w(&d("EpicEmu/nepice_settings/NemirtingasEpicEmu.json"), "{}");
    w(&d("GogEmu/UniverseLAN.ini"), "");
    w(&d("Plain/game.exe"), b"MZ");
    assert!(copy_has_emu("steam", &[d("Goldberg")]) && copy_has_emu("steam", &[d("Codex")]), "Steam emulators");
    assert!(!copy_has_emu("steam", &[d("Cream")]), "CreamAPI unlocks in Steam itself: Steam's");
    assert!(copy_has_emu("epic", &[d("EpicEmu")]) && copy_has_emu("gog", &[d("GogEmu")]), "Epic's and GOG's emulators");
    assert!(!copy_has_emu("epic", &[d("Plain")]) && !copy_has_emu("gog", &[d("Plain")]) && !copy_has_emu("steam", &[d("Plain")]));
    // ---- a record all copies shared before: each copy's own now
    let rec = d("earned"); fs::create_dir_all(&rec).unwrap();
    let save = |key: &str, folders: &[&str], won: &[(&str, &str)]| {
        let r = Record { key: key.into(), title: "G".into(), folders: folders.iter().map(|s| s.to_string()).collect(), own: false,
            won: won.iter().map(|(k, by)| (k.to_string(), Won { t: 1, by: by.to_string() })).collect() };
        record_save(&rec.join(format!("{}.json", fnv(key))), &r);
    };
    let load = |key: &str| record_load(&rec.join(format!("{}.json", fnv(key))));
    // (Steam's copy and an emulated one shared steam:10: the emulated one leaves it, Steam's keeps only the account's)
    save("steam:10", &["steamcopy", "emucopy"], &[("A", "steam:1"), ("B", "")]);
    record_split_in(&rec, "emucopy", "steam:10", "steamemu:10");
    let r = load("steam:10").unwrap();
    assert!(r.own && r.folders == vec!["steamcopy"] && r.won.keys().collect::<Vec<_>>() == vec!["A"], "{r:?}");
    record_split_in(&rec, "steamcopy", "steam:10", "steam:10");
    assert_eq!(load("steam:10").unwrap().won.len(), 1, "split once");
    // (kept by one copy alone: its own, as it was)
    save("epic:ns", &["epiccopy"], &[("X", "epic:1")]);
    record_split_in(&rec, "epiccopy", "epic:ns", "epic:ns");
    assert!(load("epic:ns").map(|r| r.own && r.won.len() == 1).unwrap_or(false));
    // (an emulated copy alone in the game's record: the record goes, its own starts from its files)
    save("gog:7", &["gogemu"], &[("Y", "")]);
    record_split_in(&rec, "gogemu", "gog:7", "gogemu:7");
    assert!(load("gog:7").is_none());
    let _ = fs::remove_dir_all(&t);
}

#[test]
fn an_accounts_trophies_kept_until_another_is_given() {
    // (its information erased: kept as last seen; given again: kept; another account: dropped)
    let none = Accounts::default();
    let ra = Accounts { ra_user: "Maxi".into(), ra_key: "k".into(), ..Default::default() };
    let other = Accounts { ra_user: "Someone".into(), ra_key: "k".into(), ..Default::default() };
    assert!(acct_still(&none, "ra:maxi") && acct_still(&ra, "ra:maxi") && !acct_still(&other, "ra:maxi"));
    let gog = Accounts { gog_user_id: "46988".into(), ..Default::default() };
    assert!(acct_still(&none, "gog:46988") && acct_still(&gog, "gog:46988") && !acct_still(&gog, "gog:51234"));
    assert!(acct_still(&none, "epic:abc") && !acct_still(&Accounts { epic_id: "def".into(), ..Default::default() }, "epic:abc"));
    // (what this computer's files showed: always kept)
    assert!(acct_still(&other, ""));
    let mut r = Record { won: [("A".to_string(), Won { t: 5, by: "ra:maxi".into() })].into_iter().collect(), ..Default::default() };
    let mut l = vec![Trophy { id: "A".into(), ..Default::default() }];
    record_apply(&mut r, &none, "ra", &HashSet::new(), &mut l);
    assert_eq!(l[0].earned, Some(5), "the RetroAchievements account erased: still won");
    let mut l = vec![Trophy { id: "A".into(), ..Default::default() }];
    record_apply(&mut r, &other, "ra", &HashSet::new(), &mut l);
    assert_eq!(l[0].earned, None, "another account: its own");
}

/// A PSP (PS2, PS1) game found by its own files has a Title ID of its own (ULUS10160): never taken
/// for a PS3 game's -- given the only RPCS3 game's list, Uncharted 2's, with its trophies won.
#[test]
fn psp_title_id_isnt_a_ps3_game() {
    let _g = ENV_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let t = std::env::temp_dir().join(format!("maxmb_tpsp_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t);
    // an RPCS3 Game Recognition knows, with one game's trophies in it
    let rp = t.join("RPCS3");
    w(&rp.join("rpcs3.exe"), b"MZ");
    w(&rp.join("dev_hdd0/home/00000001/trophy/NPWR00462_00/TROPCONF.SFM"), "<title-name>Uncharted 2: Among Thieves</title-name>");
    w(&rp.join("dev_hdd0/game/x.txt"), b"");
    let ctx = Ctx { tdir: t.join("cache"), sources: t.join("game_sources.json") };
    w(&ctx.sources, serde_json::json!({ "C:/Games": { "rpcs3": rp.join("rpcs3.exe") } }).to_string());
    let nl = Lookups { ra_has: &|_, _| None, steam_find: &|_| None, steam_list: &|_| None };
    let acc = Accounts::default();
    // (the PS3 game's own key would find it: a PS3 Title ID still counts as one)
    assert!(ps3_title_id(&serde_json::json!({ "titleId": "BCUS98123" })) && ps3_title_id(&serde_json::json!({ "titleId": "npia00010" }))
        && ps3_title_id(&serde_json::json!({ "titleId": "NPUB30001" })), "PS3 Title IDs");
    assert!(!ps3_title_id(&serde_json::json!({ "titleId": "ULUS10160" })) && !ps3_title_id(&serde_json::json!({ "titleId": "NPUH10001" }))
        && !ps3_title_id(&serde_json::json!({ "titleId": "SLUS21590" })) && !ps3_title_id(&serde_json::json!({ "titleId": "CUSA00001" })), "not PS3 Title IDs");
    let psp = game(&t, "VCS", Some(serde_json::json!({ "title": "Grand Theft Auto: Vice City Stories", "console": "PS2", "titleId": "ULUS10160",
        "emuGame": t.join("PSP/GAME/vcs.iso"), "launch": "vcs.lnk" })));
    let s = source_in(&ctx, &acc, &gref(&psp, "Grand Theft Auto: Vice City Stories", "vcs.lnk"), &nl);
    assert!(!matches!(s, Some(Src::Rpcs3(_))), "a PSP game: not the RPCS3 game's list ({s:?})");
    // (a PS3 game with no key of its own, named otherwise: still the only RPCS3 game's, as before)
    let ps3 = game(&t, "U2", Some(serde_json::json!({ "title": "Uncharted 2: El Reino de los Ladrones", "console": "PS3", "titleId": "BCUS98123", "launch": "u2.lnk" })));
    let s = source_in(&ctx, &acc, &gref(&ps3, "Uncharted 2: El Reino de los Ladrones", "u2.lnk"), &nl);
    assert!(matches!(s, Some(Src::Rpcs3(_))), "a PS3 game: RPCS3's ({s:?})");
    let _ = fs::remove_dir_all(&t);
}

#[test]
fn ra_looks_by_the_console_the_game_was_recognized_as() {
    let user: RaList = vec![(10, "Grand Theft Auto: Vice City Stories".into(), 21), (11, "Crash Bandicoot".into(), 12)];
    let psp: RaList = vec![(20, "Grand Theft Auto: Vice City Stories".into(), 41), (21, "Daxter".into(), 41)];
    let lists = |c: u32| (c == 41).then(|| psp.clone());
    let sure = RaHint { sure: Some(41), label: Some(41) };
    // recognized as PSP: the PSP game, never the PS2 one played on the account
    assert_eq!(ra_pick("Grand Theft Auto: Vice City Stories", &sure, &user, &lists), Some(20));
    // not played on the account yet: found in its console's list (shown with nothing won)
    assert_eq!(ra_pick("Daxter", &sure, &user, &lists), Some(21));
    assert_eq!(ra_pick("Crash Bandicoot", &sure, &user, &lists), None, "another console's game isn't taken");
    // labelled by hand: one played on the account first, whatever its console; else the label's list
    let label = RaHint { sure: None, label: Some(41) };
    assert_eq!(ra_pick("Grand Theft Auto: Vice City Stories", &label, &user, &lists), Some(10));
    assert_eq!(ra_pick("Daxter", &label, &user, &lists), Some(21));
    assert_eq!(ra_pick("Daxter", &RaHint::default(), &user, &lists), None);
    // RetroAchievements not answering for the console's list: nothing
    assert_eq!(ra_pick("Daxter", &sure, &user, &|_| None), None);
}

#[test]
fn ra_hint_from_the_emulator_shortcut() {
    let t = std::env::temp_dir().join(format!("xmb_rahint_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t); fs::create_dir_all(&t).unwrap();
    crate::gamesrc::write_lnk(&t.join("g.lnk"), Path::new(r"C:\Emu\PPSSPP\PPSSPPWindows64.exe"), "game.iso", Path::new(r"C:\Emu\PPSSPP"), None, "g").unwrap();
    let h = ra_hint(&serde_json::json!({ "console": "PSP" }), &t, "g.lnk");
    assert_eq!((h.sure, h.label), (Some(41), Some(41)), "PPSSPP's PSP game: sure");
    let h = ra_hint(&serde_json::json!({ "console": "PS2" }), &t, "g.lnk");
    assert_eq!((h.sure, h.label), (None, Some(21)), "labelled PS2 by hand: only the label");
    let h = ra_hint(&serde_json::json!({ "console": "SNES" }), &t, "missing.lnk");
    assert_eq!((h.sure, h.label), (None, Some(3)));
    let _ = fs::remove_dir_all(&t);
}

#[test]
fn ra_subsets_are_add_ons_after_the_game() {
    assert!(ra_is_subset("Crash Bandicoot", "Crash Bandicoot [Subset - Hard Mode]"));
    assert!(ra_is_subset("crash bandicoot", "Crash Bandicoot  [Subset - Bonus]"));
    assert!(!ra_is_subset("Crash Bandicoot", "Crash Bandicoot 2: Cortex Strikes Back"));
    assert!(!ra_is_subset("Crash Bandicoot", "Crash Bandicoot"));
    assert!(!ra_is_subset("", "[Subset - X]"));
    let game = serde_json::json!({ "NumDistinctPlayers": 10, "Achievements": {
        "5": { "ID": 5, "Title": "B", "DisplayOrder": 2, "NumAwarded": 5 },
        "4": { "ID": 4, "Title": "A", "DisplayOrder": 1, "NumAwarded": 9, "DateEarned": "2024-01-31 18:05:09" } } });
    let sub = serde_json::json!({ "NumDistinctPlayers": 2, "Achievements": { "1": { "ID": 1, "Title": "Hard", "DisplayOrder": 0, "NumAwarded": 1 } } });
    let mut l = ra_achievements(&game, 0); l.extend(ra_achievements(&sub, 1));
    l.sort_by_key(|(o, t)| (*o, t.id.parse::<u64>().unwrap_or(0)));
    let l: Vec<Trophy> = l.into_iter().map(|(_, t)| t).collect();
    assert_eq!(l.iter().map(|t| (t.id.as_str(), t.addon)).collect::<Vec<_>>(), vec![("4", false), ("5", false), ("1", true)], "the game's own first, its subset's after: add-ons");
    assert!(l[0].earned.is_some() && l[2].earned.is_none());
}
