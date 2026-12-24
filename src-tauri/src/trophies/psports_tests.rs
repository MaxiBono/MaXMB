//! Part of psports.rs: its tests (moved here unchanged).

use super::*;
use aes::cipher::{generic_array::GenericArray, BlockEncrypt, KeyInit};

fn tmp(tag: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("xmb_psp_{tag}_{}", std::process::id())); let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap(); d }
fn w(p: &Path, b: impl AsRef<[u8]>) { fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, b).unwrap(); }
const CONF: &str = "<trophyconf><npcommid>NPWR11111_00</npcommid><title-name>Port</title-name><trophy id=\"000\" hidden=\"no\" ttype=\"P\" pid=\"000\"><name>All</name><detail>d0</detail></trophy><trophy id=\"001\" hidden=\"yes\" ttype=\"G\" pid=\"000\"><name>One</name><detail>d1</detail></trophy></trophyconf>";

/// AES-128-CBC encryption the way the PS4 keeps a TROP.ESFM.
fn esfm_encrypt(plain: &[u8], np: &str, key: &[u8; 16], iv: [u8; 16]) -> Vec<u8> {
    let mut id = [0u8; 16]; for (i, b) in np.bytes().enumerate() { id[i] = b; }
    let mut d = GenericArray::from(id); aes::Aes128::new(&GenericArray::from(*key)).encrypt_block(&mut d);
    let c = aes::Aes128::new(&d);
    let mut p = plain.to_vec(); while p.len() % 16 != 0 { p.push(0); }
    let mut out = iv.to_vec(); let mut prev = iv;
    for ch in p.chunks(16) { let mut b = [0u8; 16]; for i in 0..16 { b[i] = ch[i] ^ prev[i]; } let mut g = GenericArray::from(b); c.encrypt_block(&mut g); prev.copy_from_slice(&g); out.extend_from_slice(&g); }
    out
}
/// A TRP file (PS4: its entries after a 96-byte header).
fn trp(files: &[(&str, Vec<u8>)], head: usize) -> Vec<u8> {
    let mut b = vec![0u8; head + files.len() * 64];
    b[0..4].copy_from_slice(&0xDCA2_4D00u32.to_be_bytes());
    b[16..20].copy_from_slice(&(files.len() as u32).to_be_bytes()); b[20..24].copy_from_slice(&64u32.to_be_bytes());
    for (i, (n, d)) in files.iter().enumerate() {
        let e = head + i * 64; let off = b.len() as u64;
        b[e..e + n.len()].copy_from_slice(n.as_bytes());
        b[e + 32..e + 40].copy_from_slice(&off.to_be_bytes()); b[e + 40..e + 48].copy_from_slice(&(d.len() as u64).to_be_bytes());
        b.extend_from_slice(d);
    }
    let len = b.len() as u64; b[8..16].copy_from_slice(&len.to_be_bytes()); b
}

