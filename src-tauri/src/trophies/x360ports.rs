//! Part of trophies.rs. Xbox 360 games' PC ports (recompilations and native ports), read as
//! the Achievements project reads them (PSerban93 / JokerVerse, MIT License):
//!
//! - The ports it knows by their program (Sonic Unleashed, Dante's Inferno, LEGO Dimensions,
//!   Midnight Club: Los Angeles, Spider-Man: Edge of Time, Blue Dragon re:Blue, Lost Odyssey,
//!   Castlevania SOTN, Silent Hill: Downpour, Deadly Premonition, Fable II, Naughty Bear,
//!   Condemned 2, Project Gotham Racing 4, Crackdown 2, Banjo-Kazooie: Nuts & Bolts reNut,
//!   Skate 3, Gears of War 2 Hollow), and any other ReXGlue port (rexruntime.dll next to it).
//! - Their list: the port's own (achievements.toml's [[achievements]], a GearGame
//!   Achievements.json), else the game's: the SPA inside its default.xex (the image is
//!   decrypted -- AES-128-CBC, its key encrypted with the console's published retail key --
//!   and, when compressed, LZX-decompressed: the lzxd crate, as that project's decoder), else a
//!   GPD. Gamerscore grades (gs_grade).
//! - What's won, where the port keeps it: achievements\<Title ID>.toml (ReXGlue: unlocked = [..]
//!   or [unlocked] "<id>" = { filetime = .. }), profile\achievements.ini ("# Achievements earned:
//!   id=unix time"), Achievements\<Title ID>\<profile>.tsv (EOTACH1), Sonic Unleashed's
//!   save\ACH-DATA, GearGame\SaveData\Achievements.json; in the port's folder, its user folder,
//!   Documents\<port> or %APPDATA%\<port>.

use super::*;

/// (Title ID, programs, its folder in Documents / AppData, its user folder, the game's data folders)
const PORTS: &[(&str, &[&str], &str, &str, &[&str])] = &[
    ("53450812", &["unleashedrecomp.exe"], "UnleashedRecomp", "", &[]),
    ("454108CF", &["dantes_inferno.exe", "dantes_inferno_native.exe", "dantesinferno.exe"], "dantes_inferno", "", &[]),
    ("5752084B", &["legodimensions.exe"], "legodimensions", "", &[]),
    ("545407F8", &["midnightclubla.exe"], "midnightclubla", "", &[]),
    ("545407F8", &["mcla.exe"], "mcla", "", &[]),
    ("545407F8", &["larecomp.exe"], "larecomp", "", &[]),
    ("415608B2", &["spidermaneot.exe"], "spider_man_edge_of_time", "", &[]),
    ("4D5307DF", &["reblue.exe"], "reblue", "", &[]),
    ("4D5307FA", &["lostodysseyrecomp.exe"], "", "", &["game/disc1", "game", "disc1"]),
    ("58410847", &["nocturnerecomp.exe"], "nocturnerecomp", "", &[]),
    ("4B4E0823", &["downpour.exe"], "downpour", "user", &["assets"]),
    ("4D5607D1", &["deadlyprem.exe"], "deadlyprem", "userdata", &["assets"]),
    ("494F07D4", &["deadlyprem_usa.exe"], "deadlyprem", "userdata", &["assets"]),
    ("4D5307F1", &["fable_2.exe"], "fable_2", "saves", &[]),
    ("464F07D8", &["restuff.exe"], "restuff", "", &["assets"]),
    ("534507EF", &["condemned2recomp.exe"], "condemned2recomp", "UserData", &["Assets"]),
    ("4D5307F9", &["pgr4_recomp.exe"], "pgr4_recomp", "", &[]),
    ("4D5307F9", &["pgr4_recompiled.exe"], "pgr4_recompiled", "", &[]),
    ("4D5308BC", &["crackdown2.exe"], "crackdown2", "", &[]),
    ("4D5307ED", &["renut.exe"], "renut", "", &[]),
    ("454108E6", &["skate3.exe"], "skate3", "", &[]),
];

