//! Part of trophies.rs. Games whose achievements a fan patch or a replacement of Games for
//! Windows - LIVE keeps, read as the Achievements project reads them (PSerban93 / JokerVerse,
//! MIT License):
//!
//! - XLiveLessNess (Games for Windows - LIVE games): the game's folder has xlive.dll, its
//!   program and the program's .exe.cfg (its Title ID, <titleid>); the program itself holds
//!   its list, its SPAFILE resource (an XDBF file: XACH, the achievements with their Gamerscore;
//!   XSTR, each language's texts; their pictures); each profile's achievements.dat, in
//!   XLiveLessNess\profile\title\<Title ID>\<profile>\ (%LOCALAPPDATA%, next to the program or in
//!   the game's folder), has one 16-byte record per achievement won (ID, FILETIME, flags).
//! - FINAL FANTASY VII (Steam's, 2013): its achievement.dat next to the game (8 bytes, one bit
//!   per achievement, the first bit the highest), on Steam's list (trophies/steam.rs).
//! - Dead Space 2 with MarkerPatch: its achievements\txt\en.txt (51 lines, "name|description")
//!   and achievements\img\<n>.png; won: Controls.AcL.X and .Y in %LOCALAPPDATA%\EA Games\Dead
//!   Space 2\settings.txt, one 64-bit flag. The first is its Platinum; 1 to 15 are secret.
//! - Alice: Madness Returns with MadnessPatch: its Achievements\txt\en.txt (45 lines) and
//!   Achievements\img\<n>.png next to AliceMadnessReturns.exe; won: UnlockFlag in each profile's
//!   Documents\My Games\Alice Madness Returns\AliceGame\CheckPoint\<profile>\Achievements.txt.
//!   The first is its Platinum.
//! - The Legend of Zelda: Link's Awakening DX HD (Updated): its Data\Languages\achieve_eng.lng
//!   ("achieveName<n> ...", "achieveDesc<n> ...") and Data\Achievements\achievement<n>.png;
//!   won: "achievement<n> true" lines in %LOCALAPPDATA%\Zelda_LA\achievements (or the game's own
//!   "achievements" file when it's portable: portable.txt).

use super::*;

fn text_of(b: &[u8]) -> String {
    if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xFE { return String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()); }
    if b.len() >= 2 && b[0] == 0xFE && b[1] == 0xFF { return String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()); }
    if b.contains(&0) && b.len() % 2 == 0 { return String::from_utf16_lossy(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()); }
    String::from_utf8_lossy(b).trim_start_matches('\u{feff}').to_string()
}
/// "name|description" lines.
fn bar_lines(t: &str) -> Vec<(String, String)> {
    t.lines().map(str::trim).filter(|l| !l.is_empty()).filter_map(|l| l.split_once('|').map(|(a, b)| (a.trim().to_string(), b.trim().to_string()))).collect()
}
fn local_appdata() -> Option<PathBuf> { std::env::var("LOCALAPPDATA").ok().map(PathBuf::from) }
fn docs_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = documents_dir().into_iter().collect();
    if let Ok(h) = std::env::var("USERPROFILE") { let d = PathBuf::from(h).join("Documents"); if !v.contains(&d) { v.push(d); } }
    v
}

// ------------------------------------------------------------- MarkerPatch

pub(super) fn markerpatch_root(dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter().find(|d| crate::ps3::child_ci(d, "deadspace2.exe").is_some() && crate::ps3::child_ci(d, "MarkerPatch.ini").is_some()
        && d.join("achievements").join("txt").is_dir()).cloned()
}
fn markerpatch_state() -> Option<PathBuf> { local_appdata().map(|l| l.join("EA Games").join("Dead Space 2").join("settings.txt")) }
/// The 64-bit flag in MarkerPatch's settings.txt (Controls.AcL.X: its low half, .Y: its high one).
pub fn markerpatch_flag(t: &str) -> Option<u64> {
    let (mut x, mut y) = (None, None);
    for l in t.lines() {
        let Some((k, v)) = l.trim().split_once('=') else { continue };
        let v = v.trim().split(|c: char| c == ';' || c == '#' || c.is_whitespace()).next().unwrap_or("");
        let n = if let Some(h) = v.strip_prefix("0x").or_else(|| v.strip_prefix("0X")) { u64::from_str_radix(h, 16).ok() } else { v.parse::<u64>().ok() };
        match k.trim().to_lowercase().as_str() { "controls.acl.x" => x = n, "controls.acl.y" => y = n, _ => {} }
    }
    Some((x? & 0xFFFF_FFFF) | ((y? & 0xFFFF_FFFF) << 32))
}