#[test]
fn a_ps4_list_decrypted_and_shadps4_before_it_is_started() {
    let enc = esfm_encrypt(CONF.as_bytes(), "NPWR11111_00", &RETAIL_KEY, [7u8; 16]);
    assert_eq!(&esfm_decrypt(&enc, "NPWR11111_00", &RETAIL_KEY).unwrap()[..CONF.len()], CONF.as_bytes());
    let root = tmp("ps4trp");
    let game = root.join("CUSA00001");
    w(&game.join("sce_sys").join("trophy").join("trophy00.trp"), trp(&[("TROP.ESFM", enc), ("TROP001.PNG", b"\x89PNG".to_vec())], 0x60));
    let mut nb = vec![0xD2, 0x94, 0xA0, 0x18]; nb.extend([0u8; 124]); nb.extend(b"\x00\x10\x00\x0cNPWR11111_00");
    w(&game.join("sce_sys").join("npbind.dat"), &nb);
    // ShadPS4, the game not started: its own list, nothing won
    let l = shadps4_source(&[root.join("shad")], Some(&game.join("eboot.bin")), "CUSA00001", "Port").unwrap();
    assert_eq!((l.kind.as_str(), l.id.as_str()), ("shadps4", "NPWR11111_00"));
    let t = local_set(&root.join("cache"), &l, false).unwrap();
    assert_eq!(t.iter().map(|t| (t.name.as_str(), t.grade.as_str(), t.hidden, t.earned)).collect::<Vec<_>>(), vec![("All", "P", false, None), ("One", "G", true, None)]);
    assert_eq!(fs::read(&t[1].src).unwrap(), b"\x89PNG");
    // a trophy.key next to the game takes the place of the public key
    let k2 = [9u8; 16];
    w(&game.join("sce_sys").join("trophy").join("trophy00.trp"), trp(&[("TROP.ESFM", esfm_encrypt(CONF.as_bytes(), "NPWR11111_00", &k2, [1u8; 16]))], 0x60));
    w(&game.join("trophy.key"), "09".repeat(16));
    let _ = fs::remove_dir_all(root.join("cache"));
    assert_eq!(local_set(&root.join("cache"), &l, false).unwrap().len(), 2);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn ps3_recomp_and_ps4_recomp_ports() {
    let root = tmp("ports");
    // PS3 Recomp: installer\launch.txt → the game's ELF; its TROPDIR; its progress JSON
    let p3 = root.join("p3");
    let g3 = p3.join("game").join("PS3_GAME");
    w(&g3.join("PARAM.SFO"), crate::emu::tests::sfo_of(&[("TITLE", "Port"), ("TITLE_ID", "BLUS30001")]));
    w(&g3.join("USRDIR").join("EBOOT.elf"), "x");
    w(&g3.join("TROPDIR").join("NPWR11111_00").join("TROPHY.TRP"), trp(&[("TROPCONF.SFM", CONF.as_bytes().to_vec())], 0x40));
    w(&p3.join("installer").join("launch.txt"), "exe=port.exe\narg=game/PS3_GAME/USRDIR/EBOOT.elf\nenv=PS3_GAMEDATA_ROOT=save\n");
    w(&p3.join("port.exe"), "x");
    let l = ps3recomp_source(&root.join("cache"), &[p3.clone()]).unwrap();
    assert_eq!((l.kind.as_str(), l.won.as_slice()), ("ps3recomp", &[p3.join("save").join("trophies").join("NPWR11111.json")][..]));
    w(&l.won[0], r#"{"trophies":[{"id":1,"timestamp":1765000000}]}"#);
    let t = psport_set(&root.join("cache"), &l).unwrap();
    assert_eq!(t.iter().map(|t| t.earned).collect::<Vec<_>>(), vec![None, Some(1765000000)]);
    // PS4 Recomp: its settings name the game; a trophies.tsv export; its user files
    let p4 = root.join("p4");
    let g4 = root.join("dump").join("CUSA00002");
    w(&g4.join("sce_sys").join("param.sfo"), crate::emu::tests::sfo_of(&[("TITLE", "Port4"), ("TITLE_ID", "CUSA00002")]));
    w(&p4.join("settings.json"), format!("{{\"paths\": {{\"game_dir\": {:?}}}}}", g4.display().to_string()));
    w(&p4.join("trophies").join("CUSA00002").join("trophies.tsv"), "#title\tPort4\n0\tp\t0\tAll\tEvery one\n1\tb\t1\tFirst\tStart\n2\ts\t0\tSecond\tMore\n");
    let l = ps4recomp_source(&[p4.clone()]).unwrap();
    assert_eq!((l.kind.as_str(), l.id.as_str()), ("ps4recomp", "CUSA00002"));
    // nothing won yet; then its log, then its bitset (a file of its own kind first)
    assert!(psport_set(&root.join("cache"), &l).unwrap().iter().all(|t| t.earned.is_none()));
    w(&p4.join("user").join("last_run.log"), "Runtime: trophy 2 unlocked\nnoise trophy 1 unlocked\n");
    let t = psport_set(&root.join("cache"), &l).unwrap();
    assert_eq!(t.iter().map(|t| t.earned.is_some()).collect::<Vec<_>>(), vec![false, false, true]);
    let mut bits = [0u8; 16]; bits[0] = 0b011; w(&p4.join("user").join("trophies.dat"), bits);
    let t = psport_set(&root.join("cache"), &l).unwrap();
    assert_eq!((t[0].grade.as_str(), t[1].hidden), ("P", true));
    assert_eq!(t.iter().map(|t| t.earned.is_some()).collect::<Vec<_>>(), vec![true, true, false]);
    assert_eq!(ps4recomp_won("progress_user1.txt", b"DCP-TROPHIES 1\nnpcommid NPWR1\nunlocked 4 1765000000\n"), HashMap::from([(4, 1765000000)]));
    assert_eq!(ps4recomp_won("trophies.log", b"3 1700000000\n"), HashMap::from([(3, 1700000000)]));
    let _ = fs::remove_dir_all(&root);
}

fn ucp(files: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let toc = 32usize;
    let mut b = vec![0u8; toc + 32 + files.len() * 64];
    b[0..4].copy_from_slice(&0xb228c60au32.to_be_bytes()); b[4..8].copy_from_slice(&1u32.to_be_bytes());
    b[16..20].copy_from_slice(&(files.len() as u32).to_be_bytes()); b[20..24].copy_from_slice(&(toc as u32).to_be_bytes());
    for (i, (n, d)) in files.iter().enumerate() {
        let e = toc + 32 + i * 64; let off = b.len() as u64;
        b[e..e + n.len()].copy_from_slice(n.as_bytes()); b[e + 32..e + 40].copy_from_slice(&off.to_be_bytes()); b[e + 40..e + 48].copy_from_slice(&(d.len() as u64).to_be_bytes());
        b.extend_from_slice(d);
    }
    let len = b.len() as u64; b[8..16].copy_from_slice(&len.to_be_bytes()); b
}
/// A ZArchive with one directory tree and its data in one stored block.
fn zar(files: &[(&str, &[u8])]) -> Vec<u8> {
    // the tree: root → sce_sys → (trophy2 → files..., param.json)
    let mut data = Vec::new(); let mut at: Vec<(u64, u64)> = Vec::new();
    for (_, d) in files { at.push((data.len() as u64, d.len() as u64)); data.extend_from_slice(d); }
    data.resize(65536, 0);
    let mut names = Vec::new(); let name_at = |n: &str, names: &mut Vec<u8>| { let o = names.len() as u32; names.push(n.len() as u8); names.extend_from_slice(n.as_bytes()); o };
    let n_sys = name_at("sce_sys", &mut names); let n_t2 = name_at("trophy2", &mut names);
    let fnames: Vec<u32> = files.iter().map(|(p, _)| name_at(p.rsplit('/').next().unwrap(), &mut names)).collect();
    // nodes: 0 root [1..2), 1 sce_sys [2..), 2 trophy2 [..], then files
    let in_t2: Vec<usize> = files.iter().enumerate().filter(|(_, (p, _))| p.contains("trophy2")).map(|(i, _)| i).collect();
    let in_sys: Vec<usize> = files.iter().enumerate().filter(|(_, (p, _))| !p.contains("trophy2")).map(|(i, _)| i).collect();
    let mut nodes = Vec::new();
    let dir = |nodes: &mut Vec<u8>, name: u32, start: u32, count: u32| { nodes.extend((name & 0x7fff_ffff).to_be_bytes()); nodes.extend(start.to_be_bytes()); nodes.extend(count.to_be_bytes()); nodes.extend(0u32.to_be_bytes()); };
    let file = |nodes: &mut Vec<u8>, name: u32, off: u64, size: u64| { nodes.extend((name | 0x8000_0000).to_be_bytes()); nodes.extend((off as u32).to_be_bytes()); nodes.extend((size as u32).to_be_bytes()); nodes.extend(0u32.to_be_bytes()); };
    dir(&mut nodes, 0x7fff_ffff, 1, 1);
    dir(&mut nodes, n_sys, 2, 1 + in_sys.len() as u32);
    dir(&mut nodes, n_t2, 3 + in_sys.len() as u32, in_t2.len() as u32);
    for &i in &in_sys { file(&mut nodes, fnames[i], at[i].0, at[i].1); }
    for &i in &in_t2 { file(&mut nodes, fnames[i], at[i].0, at[i].1); }
    let mut rec = vec![0u8; 40]; rec[8..10].copy_from_slice(&65535u16.to_be_bytes());
    let mut b = data; let secs = [(0u64, 65536u64), (65536, 40), (65576, names.len() as u64), (65576 + names.len() as u64, nodes.len() as u64)];
    b.extend(rec); b.extend(&names); b.extend(&nodes);
    let mut foot = vec![0u8; 144];
    for (i, (o, s)) in secs.iter().enumerate() { foot[i * 16..i * 16 + 8].copy_from_slice(&o.to_be_bytes()); foot[i * 16 + 8..i * 16 + 16].copy_from_slice(&s.to_be_bytes()); }
    let total = (b.len() + 144) as u64;
    foot[128..136].copy_from_slice(&total.to_be_bytes()); foot[136..140].copy_from_slice(&0x61bf3a01u32.to_be_bytes()); foot[140..144].copy_from_slice(&0x169f52d6u32.to_be_bytes());
    b.extend(foot); b
}

#[test]
fn kytyps5_a_games_list_from_its_folder_or_its_zarchive() {
    let root = tmp("kyty");
    let param = r#"{"titleId":"PPSA01234","contentVersion":"01.002.000","localizedParameters":{"defaultLanguage":"ja-JP","en-US":{"titleName":"Astro"},"ja-JP":{"titleName":"アストロ"}}}"#.as_bytes().to_vec();
    let pkg = ucp(&[("tropconf.json", br#"{"trophies":[{"id":0,"grade":"P","hidden":false},{"id":1,"grade":"B","hidden":true}]}"#.to_vec()),
        ("tropmeta_ja-JP.json", r#"{"metadata":{"trophyMetadata":[{"id":0,"name":"全部"}]}}"#.as_bytes().to_vec()),
        ("tropmeta_en-US.json", br#"{"metadata":{"trophyMetadata":[{"id":0,"name":"Everything","detail":"All"},{"id":1,"name":"Start","detail":"Go"}]}}"#.to_vec()),
        ("trop0001.png", b"\x89PNG1".to_vec())]);
    let g = root.join("games").join("PPSA01234");
    w(&g.join("sce_sys").join("param.json"), &param);
    w(&g.join("sce_sys").join("trophy2").join("trophy00.ucp"), &pkg);
    assert_eq!(ps5_identity(&g.join("eboot.bin")), Some(("PPSA01234".into(), "Astro".into())));
    let kyty = root.join("Kyty");
    let l = kyty_source(Some(&kyty), &g.join("eboot.bin")).unwrap();
    assert_eq!(l.won, vec![kyty.join("_Trophies").join("PPSA01234").join("trophies_1_0.json")], "watched before its first trophy");
    let t = psport_set(&root.join("cache"), &l).unwrap();
    assert_eq!(t.iter().map(|t| (t.name.as_str(), t.grade.as_str(), t.hidden, t.earned)).collect::<Vec<_>>(), vec![("Everything", "P", false, None), ("Start", "B", true, None)]);
    // won: microseconds since the year 1
    w(&kyty.join("_Trophies").join("PPSA01234").join("trophies_1000_0.json"), format!("{{\"unlockedTrophies\":[1],\"unlockedAt\":{{\"1\":{}}}}}", 62_135_596_800_000_000u64 + 1_765_000_000_000_000));
    let l = kyty_source(Some(&kyty), &g.join("eboot.bin")).unwrap();
    assert_eq!(psport_set(&root.join("cache"), &l).unwrap()[1].earned, Some(1_765_000_000));
    // the same game in a .zar
    let z = root.join("Astro.zar");
    w(&z, zar(&[("sce_sys/param.json", &param), ("sce_sys/trophy2/trophy00.ucp", &pkg)]));
    assert_eq!(ps5_identity(&z).map(|x| x.0).as_deref(), Some("PPSA01234"));
    assert_eq!(ps5_file(&z, "sce_sys/trophy2/trophy00.ucp", 1 << 20).as_deref(), Some(&pkg[..]));
    assert!(ps5_file(&z, "sce_sys/nothing.json", 1 << 20).is_none());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_ps4_recomp_collection_each_game_its_own_list() {
    let root = tmp("coll");
    let port = root.join("Uncharted Collection");
    w(&port.join("run.py"), "ELFS = ['eboot.bin', 'big2-ps4_Shipping.elf', 'big3-ps4_Shipping.elf']\nargs = ['--app0', game / 'out' / 'boot-linked.bin']\n");
    let game = port.join("game");
    w(&game.join("sce_sys").join("param.sfo"), crate::emu::tests::sfo_of(&[("TITLE", "UNCHARTED: The Nathan Drake Collection"), ("TITLE_ID", "CUSA02320")]));
    // the lists in another order than the games': told by their titles; one encrypted (its own
    // NP ID found among the game's), two exported
    let conf = |np: &str, title: &str, n: &str| format!("<trophyconf><npcommid>{np}</npcommid><title-name>{title}</title-name><trophy id=\"000\" hidden=\"no\" ttype=\"P\" pid=\"000\"><name>{n} All</name><detail>d</detail></trophy><trophy id=\"001\" hidden=\"no\" ttype=\"B\" pid=\"000\"><name>{n} One</name><detail>d</detail></trophy></trophyconf>");
    let tro = game.join("sce_sys").join("trophy");
    w(&tro.join("trophy00.trp"), trp(&[("TROP.ESFM", esfm_encrypt(conf("NPWR08888_00", "Uncharted 3: Drake&apos;s Deception\u{2122} Remastered", "U3").as_bytes(), "NPWR08888_00", &RETAIL_KEY, [3u8; 16])), ("ICON0.PNG", b"\x89PNG3".to_vec())], 0x60));
    let mut nb = vec![0xD2, 0x94, 0xA0, 0x18]; nb.extend([0u8; 124]); nb.extend(b"\x00\x10\x00\x0cNPWR07777_00\x00\x10\x00\x0cNPWR08888_00");
    w(&game.join("sce_sys").join("npbind.dat"), &nb);
    w(&port.join("TrophyFiles").join("trophy01").join("Xml").join("TROP.XML"), conf("NPWR06666_00", "Uncharted: Drake's Fortune\u{2122} Remastered", "U1"));
    w(&port.join("TrophyFiles").join("trophy02").join("Xml").join("TROP.XML"), conf("NPWR07777_00", "Uncharted 2: Among Thieves\u{2122} Remastered", "U2"));
    // its runtime's log: Uncharted 3 ran (no runtime running here: the log says which)
    w(&port.join("user").join("last_run.log"), "Loading D:/Games/Uncharted Collection/game/big3-ps4_Shipping.elf\nRuntime: trophy 1 unlocked\n");
    let l = ps4coll_source(&[port.clone()]).unwrap();
    assert_eq!((l.kind.as_str(), l.id.as_str()), ("ps4coll", "uncharted:CUSA02320"));
    let t = local_set(&root.join("cache"), &l, false).unwrap();
    assert_eq!(t.iter().map(|t| (t.id.as_str(), t.name.as_str(), t.earned.is_some())).collect::<Vec<_>>(), vec![
        ("u1:0", "U1 All", false), ("u1:1", "U1 One", false), ("u2:0", "U2 All", false), ("u2:1", "U2 One", false), ("u3:0", "U3 All", false), ("u3:1", "U3 One", true)]);
    let parts = ps4coll_parts(&l);
    assert_eq!(parts.iter().map(|p| (p.id.as_str(), p.title.as_str())).collect::<Vec<_>>(), vec![
        ("u1", "Uncharted: Drake's Fortune\u{2122} Remastered"), ("u2", "Uncharted 2: Among Thieves\u{2122} Remastered"), ("u3", "Uncharted 3: Drake's Deception\u{2122} Remastered")]);
    assert_eq!(fs::read(&parts[2].icon).unwrap(), b"\x89PNG3");
    // read again: the log's lines already counted aren't again (the record keeps them)
    assert!(local_set(&root.join("cache"), &l, false).unwrap().iter().all(|t| t.earned.is_none()));
    // which game a command line runs
    assert_eq!(coll_part_in("uncharted", "\"C:\\U C\\bin\\runtime.exe\" --app0 \"C:\\U C\\game\\big2\\out\\boot-linked.bin\" --user x"), Some("u2"));
    assert_eq!(coll_part_in("uncharted", "runtime.exe --app0 game/eboot/out/boot-linked.bin"), Some("u1"));
    assert_eq!(coll_part_in("prototype", "runtime.exe game/prototype2_ps4f.elf"), Some("p2"));
    assert_eq!(coll_part_in("prototype", "runtime.exe game/out/boot-linked.bin"), Some("p1"));
    assert_eq!(coll_part_in("uncharted", "launcher.exe"), None);
    let _ = fs::remove_dir_all(&root);
}