/// A port of an Xbox 360 game: (its folder, Title ID (or "" until read), its folder name in
/// Documents / AppData, its user folder, the game's data folders).
fn x360_port(dirs: &[PathBuf]) -> Option<(PathBuf, String, String, String, Vec<String>)> {
    let mut cands: Vec<PathBuf> = Vec::new();
    for d in dirs { cands.push(d.clone()); if let Some(p) = d.parent() { cands.push(p.to_path_buf()); } }
    for d in &cands {
        let names: Vec<String> = fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_lowercase()).collect();
        if let Some((id, _, app, user, games)) = PORTS.iter().find(|(_, exes, ..)| exes.iter().any(|e| names.contains(&e.to_string()))) {
            // (Unleashed's patched folder: the port is above it)
            let root = if d.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("patched")).unwrap_or(false) { d.parent().unwrap_or(d).to_path_buf() } else { d.clone() };
            return Some((root, id.to_string(), app.to_string(), user.to_string(), games.iter().map(|s| s.to_string()).collect()));
        }
        // Gears of War 2 Hollow (its GearGame folder)
        if ["Binaries/GearGame.exe", "Binaries/Win32/GearGame.exe", "GearGame/Binaries/GearGame.exe"].iter().any(|f| d.join(f).is_file()) && d.join("GearGame").is_dir() {
            return Some((d.clone(), String::new(), String::new(), String::new(), vec![]));
        }
        // any other ReXGlue port: its runtime next to its program
        if names.iter().any(|n| n == "rexruntime.dll" || n == "rexruntimerd.dll") && names.iter().any(|n| n.ends_with(".exe")) {
            let app = names.iter().find(|n| n.ends_with(".exe") && !n.starts_with("unins")).map(|n| n.trim_end_matches(".exe").to_string()).unwrap_or_default();
            return Some((d.clone(), String::new(), app, String::new(), vec!["game".into(), "assets".into()]));
        }
    }
    None
}

// ------------------------------------------------------------------ the XEX

