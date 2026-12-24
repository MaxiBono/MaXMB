//! Part of trophies.rs: the trophy lists kept consistent, with the real app (Tauri) running.
//! Synthetic RPCS3 games (TROPCONF.SFM / TROPUSR.DAT written here); the sync, the kept lists and
//! the session's state read and changed from several threads at once, with sudden changes
//! between (files deleted, the cache deleted or broken, games renamed, Trophies Off, games gone,
//! the sync cancelled, another user). Needs a display (GTK): run under xvfb-run with
//! XMB_APP_TEST=1 (Linux only).

use super::*;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use serde_json::json;

fn put(p: &Path, b: impl AsRef<[u8]>) { fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, b).unwrap(); }

/// A TROPUSR.DAT with `n` trophies, `won[i]` its time won (Unix seconds) or 0.
fn tropusr(won: &[i64]) -> Vec<u8> {
    let n = won.len();
    let mut b = vec![0u8; 48 + 32];
    b[0..4].copy_from_slice(&0x818F54ADu32.to_be_bytes());
    b[8..12].copy_from_slice(&1u32.to_be_bytes());
    b[48..52].copy_from_slice(&6u32.to_be_bytes()); b[52..56].copy_from_slice(&0x60u32.to_be_bytes());
    b[60..64].copy_from_slice(&(n as u32).to_be_bytes()); b[64..72].copy_from_slice(&80u64.to_be_bytes());
    for (i, unix) in won.iter().enumerate() {
        let mut e = vec![0u8; 0x70];
        e[0..4].copy_from_slice(&6u32.to_be_bytes()); e[4..8].copy_from_slice(&0x60u32.to_be_bytes());
        e[16..20].copy_from_slice(&(i as u32).to_be_bytes()); e[20..24].copy_from_slice(&((*unix > 0) as u32).to_be_bytes());
        let tick = if *unix > 0 { (unix * 1_000_000 + 62_135_596_800_000_000) as u64 } else { 0 };
        e[32..40].copy_from_slice(&tick.to_be_bytes());
        b.extend_from_slice(&e);
    }
    b
}
/// TROPCONF.SFM: a Platinum (000) and `n - 1` others, the last `addons` of them an add-on's.
fn tropconf(title: &str, n: usize, addons: usize) -> String {
    let mut x = format!("<?xml version=\"1.0\"?><trophyconf><title-name>{title}</title-name>");
    for i in 0..n {
        let (g, pid, gid) = if i == 0 { ("P", "-1", "") } else if i >= n - addons { ("B", "-1", " gid=\"001\"") } else { (["B", "S", "G"][i % 3], "000", "") };
        x += &format!("<trophy id=\"{i:03}\" hidden=\"no\" ttype=\"{g}\" pid=\"{pid}\"{gid}><name>{title} T{i}</name><detail>d{i}</detail></trophy>");
    }
    x + "</trophyconf>"
}

struct Fix { root: PathBuf, rp: PathBuf, lib: PathBuf, n: Vec<usize>, addons: Vec<usize> }
impl Fix {
    fn np(i: usize) -> String { format!("NPWR{:05}_00", 100 + i) }
    fn tro(&self, i: usize) -> PathBuf { self.rp.join("dev_hdd0/home/00000001/trophy").join(Self::np(i)) }
    fn game(&self, i: usize) -> PathBuf { self.lib.join(format!("Game {i}")) }
    fn key(&self, i: usize) -> PathBuf { self.rp.join("dev_hdd0/game").join(format!("NPUB{:05}", 100 + i)).join("USRDIR/EBOOT.BIN") }
    fn make(&self, i: usize, title: &str) {
        put(&self.tro(i).join("TROPCONF.SFM"), tropconf(&format!("Game {i}"), self.n[i], self.addons[i]));
        put(&self.tro(i).join("TROPUSR.DAT"), tropusr(&vec![0; self.n[i]]));
        let k = self.key(i);
        put(&k, b"SCE");
        fs::create_dir_all(k.parent().unwrap().parent().unwrap().join("TROPDIR").join(Self::np(i))).unwrap();
        put(&self.game(i).join("game.json"), serde_json::json!({ "title": title, "ps3Key": k.display().to_string() }).to_string());
    }
    fn win(&self, i: usize, won: &[i64]) { put(&self.tro(i).join("TROPUSR.DAT"), tropusr(won)); }
    fn gref(&self, i: usize, title: &str) -> GameRef { GameRef { folder: self.game(i).display().to_string(), title: title.into(), launch: String::new(), stamp: String::new() } }
}

