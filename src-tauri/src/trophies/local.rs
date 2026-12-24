//! Part of trophies.rs. The trophies other emulators keep on this computer, read as the
//! Achievements project reads them (PSerban93 / JokerVerse, MIT License):
//!
//! - ShadPS4 (PS4 games started by its shortcuts): its folder ("user" next to the emulator,
//!   kept there when it's portable, or %APPDATA%\shadPS4) has each game's list once the game
//!   has been started, trophy\<NPWR>\Xml\TROP*.XML (names, grades, hidden ones; the English
//!   TROP_01.XML first) and trophy\<NPWR>\Icons\TROPxxx.PNG, and each user's won ones,
//!   home\<user>\trophy\<NPWR>.xml (unlockstate="true", timestamp: Unix seconds). The game's
//!   NPWR is in its own sce_sys\npbind.dat. Older versions kept both in
//!   game_data\<Title ID>\TrophyFiles\trophy00 (the won ones in the list itself).
//! - Xenia (Xbox 360 games started by its shortcuts): the profile's <Title ID>.gpd in Xenia's
//!   content folder ("content" next to the emulator when it's portable -- portable.txt --, or
//!   Documents\Xenia\content), an XDBF file: each achievement (its name, its two descriptions,
//!   its Gamerscore, whether it's secret, when it was won: a FILETIME) and its picture (PNG).
//!   The game's Title ID is in its default.xex (an image's: on its XDVDFS disc), or in the
//!   folders of a Games on Demand copy (<Title ID>\00007000\<file>).
//!
//! Achievements with Gamerscore get their grade from it: under 20 G Bronze, 20 to 49 G
//! Silver, 50 G or more Gold (gs_grade).

use super::*;

/// A game's trophies kept in files by another emulator: what reads them (`kind`: "shadps4",
/// "xenia"), the list's ID (the NPWR, the Title ID), where the list is, and the files that
/// change when a trophy is won.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Local {
    pub kind: String,
    pub id: String,
    pub list: PathBuf,
    pub won: Vec<PathBuf>,
}

/// An achievement's grade from its Gamerscore.
pub fn gs_grade(gs: u32) -> &'static str { if gs >= 50 { "G" } else if gs >= 20 { "S" } else { "B" } }

/// The emulator a game's shortcut starts (the copy in its folder in content\Games).
fn emu_link(folder: &Path, meta: &Value) -> Option<crate::emu::EmuLink> {
    let launch = meta["launch"].as_str().unwrap_or("").trim();
    if launch.is_empty() { return None; }
    let p = folder.join(launch);
    let lnk = if p.extension().map(|x| x.to_string_lossy().eq_ignore_ascii_case(crate::medialib::LINK_EXT)).unwrap_or(false) { crate::medialib::read_link(&p)? } else { p };
    crate::emu::read_link(&lnk)
}

/// A game's trophies kept by another emulator, by what the game is (its console, from Game
/// Recognition) and the emulator its shortcut starts.
pub fn local_source(folder: &Path, meta: &Value, title: &str) -> Option<Local> {
    let console = meta["console"].as_str().unwrap_or("");
    let link = emu_link(folder, meta);
    let game = meta["emuGame"].as_str().map(PathBuf::from).or_else(|| link.as_ref().map(|l| l.game.clone()));
    let exe_dir = link.as_ref().and_then(|l| l.exe.parent().map(Path::to_path_buf));
    match (console, link.as_ref().map(|l| l.emu)) {
        ("PS4", _) | (_, Some(crate::emu::Emu::Ps4)) => shadps4_source(&shadps4_roots(exe_dir.as_deref()), game.as_deref(), meta["titleId"].as_str().unwrap_or(""), title),
        ("Xbox 360", _) | (_, Some(crate::emu::Emu::X360)) => xenia_source(&xenia_roots(exe_dir.as_deref()), game.as_deref(), title),
        ("PS5", _) | (_, Some(crate::emu::Emu::Ps5)) => kyty_source(exe_dir.as_deref(), game.as_deref()?),
        _ => None,
    }
}

/// A game kept by another emulator whose list isn't there before it's first started (it's made
/// then): looked for again while it runs.
pub(super) fn is_local_emu_game(folder: &Path) -> bool {
    matches!(meta_of(folder)["console"].as_str(), Some("PS4") | Some("PS5") | Some("Xbox 360")) && meta_of(folder)["emuGame"].is_string()
}

/// The name a list is kept under (TrophySet's source).
pub(super) fn local_name(l: &Local) -> &'static str { match l.kind.as_str() { "shadps4" => "shadps4", "xenia" => "xenia", "ubisoft" | "uplayemu" => "ubisoft", "ea" => "ea",
    "markerpatch" => "markerpatch", "madnesspatch" => "madnesspatch", "ladxhd" => "ladxhd", "xlln" => "xlln",
    "ps3recomp" => "ps3recomp", "ps3name" => "ps3name", "ps4recomp" | "ps4coll" => "ps4recomp", "kyty" => "kyty", "x360port" => "x360port", _ => "local" } }