/// The SPA (an XDBF file: its list) inside a default.xex, and its Title ID.
pub fn xex_spa(data: &[u8]) -> Option<(String, Vec<u8>)> {
    use aes::cipher::{generic_array::GenericArray, BlockDecrypt, KeyInit};
    let be32 = |o: usize| data.get(o..o + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    let be16 = |o: usize| data.get(o..o + 2).map(|x| u16::from_be_bytes([x[0], x[1]]));
    if data.get(0..4)? != b"XEX2" { return None; }
    let payload_at = be32(8)? as usize;
    let count = be32(20)? as usize;
    if count > 4096 || payload_at > data.len() { return None; }
    let mut h: HashMap<u32, u32> = HashMap::new();
    for i in 0..count { h.insert(be32(24 + i * 8)?, be32(28 + i * 8)?); }
    // (a delta patch: needs its base, never read)
    if h.contains_key(&0x0000_05ff) || be32(4)? & 0x40 != 0 { return None; }
    let (security, format, resource, exec) = (be32(16)? as usize, *h.get(&0x0000_03ff)? as usize, *h.get(&0x0000_02ff)? as usize, *h.get(&0x0004_0006)? as usize);
    let tid = format!("{:08X}", be32(exec + 12)?);
    let image_size = be32(security + 4)? as usize;
    let base = h.get(&0x0001_0201).copied().or_else(|| be32(security + 0x110))? as usize;
    if image_size == 0 || image_size > 128 << 20 { return None; }
    let rsize = be32(resource)? as usize;
    let mut spa: Option<(usize, usize)> = None;
    let mut at = resource + 4;
    while at + 16 <= resource + rsize {
        if String::from_utf8_lossy(data.get(at..at + 8)?).eq_ignore_ascii_case(&tid) { spa = Some((be32(at + 8)? as usize - base, be32(at + 12)? as usize)); break; }
        at += 16;
    }
    let (spa_off, spa_size) = spa?;
    if spa_off + spa_size > image_size || spa_size < 24 { return None; }
    let (encryption, compression) = (be16(format + 4)?, be16(format + 6)?);
    let payload = &data[payload_at..];
    let decrypt = |bytes: &[u8], key: &[u8]| -> Vec<u8> {
        let c = aes::Aes128::new(GenericArray::from_slice(key));
        let mut prev = [0u8; 16]; let mut out = Vec::with_capacity(bytes.len());
        for ch in bytes.chunks(16) {
            if ch.len() < 16 { out.extend_from_slice(ch); break; }
            let mut b = GenericArray::clone_from_slice(ch); c.decrypt_block(&mut b);
            for i in 0..16 { out.push(b[i] ^ prev[i]); }
            prev.copy_from_slice(ch);
        }
        out
    };
    // the console's published retail key (and the development one, zeros)
    const RETAIL: [u8; 16] = [0x20, 0xB1, 0x85, 0xA5, 0x9D, 0x28, 0xFD, 0xC3, 0x40, 0x58, 0x3F, 0xBB, 0x08, 0x96, 0xBF, 0x91];
    let masters: Vec<Option<[u8; 16]>> = if encryption == 1 { vec![Some(RETAIL), Some([0u8; 16])] } else { vec![None] };
    for m in masters {
        let bytes = match m { Some(k) => { let session = decrypt(data.get(security + 0x150..security + 0x160)?, &k); decrypt(payload, &session) } None => payload.to_vec() };
        let image: Option<Vec<u8>> = match compression {
            0 => (bytes.len() >= image_size).then(|| bytes[..image_size].to_vec()),
            1 => {
                let info = be32(format)? as usize;
                let mut img = vec![0u8; image_size]; let (mut i, mut o) = (0usize, 0usize);
                let mut a = format + 8;
                let mut ok = true;
                while a + 8 <= format + info {
                    let (len, zeros) = (be32(a)? as usize, be32(a + 4)? as usize);
                    if i + len > bytes.len() || o + len + zeros > image_size { ok = false; break; }
                    img[o..o + len].copy_from_slice(&bytes[i..i + len]); i += len; o += len + zeros; a += 8;
                }
                (ok && spa_off + spa_size <= o).then_some(img)
            }
            2 => xex_lzx(&bytes, be32(format + 8)?, be32(format + 12)? as usize, image_size),
            _ => None,
        };
        if let Some(img) = image {
            let s = img.get(spa_off..spa_off + spa_size)?.to_vec();
            let (t, achs, _) = spa_parse(&s);
            if t.map(|t| format!("{t:08X}")) == Some(tid.clone()) && !achs.is_empty() { return Some((tid, s)); }
        }
    }
    None
}
/// An LZX-compressed XEX image: its chained blocks (each one telling the next one's size), each
/// holding 32 KiB chunks.
fn xex_lzx(bytes: &[u8], window: u32, first: usize, image_size: usize) -> Option<Vec<u8>> {
    let ws = match window { 0x8000 => lzxd::WindowSize::KB32, 0x10000 => lzxd::WindowSize::KB64, 0x20000 => lzxd::WindowSize::KB128,
        0x40000 => lzxd::WindowSize::KB256, 0x80000 => lzxd::WindowSize::KB512, 0x100000 => lzxd::WindowSize::MB1, 0x200000 => lzxd::WindowSize::MB2, _ => return None };
    let mut chunks: Vec<&[u8]> = Vec::new();
    let (mut off, mut size) = (0usize, first);
    while size != 0 {
        if size < 26 || off + size > bytes.len() { return None; }
        let block = &bytes[off..off + size];
        let next = u32::from_be_bytes(block[0..4].try_into().ok()?) as usize;
        let mut at = 24;
        loop {
            if at + 2 > block.len() { return None; }
            let len = u16::from_be_bytes([block[at], block[at + 1]]) as usize; at += 2;
            if len == 0 { break; }
            if at + len > block.len() { return None; }
            chunks.push(&block[at..at + len]); at += len;
        }
        off += size; size = next;
    }
    let mut d = lzxd::Lzxd::new(ws);
    let mut out = Vec::with_capacity(image_size);
    for c in chunks {
        let len = (image_size - out.len()).min(0x8000);
        if len == 0 { break; }
        out.extend_from_slice(d.decompress_next(c, len).ok()?);
    }
    (out.len() == image_size).then_some(out)
}

// ------------------------------------------------------------ what's won

/// ReXGlue's <Title ID>.toml: (id, when).
pub fn rex_toml_won(t: &str) -> HashMap<u32, i64> {
    let mut out = HashMap::new();
    let mut sec = String::new();
    let mut in_array = false;
    let num = |s: &str| s.trim().trim_matches('"').parse::<u32>().ok();
    let ft = |s: &str| -> i64 { s.split("filetime").nth(1).and_then(|r| r.trim_start_matches(|c: char| c == ' ' || c == '=').split(|c: char| !c.is_ascii_digit()).next()?.parse::<u64>().ok()).map(filetime_secs).unwrap_or(0) };
    for l in t.lines() {
        let l = l.split('#').next().unwrap_or("").trim();
        if l.is_empty() { continue; }
        if in_array {
            for v in l.trim_end_matches(']').split(',') { if let Some(n) = num(v) { out.insert(n, 0); } }
            if l.contains(']') { in_array = false; }
            continue;
        }
        if l.starts_with('[') {
            sec = l.trim_matches(|c| c == '[' || c == ']').trim().to_string();
            // [unlocked.12]
            if let Some(id) = sec.strip_prefix("unlocked.").and_then(num) { out.insert(id, 0); }
            continue;
        }
        let Some((k, v)) = l.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        if sec.is_empty() && k == "unlocked" {
            if v.starts_with('[') { for x in v.trim_start_matches('[').trim_end_matches(']').split(',') { if let Some(n) = num(x) { out.insert(n, 0); } } in_array = !v.contains(']'); }
        } else if sec == "unlocked" {
            if let Some(n) = num(k) { out.insert(n, ft(v)); }
        } else if let Some(id) = sec.strip_prefix("unlocked.").and_then(num) {
            if k == "filetime" { out.insert(id, v.parse::<u64>().map(filetime_secs).unwrap_or(0)); }
        }
    }
    out
}
/// "# Achievements earned: id=unix time" .ini.
pub fn earned_ini_won(t: &str) -> HashMap<u32, i64> {
    if !t.to_lowercase().contains("achievements earned") { return HashMap::new(); }
    t.lines().filter(|l| !l.trim_start().starts_with('#') && !l.trim_start().starts_with(';')).filter_map(|l| { let (a, b) = l.split_once('=')?; Some((a.trim().parse().ok()?, b.trim().parse().ok()?)) }).collect()
}
/// EOTACH1 .tsv: "EOTACH1<tab><Title ID><tab><profile>", then "<id><tab><FILETIME>".
pub fn eotach_won(t: &str, tid: &str) -> HashMap<u32, i64> {
    let mut lines = t.trim_start_matches('\u{feff}').lines();
    let Some(h) = lines.next() else { return HashMap::new() };
    let f: Vec<&str> = h.split('\t').collect();
    if f.len() != 3 || f[0] != "EOTACH1" || !f[1].eq_ignore_ascii_case(tid) { return HashMap::new(); }
    lines.filter_map(|l| { let (a, b) = l.trim().split_once('\t')?; Some((a.parse().ok()?, filetime_secs(b.trim().parse().ok()?))) }).collect()
}
/// Sonic Unleashed's ACH-DATA (816 bytes: "ACH ", then records: ID, time_t).
pub fn unleashed_won(b: &[u8]) -> HashMap<u32, i64> {
    let mut out = HashMap::new();
    if b.len() != 816 || &b[0..4] != b"ACH " { return out; }
    for r in b[16..].chunks_exact(16) {
        let id = u16::from_le_bytes([r[0], r[1]]) as u32;
        if id == 0 { continue; }
        out.insert(id, i64::from_le_bytes(r[2..10].try_into().unwrap()));
    }
    out
}
/// The port's own JSON list (Gears of War 2 Hollow): ID, name, description, Gamerscore, unlocked.
fn json_list(v: &Value) -> Option<Vec<(SpaAch, bool)>> {
    Some(v["achievements"].as_array()?.iter().filter_map(|a| {
        let id = a["id"].as_u64().or_else(|| a["id"].as_str()?.parse().ok())? as u32;
        Some((SpaAch { id, name: a["name"].as_str()?.to_string(), unlocked: a["description"].as_str().unwrap_or("").to_string(), locked: a["description"].as_str().unwrap_or("").to_string(),
            image: 0, gs: a["gamerscore"].as_u64().unwrap_or(0) as u32, flags: if a["hidden"].as_bool() == Some(true) { 0 } else { 8 } }, a["unlocked"].as_bool() == Some(true)))
    }).collect())
}
/// ReXGlue's achievements.toml list: [[achievements]] id, label, description,
/// unachieved_description, gamerscore, flags, image_id, icon_path.
pub fn rex_meta_list(t: &str) -> Vec<(SpaAch, String)> {
    let mut out: Vec<(SpaAch, String)> = Vec::new();
    let mut cur: Option<(SpaAch, String)> = None;
    let unq = |v: &str| { let v = v.trim(); v.strip_prefix('"').and_then(|x| x.strip_suffix('"')).map(|x| x.replace("\\\"", "\"").replace("\\n", "\n")).unwrap_or_else(|| v.to_string()) };
    for l in t.lines() {
        let l = l.trim();
        if l == "[[achievements]]" { if let Some(c) = cur.take() { out.push(c); } cur = Some((SpaAch { flags: 8, ..Default::default() }, String::new())); continue; }
        if l.starts_with('[') { if let Some(c) = cur.take() { out.push(c); } continue; }
        let (Some(c), Some((k, v))) = (cur.as_mut(), l.split_once('=')) else { continue };
        let v = v.trim();
        match k.trim() {
            "id" => c.0.id = v.parse().unwrap_or(0), "label" => c.0.name = unq(v), "description" => c.0.unlocked = unq(v),
            "unachieved_description" => c.0.locked = unq(v), "gamerscore" => c.0.gs = v.parse().unwrap_or(0),
            "flags" => c.0.flags = v.parse().unwrap_or(8), "image_id" => c.0.image = v.parse().unwrap_or(0), "icon_path" => c.1 = unq(v), _ => {}
        }
    }
    if let Some(c) = cur { out.push(c); }
    out.retain(|(a, _)| a.id > 0 && !a.name.is_empty());
    out
}

/// Where a port keeps what's won, and how it's read.
fn port_state_files(root: &Path, tid: &str, app: &str, user: &str) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = vec![root.to_path_buf(), root.join("user"), root.join("user-data"), root.join("content"), root.join("profile"), root.join("save")];
    if !user.is_empty() { roots.insert(0, root.join(user)); }
    for p in fs::read_dir(root.join("profiles")).into_iter().flatten().flatten() { roots.push(p.path()); }
    if !app.is_empty() {
        for docs in documents_dir().into_iter().chain(std::env::var("USERPROFILE").ok().map(|h| PathBuf::from(h).join("Documents"))) { roots.push(docs.join(app)); }
        if let Ok(a) = std::env::var("APPDATA") { roots.push(PathBuf::from(a).join(app)); }
    }
    let mut v: Vec<PathBuf> = Vec::new();
    let mut add = |p: PathBuf| { if !v.contains(&p) { v.push(p); } };
    for r in &roots {
        add(r.join("achievements").join(format!("{tid}.toml")));
        add(r.join("profile").join("achievements.ini"));
        add(r.join("save").join("ACH-DATA"));
        for e in fs::read_dir(r.join("Achievements").join(tid)).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.len() == 20 && n.to_lowercase().ends_with(".tsv") { add(e.path()); }
        }
    }
    add(root.join("GearGame").join("SaveData").join("Achievements.json"));
    v
}
fn state_won(f: &Path, tid: &str) -> HashMap<u32, i64> {
    let Ok(b) = fs::read(f) else { return HashMap::new() };
    let n = f.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let text = || { if b.len() >= 2 && b[0] == 0xFF && b[1] == 0xFE { String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()) } else { String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string() } };
    if n == "ach-data" { unleashed_won(&b) }
    else if n.ends_with(".toml") { rex_toml_won(&text()) }
    else if n.ends_with(".ini") { earned_ini_won(&text()) }
    else if n.ends_with(".tsv") { eotach_won(&text(), tid) }
    else if n.ends_with(".json") { serde_json::from_str::<Value>(&text()).ok().and_then(|v| json_list(&v)).map(|l| l.into_iter().filter(|(_, u)| *u).map(|(a, _)| (a.id, 0)).collect()).unwrap_or_default() }
    else { HashMap::new() }
}