// ------------------------------------------------------------ MadnessPatch

pub(super) fn madnesspatch_root(dirs: &[PathBuf]) -> Option<PathBuf> {
    let mut c: Vec<PathBuf> = Vec::new();
    for d in dirs { for p in [d.clone(), d.join("Binaries").join("Win32"), d.join("Alice2").join("Binaries").join("Win32"), d.join("Game").join("Alice2").join("Binaries").join("Win32")] { c.push(p); } }
    c.into_iter().find(|d| crate::ps3::child_ci(d, "AliceMadnessReturns.exe").is_some() && crate::ps3::child_ci(d, "MadnessPatch.ini").is_some()
        && crate::ps3::child_ci(d, "Achievements").map(|a| a.join("txt").is_dir() || crate::ps3::child_ci(&a, "txt").is_some()).unwrap_or(false))
}
fn madnesspatch_states() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for docs in docs_dirs() {
        let root = docs.join("My Games").join("Alice Madness Returns").join("AliceGame").join("CheckPoint");
        for p in fs::read_dir(&root).into_iter().flatten().flatten() {
            if let Some(f) = crate::ps3::child_ci(&p.path(), "Achievements.txt") { v.push(f); }
        }
    }
    v
}
pub fn madnesspatch_flag(t: &str) -> Option<u64> {
    t.lines().filter_map(|l| l.trim().split_once('=')).filter(|(k, _)| k.trim().eq_ignore_ascii_case("UnlockFlag"))
        .filter_map(|(_, v)| v.trim().split(|c: char| c == ';' || c == '#' || c.is_whitespace()).next()?.parse::<u64>().ok()).last()
}

/// A patch's list (its texts and pictures) with its flag's bits as what's won; the first one its
/// Platinum. (`when`: the time a newly won one is given: none kept, they're the record's)
fn flag_list(rows: Vec<(String, String)>, img: &Path, flag: u64, secret: &dyn Fn(usize) -> bool) -> Vec<Trophy> {
    rows.into_iter().enumerate().take(64).map(|(i, (name, desc))| {
        let pic = crate::ps3::child_ci(img, &format!("{i}.png")).unwrap_or_else(|| img.join(format!("{i}.png")));
        Trophy { id: i.to_string(), name, desc, grade: if i == 0 { "P".into() } else { "B".into() }, hidden: secret(i),
            earned: (flag & (1u64 << i) != 0).then(now), icon: String::new(), src: pic.display().to_string(), pct: None, auto_plat: false, addon: false }
    }).collect()
}

// ------------------------------------------------------------------ LADXHD

pub(super) fn ladx_root(dirs: &[PathBuf]) -> Option<PathBuf> {
    dirs.iter().find(|d| {
        let exe = fs::read_dir(d).into_iter().flatten().flatten().any(|e| { let n = e.file_name().to_string_lossy().to_lowercase(); n == "link's awakening dx hd.exe" || n == "links awakening dx hd.exe" || n == "link’s awakening dx hd.exe" || n == "ladxhd.exe" });
        exe && d.join("Data").join("Languages").join("achieve_eng.lng").is_file() && d.join("Data").join("Achievements").join("achievement0.png").is_file()
    }).cloned()
}
fn ladx_state(root: &Path) -> Option<PathBuf> {
    if root.join("portable.txt").is_file() { Some(root.join("achievements")) } else { local_appdata().map(|l| l.join("Zelda_LA").join("achievements")) }
}
pub fn ladx_names(t: &str) -> HashMap<String, String> {
    t.lines().filter_map(|l| { let (k, v) = l.trim_end().split_once(' ')?; (k.starts_with("achieveName") || k.starts_with("achieveDesc")).then(|| (k.to_string(), v.trim().to_string())) }).collect()
}
pub fn ladx_won(t: &str) -> HashSet<String> {
    t.lines().filter_map(|l| { let (k, v) = l.trim().split_once(' ')?; (v.trim().eq_ignore_ascii_case("true") && k.to_lowercase().starts_with("achievement")).then(|| k.to_lowercase()) }).collect()
}

// ------------------------------------------------------------ XLiveLessNess