/// The trophies of a game kept by another emulator.
pub(super) fn local_set(tdir: &Path, l: &Local, web: bool) -> Option<Vec<Trophy>> {
    match l.kind.as_str() {
        "shadps4" => shadps4_set(tdir, l),
        "ps3recomp" | "ps3name" | "ps4recomp" | "ps4coll" | "kyty" => psport_set(tdir, l),
        "xenia" => xenia_set(tdir, l),
        "x360port" => x360port_set(tdir, l),
        "ubisoft" => ubisoft_set(&tdir.join("local").join("ubisoft").join(safe(&l.id)), l),
        "ea" => ea_set(l),
        "uplayemu" => uplay_emu_set(tdir, l, web),
        "markerpatch" | "madnesspatch" | "ladxhd" | "xlln" => patch_set(tdir, l),
        _ => None,
    }
}

/// The files that change when its trophies do.
pub(super) fn local_files(l: &Local) -> Vec<PathBuf> {
    let mut v = l.won.clone();
    if l.kind == "shadps4" {
        // (a user's file made by the first trophy won: every user's looked at)
        if let Some(root) = l.list.parent().and_then(Path::parent) {
            for u in fs::read_dir(root.join("home")).into_iter().flatten().flatten() {
                let f = u.path().join("trophy").join(format!("{}.xml", l.id));
                if !v.contains(&f) { v.push(f); }
            }
        }
    }
    v
}

// ------------------------------------------------------------------ ShadPS4

/// ShadPS4's folders: the "user" folder next to the emulator (a portable one), then its usual one.
pub(super) fn shadps4_roots(exe_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = exe_dir { let u = d.join("user"); if u.is_dir() { v.push(u); } }
    if let Ok(a) = std::env::var("APPDATA") { let d = PathBuf::from(a).join("shadPS4"); if d.is_dir() { v.push(d); } }
    v
}

/// The NP communication IDs (NPWRxxxxx_xx) a PS4 game's npbind.dat names, in its order.
pub fn npbind_ids(b: &[u8]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut i = 0;
    while i + 12 <= b.len() {
        if &b[i..i + 4] == b"NPWR" && b[i + 4..i + 9].iter().all(u8::is_ascii_digit) && b[i + 9] == b'_' && b[i + 10..i + 12].iter().all(u8::is_ascii_digit) {
            let id = String::from_utf8_lossy(&b[i..i + 12]).to_string();
            if !out.contains(&id) { out.push(id); }
            i += 12;
        } else { i += 1; }
    }
    out
}

/// A PS4 game's folder (its eboot.bin's).
fn ps4_dir(game: &Path) -> PathBuf { if game.is_dir() { game.to_path_buf() } else { game.parent().map(Path::to_path_buf).unwrap_or_default() } }

pub(super) fn shadps4_source(roots: &[PathBuf], game: Option<&Path>, title_id: &str, title: &str) -> Option<Local> {
    let ids = game.map(ps4_dir).and_then(|d| crate::ps3::child_ci(&d, "sce_sys")).and_then(|s| crate::ps3::child_ci(&s, "npbind.dat"))
        .and_then(|f| fs::read(f).ok()).map(|b| npbind_ids(&b)).unwrap_or_default();
    let set = |root: &Path, np: &str, list: PathBuf| -> Local {
        let won: Vec<PathBuf> = fs::read_dir(root.join("home")).into_iter().flatten().flatten()
            .map(|u| u.path().join("trophy").join(format!("{np}.xml"))).filter(|f| f.is_file()).collect();
        Local { kind: "shadps4".into(), id: np.into(), list, won }
    };
    for root in roots {
        // its own list (by its npbind.dat)
        for np in &ids {
            let d = root.join("trophy").join(np);
            if d.join("Xml").is_dir() { return Some(set(root, np, d)); }
        }
        // (an older version's: in its Title ID's game_data, won ones in the list itself)
        if !title_id.is_empty() {
            let d = root.join("game_data").join(title_id).join("TrophyFiles").join("trophy00");
            if d.join("Xml").is_dir() {
                let np = ps4_xml_dir_npcommid(&d.join("Xml")).unwrap_or_else(|| title_id.to_string());
                let mut l = set(root, &np, d.clone());
                if l.won.is_empty() { l.won = ps4_xml_files(&d.join("Xml")); }
                return Some(l);
            }
        }
    }
    // (no npbind.dat read: the list whose game has its name)
    if ids.is_empty() {
        let want = clean_title(title);
        let mut best: Option<(f32, PathBuf, PathBuf, String)> = None;
        for root in roots {
            for d in fs::read_dir(root.join("trophy")).into_iter().flatten().flatten() {
                let Some(f) = ps4_main_xml(&d.path().join("Xml")) else { continue };
                let Ok(b) = fs::read(&f) else { continue };
                let txt = String::from_utf8_lossy(&b);
                let Some(name) = tag(&txt, "title-name").map(|n| xml_unescape(n.trim())) else { continue };
                let sc = crate::gameart::likeness(&want, &clean_title(&name));
                if sc >= 0.85 && best.as_ref().map(|(b, ..)| sc > *b).unwrap_or(true) {
                    best = Some((sc, root.clone(), d.path(), d.file_name().to_string_lossy().to_string()));
                }
            }
        }
        if let Some((_, root, d, np)) = best { return Some(set(&root, &np, d)); }
    }
    // (not started yet: its own list, nothing won; looked at again while it runs)
    if let Some((trp, np)) = game.map(ps4_dir).and_then(|d| ps4_own_list(&d)) { return Some(Local { kind: "shadps4".into(), id: np, list: trp, won: vec![] }); }
    None
}