/// The game's default.xex for a port (its data folders, game-path.txt, the port's folder).
fn port_xex(root: &Path, games: &[String]) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = games.iter().map(|g| root.join(g)).collect();
    if let Ok(t) = fs::read_to_string(root.join("game-path.txt")) { if let Some(l) = t.lines().next().map(str::trim).filter(|l| !l.is_empty()) { dirs.insert(0, root.join(l)); } }
    dirs.push(root.to_path_buf());
    fn find(d: &Path, depth: u32) -> Option<PathBuf> {
        if let Some(f) = crate::ps3::child_ci(d, "default.xex") { return Some(f); }
        if depth == 0 { return None; }
        fs::read_dir(d).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| find(&e.path(), depth - 1))
    }
    dirs.iter().find_map(|d| find(d, 2))
}

pub(super) fn x360port_source(dirs: &[PathBuf]) -> Option<Local> {
    let (root, id, app, user, games) = x360_port(dirs)?;
    let xex = port_xex(&root, &games);
    let meta = ["achievements.toml", "metadata/achievements.toml", "game-info/achievements.toml"].iter().map(|f| root.join(f)).find(|f| f.is_file());
    let tid = if !id.is_empty() { id } else {
        xex.as_ref().and_then(|x| read_head(x, 0, 1 << 16)).and_then(|h| xex_title_id(&h)).map(|t| format!("{t:08X}"))
            .or_else(|| meta.as_ref().and_then(|m| fs::read_to_string(m).ok()).and_then(|t| t.lines().find_map(|l| l.split("Title ID:").nth(1).map(|x| x.trim().trim_start_matches("0x").to_uppercase()))))
            .unwrap_or_default()
    };
    if tid.is_empty() { return None; }
    // the list: the port's own, else the game's XEX (kept in `list`); what's won: `won`
    let list = meta.or(xex).unwrap_or_else(|| root.join("GearGame").join("SaveData").join("Achievements.json"));
    Some(Local { kind: "x360port".into(), id: tid.clone(), list, won: port_state_files(&root, &tid, &app, &user) })
}
pub(super) fn x360port_set(tdir: &Path, l: &Local) -> Option<Vec<Trophy>> {
    let pics = tdir.join("local").join("x360").join(safe(&l.id));
    let _ = fs::create_dir_all(&pics);
    let n = l.list.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut images: HashMap<u64, Vec<u8>> = HashMap::new();
    let mut icons: HashMap<u32, PathBuf> = HashMap::new();
    let achs: Vec<SpaAch> = if n.ends_with(".toml") {
        let t = fs::read_to_string(&l.list).ok()?;
        rex_meta_list(&t).into_iter().map(|(a, icon)| {
            if !icon.is_empty() { let p = l.list.parent().map(|d| d.join(&icon)).filter(|p| p.is_file()); if let Some(p) = p { icons.insert(a.id, p); } }
            a
        }).collect()
    } else if n.ends_with(".json") {
        json_list(&serde_json::from_slice::<Value>(&fs::read(&l.list).ok()?).ok()?)?.into_iter().map(|(a, _)| a).collect()
    } else {
        // the game's own: kept once read (decrypting and decompressing the XEX is long)
        let kept = pics.join("spa.xdbf");
        let spa = match fs::read(&kept) { Ok(b) => b, Err(_) => { let (_, s) = xex_spa(&fs::read(&l.list).ok()?)?; let _ = fs::write(&kept, &s); s } };
        let (_, a, imgs) = spa_parse(&spa);
        images = imgs; a
    };
    let mut won: HashMap<u32, i64> = HashMap::new();
    // (the profile played last: its file changed last)
    if let Some(f) = l.won.iter().filter(|f| f.is_file()).max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok()) { won = state_won(f, &l.id); }
    let list: Vec<Trophy> = achs.into_iter().map(|a| {
        let pic = pics.join(format!("{}.png", if a.image > 0 { a.image } else { a.id }));
        if let Some(p) = images.get(&(a.image as u64)) { if fs::metadata(&pic).map(|m| m.len() as usize != p.len()).unwrap_or(true) { let _ = fs::write(&pic, p); } }
        let src = icons.get(&a.id).cloned().or_else(|| pic.is_file().then(|| pic.clone())).map(|p| p.display().to_string()).unwrap_or_default();
        let earned = won.get(&a.id).map(|t| if *t > 0 { *t } else { now() });
        let desc = if earned.is_some() { if a.unlocked.is_empty() { a.locked.clone() } else { a.unlocked.clone() } } else if a.locked.is_empty() { a.unlocked.clone() } else { a.locked.clone() };
        Trophy { id: a.id.to_string(), name: a.name, desc, grade: gs_grade(a.gs).into(), hidden: a.flags & 0x8 == 0, earned, icon: String::new(), src, pct: None, auto_plat: false, addon: false }
    }).collect();
    (!list.is_empty()).then_some(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whats_won_in_each_ports_files() {
        let ft = (1_765_000_000u64 + 11_644_473_600) * 10_000_000;
        assert_eq!(rex_toml_won("# Achievement unlock state (ReXGlue)\nunlocked = [1, 2,\n 3]\n"), HashMap::from([(1, 0), (2, 0), (3, 0)]));
        assert_eq!(rex_toml_won(&format!("[unlocked]\n\"7\" = {{ filetime = {ft} }}\n12 = {{ filetime = 0 }}\n")), HashMap::from([(7, 1_765_000_000), (12, 0)]));
        assert_eq!(rex_toml_won(&format!("[unlocked.5]\nfiletime = {ft}\n")), HashMap::from([(5, 1_765_000_000)]));
        assert_eq!(earned_ini_won("# Achievements earned: id=unix time\n4=1700000000\n"), HashMap::from([(4, 1_700_000_000)]));
        assert!(earned_ini_won("4=1700000000\n").is_empty(), "only with its header");
        assert_eq!(eotach_won(&format!("EOTACH1\t415608B2\t0123456789ABCDEF\n9\t{ft}\n"), "415608B2"), HashMap::from([(9, 1_765_000_000)]));
        let mut ach = b"ACH ".to_vec(); ach.resize(816, 0); ach[16..18].copy_from_slice(&24u16.to_le_bytes()); ach[18..26].copy_from_slice(&1_700_000_000i64.to_le_bytes());
        assert_eq!(unleashed_won(&ach), HashMap::from([(24, 1_700_000_000)]));
        let m = rex_meta_list("# Title ID: 0x4D5307ED\n[[achievements]]\nid = 1\nlabel = \"First\"\ndescription = \"Did\"\nunachieved_description = \"Do\"\ngamerscore = 20\nflags = 8\n[[achievements]]\nid = 2\nlabel = \"Hidden\"\ngamerscore = 100\nflags = 0\n");
        assert_eq!(m.iter().map(|(a, _)| (a.id, a.name.as_str(), a.gs, a.flags)).collect::<Vec<_>>(), vec![(1, "First", 20, 8), (2, "Hidden", 100, 0)]);
    }

    #[test]
    fn a_port_its_xex_and_its_toml() {
        use aes::cipher::{generic_array::GenericArray, BlockEncrypt, KeyInit};
        let root = std::env::temp_dir().join(format!("xmb_x360p_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root); fs::create_dir_all(root.join("assets")).unwrap();
        // the game's SPA (XACH, XSTR English, XTHD)
        let xach = { let mut d = b"XACH".to_vec(); d.extend([0u8; 8]); d.extend(2u16.to_be_bytes());
            for (id, t, gs, fl) in [(1u16, 10u16, 10u16, 8u32), (2, 20, 50, 0)] { d.extend(id.to_be_bytes()); d.extend(t.to_be_bytes()); d.extend([0u8; 4]); d.extend(0u32.to_be_bytes()); d.extend(gs.to_be_bytes()); d.extend([0u8; 2]); d.extend(fl.to_be_bytes()); d.extend([0u8; 16]); } d };
        let xstr = { let mut d = b"XSTR".to_vec(); d.extend([0u8; 8]); d.extend(2u16.to_be_bytes()); for (id, s) in [(10u16, "Start"), (20, "Finish")] { d.extend(id.to_be_bytes()); d.extend((s.len() as u16).to_be_bytes()); d.extend(s.as_bytes()); } d };
        let mut xthd = b"XTHD".to_vec(); xthd.extend([0u8; 8]); xthd.extend(0x4B4E0823u32.to_be_bytes());
        let spa = crate::trophies::local::tests_support::xdbf(&[(1, 0x58414348, xach), (1, 0x58544844, xthd), (3, 1, xstr)]);
        // its default.xex: an encrypted, uncompressed image holding the SPA as a resource
        let (base, spa_at) = (0x8200_0000u32, 0x400usize);
        let mut image = vec![0u8; 0x1000]; image[0..2].copy_from_slice(b"MZ"); image[spa_at..spa_at + spa.len()].copy_from_slice(&spa);
        let session = [5u8; 16];
        const RETAIL: [u8; 16] = [0x20, 0xB1, 0x85, 0xA5, 0x9D, 0x28, 0xFD, 0xC3, 0x40, 0x58, 0x3F, 0xBB, 0x08, 0x96, 0xBF, 0x91];
        let cbc = |key: &[u8; 16], plain: &[u8]| { let c = aes::Aes128::new(&GenericArray::from(*key)); let mut prev = [0u8; 16]; let mut out = Vec::new();
            for ch in plain.chunks(16) { let mut b = [0u8; 16]; for i in 0..16 { b[i] = ch[i] ^ prev[i]; } let mut g = GenericArray::from(b); c.encrypt_block(&mut g); prev.copy_from_slice(&g); out.extend_from_slice(&g); } out };
        let enc_session = cbc(&RETAIL, &session);
        let payload = cbc(&session, &image);
        let mut x = vec![0u8; 0x800];
        x[0..4].copy_from_slice(b"XEX2"); x[8..12].copy_from_slice(&0x800u32.to_be_bytes()); x[16..20].copy_from_slice(&0x200u32.to_be_bytes());
        let hdrs: [(u32, u32); 4] = [(0x3ff, 0x100), (0x2ff, 0x120), (0x40006, 0x140), (0x10201, base)];
        x[20..24].copy_from_slice(&(hdrs.len() as u32).to_be_bytes());
        for (i, (k, v)) in hdrs.iter().enumerate() { x[24 + i * 8..28 + i * 8].copy_from_slice(&k.to_be_bytes()); x[28 + i * 8..32 + i * 8].copy_from_slice(&v.to_be_bytes()); }
        x[0x100..0x104].copy_from_slice(&8u32.to_be_bytes()); x[0x104..0x106].copy_from_slice(&1u16.to_be_bytes()); // encrypted, not compressed
        x[0x120..0x124].copy_from_slice(&20u32.to_be_bytes()); x[0x124..0x12C].copy_from_slice(b"4B4E0823");
        x[0x12C..0x130].copy_from_slice(&(base + spa_at as u32).to_be_bytes()); x[0x130..0x134].copy_from_slice(&(spa.len() as u32).to_be_bytes());
        x[0x14C..0x150].copy_from_slice(&0x4B4E0823u32.to_be_bytes());
        x[0x204..0x208].copy_from_slice(&(image.len() as u32).to_be_bytes());
        x[0x350..0x360].copy_from_slice(&enc_session);
        x.extend(payload);
        assert_eq!(xex_spa(&x).map(|(t, s)| (t, s.len())), Some(("4B4E0823".into(), spa.len())));
        fs::write(root.join("assets").join("default.xex"), &x).unwrap();
        // Silent Hill: Downpour's port (downpour.exe), what's won in its user folder
        fs::write(root.join("downpour.exe"), b"x").unwrap();
        let l = x360port_source(&[root.clone()]).unwrap();
        assert_eq!((l.kind.as_str(), l.id.as_str()), ("x360port", "4B4E0823"));
        assert!(l.list.ends_with("default.xex"));
        let st = root.join("user").join("achievements").join("4B4E0823.toml");
        assert!(l.won.contains(&st));
        fs::create_dir_all(st.parent().unwrap()).unwrap(); fs::write(&st, "unlocked = [2]\n").unwrap();
        let t = x360port_set(&root.join("cache"), &l).unwrap();
        assert_eq!(t.iter().map(|t| (t.name.as_str(), t.grade.as_str(), t.hidden, t.earned.is_some())).collect::<Vec<_>>(), vec![("Start", "B", false, false), ("Finish", "G", true, true)]);
        // a file made by the first trophy won, after the source was found: found when looked for again
        // (the watch does so every 6 s while the game runs), so its trophies pop up
        let tsv = root.join("Achievements").join("4B4E0823").join("0123456789ABCDEF.tsv");
        assert!(!l.won.contains(&tsv));
        fs::create_dir_all(tsv.parent().unwrap()).unwrap(); fs::write(&tsv, "x").unwrap();
        let l2 = x360port_source(&[root.clone()]).unwrap();
        assert!(l2.won.contains(&tsv) && l2 != l);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_lzx_compressed_xex() {
        // the image (an XDBF SPA at 0x400) as one LZX frame holding a stored block
        let mut xthd = b"XTHD".to_vec(); xthd.extend([0u8; 8]); xthd.extend(0x4D5307EDu32.to_be_bytes());
        let xach = { let mut d = b"XACH".to_vec(); d.extend([0u8; 8]); d.extend(1u16.to_be_bytes()); d.extend(3u16.to_be_bytes()); d.extend(10u16.to_be_bytes()); d.extend([0u8; 8]); d.extend(30u16.to_be_bytes()); d.extend([0u8; 2]); d.extend(8u32.to_be_bytes()); d.extend([0u8; 16]); d };
        let xstr = { let mut d = b"XSTR".to_vec(); d.extend([0u8; 8]); d.extend(1u16.to_be_bytes()); d.extend(10u16.to_be_bytes()); d.extend(4u16.to_be_bytes()); d.extend(b"Bolt"); d };
        let spa = crate::trophies::local::tests_support::xdbf(&[(1, 0x58414348, xach), (1, 0x58544844, xthd), (3, 1, xstr)]);
        let mut image = vec![0u8; 0x1000]; image[0x400..0x400 + spa.len()].copy_from_slice(&spa);
        // (E8 off, block type 3, size 0x1000, aligned; R0-R2; the bytes)
        let mut lzx = vec![0x01, 0x30, 0x00, 0x00]; for _ in 0..3 { lzx.extend(1u32.to_le_bytes()); } lzx.extend(&image);
        let mut block = 0u32.to_be_bytes().to_vec(); block.extend([0u8; 20]); block.extend((lzx.len() as u16).to_be_bytes()); block.extend(&lzx); block.extend([0u8; 2]);
        let base = 0x8200_0000u32;
        let mut x = vec![0u8; 0x800];
        x[0..4].copy_from_slice(b"XEX2"); x[8..12].copy_from_slice(&0x800u32.to_be_bytes()); x[16..20].copy_from_slice(&0x200u32.to_be_bytes());
        let hdrs: [(u32, u32); 4] = [(0x3ff, 0x100), (0x2ff, 0x140), (0x40006, 0x160), (0x10201, base)];
        x[20..24].copy_from_slice(&4u32.to_be_bytes());
        for (i, (k, v)) in hdrs.iter().enumerate() { x[24 + i * 8..28 + i * 8].copy_from_slice(&k.to_be_bytes()); x[28 + i * 8..32 + i * 8].copy_from_slice(&v.to_be_bytes()); }
        x[0x100..0x104].copy_from_slice(&36u32.to_be_bytes()); x[0x106..0x108].copy_from_slice(&2u16.to_be_bytes());
        x[0x108..0x10C].copy_from_slice(&0x8000u32.to_be_bytes()); x[0x10C..0x110].copy_from_slice(&(block.len() as u32).to_be_bytes());
        x[0x140..0x144].copy_from_slice(&20u32.to_be_bytes()); x[0x144..0x14C].copy_from_slice(b"4D5307ED");
        x[0x14C..0x150].copy_from_slice(&(base + 0x400).to_be_bytes()); x[0x150..0x154].copy_from_slice(&(spa.len() as u32).to_be_bytes());
        x[0x16C..0x170].copy_from_slice(&0x4D5307EDu32.to_be_bytes());
        x[0x204..0x208].copy_from_slice(&0x1000u32.to_be_bytes());
        x.extend(block);
        let (tid, s) = xex_spa(&x).unwrap();
        assert_eq!((tid.as_str(), spa_parse(&s).1.iter().map(|a| (a.name.as_str(), a.gs)).collect::<Vec<_>>()), ("4D5307ED", vec![("Bolt", 30)]));
    }
}