/// What must always hold of the lists the page is given.
fn consistent(sets: &[TrophySet], what: &str) {
    let mut folders = HashSet::new();
    for s in sets {
        assert!(folders.insert(s.folder.clone()), "{what}: {} given twice", s.folder);
        let mut ids = HashSet::new();
        for t in &s.trophies { assert!(ids.insert(t.id.clone()), "{what}: {}: trophy {} twice", s.title, t.id); }
        assert!(s.trophies.iter().filter(|t| t.grade == "P").count() <= 1, "{what}: {}: more than one Platinum", s.title);
        assert!(!s.trophies.iter().any(|t| t.earned.is_some() && t.earned.unwrap() < 0), "{what}: a negative time");
    }
}
fn won_ids(s: &TrophySet) -> Vec<String> { let mut v: Vec<String> = s.trophies.iter().filter(|t| t.earned.is_some()).map(|t| t.id.clone()).collect(); v.sort(); v }
fn find<'a>(v: &'a [TrophySet], f: &Fix, i: usize) -> Option<&'a TrophySet> { v.iter().find(|s| s.folder == f.game(i).display().to_string()) }
fn rss_kb() -> u64 {
    fs::read_to_string("/proc/self/status").ok().and_then(|t| t.lines().find(|l| l.starts_with("VmRSS:")).and_then(|l| l.split_whitespace().nth(1)?.parse().ok())).unwrap_or(0)
}
fn state_sizes() -> (usize, usize, usize, usize) {
    STATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| (s.sets.len(), s.srcs.len(), s.stamps.len(), s.last_web.len())).unwrap_or_default()
}