/// A list's TROP*.XML files.
fn ps4_xml_files(xml: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(xml).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| { let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default(); n.starts_with("trop") && n.ends_with(".xml") }).collect();
    v.sort(); v
}
/// The list in English (TROP_01.XML), else the game's own language's (TROP.XML), else any.
fn ps4_main_xml(xml: &Path) -> Option<PathBuf> {
    crate::ps3::child_ci(xml, "TROP_01.XML").or_else(|| crate::ps3::child_ci(xml, "TROP.XML")).or_else(|| ps4_xml_files(xml).into_iter().next())
}
fn ps4_xml_dir_npcommid(xml: &Path) -> Option<String> {
    let b = fs::read(ps4_main_xml(xml)?).ok()?;
    tag(&String::from_utf8_lossy(&b), "npcommid").map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// The trophies won in a ShadPS4 file: (id, when: Unix seconds).
pub fn shadps4_won(xml: &str) -> HashMap<u32, i64> {
    // (an attribute by its whole name: "id", never the end of "pid")
    fn at<'a>(head: &'a str, name: &str) -> Option<&'a str> {
        let k = format!(" {name}=\"");
        let a = head.find(&k)? + k.len();
        let b = head[a..].find('"')? + a;
        Some(&head[a..b])
    }
    let mut out = HashMap::new();
    let mut rest = xml;
    while let Some(i) = rest.find("<trophy ") {
        rest = &rest[i + 7..];
        let end = rest.find('>').unwrap_or(rest.len());
        let head = &rest[..end];
        let on = at(head, "unlockstate").map(|v| v.eq_ignore_ascii_case("true") || v == "1").unwrap_or(false)
            || at(head, "unlocked").map(|v| v.eq_ignore_ascii_case("yes")).unwrap_or(false);
        if on {
            if let Some(id) = at(head, "id").and_then(|v| v.trim().parse::<u32>().ok()) {
                let ts = at(head, "timestamp").and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(0);
                // (seconds; a value in milliseconds or microseconds, from another version, brought down)
                let ts = if ts > 100_000_000_000_000 { ts / 1_000_000 } else if ts > 100_000_000_000 { ts / 1000 } else { ts };
                out.insert(id, ts);
            }
        }
        rest = &rest[end..];
    }
    out
}

fn shadps4_set(tdir: &Path, l: &Local) -> Option<Vec<Trophy>> {
    // (not started yet: the game's own list, psports.rs)
    if l.list.is_file() { return ps4_own_set(tdir, &l.list, &l.id); }
    let xml_dir = l.list.join("Xml");
    let main = ps4_main_xml(&xml_dir)?;
    let text = String::from_utf8_lossy(&fs::read(&main).ok()?).to_string();
    // the won ones: the user who played last (their file changed last), else the list's own
    let user = l.won.iter().filter(|f| f.is_file() && f.parent().map(|p| !p.starts_with(&xml_dir)).unwrap_or(true))
        .max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok());
    let mut won: HashMap<u32, i64> = HashMap::new();
    match user {
        Some(f) => { if let Ok(b) = fs::read(f) { won = shadps4_won(&String::from_utf8_lossy(&b)); } }
        None => for f in ps4_xml_files(&xml_dir) {
            if let Ok(b) = fs::read(&f) { for (k, v) in shadps4_won(&String::from_utf8_lossy(&b)) { won.entry(k).or_insert(v); } }
        },
    }
    let icons = l.list.join("Icons");
    let mut list: Vec<Trophy> = parse_tropconf(&text).into_iter().map(|(id, grade, hidden, name, desc, addon)| {
        let pic = crate::ps3::child_ci(&icons, &format!("TROP{id:03}.PNG")).unwrap_or_else(|| icons.join(format!("TROP{id:03}.PNG")));
        Trophy { id: id.to_string(), name, desc, grade: if ["B", "S", "G", "P"].contains(&grade.as_str()) { grade } else { "B".into() },
            hidden, earned: won.get(&id).map(|t| if *t > 0 { *t } else { now() }), icon: String::new(), src: pic.display().to_string(), pct: None, auto_plat: false, addon }
    }).collect();
    list.sort_by_key(|t| t.addon);
    (!list.is_empty()).then_some(list)
}

// -------------------------------------------------------------------- Xenia

/// Xenia's content folders: next to the emulator when it's portable (or has one), then Documents\Xenia.
pub(super) fn xenia_roots(exe_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Some(d) = exe_dir { let c = d.join("content"); if c.is_dir() { v.push(c); } }
    for docs in documents_dir().into_iter().chain(std::env::var("USERPROFILE").ok().map(|h| PathBuf::from(h).join("Documents"))) {
        let c = docs.join("Xenia").join("content");
        if c.is_dir() && !v.contains(&c) { v.push(c); }
    }
    v
}

/// The profiles' achievement files (<Title ID>.gpd) in Xenia's content folders.
fn gpd_files(roots: &[PathBuf]) -> Vec<PathBuf> {
    fn walk(d: &Path, depth: u32, out: &mut Vec<PathBuf>) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { if depth < 6 { walk(&p, depth + 1, out); } continue; }
            let n = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let Some(stem) = n.strip_suffix(".gpd").or_else(|| n.strip_suffix(".GPD")) else { continue };
            // (a game's, not the dashboard's own, FFFE07D1)
            if stem.len() == 8 && stem.chars().all(|c| c.is_ascii_hexdigit()) && !stem.eq_ignore_ascii_case("FFFE07D1") { out.push(p); }
        }
    }
    let mut v = Vec::new();
    for r in roots { walk(r, 0, &mut v); }
    v
}