/// The SPAFILE resource (RT_RCDATA) in a program.
pub fn pe_spafile(b: &[u8]) -> Option<Vec<u8>> {
    let u16le = |o: usize| b.get(o..o + 2).map(|x| u16::from_le_bytes([x[0], x[1]]));
    let u32le = |o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    if b.get(0..2)? != b"MZ" { return None; }
    let pe = u32le(0x3c)? as usize;
    if b.get(pe..pe + 4)? != b"PE\0\0" { return None; }
    let nsec = u16le(pe + 6)? as usize; let opt_size = u16le(pe + 20)? as usize; let opt = pe + 24;
    let dd = match u16le(opt)? { 0x10b => opt + 96, 0x20b => opt + 112, _ => return None };
    let (res_rva, res_size) = (u32le(dd + 16)? as usize, u32le(dd + 20)? as usize);
    if res_rva == 0 || res_size == 0 || nsec > 96 { return None; }
    let secs: Vec<(usize, usize, usize, usize)> = (0..nsec).filter_map(|i| { let s = opt + opt_size + i * 40; Some((u32le(s + 8)? as usize, u32le(s + 12)? as usize, u32le(s + 16)? as usize, u32le(s + 20)? as usize)) }).collect();
    let rva_off = |rva: usize| -> Option<usize> {
        for &(vs, va, rs, ro) in &secs { if rva >= va && rva < va + vs.max(rs) { let o = ro + (rva - va); if o < b.len() { return Some(o); } } }
        None
    };
    let base = rva_off(res_rva)?;
    // a resource directory's entries: (ID, name, is a directory, where)
    let dir = |off: usize| -> Option<Vec<(u32, String, bool, usize)>> {
        let o = base + off;
        let n = u16le(o + 12)? as usize + u16le(o + 14)? as usize;
        if n > 0x4000 { return None; }
        Some((0..n).filter_map(|i| {
            let e = o + 16 + i * 8;
            let (nv, dv) = (u32le(e)?, u32le(e + 4)?);
            let name = if nv & 0x8000_0000 != 0 {
                let so = base + (nv & 0x7FFF_FFFF) as usize; let len = u16le(so)? as usize;
                String::from_utf16_lossy(&b.get(so + 2..so + 2 + len * 2)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
            } else { String::new() };
            Some((nv & 0xFFFF, name, dv & 0x8000_0000 != 0, (dv & 0x7FFF_FFFF) as usize))
        }).collect())
    };
    let rc = dir(0)?.into_iter().find(|e| e.2 && (e.0 == 10 || e.1.eq_ignore_ascii_case("RT_RCDATA")))?;
    let spa = dir(rc.3)?.into_iter().find(|e| e.2 && e.1.trim_start_matches('#').eq_ignore_ascii_case("SPAFILE"))?;
    let lang = dir(spa.3)?.into_iter().find(|e| !e.2)?;
    let de = base + lang.3;
    let (rva, size) = (u32le(de)? as usize, u32le(de + 4)? as usize);
    if size == 0 || size > 64 << 20 { return None; }
    let o = rva_off(rva)?;
    let d = b.get(o..o + size)?;
    (d.get(0..4)? == b"XDBF").then(|| d.to_vec())
}

/// An achievement of a SPA file (its texts already looked up).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpaAch { pub id: u32, pub name: String, pub unlocked: String, pub locked: String, pub image: u32, pub gs: u32, pub flags: u32 }
/// A SPA file: its Title ID, achievements (English texts, else the first language's), pictures.
pub fn spa_parse(b: &[u8]) -> (Option<u32>, Vec<SpaAch>, HashMap<u64, Vec<u8>>) {
    let ents = xdbf_entries(b);
    let be16 = |d: &[u8], o: usize| d.get(o..o + 2).map(|x| u16::from_be_bytes([x[0], x[1]]));
    let be32 = |d: &[u8], o: usize| d.get(o..o + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    let title = ents.iter().find(|(ns, _, d)| *ns == 1 && d.starts_with(b"XTHD")).and_then(|(_, _, d)| be32(d, 12));
    // each language's texts (namespace 3: its ID the language's, 1 English)
    let mut langs: Vec<(u64, HashMap<u16, String>)> = Vec::new();
    for (ns, id, d) in &ents {
        if *ns != 3 || !d.starts_with(b"XSTR") { continue; }
        let Some(n) = be16(d, 12) else { continue };
        let mut m = HashMap::new(); let mut o = 14;
        for _ in 0..n.min(10000) {
            let (Some(sid), Some(len)) = (be16(d, o), be16(d, o + 2)) else { break };
            o += 4;
            let Some(s) = d.get(o..o + len as usize) else { break };
            m.insert(sid, String::from_utf8_lossy(s).trim_end_matches('\0').to_string());
            o += len as usize;
        }
        langs.push((*id, m));
    }
    langs.sort_by_key(|(id, _)| if *id == 1 { 0 } else { *id });
    let empty = HashMap::new();
    let strings = langs.first().map(|(_, m)| m).unwrap_or(&empty);
    let mut achs = Vec::new();
    if let Some((_, _, d)) = ents.iter().find(|(ns, _, d)| *ns == 1 && d.starts_with(b"XACH")) {
        let n = be16(d, 12).unwrap_or(0) as usize;
        for i in 0..n.min(10000) {
            let o = 14 + i * 36;
            let (Some(id), Some(t), Some(u), Some(l), Some(img), Some(gs), Some(fl)) = (be16(d, o), be16(d, o + 2), be16(d, o + 4), be16(d, o + 6), be32(d, o + 8), be16(d, o + 12), be32(d, o + 16)) else { break };
            let get = |k: u16| strings.get(&k).cloned().unwrap_or_default();
            achs.push(SpaAch { id: id as u32, name: get(t), unlocked: get(u), locked: get(l), image: img, gs: gs as u32, flags: fl });
        }
    }
    let images: HashMap<u64, Vec<u8>> = ents.iter().filter(|(ns, _, d)| *ns == 2 && d.starts_with(b"\x89PNG")).map(|(_, id, d)| (*id, d.to_vec())).collect();
    (title, achs, images)
}
/// The achievements won in XLiveLessNess' achievements.dat: (ID, when).
pub fn xlln_won(b: &[u8]) -> HashMap<u32, i64> {
    let mut out: HashMap<u32, i64> = HashMap::new();
    if b.len() % 16 != 0 { return out; }
    for r in b.chunks_exact(16) {
        let id = u32::from_le_bytes([r[0], r[1], r[2], r[3]]);
        let ft = (u32::from_le_bytes([r[4], r[5], r[6], r[7]]) as u64) | ((u32::from_le_bytes([r[8], r[9], r[10], r[11]]) as u64) << 32);
        let t = filetime_secs(ft);
        let e = out.entry(id).or_insert(t);
        if *e == 0 || (t > 0 && t < *e) { *e = t; }
    }
    out
}
/// A game with XLiveLessNess: its program (with xlive.dll and its .exe.cfg next to it) and Title ID.
pub(super) fn xlln_game(dirs: &[PathBuf]) -> Option<(PathBuf, String)> {
    fn look(d: &Path, depth: u32) -> Option<(PathBuf, String)> {
        let entries: Vec<PathBuf> = fs::read_dir(d).ok()?.flatten().map(|e| e.path()).collect();
        if entries.iter().any(|p| p.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("xlive.dll")).unwrap_or(false)) {
            for cfg in entries.iter().filter(|p| p.to_string_lossy().to_lowercase().ends_with(".exe.cfg")) {
                let exe = PathBuf::from(cfg.to_string_lossy()[..cfg.to_string_lossy().len() - 4].to_string());
                if !exe.is_file() { continue; }
                let t = text_of(&fs::read(cfg).ok()?);
                let low = t.to_lowercase();
                let Some(a) = low.find("<titleid") else { continue };
                let Some(gt) = low[a..].find('>') else { continue };
                let rest = &t[a + gt + 1..];
                let id: String = rest.trim_start().chars().take_while(|c| c.is_ascii_hexdigit()).collect();
                if id.is_empty() || id.len() > 8 { continue; }
                return Some((exe, format!("{:0>8}", id.to_uppercase())));
            }
        }
        if depth < 2 { for p in entries.iter().filter(|p| p.is_dir()) { if let Some(r) = look(p, depth + 1) { return Some(r); } } }
        None
    }
    dirs.iter().find_map(|d| look(d, 0))
}
/// XLiveLessNess' profiles' files of a game.
fn xlln_states(exe: &Path, tid: &str) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    if let Some(l) = local_appdata() { roots.push(l.join("XLiveLessNess")); }
    if let Some(d) = exe.parent() { roots.push(d.join("XLiveLessNess")); if let Some(u) = d.parent() { roots.push(u.join("XLiveLessNess")); } }
    let mut v = Vec::new();
    for r in roots {
        for p in fs::read_dir(r.join("profile").join("title").join(tid)).into_iter().flatten().flatten() {
            let f = p.path().join("achievements.dat"); if f.is_file() && !v.contains(&f) { v.push(f); }
        }
    }
    v
}