#[cfg(target_os = "linux")]
#[test]
fn trophy_lists_kept_consistent_with_the_app() {
    if std::env::var("XMB_APP_TEST").ok().as_deref() != Some("1") { return; }
    let root = std::env::temp_dir().join(format!("xmb-trapp-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let content = root.join("content");
    std::env::set_var("PS3XMB_CONTENT", &content);
    let app = tauri::Builder::default().any_thread().build(tauri::generate_context!()).expect("the app");
    let h = app.handle().clone();
    // (offline throughout: no store asked)
    crate::net::set_online_for_tests(false);
    let f = Fix { root: root.clone(), rp: root.join("RPCS3"), lib: root.join("lib"), n: vec![5, 4, 6, 3, 8, 4], addons: vec![0, 0, 1, 0, 2, 0] };
    put(&f.rp.join("rpcs3.exe"), b"MZ");
    put(&crate::paths::game_sources_file(&h), serde_json::json!({ "entries": [], "rpcs3": f.rp.join("rpcs3.exe").display().to_string() }).to_string());
    for i in 0..6 { f.make(i, &format!("Game {i}")); }
    let user = "1".to_string();
    let games = |idx: &[usize]| -> Vec<GameRef> { idx.iter().map(|&i| f.gref(i, &format!("Game {i}"))).collect() };
    let sync = |g: Vec<GameRef>| -> Vec<TrophySet> { tauri::async_runtime::block_on(trophies_refresh(h.clone(), user.clone(), g, Some(true))) };
    let needed = |g: Vec<GameRef>| -> serde_json::Value { tauri::async_runtime::block_on(trophies_sync_needed(h.clone(), user.clone(), g)) };
    let all = [0, 1, 2, 3, 4, 5];

    // A. first sync: every list, nothing won, each its own Platinum
    assert_eq!(needed(games(&all))["changed"], true);
    let v = sync(games(&all));
    consistent(&v, "A");
    assert_eq!(v.len(), 6, "{:?}", v.iter().map(|s| &s.title).collect::<Vec<_>>());
    for (i, s) in v.iter().enumerate() { assert_eq!(s.trophies.len(), f.n[i]); assert!(won_ids(s).is_empty()); assert_eq!(s.source, "rpcs3"); }
    assert_eq!(needed(games(&all))["changed"], false, "A: read once, nothing changed");
    let c = cached_now(&h, &user, games(&all));
    assert_eq!(c.len(), 6); consistent(&c, "A cached");

    // B. one trophy won, then two at once; the order kept; the sync knows it changed
    f.win(0, &[0, 1_700_000_000, 0, 0, 0]);
    assert_eq!(needed(games(&all))["changed"], true, "B: TROPUSR changed");
    let v = sync(games(&all)); consistent(&v, "B");
    assert_eq!(won_ids(find(&v, &f, 0).unwrap()), ["1"]);
    f.win(0, &[0, 1_700_000_000, 1_700_000_100, 1_700_000_050, 0]);
    let v = sync(games(&all));
    assert_eq!(won_ids(find(&v, &f, 0).unwrap()), ["1", "2", "3"]);

    // C. all of a game's own won, its Platinum too; an add-on's not needed
    f.win(2, &[1_700_000_900, 1_700_000_100, 1_700_000_200, 1_700_000_300, 1_700_000_400, 0]);
    f.win(4, &[1_700_001_000, 1, 2, 3, 4, 5, 0, 0]);
    let v = sync(games(&all)); consistent(&v, "C");
    let g2 = find(&v, &f, 2).unwrap();
    assert!(g2.trophies.iter().find(|t| t.grade == "P").unwrap().earned.is_some(), "C: the Platinum");
    assert!(g2.trophies.iter().filter(|t| t.addon).all(|t| t.earned.is_none()));
    assert_eq!(g2.trophies.last().map(|t| t.addon), Some(true), "C: an add-on's listed last");

    // D. renamed in the system: the list follows the name, the same trophies
    let mut gs = games(&all); gs[3].title = "Renamed Three".into();
    let v = sync(gs.clone()); consistent(&v, "D");
    let g3 = find(&v, &f, 3).unwrap();
    assert_eq!(g3.title, "Renamed Three"); assert_eq!(g3.trophies.len(), 3);
    let c = cached_now(&h, &user, gs.clone());
    assert_eq!(find(&c, &f, 3).unwrap().title, "Renamed Three");

    // E. Trophies Off: out of the lists (its record forgotten); On again: back as its files show
    let gj = f.game(1).join("game.json");
    let mut m: Value = serde_json::from_str(&fs::read_to_string(&gj).unwrap()).unwrap();
    f.win(1, &[0, 1_700_000_500, 0, 0]);
    let v = sync(games(&all)); assert_eq!(won_ids(find(&v, &f, 1).unwrap()), ["1"]);
    m["trophies"] = json!(false); put(&gj, m.to_string());
    tauri::async_runtime::block_on(trophies_game_off(h.clone(), user.clone(), f.game(1).display().to_string()));
    let v = sync(games(&all)); consistent(&v, "E off");
    assert!(find(&v, &f, 1).is_none(), "E: Off, not listed");
    assert!(find(&cached_now(&h, &user, games(&all)), &f, 1).is_none(), "E: nor kept");
    m["trophies"] = json!(true); put(&gj, m.to_string());
    let v = sync(games(&all)); consistent(&v, "E on");
    assert_eq!(won_ids(find(&v, &f, 1).unwrap()), ["1"], "E: On again, as its files show");

    // F. the whole trophy cache deleted while the system runs: read again, nothing lost
    let before: Vec<(String, Vec<String>)> = v.iter().map(|s| (s.folder.clone(), won_ids(s))).collect();
    let _ = fs::remove_dir_all(crate::paths::trophies_dir(&h));
    let v = sync(games(&all)); consistent(&v, "F");
    let after: Vec<(String, Vec<String>)> = v.iter().map(|s| (s.folder.clone(), won_ids(s))).collect();
    assert_eq!(before, after, "F: the cache deleted: the same lists");
    // (and with the session's state gone too: a new start)
    *STATE.lock().unwrap() = None;
    let v = sync(games(&all));
    assert_eq!(before, v.iter().map(|s| (s.folder.clone(), won_ids(s))).collect::<Vec<_>>(), "F: a new start: the same");

    // G. a kept list broken (cut short, garbage, empty): read again from its files
    let sf = set_file(&h, &user, &f.game(0).display().to_string());
    for junk in [b"{\"folder\":\"x\",\"troph".to_vec(), vec![0u8, 1, 2, 255], Vec::new()] {
        *STATE.lock().unwrap() = None;
        put(&sf, &junk);
        let c = cached_now(&h, &user, games(&all)); consistent(&c, "G cached");
        let v = sync(games(&all)); consistent(&v, "G");
        assert_eq!(won_ids(find(&v, &f, 0).unwrap()), ["1", "2", "3"], "G: from its files");
    }

    // H. its TROPUSR.DAT deleted (the saves deleted): what was won stays (the record)
    let _ = fs::remove_file(f.tro(0).join("TROPUSR.DAT"));
    let v = sync(games(&all)); consistent(&v, "H");
    assert_eq!(won_ids(find(&v, &f, 0).unwrap()), ["1", "2", "3"], "H: kept by the record");
    f.win(0, &[0, 1_700_000_000, 1_700_000_100, 1_700_000_050, 0]);

    // I. a game deleted outside the system (its folder gone, the page's list without it)
    let _ = fs::remove_dir_all(f.game(5));
    let v = sync(games(&[0, 1, 2, 3, 4])); consistent(&v, "I");
    assert!(find(&v, &f, 5).is_none());
    assert!(STATE.lock().unwrap().as_ref().unwrap().sets.keys().all(|k| *k != f.game(5).display().to_string()), "I: out of the session's lists");
    // (its folder gone but still in the page's list, the page not told yet: no list, no failure)
    let v = sync(games(&all)); consistent(&v, "I late");
    f.make(5, "Game 5");

    // J. its RPCS3 trophy folder deleted: as last seen (or none), never a failure
    let _ = fs::remove_dir_all(f.tro(3));
    let v = sync(games(&all)); consistent(&v, "J");
    let c = cached_now(&h, &user, games(&all)); consistent(&c, "J cached");
    f.make(3, "Game 3");
    let v = sync(games(&all)); consistent(&v, "J back");
    assert_eq!(find(&v, &f, 3).unwrap().trophies.len(), 3);

    // K. the sync cancelled at once, then a whole one: every list, as before
    trophies_sync_cancel();
    let v = sync(games(&all)); consistent(&v, "K");
    std::thread::scope(|sc| {
        let t = sc.spawn(|| sync(games(&all)));
        std::thread::sleep(Duration::from_millis(2));
        trophies_sync_cancel();
        consistent(&t.join().unwrap(), "K cancelled");
    });
    let v = sync(games(&all)); consistent(&v, "K after");
    assert_eq!(v.len(), 6);
    // (a newer sync started while one runs: the older stops, and both give every game's list)
    for _ in 0..20 {
        let (a, b) = std::thread::scope(|sc| { let a = sc.spawn(|| sync(games(&all))); std::thread::sleep(Duration::from_millis(1)); let b = sc.spawn(|| sync(games(&all))); (a.join().unwrap(), b.join().unwrap()) });
        consistent(&a, "K older"); consistent(&b, "K newer");
        assert_eq!((a.len(), b.len()), (6, 6), "K: every game's list, also from the one stopped");
    }

    // L. another user: their own lists, the first's untouched
    let u2 = "2".to_string();
    let v2 = tauri::async_runtime::block_on(trophies_refresh(h.clone(), u2.clone(), games(&all), Some(true)));
    consistent(&v2, "L");
    let v1 = sync(games(&all));
    assert_eq!(won_ids(find(&v1, &f, 0).unwrap()), ["1", "2", "3"]);

    // M. everything at once, for a while: the sync, the kept lists, what's needed, Trophies Off and
    // On, trophies won, files and the cache deleted, games coming and going, users switched; every
    // answer consistent, nothing failing, the session's lists only of the games given, the memory
    // not growing
    let stop = AtomicBool::new(false);
    let rounds = AtomicUsize::new(0);
    let rss0 = rss_kb();
    let live0 = crate::test_alloc::live();
    let mut peaks = Vec::new();
    let mut lives: Vec<isize> = Vec::new();
    std::thread::scope(|sc| {
        let (h, f, stop, rounds, user) = (&h, &f, &stop, &rounds, &user);
        // the sync, again and again, with the games given changing
        sc.spawn(move || { let mut k = 0usize; while !stop.load(Ordering::SeqCst) {
            k += 1;
            let idx: Vec<usize> = (0..6).filter(|i| (k + i) % 4 != 0).collect();
            let g: Vec<GameRef> = idx.iter().map(|&i| f.gref(i, &format!("Game {i}{}", if k % 3 == 0 { "" } else { " " }).trim().to_string())).collect();
            let v = tauri::async_runtime::block_on(trophies_refresh(h.clone(), user.clone(), g.clone(), Some(true)));
            consistent(&v, "M sync");
            let given: HashSet<String> = g.iter().map(|g| g.folder.clone()).collect();
            assert!(v.iter().all(|s| given.contains(&s.folder)), "M: only the games given");
            rounds.fetch_add(1, Ordering::SeqCst);
        } });
        // the kept lists and whether a sync is needed (Trophy Collection opened, the menus)
        for _ in 0..2 { sc.spawn(move || { while !stop.load(Ordering::SeqCst) {
            consistent(&cached_now(h, user, (0..6).map(|i| f.gref(i, &format!("Game {i}"))).collect()), "M cached");
            let _ = tauri::async_runtime::block_on(trophies_sync_needed(h.clone(), user.clone(), (0..6).map(|i| f.gref(i, &format!("Game {i}"))).collect()));
        } }); }
        // the background sync (the menus' minute) at the same time, held and let go now and then (a player
        // opened and closed, the browser): its lists consistent too, and only of the games given
        sc.spawn(move || { let mut k = 0usize; while !stop.load(Ordering::SeqCst) {
            k += 1;
            if k % 3 == 0 { trophies_bg_hold(k % 6 == 0); }
            let g: Vec<GameRef> = (0..6).filter(|i| (k + i) % 5 != 0).map(|i| f.gref(i, &format!("Game {i}"))).collect();
            let given: HashSet<String> = g.iter().map(|g| g.folder.clone()).collect();
            if let Some(v) = tauri::async_runtime::block_on(trophies_background(h.clone(), user.clone(), g)) {
                consistent(&v, "M background");
                assert!(v.iter().all(|s| given.contains(&s.folder)), "M background: only the games given");
            }
            std::thread::sleep(Duration::from_millis(20));
        } trophies_bg_hold(false); });
        // (more at once, XMB_SOAK_MORE=1: a second sync of every game, the other user's kept lists, songs
        // converted and their copies deleted while asked for, the trophy-pictures and record lookups)
        if std::env::var("XMB_SOAK_MORE").ok().as_deref() == Some("1") {
            sc.spawn(move || { while !stop.load(Ordering::SeqCst) {
                let v = tauri::async_runtime::block_on(trophies_refresh(h.clone(), user.clone(), (0..6).map(|i| f.gref(i, &format!("Game {i}"))).collect(), Some(true)));
                consistent(&v, "M sync 2");
            } });
            sc.spawn(move || { while !stop.load(Ordering::SeqCst) {
                consistent(&cached_now(h, "2", (0..6).map(|i| f.gref(i, &format!("Game {i}"))).collect()), "M cached 2");
                let _ = tauri::async_runtime::block_on(trophies_game_has_local(h.clone(), user.clone(), f.game(2).display().to_string()));
                let _ = trophies_sync_progress();
                std::thread::sleep(Duration::from_millis(5));
            } });
            if std::process::Command::new("ffmpeg").arg("-version").output().is_ok() {
                let md = f.root.join("soakmusic"); fs::create_dir_all(&md).unwrap();
                let songs: Vec<String> = (0..4).map(|i| { let p = md.join(format!("s{i}.wma"));
                    let _ = std::process::Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", &format!("sine=frequency={}:duration={}", 300 + i * 100, if i == 3 { 1800 } else { 4 }), "-c:a", "wmav2"]).arg(&p).status();
                    p.display().to_string() }).collect();
                for t in 0..2 { let songs = songs.clone(); sc.spawn(move || { let mut k = 0usize; while !stop.load(Ordering::SeqCst) {
                    k += 1;
                    let s = &songs[(2 * k + t) % songs.len()];   // (each its own songs: one deletes only its own copies)
                    let r = tauri::async_runtime::block_on(crate::audio::decode_audio(h.clone(), s.clone(), Some(if s.ends_with("s3.wma") { 150 } else { 4000 })));
                    if let Ok(w) = &r { assert!(Path::new(w).is_file() || k % 3 == 0, "M: a converted song's file"); if k % 3 == 0 { let _ = fs::remove_file(w); } }
                    let kn = tauri::async_runtime::block_on(crate::audio::decoded_known(h.clone(), songs.clone()));
                    assert_eq!(kn.len(), songs.len());
                    assert!(kn[3].is_empty(), "M: the long one never kept");
                } }); }
            }
        }
        // the changes
        sc.spawn(move || { let mut k = 0u64; while !stop.load(Ordering::SeqCst) {
            k += 1;
            let i = (k % 6) as usize;
            match k % 7 {
                0 => { let n = f.n[i]; let w: Vec<i64> = (0..n).map(|j| if (j as u64 + k) % 2 == 0 { 1_700_000_000 + j as i64 } else { 0 }).collect(); f.win(i, &w); }
                1 => { let _ = fs::remove_file(set_file(h, user, &f.game(i).display().to_string())); }
                2 => { put(&set_file(h, user, &f.game(i).display().to_string()), b"{broken"); }
                3 => { let _ = fs::remove_file(f.tro(i).join("TROPUSR.DAT")); }
                4 => { let gj = f.game(i).join("game.json"); if let Ok(t) = fs::read_to_string(&gj) { if let Ok(mut m) = serde_json::from_str::<Value>(&t) {
                        m["trophies"] = json!(m["trophies"].as_bool() == Some(false)); put(&gj, m.to_string()); } } }
                5 => { if k % 5 == 0 { let _ = fs::remove_dir_all(crate::paths::trophies_dir(h)); } else { trophies_sync_cancel(); } }
                _ => { let _ = tauri::async_runtime::block_on(trophies_refresh(h.clone(), "2".into(), (0..6).map(|i| f.gref(i, &format!("Game {i}"))).collect(), Some(true))); }
            }
            std::thread::sleep(Duration::from_millis(15));
        } });
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(std::env::var("XMB_SOAK_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(60)) {
            std::thread::sleep(Duration::from_secs(5));
            peaks.push((rss_kb(), state_sizes()));
            lives.push(crate::test_alloc::live() / 1024);
        }
        stop.store(true, Ordering::SeqCst);
    });
    // (everything put back: one more sync, all of it)
    for i in 0..6 { let gj = f.game(i).join("game.json"); let mut m: Value = serde_json::from_str(&fs::read_to_string(&gj).unwrap()).unwrap(); m["trophies"] = json!(true); put(&gj, m.to_string()); }
    let v = sync(games(&all)); consistent(&v, "M after");
    assert_eq!(v.len(), 6);
    let (s, srcs, stamps, web) = state_sizes();
    eprintln!("M: {} syncs; RSS {} kB at the start, then {:?}; session lists {s}, sources {srcs}, stamps {stamps}, asked {web}",
        rounds.load(Ordering::SeqCst), rss0, peaks);
    assert!(s <= 6 && srcs <= 6 && stamps <= 6 && web <= 6, "M: the session's lists only of the games there are");
    // (the memory: the second half no higher than the first half's highest by more than 8 MB)
    let half = peaks.len() / 2;
    let first = peaks[..half].iter().map(|p| p.0).max().unwrap_or(0);
    let last = peaks[half..].iter().map(|p| p.0).max().unwrap_or(0);
    assert!(last <= first + 8 * 1024, "M: memory growing: {first} kB, then {last} kB");
    // (the Rust heap itself, counted: its live bytes in the second half no higher than the first half's
    // highest by more than 2 MB -- a leak of a few hundred bytes a sync shows here over a long soak)
    eprintln!("M: Rust heap live {} kB at the start, then {:?} kB", live0 / 1024, lives);
    let lf = lives[..half].iter().copied().max().unwrap_or(0);
    let ll = lives[half..].iter().copied().max().unwrap_or(0);
    assert!(ll <= lf + 2 * 1024, "M: the Rust heap growing: {lf} kB, then {ll} kB");
    let _ = f.root;

    // N. songs converted for playing (background music): a long one cut at its limit leaves nothing;
    // a short one converted and then known at once (after a restart too); its WAV deleted while the
    // system runs: not known any more, converted again when asked; several asking for the same song at
    // once: one conversion, the same file
    let ff_ok = std::process::Command::new("ffmpeg").arg("-version").output().is_ok();
    if ff_ok {
        let md = root.join("music"); fs::create_dir_all(&md).unwrap();
        let mk = |name: &str, secs: u32| { let p = md.join(name); assert!(std::process::Command::new("ffmpeg").args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", &format!("sine=frequency=440:duration={secs}"), "-c:a", "wmav2"]).arg(&p).status().unwrap().success()); p.display().to_string() };
        let (long, short) = (mk("long.wma", 1800), mk("short.wma", 3));
        let dec = |p: &str, lim: Option<u64>| tauri::async_runtime::block_on(crate::audio::decode_audio(h.clone(), p.to_string(), lim));
        let known = |v: Vec<String>| tauri::async_runtime::block_on(crate::audio::decoded_known(h.clone(), v));
        // (parts left by a run stopped in the middle before -- the app closed while converting: its
        // start's sweep deletes them -- aren't this one's)
        let parts = || -> HashSet<String> { fs::read_dir(crate::paths::temp_dir(&h)).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().to_string()).filter(|n| n.contains("part")).collect()).unwrap_or_default() };
        let before = parts();
        let t = Instant::now();
        assert!(dec(&long, Some(150)).is_err(), "N: past its limit: not converted");
        assert!(t.elapsed() < Duration::from_secs(4), "N: stopped at its limit ({:?})", t.elapsed());
        assert_eq!(known(vec![long.clone()]), vec![String::new()], "N: nothing of it kept");
        let leftovers: Vec<String> = parts().difference(&before).cloned().collect();
        assert!(leftovers.is_empty(), "N: no part left: {leftovers:?}");
        let w = dec(&short, Some(10_000)).expect("N: a short one converted");
        assert_eq!(known(vec![short.clone(), long.clone(), "/gone.wma".into()]), vec![w.clone(), String::new(), String::new()]);
        fs::remove_file(&w).unwrap();
        assert_eq!(known(vec![short.clone()]), vec![String::new()], "N: its WAV deleted: not known");
        let r: Vec<Result<String, String>> = std::thread::scope(|sc| { let hs: Vec<_> = (0..4).map(|_| sc.spawn(|| dec(&short, None))).collect(); hs.into_iter().map(|x| x.join().unwrap()).collect() });
        assert!(r.iter().all(|x| x.as_deref() == Ok(w.as_str())), "N: the same file for all: {r:?}");
        let _ = fs::remove_file(md.join("short.wma"));
        assert_eq!(known(vec![short.clone()]), vec![String::new()], "N: the song itself deleted: not known");
    } else { eprintln!("N: (no ffmpeg: skipped)"); }

    // O. the name a PC game's PlayStation version is looked for by: told by its own files (Steam's
    // appmanifest), the name Steam gives it, renamed in the system or not; with a Trophy List chosen,
    // that list's name; not a PC store's game: none
    let sa = root.join("Steam/steamapps"); let gdir = sa.join("common/MyGameDir"); fs::create_dir_all(&gdir).unwrap();
    put(&gdir.join("game.exe"), b"MZ");
    put(&sa.join("appmanifest_4242.acf"), "\"AppState\"\n{\n\t\"appid\"\t\t\"4242\"\n\t\"name\"\t\t\"Real Store Name\"\n\t\"installdir\"\t\t\"MyGameDir\"\n}\n");
    let gf = root.join("lib/Renamed"); put(&gf.join("game.json"), serde_json::json!({ "title": "My Own Name", "sourceDir": gdir.display().to_string(), "sourceExe": gdir.join("game.exe").display().to_string(), "store": "Steam", "steamAppId": "4242" }).to_string());
    let g = GameRef { folder: gf.display().to_string(), title: "My Own Name".into(), launch: "steam://rungameid/4242".into(), stamp: String::new() };
    assert_eq!(exophase::ps_name_for(&h, &user, &g, None, "steam"), "Real Store Name", "O: its store's name, not the one given in the system");
    assert_eq!(exophase::ps_name_for(&h, &user, &GameRef { title: "Another Name".into(), ..g.clone() }, None, "steam"), "Real Store Name", "O: renamed again: the same");
    assert_eq!(exophase::ps_name_for(&h, &user, &g, None, "rpcs3"), "", "O: not a PC store's game");
    let gf2 = root.join("lib/ByList"); put(&gf2.join("game.json"), r#"{"title":"Whatever","trophyTitle":"Chosen List"}"#);
    assert_eq!(exophase::ps_name_for(&h, &user, &GameRef { folder: gf2.display().to_string(), title: "Chosen List".into(), launch: String::new(), stamp: String::new() }, None, "steam"), "Chosen List", "O: its Trophy List's name");
    let mut ts = TrophySet { title: "My Own Name".into(), ..Default::default() };
    assert_eq!(exophase::look_name(&ts), "My Own Name", "O: a list kept before: its title");
    ts.ps_name = "Real Store Name".into();
    assert_eq!(exophase::look_name(&ts), "Real Store Name");

    // P. online: the accounts asked while the games are read (none linked here: nothing added), every
    // list as offline; the check from memory: nothing read from disk the second time
    crate::net::set_online_for_tests(true);
    let v = sync(games(&all)); consistent(&v, "P online");
    assert_eq!(v.len(), 6, "P: every game's list");
    crate::net::set_online_for_tests(false);
    let _ = needed(games(&all));
    let t = Instant::now(); let n = needed(games(&all));
    assert_eq!(n["changed"], false, "P: nothing changed");
    assert!(t.elapsed() < Duration::from_millis(500), "P: the check from memory: {:?}", t.elapsed());

    // Q. the accounts' games file from memory follows the file: changed (a game turned Off), deleted
    let mut l = acct_load(&h, "u1");
    l.at = 12345; l.games.push(AcctGame { folder: "acct:steam:777".into(), title: "Q Game".into(), ..Default::default() });
    acct_save(&h, "u1", &l);
    let r = acct_load(&h, "u1");
    assert!(r.at == 12345 && r.games.iter().any(|g| g.folder == "acct:steam:777" && g.on), "Q: the saved list read");
    fs::write(acct_off_file(&h, "u1"), r#"["acct:steam:777"]"#).unwrap();
    assert!(acct_load(&h, "u1").games.iter().any(|g| g.folder == "acct:steam:777" && !g.on), "Q: Off read again");
    let _ = fs::remove_file(acct_file(&h, "u1")); let _ = fs::remove_file(acct_off_file(&h, "u1"));
    assert!(acct_load(&h, "u1").games.is_empty(), "Q: deleted: none");

    // R. a Steam game Steam has no achievements for (its answer kept 7 days): Trophy Collection goes
    // straight in -- before, "no list kept yet" showed the loading screen every time --; the answer
    // gone (a week later): read again
    let mut with_r = games(&all); with_r.push(g.clone());
    let none = crate::paths::trophies_dir(&h).join("schemas").join("steam_4242.none");
    let _ = fs::remove_file(&none);
    let _ = sync(with_r.clone());
    let n = needed(with_r.clone());
    assert_eq!(n["changed"], true, "R: nothing known of its list: read");
    put(&none, b"");
    let v = sync(with_r.clone()); consistent(&v, "R");
    assert!(!v.iter().any(|s| s.folder == g.folder), "R: no list given for it");
    assert_eq!(needed(with_r.clone())["changed"], false, "R: Steam has none: straight in");
    assert_eq!(needed(with_r.clone())["changed"], false, "R: again");
    fs::remove_file(&none).unwrap();
    assert_eq!(needed(with_r.clone())["changed"], true, "R: Steam's answer gone: read again");
    let _ = sync(with_r.clone());

    // S. the background sync (the menus' minute): nothing changed -- nothing read, None --; a trophy
    // won: read quietly, the lists given (Trophy Collection then straight in); the loading screen's bar
    // untouched; held: waits, let go: goes on; Trophy Collection's own sync starting: it stops
    let bg = |g: Vec<GameRef>| -> Option<Vec<TrophySet>> { tauri::async_runtime::block_on(trophies_background(h.clone(), user.clone(), g)) };
    // (from a known start: the soak before may have left trophies won)
    f.win(1, &[0, 0, 0, 0]); let _ = sync(games(&all));
    assert!(bg(games(&all)).is_none(), "S: nothing changed: nothing read");
    f.win(1, &[0, 1_700_100_000, 0, 0]);
    super::sync::SYNC_DONE.store(777, std::sync::atomic::Ordering::SeqCst);
    let v = bg(games(&all)).expect("S: a trophy won: read");
    consistent(&v, "S");
    assert!(won_ids(find(&v, &f, 1).unwrap()).contains(&"1".to_string()), "S: the trophy won, in the lists given");
    assert_eq!(super::sync::SYNC_DONE.load(std::sync::atomic::Ordering::SeqCst), 777, "S: the loading screen's bar untouched");
    assert_eq!(needed(games(&all))["changed"], false, "S: Trophy Collection then straight in");
    assert!(bg(games(&all)).is_none(), "S: again: nothing to read");
    // held: it waits; let go: it goes on
    trophies_bg_hold(true);
    f.win(1, &[0, 1_700_100_000, 1_700_100_100, 0]);
    let (tx, rx) = std::sync::mpsc::channel();
    { let (h2, u2, g2) = (h.clone(), user.clone(), games(&all)); std::thread::spawn(move || { let _ = tx.send(tauri::async_runtime::block_on(trophies_background(h2, u2, g2))); }); }
    assert!(rx.recv_timeout(Duration::from_millis(1500)).is_err(), "S: held: not done");
    trophies_bg_hold(false);
    let v = rx.recv_timeout(Duration::from_secs(10)).expect("S: let go: done").expect("S: read");
    assert!(won_ids(find(&v, &f, 1).unwrap()).contains(&"2".to_string()), "S: let go: read");
    // held again, then Trophy Collection's own sync: the background's stops, the screen's reads all
    trophies_bg_hold(true);
    f.win(1, &[0, 1_700_100_000, 1_700_100_100, 1_700_100_200]);
    let (tx, rx) = std::sync::mpsc::channel();
    { let (h2, u2, g2) = (h.clone(), user.clone(), games(&all)); std::thread::spawn(move || { let _ = tx.send(tauri::async_runtime::block_on(trophies_background(h2, u2, g2))); }); }
    std::thread::sleep(Duration::from_millis(600));
    let v = sync(games(&all)); consistent(&v, "S screen");
    assert!(["1", "2", "3"].iter().all(|i| won_ids(find(&v, &f, 1).unwrap()).contains(&i.to_string())), "S: the screen's sync: all read");
    let t = Instant::now();
    let r = rx.recv_timeout(Duration::from_secs(5)).expect("S: the background's stopped, though held");
    assert!(t.elapsed() < Duration::from_secs(5) && r.is_some());
    trophies_bg_hold(false);
    // a sync running: the background's doesn't start
    let _g = Running::new();
    f.win(1, &[0, 1, 2, 3]);
    assert!(bg(games(&all)).is_none(), "S: a sync running: not started");
    drop(_g);
    let _ = fs::remove_dir_all(&root);
}