pub(super) fn xenia_source(roots: &[PathBuf], game: Option<&Path>, title: &str) -> Option<Local> {
    let gpds = gpd_files(roots);
    if gpds.is_empty() { return None; }
    let newest = |v: Vec<&PathBuf>| v.into_iter().max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok()).cloned();
    let pick = |gpd: PathBuf, id: String| {
        // (the same game in every profile: the one played last, the others watched too)
        let won: Vec<PathBuf> = gpds.iter().filter(|f| f.file_stem().map(|s| s.to_string_lossy().eq_ignore_ascii_case(&id)).unwrap_or(false)).cloned().collect();
        Local { kind: "xenia".into(), id: id.to_uppercase(), list: gpd, won }
    };
    if let Some(tid) = game.and_then(x360_title_id) {
        let id = format!("{tid:08X}");
        let same: Vec<&PathBuf> = gpds.iter().filter(|f| f.file_stem().map(|s| s.to_string_lossy().eq_ignore_ascii_case(&id)).unwrap_or(false)).collect();
        if let Some(g) = newest(same) { return Some(pick(g, id)); }
    }
    // (its Title ID not read: the file whose game has its name)
    let want = clean_title(title);
    let mut best: Option<(f32, PathBuf)> = None;
    for f in &gpds {
        let Ok(b) = fs::read(f) else { continue };
        let name = gpd_parse(&b).title;
        if name.is_empty() { continue; }
        let sc = crate::gameart::likeness(&want, &clean_title(&name));
        let newer = |o: &PathBuf| fs::metadata(f).and_then(|m| m.modified()).ok() > fs::metadata(o).and_then(|m| m.modified()).ok();
        if sc >= 0.85 && best.as_ref().map(|(b, o)| sc > *b || (sc == *b && newer(o))).unwrap_or(true) { best = Some((sc, f.clone())); }
    }
    let (_, f) = best?;
    let id = f.file_stem()?.to_string_lossy().to_string();
    Some(pick(f, id))
}

/// An achievement in a GPD file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GpdAch { pub id: u32, pub image: u32, pub gs: u32, pub flags: u32, pub when: u64, pub name: String, pub unlocked_desc: String, pub locked_desc: String }
#[derive(Debug, Clone, Default)]
pub struct Gpd { pub title: String, pub achs: Vec<GpdAch>, pub images: HashMap<u64, Vec<u8>> }

/// A UTF-16 (big-endian) text ending in a 0, and where the next one starts.
fn utf16be_z(b: &[u8], at: usize) -> (String, usize, bool) {
    let mut u = Vec::new(); let mut i = at;
    while i + 1 < b.len() {
        let c = u16::from_be_bytes([b[i], b[i + 1]]); i += 2;
        if c == 0 { return (String::from_utf16_lossy(&u).trim().to_string(), i, true); }
        u.push(c);
    }
    (String::from_utf16_lossy(&u).trim().to_string(), i, false)
}

/// An XDBF file (a profile's GPD, a game's SPA): its entries (namespace, ID, data).
pub fn xdbf_entries(b: &[u8]) -> Vec<(u16, u64, &[u8])> {
    if b.len() < 0x18 || &b[0..4] != b"XDBF" { return Vec::new(); }
    let be32 = |o: usize| u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    let le32 = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    // (big-endian, as the console writes them; little-endian ones exist too)
    let ok = |v: u32| (0x10000..=0x20000).contains(&v);
    let be = ok(be32(4)) || !ok(le32(4));
    let r32 = |o: usize| if be { be32(o) } else { le32(o) };
    let (etl, ec, ftl) = (r32(8) as usize, r32(12) as usize, r32(16) as usize);
    // (the tables' lengths are counts of entries; some writers give bytes)
    let (mut ents, mut frees) = (etl, ftl);
    if 0x18 + ents * 0x12 + frees * 8 > b.len() || ec > ents {
        if etl % 0x12 == 0 { ents = etl / 0x12; }
        if ftl % 8 == 0 { frees = ftl / 8; }
    }
    let base = 0x18 + ents * 0x12 + frees * 8;
    let n = if ec > 0 && ec <= ents { ec } else { ents };
    let mut out = Vec::new();
    for i in 0..n {
        let e = 0x18 + i * 0x12;
        if e + 0x12 > b.len() { break; }
        let ns = if be { u16::from_be_bytes([b[e], b[e + 1]]) } else { u16::from_le_bytes([b[e], b[e + 1]]) };
        let id = if be { u64::from_be_bytes(b[e + 2..e + 10].try_into().unwrap()) } else { u64::from_le_bytes(b[e + 2..e + 10].try_into().unwrap()) };
        let (off, len) = (r32(e + 10) as usize, r32(e + 14) as usize);
        if len == 0 || base + off + len > b.len() { continue; }
        out.push((ns, id, &b[base + off..base + off + len]));
    }
    out
}