// --------------------------------------------------------- a game's source

/// A PC game kept by one of these (by what's in its folders).
pub(super) fn patch_source(dirs: &[PathBuf]) -> Option<Local> {
    if let Some(r) = markerpatch_root(dirs) {
        return Some(Local { kind: "markerpatch".into(), id: "47780".into(), list: r, won: markerpatch_state().into_iter().collect() });
    }
    if let Some(r) = madnesspatch_root(dirs) {
        return Some(Local { kind: "madnesspatch".into(), id: "19680".into(), list: r, won: madnesspatch_states() });
    }
    if let Some(r) = ladx_root(dirs) {
        return Some(Local { kind: "ladxhd".into(), id: "ladxhd".into(), won: ladx_state(&r).into_iter().collect(), list: r });
    }
    if let Some((exe, tid)) = xlln_game(dirs) {
        let won = xlln_states(&exe, &tid);
        return Some(Local { kind: "xlln".into(), id: tid, list: exe, won });
    }
    None
}
pub(super) fn patch_set(tdir: &Path, l: &Local) -> Option<Vec<Trophy>> {
    match l.kind.as_str() {
        "markerpatch" => {
            let txt = l.list.join("achievements").join("txt").join("en.txt");
            let rows = bar_lines(&text_of(&fs::read(txt).ok()?));
            let flag = l.won.first().and_then(|f| fs::read(f).ok()).and_then(|b| markerpatch_flag(&text_of(&b))).unwrap_or(0);
            let list = flag_list(rows, &l.list.join("achievements").join("img"), flag, &|i| (1..=15).contains(&i));
            (!list.is_empty()).then_some(list)
        }
        "madnesspatch" => {
            let ach = crate::ps3::child_ci(&l.list, "Achievements")?;
            let txt = crate::ps3::child_ci(&ach, "txt")?;
            let rows = bar_lines(&text_of(&fs::read(crate::ps3::child_ci(&txt, "en.txt")?).ok()?));
            // (the profile played last)
            let f = l.won.iter().filter(|f| f.is_file()).max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok());
            let flag = f.and_then(|f| fs::read(f).ok()).and_then(|b| madnesspatch_flag(&text_of(&b))).unwrap_or(0);
            const SECRET: [usize; 17] = [1, 2, 3, 4, 5, 6, 7, 13, 14, 15, 16, 17, 18, 19, 31, 33, 35];
            let img = crate::ps3::child_ci(&ach, "img").unwrap_or_else(|| ach.join("img"));
            let list = flag_list(rows, &img, flag, &|i| SECRET.contains(&i));
            (!list.is_empty()).then_some(list)
        }
        "ladxhd" => {
            let names = ladx_names(&text_of(&fs::read(l.list.join("Data").join("Languages").join("achieve_eng.lng")).ok()?));
            let won = l.won.first().and_then(|f| fs::read(f).ok()).map(|b| ladx_won(&text_of(&b))).unwrap_or_default();
            let list: Vec<Trophy> = (0..110).filter_map(|i| {
                let name = names.get(&format!("achieveName{i}"))?.clone();
                let pic = l.list.join("Data").join("Achievements").join(format!("achievement{i}.png"));
                Some(Trophy { id: format!("achievement{i}"), name, desc: names.get(&format!("achieveDesc{i}")).cloned().unwrap_or_default(), grade: "B".into(), hidden: false,
                    earned: won.contains(&format!("achievement{i}")).then(now), icon: String::new(), src: pic.display().to_string(), pct: None, auto_plat: false, addon: false })
            }).collect();
            (!list.is_empty()).then_some(list)
        }
        "xlln" => {
            let spa = pe_spafile(&fs::read(&l.list).ok()?)?;
            let (_, achs, images) = spa_parse(&spa);
            let f = l.won.iter().filter(|f| f.is_file()).max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok());
            let won = f.and_then(|f| fs::read(f).ok()).map(|b| xlln_won(&b)).unwrap_or_default();
            let pics = tdir.join("local").join("xlln").join(safe(&l.id));
            let _ = fs::create_dir_all(&pics);
            let list: Vec<Trophy> = achs.into_iter().map(|a| {
                let pic = pics.join(format!("{}.png", a.image));
                if let Some(p) = images.get(&(a.image as u64)) { if fs::metadata(&pic).map(|m| m.len() as usize != p.len()).unwrap_or(true) { let _ = fs::write(&pic, p); } }
                let earned = won.get(&a.id).map(|t| if *t > 0 { *t } else { now() });
                let desc = if earned.is_some() { if a.unlocked.is_empty() { a.locked.clone() } else { a.unlocked.clone() } } else if a.locked.is_empty() { a.unlocked.clone() } else { a.locked.clone() };
                Trophy { id: a.id.to_string(), name: if a.name.is_empty() { a.id.to_string() } else { a.name }, desc, grade: gs_grade(a.gs).into(), hidden: a.flags & 0x8 == 0,
                    earned, icon: String::new(), src: if pic.is_file() { pic.display().to_string() } else { String::new() }, pct: None, auto_plat: false, addon: false }
            }).collect();
            (!list.is_empty()).then_some(list)
        }
        _ => None,
    }
}