/// A GPD file: its game's name, its achievements (the best-filled one of each ID) and pictures.
pub fn gpd_parse(b: &[u8]) -> Gpd {
    let mut g = Gpd::default();
    let mut by_id: HashMap<u32, GpdAch> = HashMap::new();
    let score = |a: &GpdAch| a.name.len() + a.locked_desc.len() + a.unlocked_desc.len() + if a.flags > 0 { 1000 } else { 0 } + if a.image > 0 { 1000 } else { 0 } + if a.flags & 0x20000 != 0 { 10 } else { 0 };
    for (ns, id, d) in xdbf_entries(b) {
        match ns {
            // achievements (the two sync entries aren't)
            1 => {
                if id == 0x1_0000_0000 || id == 0x2_0000_0000 || d.len() < 0x1c { continue; }
                let r = |o: usize| u32::from_be_bytes([d[o], d[o + 1], d[o + 2], d[o + 3]]);
                if r(0) != 0x1c { continue; }
                let (name, n1, t1) = utf16be_z(d, 0x1c);
                let (unlocked_desc, n2, t2) = utf16be_z(d, n1);
                let (locked_desc, _, t3) = utf16be_z(d, n2);
                if !(t1 && t2 && t3) { continue; }
                let a = GpdAch { id: r(4), image: r(8), gs: r(12), flags: r(16), when: u64::from_be_bytes(d[0x14..0x1c].try_into().unwrap()), name, unlocked_desc, locked_desc };
                if a.id as u64 != id { continue; }
                match by_id.get(&a.id) { Some(o) if score(o) >= score(&a) => {}, _ => { by_id.insert(a.id, a); } }
            }
            2 => { g.images.insert(id, d.to_vec()); }
            // the game's name
            5 if id == 0x8000 => { let u: Vec<u16> = d.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect(); g.title = String::from_utf16_lossy(&u).trim().to_string(); }
            _ => {}
        }
    }
    let mut v: Vec<GpdAch> = by_id.into_values().collect();
    v.sort_by_key(|a| a.id);
    g.achs = v;
    g
}

/// A FILETIME (or a .NET date, written by some versions) as Unix seconds.
pub fn filetime_secs(v: u64) -> i64 {
    if v == 0 { return 0; }
    let ft = (v / 10_000_000) as i64 - 11_644_473_600;
    if (946_684_800..4_102_444_800).contains(&ft) { return ft; }
    let net = (v / 10_000_000) as i64 - 62_135_596_800;
    if (946_684_800..4_102_444_800).contains(&net) { return net; }
    ft
}

/// GPD achievements as trophies (their pictures written out to `pics`).
pub fn gpd_trophies(g: &Gpd, pics: &Path) -> Vec<Trophy> {
    let _ = fs::create_dir_all(pics);
    g.achs.iter().map(|a| {
        let won = a.flags & 0x30000 != 0;
        let pic = pics.join(format!("{}.png", a.image));
        if let Some(png) = g.images.get(&(a.image as u64)) {
            if fs::metadata(&pic).map(|m| m.len() as usize != png.len()).unwrap_or(true) { let _ = fs::write(&pic, png); }
        }
        let (u, l) = (a.unlocked_desc.clone(), a.locked_desc.clone());
        let desc = if won { if u.is_empty() { l } else { u } } else if l.is_empty() { u } else { l };
        Trophy { id: a.id.to_string(), name: if a.name.is_empty() { a.id.to_string() } else { a.name.clone() }, desc,
            grade: gs_grade(a.gs).into(), hidden: a.flags & 0x8 == 0,
            earned: won.then(|| { let t = filetime_secs(a.when); if t > 0 { t } else { now() } }),
            icon: String::new(), src: if pic.is_file() { pic.display().to_string() } else { String::new() }, pct: None, auto_plat: false, addon: false }
    }).collect()
}

fn xenia_set(tdir: &Path, l: &Local) -> Option<Vec<Trophy>> {
    // (the profile that played last: its file changed last)
    let f = l.won.iter().chain(std::iter::once(&l.list)).filter(|f| f.is_file()).max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok())?;
    let g = gpd_parse(&fs::read(f).ok()?);
    let list = gpd_trophies(&g, &tdir.join("local").join("xenia").join(safe(&l.id)));
    (!list.is_empty()).then_some(list)
}

/// An Xbox 360 game's Title ID: its default.xex's (the file itself, in its folder, or on its
/// disc image), or a Games on Demand copy's folder (<Title ID>\00007000\<file>).
pub fn x360_title_id(game: &Path) -> Option<u32> {
    let hex8 = |s: &str| (s.len() == 8 && s.chars().all(|c| c.is_ascii_hexdigit())).then(|| u32::from_str_radix(s, 16).ok()).flatten();
    if let Some(p) = game.parent() {
        let kind = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if matches!(kind.as_str(), "00007000" | "00004000" | "000D0000") {
            if let Some(id) = p.parent().and_then(|t| t.file_name()).and_then(|n| hex8(&n.to_string_lossy())) { return Some(id); }
        }
    }
    let ext = game.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let head = if game.is_dir() {
        let f = crate::ps3::child_ci(game, "default.xex")?;
        read_head(&f, 0, 1 << 16)?
    } else if ext == "xex" { read_head(game, 0, 1 << 16)? }
    else if ext == "iso" { xdvdfs_file(game, "default.xex", 1 << 16)? }
    else { return None };
    xex_title_id(&head)
}

pub(crate) fn read_head(f: &Path, at: u64, n: usize) -> Option<Vec<u8>> {
    use std::io::{Read, Seek, SeekFrom};
    let mut h = fs::File::open(f).ok()?;
    h.seek(SeekFrom::Start(at)).ok()?;
    let mut b = vec![0u8; n];
    let mut got = 0;
    while got < n { match h.read(&mut b[got..]) { Ok(0) => break, Ok(k) => got += k, Err(_) => return None } }
    b.truncate(got);
    Some(b)
}

/// A XEX2 header's Title ID (its execution info, key 0x00040006).
pub fn xex_title_id(b: &[u8]) -> Option<u32> {
    if b.len() < 0x18 || &b[0..4] != b"XEX2" { return None; }
    let r = |o: usize| b.get(o..o + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    let n = r(0x14)? as usize;
    for i in 0..n.min(64) {
        let e = 0x18 + i * 8;
        if r(e)? == 0x0004_0006 { let off = r(e + 4)? as usize; return r(off + 12).filter(|v| *v != 0); }
    }
    None
}

/// A file on an Xbox 360 disc image (XDVDFS: its game partition where the console's discs
/// have it, or at the start of a rebuilt image): its first `max` bytes.
pub fn xdvdfs_file(iso: &Path, name: &str, max: usize) -> Option<Vec<u8>> {
    for part in [0u64, 0xFD9_0000, 0x208_0000, 0x1830_0000] {
        let Some(vd) = read_head(iso, part + 0x10000, 0x20) else { continue };
        if vd.len() < 28 || &vd[0..20] != b"MICROSOFT*XBOX*MEDIA" { continue; }
        let root = u32::from_le_bytes(vd[20..24].try_into().ok()?) as u64;
        let size = u32::from_le_bytes(vd[24..28].try_into().ok()?) as usize;
        let dir = read_head(iso, part + root * 2048, size.min(1 << 20))?;
        // (the directory is a tree: every entry looked at)
        let mut stack = vec![0usize]; let mut seen = HashSet::new();
        while let Some(o) = stack.pop() {
            if !seen.insert(o) || o + 14 > dir.len() { continue; }
            let l = u16::from_le_bytes([dir[o], dir[o + 1]]); let rgt = u16::from_le_bytes([dir[o + 2], dir[o + 3]]);
            if l == 0xFFFF && rgt == 0xFFFF { continue; }
            let sec = u32::from_le_bytes(dir[o + 4..o + 8].try_into().ok()?) as u64;
            let len = u32::from_le_bytes(dir[o + 8..o + 12].try_into().ok()?) as usize;
            let nl = dir[o + 13] as usize;
            if o + 14 + nl <= dir.len() && String::from_utf8_lossy(&dir[o + 14..o + 14 + nl]).eq_ignore_ascii_case(name) {
                return read_head(iso, part + sec * 2048, len.min(max));
            }
            if l != 0 && l != 0xFFFF { stack.push(l as usize * 4); }
            if rgt != 0 && rgt != 0xFFFF { stack.push(rgt as usize * 4); }
        }
    }
    None
}

/// (an XDBF file for other parts' tests)
#[cfg(test)]
pub(crate) mod tests_support {
    pub(crate) fn xdbf(entries: &[(u16, u64, Vec<u8>)]) -> Vec<u8> {
        let n = entries.len() as u32;
        let mut b = b"XDBF".to_vec();
        for v in [0x10000u32, n, n, 1, 0] { b.extend(v.to_be_bytes()); }
        let mut data: Vec<u8> = Vec::new();
        for (ns, id, d) in entries {
            b.extend(ns.to_be_bytes()); b.extend(id.to_be_bytes());
            b.extend((data.len() as u32).to_be_bytes()); b.extend((d.len() as u32).to_be_bytes());
            data.extend(d);
        }
        b.extend([0u8; 8]);
        b.extend(data); b
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("xmb_local_{tag}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap(); d
    }
    fn w(p: &Path, b: impl AsRef<[u8]>) { fs::create_dir_all(p.parent().unwrap()).unwrap(); fs::write(p, b).unwrap(); }

    const TROP: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<trophyconf version="1.1" platform="ps4"><npcommid>NPWR12345_00</npcommid><title-name>Bloodborne&#8482;</title-name>
<trophy id="000" hidden="no" ttype="P" pid="000"><name>Bloodborne</name><detail>All trophies</detail></trophy>
<trophy id="001" hidden="no" ttype="B" pid="000"><name>Yharnam</name><detail>Reach it</detail></trophy>
<trophy id="002" hidden="yes" ttype="G" pid="000"><name>Moon</name><detail>Secret</detail></trophy>
</trophyconf>"#;

    #[test]
    fn shadps4_its_list_and_each_users_won_ones() {
        let root = tmp("shad");
        let user = root.join("user");
        let game = root.join("CUSA00900");
        // the game's npbind.dat (binary, its NP communication ID inside)
        let mut nb = vec![0xD2, 0x94, 0xA0, 0x18, 0, 0, 0, 1]; nb.extend([0u8; 120]); nb.extend(b"\x00\x10\x00\x0cNPWR12345_00"); nb.extend([0u8; 40]);
        w(&game.join("sce_sys").join("npbind.dat"), &nb);
        assert_eq!(npbind_ids(&nb), vec!["NPWR12345_00".to_string()]);
        // not started yet: no list
        assert!(shadps4_source(&[user.clone()], Some(&game.join("eboot.bin")), "CUSA00900", "Bloodborne").is_none());
        let td = user.join("trophy").join("NPWR12345_00");
        w(&td.join("Xml").join("TROP.XML"), TROP.replace("Moon", "Lune"));
        w(&td.join("Xml").join("TROP_01.XML"), TROP);
        w(&td.join("Icons").join("TROP001.PNG"), b"png");
        let l = shadps4_source(&[user.clone()], Some(&game.join("eboot.bin")), "CUSA00900", "Bloodborne").unwrap();
        assert_eq!((l.kind.as_str(), l.id.as_str(), l.won.len()), ("shadps4", "NPWR12345_00", 0));
        // nothing won yet
        let t = local_set(Path::new(""), &l, false).unwrap();
        assert_eq!(t.len(), 3);
        assert!(t.iter().all(|t| t.earned.is_none()));
        assert_eq!((t[0].grade.as_str(), t[1].grade.as_str(), t[2].grade.as_str()), ("P", "B", "G"));
        assert!(t[2].hidden && t[2].name == "Moon", "the English list");
        assert!(t[1].src.ends_with("TROP001.PNG"));
        // a user won one (seconds), and the file watched is the one the first trophy makes
        assert!(local_files(&l).iter().any(|f| f.ends_with(Path::new("home").join("1000").join("trophy").join("NPWR12345_00.xml"))) == false);
        fs::create_dir_all(user.join("home").join("1000")).unwrap();
        assert!(local_files(&l).contains(&user.join("home").join("1000").join("trophy").join("NPWR12345_00.xml")));
        w(&user.join("home").join("1000").join("trophy").join("NPWR12345_00.xml"),
            TROP.replace(r#"<trophy id="001" hidden="no" ttype="B" pid="000">"#, r#"<trophy id="001" hidden="no" ttype="B" pid="000" unlockstate="true" timestamp="1765000000">"#));
        let l = shadps4_source(&[user.clone()], Some(&game.join("eboot.bin")), "CUSA00900", "Bloodborne").unwrap();
        let t = local_set(Path::new(""), &l, false).unwrap();
        assert_eq!(t[1].earned, Some(1765000000));
        assert!(t[0].earned.is_none() && t[2].earned.is_none());
        // ("pid" isn't "id"; milliseconds brought down to seconds)
        assert_eq!(shadps4_won(r#"<trophy pid="7" id="3" unlockstate="true" timestamp="1765000000123">"#).get(&3), Some(&1765000000));
        // the game without its npbind.dat: by its name
        fs::remove_file(game.join("sce_sys").join("npbind.dat")).unwrap();
        assert_eq!(shadps4_source(&[user.clone()], Some(&game), "CUSA00900", "Bloodborne").unwrap().id, "NPWR12345_00");
        assert!(shadps4_source(&[user.clone()], Some(&game), "CUSA00900", "Dark Souls").is_none());
        // an older version's: in game_data, the won ones in the list
        let old = tmp("shad_old");
        let d = old.join("game_data").join("CUSA00207").join("TrophyFiles").join("trophy00");
        w(&d.join("Xml").join("TROP.XML"), TROP.replace(r#"<trophy id="002" hidden="yes" ttype="G" pid="000">"#, r#"<trophy id="002" hidden="yes" ttype="G" pid="000" unlockstate="true" timestamp="1700000000">"#));
        let l = shadps4_source(&[old.clone()], Some(&root.join("nothing")), "CUSA00207", "x").unwrap();
        let t = local_set(Path::new(""), &l, false).unwrap();
        assert_eq!(t[2].earned, Some(1700000000));
        let _ = fs::remove_dir_all(&root); let _ = fs::remove_dir_all(&old);
    }

    /// An XDBF file (big-endian, as Xenia writes a profile's GPD).
    pub(crate) fn xdbf(entries: &[(u16, u64, Vec<u8>)]) -> Vec<u8> {
        let n = entries.len() as u32;
        let mut b = b"XDBF".to_vec();
        for v in [0x10000u32, n, n, 1, 0] { b.extend(v.to_be_bytes()); }
        let mut data: Vec<u8> = Vec::new();
        for (ns, id, d) in entries {
            b.extend(ns.to_be_bytes()); b.extend(id.to_be_bytes());
            b.extend((data.len() as u32).to_be_bytes()); b.extend((d.len() as u32).to_be_bytes());
            data.extend(d);
        }
        b.extend([0u8; 8]);
        b.extend(data); b
    }
    fn u16be(s: &str) -> Vec<u8> { let mut v: Vec<u8> = s.encode_utf16().flat_map(|c| c.to_be_bytes()).collect(); v.extend([0, 0]); v }
    pub(crate) fn ach(id: u32, image: u32, gs: u32, flags: u32, when: u64, name: &str, un: &str, lock: &str) -> Vec<u8> {
        let mut d = Vec::new();
        for v in [0x1cu32, id, image, gs, flags] { d.extend(v.to_be_bytes()); }
        d.extend(when.to_be_bytes());
        d.extend(u16be(name)); d.extend(u16be(un)); d.extend(u16be(lock)); d
    }

    #[test]
    fn xenia_a_profiles_gpd_and_the_games_title_id() {
        let root = tmp("xenia");
        let content = root.join("content");
        // 2025-12-06 as a FILETIME
        let ft = (1_765_000_000u64 + 11_644_473_600) * 10_000_000;
        let gpd = xdbf(&[
            (1, 1, ach(1, 10, 10, 0x8 | 0x20000, ft, "First", "You did it", "Do it")),
            (1, 2, ach(2, 11, 30, 0x8, 0, "Second", "Done", "How to")),
            (1, 3, ach(3, 12, 100, 0, 0, "Secret", "S", "?")),
            (1, 0x1_0000_0000, vec![0; 8]),
            (2, 10, b"\x89PNG ten".to_vec()),
            (5, 0x8000, u16be("Banjo-Kazooie: Nuts & Bolts")),
        ]);
        let gd = content.join("E0000ABCDEF").join("FFFE07D1").join("00010000").join("E0000ABCDEF");
        w(&gd.join("4D5307ED.gpd"), &gpd);
        w(&gd.join("FFFE07D1.gpd"), xdbf(&[]));
        let g = gpd_parse(&gpd);
        assert_eq!((g.title.as_str(), g.achs.len(), g.images.len()), ("Banjo-Kazooie: Nuts & Bolts", 3, 1));
        // the game's Title ID: its default.xex (execution info: title ID at +12)
        let mut xex = b"XEX2".to_vec(); xex.extend([0u8; 16]); xex.extend(1u32.to_be_bytes());
        xex.extend(0x0004_0006u32.to_be_bytes()); xex.extend(0x40u32.to_be_bytes());
        xex.resize(0x40, 0); for v in [1u32, 2, 3, 0x4D5307ED] { xex.extend(v.to_be_bytes()); }
        assert_eq!(xex_title_id(&xex), Some(0x4D5307ED));
        let gdir = root.join("Banjo");
        w(&gdir.join("default.xex"), &xex);
        let l = xenia_source(&[content.clone()], Some(&gdir), "anything").unwrap();
        assert_eq!((l.kind.as_str(), l.id.as_str()), ("xenia", "4D5307ED"));
        let pics = root.join("pics");
        let t = xenia_set(&pics, &l).unwrap();
        assert_eq!(t.len(), 3);
        assert_eq!((t[0].grade.as_str(), t[1].grade.as_str(), t[2].grade.as_str()), ("B", "S", "G"));
        assert_eq!(t[0].earned, Some(1_765_000_000));
        assert_eq!((t[0].desc.as_str(), t[1].desc.as_str()), ("You did it", "How to"), "won: its unlocked text; not won: how to");
        assert!(!t[0].hidden && t[2].hidden && t[1].earned.is_none());
        assert_eq!(fs::read(&t[0].src).unwrap(), b"\x89PNG ten");
        assert!(t[1].src.is_empty());
        // a disc image (XDVDFS in its game partition) with its default.xex
        let mut iso = vec![0u8; 0xFD9_0000 + 0x10000 + 2048 * 40];
        let p = 0xFD9_0000usize;
        iso[p + 0x10000..p + 0x10014].copy_from_slice(b"MICROSOFT*XBOX*MEDIA");
        iso[p + 0x10014..p + 0x10018].copy_from_slice(&33u32.to_le_bytes()); iso[p + 0x10018..p + 0x1001C].copy_from_slice(&2048u32.to_le_bytes());
        // the root: "media" (left: none, right: default.xex at 4*5)
        let rd = p + 33 * 2048;
        let ent = |at: usize, iso: &mut Vec<u8>, l: u16, r: u16, sec: u32, size: u32, name: &str| {
            iso[at..at + 2].copy_from_slice(&l.to_le_bytes()); iso[at + 2..at + 4].copy_from_slice(&r.to_le_bytes());
            iso[at + 4..at + 8].copy_from_slice(&sec.to_le_bytes()); iso[at + 8..at + 12].copy_from_slice(&size.to_le_bytes());
            iso[at + 12] = 0x10; iso[at + 13] = name.len() as u8; iso[at + 14..at + 14 + name.len()].copy_from_slice(name.as_bytes());
        };
        ent(rd, &mut iso, 0, 5, 34, 2048, "media");
        ent(rd + 20, &mut iso, 0, 0, 35, xex.len() as u32, "default.xex");
        iso[p + 35 * 2048..p + 35 * 2048 + xex.len()].copy_from_slice(&xex);
        w(&root.join("Banjo.iso"), &iso);
        assert_eq!(x360_title_id(&root.join("Banjo.iso")), Some(0x4D5307ED));
        // a Games on Demand copy: its folders
        assert_eq!(x360_title_id(&root.join("GOD").join("4D5307ED").join("00007000").join("ABCDEF0123")), Some(0x4D5307ED));
        // no Title ID: by the game's name
        let l = xenia_source(&[content.clone()], Some(&root.join("x.zar")), "Banjo-Kazooie Nuts & Bolts").unwrap();
        assert_eq!(l.id, "4D5307ED");
        assert!(xenia_source(&[content.clone()], None, "Halo 3").is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn gamerscore_grades() {
        assert_eq!([gs_grade(0), gs_grade(5), gs_grade(19), gs_grade(20), gs_grade(49), gs_grade(50), gs_grade(200)], ["B", "B", "B", "S", "S", "G", "G"]);
        assert_eq!(filetime_secs((1_700_000_000u64 + 62_135_596_800) * 10_000_000), 1_700_000_000, "a .NET date");
    }
}