/// FINAL FANTASY VII's achievement.dat (the 2013 Steam release): its bits as Steam's names.
pub fn ff7_won(b: &[u8]) -> HashMap<String, i64> {
    const NAMES: [&str; 36] = ["USE_1ST_LIMIT_CAITSITH", "USE_1ST_LIMIT_REDXIII", "USE_1ST_LIMIT_YUFFIE", "USE_1ST_LIMIT_TIFA", "USE_1ST_LIMIT_CID",
        "USE_1ST_LIMIT_AERITH", "USE_1ST_LIMIT_VINCENT", "USE_1ST_LIMIT_BARRET", "USE_1ST_LIMIT_CLOUD", "WON_1ST_BATTLE", "GET_GOLD_CHOCOBO",
        "FIGHT_IN_BATTLE_SQUARE", "MASTER_ALL_MATERIA", "GET_YUFFIE_IN_TEAM", "GET_VINCENT_IN_TEAM", "BEAT_EMERALD_WEAPON", "BEAT_RUBY_WEAPON",
        "BEAT_DIAMOND_WEAPON", "BEAT_ULTIMATE_WEAPON", "GET_MATERIA_BAHAMUT_ZERO", "GET_FOURTH_CAITSITH_LAST_LIMIT", "GET_FOURTH_REDXIII_LAST_LIMIT",
        "GET_FOURTH_YUFFIE_LAST_LIMIT", "GET_FOURTH_TIFA_LAST_LIMIT", "GET_FOURTH_CID_LAST_LIMIT", "GET_FOURTH_AERITH_LAST_LIMIT",
        "GET_FOURTH_VINCENT_LAST_LIMIT", "GET_FOURTH_BARRET_LAST_LIMIT", "GET_FOURTH_CLOUD_LAST_LIMIT", "GET_MATERIA_KOTR", "GET_LEVEL_99_WITH_A_CHAR",
        "GET_99999999_GILS", "LEVEL_UP_MATERIA_LVL5", "END_OF_GAME", "SHINRA_ANNIHILATED", "DEATH_OF_AERITH"];
    let mut out = HashMap::new();
    if b.len() != 8 { return out; }
    for (k, n) in NAMES.iter().enumerate() {
        let bit = 28 + k;
        if b[bit / 8] & (1 << (7 - bit % 8)) != 0 { out.insert(n.to_string(), 0); }
    }
    out
}
/// FINAL FANTASY VII's achievement.dat in its folder (with its own settings files next to it).
pub fn ff7_file(dir: &Path) -> Option<PathBuf> {
    let f = dir.join("achievement.dat");
    (f.is_file() && ["ff7input.cfg", "ff7sound.cfg", "ff7video.cfg"].iter().all(|n| dir.join(n).is_file())).then_some(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf { let d = std::env::temp_dir().join(format!("xmb_patch_{tag}_{}", std::process::id())); let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap(); d }
    fn w(p: &Path, b: impl AsRef<[u8]>) { fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, b).unwrap(); }

    #[test]
    fn markerpatch_madnesspatch_ladxhd_and_ff7() {
        assert_eq!(markerpatch_flag("Controls.AcL.X = 5 ; low\nControls.AcL.Y = 0x2\n"), Some(5 | (2 << 32)));
        assert_eq!(markerpatch_flag("Controls.AcL.X = 5\n"), None);
        assert_eq!(madnesspatch_flag("[x]\nUnlockFlag=9\n"), Some(9));
        let ds = tmp("ds2");
        w(&ds.join("deadspace2.exe"), "x"); w(&ds.join("MarkerPatch.ini"), "x");
        w(&ds.join("achievements").join("txt").join("en.txt"), (0..51).map(|i| format!("Ach {i}|Do {i}\n")).collect::<String>());
        let l = patch_source(&[ds.clone()]).unwrap();
        assert_eq!(l.kind, "markerpatch");
        let st = ds.join("settings.txt");
        w(&st, "Controls.AcL.X = 3\nControls.AcL.Y = 1\n");
        let l = Local { won: vec![st], ..l };
        let t = patch_set(Path::new(""), &l).unwrap();
        assert_eq!(t.len(), 51);
        assert_eq!((t[0].grade.as_str(), t[0].earned.is_some(), t[1].earned.is_some(), t[2].earned.is_some(), t[32].earned.is_some()), ("P", true, true, false, true));
        assert!(t[1].hidden && t[15].hidden && !t[16].hidden);
        // MadnessPatch: in Binaries\Win32
        let al = tmp("alice");
        let b = al.join("Binaries").join("Win32");
        w(&b.join("AliceMadnessReturns.exe"), "x"); w(&b.join("MadnessPatch.ini"), "x");
        w(&b.join("Achievements").join("txt").join("en.txt"), (0..45).map(|i| format!("A{i}|D{i}\n")).collect::<String>());
        let l = patch_source(&[al.clone()]).unwrap();
        assert_eq!((l.kind.as_str(), l.list.as_path()), ("madnesspatch", b.as_path()));
        let sf = al.join("Achievements.txt"); w(&sf, "UnlockFlag=4\n");
        let t = patch_set(Path::new(""), &Local { won: vec![sf], ..l }).unwrap();
        assert_eq!(t.iter().filter(|t| t.earned.is_some()).map(|t| t.id.as_str()).collect::<Vec<_>>(), vec!["2"]);
        // LADXHD (portable)
        let z = tmp("ladx");
        w(&z.join("Link's Awakening DX HD.exe"), "x"); w(&z.join("portable.txt"), "");
        w(&z.join("Data").join("Languages").join("achieve_eng.lng"), "achieveName0 Hello\nachieveDesc0 Start\nachieveName1 Two\nachieveDesc1 More\n");
        w(&z.join("Data").join("Achievements").join("achievement0.png"), "png");
        let l = patch_source(&[z.clone()]).unwrap();
        assert_eq!((l.kind.as_str(), l.won.as_slice()), ("ladxhd", &[z.join("achievements")][..]));
        w(&z.join("achievements"), "achievement0 true\nachievement1 false\n");
        let t = patch_set(Path::new(""), &l).unwrap();
        assert_eq!(t.iter().map(|t| (t.name.as_str(), t.earned.is_some())).collect::<Vec<_>>(), vec![("Hello", true), ("Two", false)]);
        // FF VII: bit 28 (the first named) and 63 (the last)
        let mut b8 = [0u8; 8]; b8[3] = 0b0000_1000; b8[7] = 1;
        let w8 = ff7_won(&b8);
        assert!(w8.contains_key("USE_1ST_LIMIT_CAITSITH") && w8.contains_key("DEATH_OF_AERITH") && w8.len() == 2);
        for d in [ds, al, z] { let _ = fs::remove_dir_all(d); }
    }

    /// A program with a SPAFILE resource (RT_RCDATA \ "SPAFILE" \ 1033).
    fn pe_with(spa: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8; 0x400];
        b[0..2].copy_from_slice(b"MZ"); b[0x3c..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        let pe = 0x80; b[pe..pe + 4].copy_from_slice(b"PE\0\0");
        b[pe + 6..pe + 8].copy_from_slice(&1u16.to_le_bytes()); b[pe + 20..pe + 22].copy_from_slice(&0xE0u16.to_le_bytes());
        let opt = pe + 24; b[opt..opt + 2].copy_from_slice(&0x10bu16.to_le_bytes());
        let dd = opt + 96; b[dd + 16..dd + 20].copy_from_slice(&0x1000u32.to_le_bytes()); b[dd + 20..dd + 24].copy_from_slice(&0x200u32.to_le_bytes());
        let sec = opt + 0xE0; // .rsrc: virtual 0x1000, raw at 0x200
        b[sec + 8..sec + 12].copy_from_slice(&0x1000u32.to_le_bytes()); b[sec + 12..sec + 16].copy_from_slice(&0x1000u32.to_le_bytes());
        b[sec + 16..sec + 20].copy_from_slice(&0x1000u32.to_le_bytes()); b[sec + 20..sec + 24].copy_from_slice(&0x200u32.to_le_bytes());
        let mut r = vec![0u8; 0x200];
        let ent = |r: &mut Vec<u8>, at: usize, n_named: u16, n_id: u16, entries: &[(u32, u32)]| {
            r[at + 12..at + 14].copy_from_slice(&n_named.to_le_bytes()); r[at + 14..at + 16].copy_from_slice(&n_id.to_le_bytes());
            for (i, (a, c)) in entries.iter().enumerate() { let e = at + 16 + i * 8; r[e..e + 4].copy_from_slice(&a.to_le_bytes()); r[e + 4..e + 8].copy_from_slice(&c.to_le_bytes()); }
        };
        ent(&mut r, 0, 0, 1, &[(10, 0x8000_0000 | 0x20)]);
        ent(&mut r, 0x20, 1, 0, &[(0x8000_0000 | 0x80, 0x8000_0000 | 0x40)]);
        ent(&mut r, 0x40, 0, 1, &[(1033, 0x60)]);
        r[0x60..0x64].copy_from_slice(&0x1100u32.to_le_bytes()); r[0x64..0x68].copy_from_slice(&(spa.len() as u32).to_le_bytes());
        r[0x80..0x82].copy_from_slice(&7u16.to_le_bytes());
        for (i, c) in "SPAFILE".encode_utf16().enumerate() { r[0x82 + i * 2..0x84 + i * 2].copy_from_slice(&c.to_le_bytes()); }
        r.resize(0x100, 0); r.extend_from_slice(spa);
        b.truncate(0x200); b.extend(r); b
    }

    #[test]
    fn xlivelessness() {
        let xach = { let mut d = b"XACH".to_vec(); d.extend([0u8; 8]); d.extend(2u16.to_be_bytes());
            for (id, t, u, l, img, gs, fl) in [(1u16, 10u16, 11u16, 12u16, 100u32, 10u16, 8u32), (2, 20, 21, 22, 101, 50, 0)] {
                d.extend(id.to_be_bytes()); d.extend(t.to_be_bytes()); d.extend(u.to_be_bytes()); d.extend(l.to_be_bytes()); d.extend(img.to_be_bytes());
                d.extend(gs.to_be_bytes()); d.extend([0u8; 2]); d.extend(fl.to_be_bytes()); d.extend([0u8; 16]);
            } d };
        let xstr = |pairs: &[(u16, &str)]| { let mut d = b"XSTR".to_vec(); d.extend([0u8; 8]); d.extend((pairs.len() as u16).to_be_bytes());
            for (id, s) in pairs { d.extend(id.to_be_bytes()); d.extend((s.len() as u16).to_be_bytes()); d.extend(s.as_bytes()); } d };
        let mut xthd = b"XTHD".to_vec(); xthd.extend([0u8; 8]); xthd.extend(0x4D5307E6u32.to_be_bytes());
        let spa = crate::trophies::local::tests_support::xdbf(&[(1, 0x58414348, xach), (1, 0x58544844, xthd), (3, 2, xstr(&[(10, "Erste")])),
            (3, 1, xstr(&[(10, "First"), (11, "Done it"), (12, "Do it"), (20, "Big"), (21, "Got"), (22, "Get")])), (2, 100, b"\x89PNG one".to_vec())]);
        let (tid, achs, imgs) = spa_parse(&spa);
        assert_eq!(tid, Some(0x4D5307E6));
        assert_eq!((achs.len(), achs[0].name.as_str(), achs[1].gs), (2, "First", 50));
        assert_eq!(imgs.len(), 1);
        let exe = pe_with(&spa);
        assert_eq!(pe_spafile(&exe).as_deref(), Some(&spa[..]));
        // the game's folder: xlive.dll, its program, its .exe.cfg (UTF-16)
        let g = tmp("xlln");
        let bin = g.join("bin");
        w(&bin.join("xlive.dll"), "x"); w(&bin.join("game.exe"), &exe);
        let mut cfg = vec![0xFF, 0xFE]; for c in "<xlln><titleid>4D5307E6</titleid></xlln>".encode_utf16() { cfg.extend(c.to_le_bytes()); }
        w(&bin.join("game.exe.cfg"), cfg);
        let l = patch_source(&[g.clone()]).unwrap();
        assert_eq!((l.kind.as_str(), l.id.as_str()), ("xlln", "4D5307E6"));
        // a profile's achievements.dat: achievement 2 won
        let ft = (1_765_000_000u64 + 11_644_473_600) * 10_000_000;
        let mut dat = 2u32.to_le_bytes().to_vec(); dat.extend((ft as u32).to_le_bytes()); dat.extend(((ft >> 32) as u32).to_le_bytes()); dat.extend(0u32.to_le_bytes());
        assert_eq!(xlln_won(&dat), HashMap::from([(2, 1_765_000_000)]));
        let st = bin.join("XLiveLessNess").join("profile").join("title").join("4D5307E6").join("P1").join("achievements.dat");
        w(&st, &dat);
        let l = patch_source(&[g.clone()]).unwrap();
        assert_eq!(l.won, vec![st]);
        let t = patch_set(&g.join("pics"), &l).unwrap();
        assert_eq!(t.iter().map(|t| (t.name.as_str(), t.grade.as_str(), t.hidden, t.earned)).collect::<Vec<_>>(),
            vec![("First", "B", false, None), ("Big", "G", true, Some(1_765_000_000))]);
        assert_eq!((t[0].desc.as_str(), t[1].desc.as_str()), ("Do it", "Got"));
        assert_eq!(fs::read(&t[0].src).unwrap(), b"\x89PNG one");
        let _ = fs::remove_dir_all(&g);
    }
}
