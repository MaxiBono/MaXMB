//! Part of trophies.rs. PlayStation games played as PC ports and on the PS5 emulator, read as the
//! Achievements project reads them (PSerban93 / JokerVerse, MIT License):
//!
//! - PS4 trophy lists (a game's sce_sys\trophy\trophyNN.trp): their TROP*.ESFM are encrypted
//!   with AES-128-CBC; the key is the public retail trophy key (or a trophy.key file next to the
//!   game or its port) encrypted with the list's NP communication ID (its npbind.dat), the first
//!   16 bytes the IV. ShadPS4's games not started yet show their list this way, nothing won.
//! - PS3 Recomp ports: their installer\launch.txt (exe=, arg=, cwd=, env=PS3_GAMEDATA_ROOT=) or
//!   config.toml / ps3recomp.toml ([input] sfo_path / elf_path) point at the original game
//!   (PARAM.SFO and TROPDIR\<NPWR>\TROPHY.TRP); what's won: <cwd>\<gamedata>\trophies\<NPWRxxxxx>.json
//!   ({"trophies": [{"id", "timestamp"}]}).
//! - PS4 Recomp ports: the original game's folder from the port's settings (game_dir, game_path,
//!   app0, base_dir...) or a game folder in it (sce_sys\param.sfo, a CUSA Title ID); its list: the
//!   port's trophies\<Title ID>\trophies.tsv export (id, grade, hidden, name, detail), else the
//!   game's trophy00.trp; what's won, from the port's user folder: <Title ID>-user<n>.bin or
//!   trophies.dat (128 bits, one per trophy), trophy\<NPWR>\progress_user<n>.txt ("unlocked <id>
//!   <time>"), trophies\<Title ID>\unlocked.txt and trophies.log ("<id> <time>"), else its logs
//!   ("trophy <id> unlocked").
//! - KytyPS5 (PS5 games started by its shortcuts: kyty_emulator.exe "<game>\eboot.bin" or
//!   "<game>.zar"): the game's sce_sys\trophy2\trophy00.ucp (tropconf.json: IDs, grades, hidden;
//!   tropmeta_<language>.json: names; trop0000.png...), from its folder or its ZArchive (.zar,
//!   64 KiB Zstandard blocks); what's won: <Kyty>\_Trophies\<Title ID>\trophies_<user>_0.json
//!   (unlockedTrophies; unlockedAt in microseconds since the year 1).

use super::*;

// --------------------------------------------------------------- PS4 lists

const RETAIL_KEY: [u8; 16] = [0x21, 0xF4, 0x1A, 0x6B, 0xAD, 0x8A, 0x1D, 0x3E, 0xCA, 0x7A, 0xD5, 0x86, 0xC1, 0x01, 0xB7, 0xA9];

/// A trophy.key next to the game or its port (32 hex digits), else the public retail one.
fn trophy_key(near: &[&Path]) -> [u8; 16] {
    for d in near {
        for a in d.ancestors().take(5) {
            if let Ok(t) = fs::read_to_string(a.join("trophy.key")) {
                let h: String = t.chars().filter(|c| c.is_ascii_hexdigit()).collect();
                if h.len() == 32 {
                    let mut k = [0u8; 16];
                    for i in 0..16 { k[i] = u8::from_str_radix(&h[i * 2..i * 2 + 2], 16).unwrap_or(0); }
                    return k;
                }
            }
        }
    }
    RETAIL_KEY
}
/// A TROP*.ESFM decrypted (its XML), with the list's NP communication ID.
pub fn esfm_decrypt(data: &[u8], np: &str, key: &[u8; 16]) -> Option<Vec<u8>> {
    use aes::cipher::{generic_array::GenericArray, BlockDecrypt, BlockEncrypt, KeyInit};
    if data.len() < 32 || data.len() % 16 != 0 { return None; }
    let mut id = [0u8; 16];
    for (i, b) in np.bytes().take(16).enumerate() { id[i] = b; }
    let mut derived = GenericArray::from(id);
    aes::Aes128::new(&GenericArray::from(*key)).encrypt_block(&mut derived);
    let c = aes::Aes128::new(&derived);
    let mut prev: [u8; 16] = data[0..16].try_into().ok()?;
    let mut out = Vec::with_capacity(data.len() - 16);
    for chunk in data[16..].chunks_exact(16) {
        let mut b = GenericArray::clone_from_slice(chunk);
        c.decrypt_block(&mut b);
        for i in 0..16 { out.push(b[i] ^ prev[i]); }
        prev.copy_from_slice(chunk);
    }
    Some(out)
}
/// A PS4 trophy list (TROPHY.TRP / trophy00.trp): its trophies (pictures written out to `pics`).
pub fn ps4_trp_list(trp: &Path, np: &str, key: &[u8; 16], pics: &Path) -> Option<Vec<Trophy>> {
    let b = fs::read(trp).ok()?;
    let files = trp_files(&b);
    let pick = |names: &[&str]| names.iter().find_map(|n| files.iter().find(|(f, _)| f.eq_ignore_ascii_case(n)).cloned());
    let xml = if let Some((n, r)) = pick(&["TROP_01.ESFM", "TROP.ESFM"]).or_else(|| files.iter().find(|(f, _)| f.to_uppercase().ends_with(".ESFM")).cloned()) {
        let d = esfm_decrypt(&b[r], np, key)?;
        let t = String::from_utf8_lossy(&d).to_string();
        let _ = n;
        t[..t.rfind('>').map(|i| i + 1).unwrap_or(t.len())].to_string()
    } else {
        let (_, r) = pick(&["TROP_01.SFM", "TROP.SFM", "TROPCONF.SFM", "TROP_01.XML", "TROP.XML"])?;
        String::from_utf8_lossy(&b[r]).to_string()
    };
    if !xml.contains("<trophyconf") { return None; }
    let _ = fs::create_dir_all(pics);
    let mut list: Vec<Trophy> = parse_tropconf(&xml).into_iter().map(|(id, grade, hidden, name, desc, addon)| {
        let n = format!("TROP{id:03}.PNG");
        let pic = pics.join(&n);
        if let Some((_, r)) = files.iter().find(|(f, _)| f.eq_ignore_ascii_case(&n)) { if !pic.is_file() { let _ = fs::write(&pic, &b[r.clone()]); } }
        Trophy { id: id.to_string(), name, desc, grade: if ["B", "S", "G", "P"].contains(&grade.as_str()) { grade } else { "B".into() }, hidden, earned: None,
            icon: String::new(), src: if pic.is_file() { pic.display().to_string() } else { String::new() }, pct: None, auto_plat: false, addon }
    }).collect();
    list.sort_by_key(|t| t.addon);
    (!list.is_empty()).then_some(list)
}
/// A PS4 game's own list: (its trophy00.trp, its NP communication ID).
pub fn ps4_own_list(game_dir: &Path) -> Option<(PathBuf, String)> {
    let sys = crate::ps3::child_ci(game_dir, "sce_sys")?;
    let np = crate::ps3::child_ci(&sys, "npbind.dat").and_then(|f| fs::read(f).ok()).map(|b| npbind_ids(&b)).unwrap_or_default().into_iter().next()?;
    let trp = crate::ps3::child_ci(&sys, "trophy").and_then(|t| crate::ps3::child_ci(&t, "trophy00.trp"))?;
    Some((trp, np))
}
pub(super) fn ps4_own_set(tdir: &Path, trp: &Path, np: &str) -> Option<Vec<Trophy>> {
    let key = trophy_key(&[trp]);
    ps4_trp_list(trp, np, &key, &tdir.join("local").join("ps4").join(safe(np)))
}

// -------------------------------------------------------------- PS3 Recomp

fn ps3_sfo_dir(file: &Path) -> Option<PathBuf> {
    let mut d = file.parent()?.to_path_buf();
    for _ in 0..4 {
        if d.join("PARAM.SFO").is_file() && d.join("TROPDIR").is_dir() { return Some(d); }
        if d.join("PS3_GAME").join("PARAM.SFO").is_file() { return Some(d.join("PS3_GAME")); }
        d = d.parent()?.to_path_buf();
    }
    None
}
/// A PS3 Recomp port: (the original game's folder, where its progress is kept).
pub fn ps3recomp_game(root: &Path) -> Option<(PathBuf, PathBuf)> {
    let mut cands: Vec<PathBuf> = Vec::new();
    let (mut cwd, mut data_root, mut launch) = (root.to_path_buf(), None::<String>, false);
    if let Ok(t) = fs::read_to_string(root.join("installer").join("launch.txt")) {
        for l in t.trim_start_matches('\u{feff}').lines() {
            let Some((k, v)) = l.split_once('=') else { continue };
            match k { "exe" => launch = v.to_lowercase().ends_with(".exe"), "cwd" => cwd = root.join(v), "arg" => {
                let p = root.join(v);
                let low = v.to_lowercase();
                if low.ends_with(".elf") || low.ends_with(".bin") { if let Some(g) = ps3_sfo_dir(&p) { if !cands.contains(&g) { cands.push(g); } } }
            } "env" => if let Some(r) = v.strip_prefix("PS3_GAMEDATA_ROOT=") { data_root = Some(r.to_string()); }, _ => {} }
        }
    }
    for f in ["config.toml", "ps3recomp.toml"] {
        let Ok(t) = fs::read_to_string(root.join(f)) else { continue };
        let mut sec = String::new();
        for l in t.lines() {
            let l = l.trim();
            if l.starts_with('[') { sec = l.trim_matches(|c| c == '[' || c == ']').trim().to_string(); continue; }
            if sec != "input" { continue; }
            if let Some((k, v)) = l.split_once('=') {
                if matches!(k.trim(), "sfo_path" | "elf_path") {
                    let v = v.trim().trim_matches('"').trim_matches('\'');
                    let p = root.join(v);
                    let g = if p.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("PARAM.SFO")).unwrap_or(false) { ps3_sfo_dir(&p.join("x")) } else { ps3_sfo_dir(&p) };
                    if let Some(g) = g { if !cands.contains(&g) { cands.push(g); } }
                }
            }
        }
    }
    let evidence = root.join("ps3recomp").join("libs").join("network").join("sceNpTrophy.c").is_file();
    if !launch && !evidence && cands.is_empty() { return None; }
    if cands.is_empty() && evidence {
        for d in [root.to_path_buf(), root.join("game"), root.join("gamedata").join("dev_bdvd")] { if d.join("PS3_GAME").join("PARAM.SFO").is_file() { cands.push(d.join("PS3_GAME")); } }
    }
    // (one game: never guessed between several)
    if cands.len() != 1 { return None; }
    let storage = cwd.join(data_root.unwrap_or_else(|| "gamedata".into()));
    Some((cands.remove(0), storage.join("trophies")))
}
pub(super) fn ps3recomp_source(tdir: &Path, dirs: &[PathBuf]) -> Option<Local> {
    for d in dirs {
        let Some((game, store)) = ps3recomp_game(d) else { continue };
        let set = fs::read_dir(game.join("TROPDIR")).ok()?.flatten().map(|e| e.path()).find(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            n.len() == 12 && n.starts_with("NPWR") && p.join("TROPHY.TRP").is_file()
        })?;
        let np = set.file_name()?.to_string_lossy().to_string();
        let list = trp_dir(tdir, &np, &set.join("TROPHY.TRP"))?;
        return Some(Local { kind: "ps3recomp".into(), id: np.clone(), list, won: vec![store.join(format!("{}.json", &np[..9]))] });
    }
    None
}
fn ps3recomp_set(l: &Local) -> Option<Vec<Trophy>> {
    let mut list = rpcs3_set(&l.list)?;
    for t in list.iter_mut() { t.earned = None; }
    if let Some(v) = l.won.first().and_then(|f| fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok()) {
        for r in v["trophies"].as_array().into_iter().flatten() {
            let (Some(id), ts) = (r["id"].as_u64(), r["timestamp"].as_i64().unwrap_or(0)) else { continue };
            if let Some(t) = list.iter_mut().find(|t| t.id == id.to_string()) { t.earned = Some(if ts > 0 { ts } else { now() }); }
        }
    }
    Some(list)
}

// -------------------------------------------------------------- PS4 Recomp

fn param_sfo(dir: &Path) -> Option<HashMap<String, String>> {
    crate::ps3::parse_sfo(&fs::read(crate::ps3::child_ci(&crate::ps3::child_ci(dir, "sce_sys")?, "param.sfo")?).ok()?)
}
/// A port's settings (JSON or .ini): its keys and values (plain ones, and a "paths" / "launcher"
/// / "folders" section's).
fn port_settings(root: &Path) -> HashMap<String, String> {
    let mut m = HashMap::new();
    let mut files: Vec<PathBuf> = Vec::new();
    for d in [root.to_path_buf(), root.join("launcher")] {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if (n.ends_with(".json") && (n.contains("setting") || n.contains("config") || n.contains("launcher"))) || (n.ends_with(".ini") && !n.contains("controller") && !n.contains("display")) { files.push(e.path()); }
        }
    }
    for f in files { settings_into(&mut m, &f); }
    m
}
/// One settings file's keys and values added to `m` (the ones already there kept).
fn settings_into(m: &mut HashMap<String, String>, f: &Path) {
    let Ok(t) = fs::read_to_string(f) else { return };
    let t = t.trim_start_matches('\u{feff}');
    if f.extension().map(|x| x.eq_ignore_ascii_case("json")).unwrap_or(false) {
        if let Ok(Value::Object(o)) = serde_json::from_str::<Value>(t) {
            for (k, v) in &o {
                if let Some(s) = v.as_str() { m.entry(k.clone()).or_insert(s.to_string()); }
                if let (true, Some(sub)) = (["launcher", "paths", "folders"].contains(&k.to_lowercase().as_str()), v.as_object()) {
                    for (k2, v2) in sub { if let Some(s) = v2.as_str() { m.entry(k2.clone()).or_insert(s.to_string()); } } }
            }
        }
    } else {
        for l in t.lines() { if let Some((k, v)) = l.split_once('=') { m.entry(k.trim().to_string()).or_insert(v.trim().trim_matches('"').trim_matches('\'').to_string()); } }
    }
}
/// A PS4 Recomp port: (the original game's folder, its Title ID, the port's user folder).
pub fn ps4recomp_game(root: &Path) -> Option<(PathBuf, String, PathBuf)> {
    let set = port_settings(root);
    let abs = |v: &str| { let p = PathBuf::from(v); if p.is_absolute() || v.as_bytes().get(1) == Some(&b':') { p } else { root.join(p) } };
    let mut game: Option<PathBuf> = None;
    for k in ["game_dir", "game_path", "game", "app0", "prepared_dir", "base", "base_dir"] {
        if let Some(v) = set.get(k).filter(|v| !v.trim().is_empty()) { let p = abs(v); if param_sfo(&p).is_some() { game = Some(p); break; } }
    }
    if game.is_none() {
        // (the game kept in the port's own folder: game, app0, a CUSA folder)
        let mut dirs: Vec<PathBuf> = vec![root.join("game"), root.join("app0")];
        for e in fs::read_dir(root).into_iter().flatten().flatten() { let n = e.file_name().to_string_lossy().to_string(); if n.starts_with("CUSA") && n.len() == 9 { dirs.push(e.path()); } }
        game = dirs.into_iter().find(|d| param_sfo(d).is_some());
    }
    let game = game?;
    // (a port, not the game itself: the port's program or runtime next to it)
    if game == root { return None; }
    let tid = param_sfo(&game)?.get("TITLE_ID").cloned().filter(|t| t.starts_with("CUSA"))?;
    let user = ["user_dir", "saves_dir", "data_dir"].iter().find_map(|k| set.get(*k).filter(|v| !v.trim().is_empty()).map(|v| abs(v)))
        .or_else(|| [root.join("user"), root.join("bin").join("user")].into_iter().find(|p| p.is_dir())).unwrap_or_else(|| root.join("user"));
    Some((game, tid, user))
}
pub(super) fn ps4recomp_source(dirs: &[PathBuf]) -> Option<Local> {
    for d in dirs {
        let Some((game, tid, user)) = ps4recomp_game(d) else { continue };
        let tsv = [d.join("trophies").join(&tid).join("trophies.tsv"), user.join("trophies").join(&tid).join("trophies.tsv")].into_iter().find(|p| p.is_file());
        let own = ps4_own_list(&game);
        let np = own.as_ref().map(|(_, n)| n.clone()).unwrap_or_default();
        let list = tsv.clone().or_else(|| own.as_ref().map(|(t, _)| t.clone()))?;
        // what's won: the port's files, in the order they're looked at
        let mut won: Vec<PathBuf> = Vec::new();
        for r in [user.join("trophies"), d.join("bin").join("user").join("trophies")] {
            for e in fs::read_dir(&r).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().to_string();
                if n.starts_with(&format!("{tid}-user")) && n.ends_with(".bin") { won.push(e.path()); }
            }
        }
        if !np.is_empty() {
            for e in fs::read_dir(user.join("trophy").join(&np)).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().to_lowercase();
                if n.starts_with("progress_user") && n.ends_with(".txt") { won.push(e.path()); }
            }
        }
        won.push(user.join("trophies").join(&tid).join("unlocked.txt"));
        won.push(user.join("trophies.dat"));
        won.push(user.join("trophies.log"));
        let mut logs: Vec<PathBuf> = vec![user.join("last_run.log"), d.join("last_run.log")];
        for r in [d.join("logs"), user.join("logs")] {
            for e in fs::read_dir(&r).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().to_lowercase();
                if n.ends_with(".log") && !n.starts_with("server") { logs.push(e.path()); }
                if e.path().is_dir() { logs.push(e.path().join("game.log")); }
            }
        }
        won.extend(logs);
        return Some(Local { kind: "ps4recomp".into(), id: if np.is_empty() { tid } else { format!("{tid}:{np}") }, list, won });
    }
    None
}
/// A trophies.tsv export: id, grade (p/g/s/b), hidden (0/1), name, detail.
pub fn tsv_list(t: &str) -> Vec<Trophy> {
    let mut v: Vec<Trophy> = t.trim_start_matches('\u{feff}').lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()).filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() != 5 { return None; }
        let id: u32 = f[0].trim().parse().ok()?;
        let g = match f[1].trim().to_lowercase().as_str() { "p" => "P", "g" => "G", "s" => "S", "b" => "B", _ => return None };
        Some(Trophy { id: id.to_string(), name: f[3].trim().to_string(), desc: f[4].trim().to_string(), grade: g.into(), hidden: f[2].trim() == "1", ..Default::default() })
    }).collect();
    v.sort_by_key(|t| t.id.parse::<u32>().unwrap_or(0));
    v
}
/// What's won in one of a PS4 Recomp port's files: (id, when; 0: not said).
pub fn ps4recomp_won(name: &str, b: &[u8]) -> HashMap<u32, i64> {
    let mut out: HashMap<u32, i64> = HashMap::new();
    let n = name.to_lowercase();
    if n.ends_with(".bin") || n == "trophies.dat" {
        if b.len() != 16 { return out; }
        for id in 0..128u32 { let w = u32::from_le_bytes(b[(id / 32 * 4) as usize..(id / 32 * 4 + 4) as usize].try_into().unwrap()); if w & (1 << (id % 32)) != 0 { out.insert(id, 0); } }
        return out;
    }
    let t = String::from_utf8_lossy(b);
    let progress = n.starts_with("progress_user");
    let timed = progress || n == "unlocked.txt" || n == "trophies.log";
    for l in t.lines().map(str::trim) {
        let (id, when) = if progress {
            let Some(r) = l.strip_prefix("unlocked ") else { continue };
            let mut p = r.split_whitespace();
            (p.next().and_then(|x| x.parse::<u32>().ok()), p.next().and_then(|x| x.parse::<i64>().ok()).unwrap_or(0))
        } else if timed {
            let mut p = l.split_whitespace();
            (p.next().and_then(|x| x.parse::<u32>().ok()), p.next().and_then(|x| x.parse::<i64>().ok()).unwrap_or(0))
        } else {
            // a log: "Runtime: trophy 12 unlocked" / "Trophies: trophy 0 (platinum) unlocked"
            let Some(i) = l.find("trophy ") else { continue };
            if !(l[..i].ends_with("Runtime: ") || l[..i].ends_with("Trophies: ")) || !l.contains("unlocked") { continue; }
            (l[i + 7..].split(|c: char| !c.is_ascii_digit()).next().and_then(|x| x.parse::<u32>().ok()), 0)
        };
        if let Some(id) = id { let e = out.entry(id).or_insert(when); if *e == 0 { *e = when; } }
    }
    out
}
fn ps4recomp_set(tdir: &Path, l: &Local) -> Option<Vec<Trophy>> {
    let mut list = if l.list.extension().map(|x| x.eq_ignore_ascii_case("tsv")).unwrap_or(false) {
        tsv_list(&fs::read_to_string(&l.list).ok()?)
    } else {
        let np = l.id.split_once(':').map(|(_, n)| n.to_string())?;
        ps4_trp_list(&l.list, &np, &trophy_key(&[&l.list]), &tdir.join("local").join("ps4").join(safe(&np)))?
    };
    // (the first of the files that's there: the port keeps only one kind; the newest log)
    let first = l.won.iter().filter(|f| f.is_file() && !f.to_string_lossy().to_lowercase().ends_with(".log")).next().cloned()
        .or_else(|| l.won.iter().filter(|f| f.is_file()).max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok()).cloned());
    if let Some(f) = first {
        let won = fs::read(&f).map(|b| ps4recomp_won(&f.file_name().unwrap_or_default().to_string_lossy(), &b)).unwrap_or_default();
        for t in list.iter_mut() { if let Some(w) = t.id.parse::<u32>().ok().and_then(|i| won.get(&i)) { t.earned = Some(if *w > 0 { if *w > 10_000_000_000 { *w / 1000 } else { *w } } else { now() }); } }
    }
    (!list.is_empty()).then_some(list)
}

// ------------------------------------------------------ PS4 Recomp collections

/// How a collection's game's list is told by its title (letters and digits only, lowercase).
enum TitleIs { Has(&'static str), Is(&'static str) }
/// The PS4 Recomp collections (several games in one port, each its own list): their port, their
/// settings in %APPDATA% (folder, file), their environment's prefix, their games (part, title).
struct Coll { port: &'static str, settings: (&'static str, &'static str), env: &'static str, games: &'static [(&'static str, TitleIs)] }
const COLLS: &[Coll] = &[
    Coll { port: "uncharted", settings: ("uncharted-launcher", "settings.json"), env: "BB",
        games: &[("u1", TitleIs::Has("drakesfortune")), ("u2", TitleIs::Has("amongthieves")), ("u3", TitleIs::Has("drakesdeception"))] },
    Coll { port: "prototype", settings: ("prototype-port", "launcher.json"), env: "THEORDER",
        games: &[("p1", TitleIs::Is("prototype")), ("p2", TitleIs::Is("prototype2"))] },
];
fn letters(s: &str) -> String { s.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_lowercase() }

/// Which of a collection's games a command line (or a log) runs: its program
/// (Uncharted: big2-ps4_Shipping.elf, big3-ps4_Shipping.elf, eboot.bin or the boot-linked.bin
/// made from each; PROTOTYPE: prototype2_ps4f.elf, eboot.bin).
pub fn coll_part_in(port: &str, text: &str) -> Option<&'static str> {
    let t = text.to_lowercase().replace('\\', "/");
    let toks: Vec<&str> = t.split(|c: char| c.is_whitespace() || c == '"' || c == '\'' || c == '=').filter(|x| !x.is_empty()).collect();
    let made = |tok: &str, dir: &str| tok.contains(&format!("{dir}/")) && tok.ends_with("boot-linked.bin");
    let any = |f: &dyn Fn(&str) -> bool| toks.iter().any(|x| f(x));
    match port {
        "uncharted" => {
            if any(&|x| x.contains("big2-ps4_shipping.elf") || made(x, "big2")) { Some("u2") }
            else if any(&|x| x.contains("big3-ps4_shipping.elf") || made(x, "big3")) { Some("u3") }
            else if any(&|x| x.ends_with("eboot.bin") || made(x, "/eboot")) { Some("u1") } else { None }
        }
        "prototype" => {
            if any(&|x| x.contains("prototype2_ps4f.elf") || made(x, "prototype2_ps4f")) { Some("p2") }
            else if any(&|x| x.ends_with("eboot.bin") || x.ends_with("/out/boot-linked.bin")) { Some("p1") } else { None }
        }
        _ => None,
    }
}
/// The collection a port is: its runner's / launcher's scripts, else the game's own programs.
fn coll_of(root: &Path, game: Option<&Path>) -> Option<&'static Coll> {
    let mut text = String::new();
    for (d, all) in [(root.to_path_buf(), false), (root.join("launcher"), true), (root.join("source"), false)] {
        for e in fs::read_dir(&d).into_iter().flatten().flatten().take(64) {
            let n = e.file_name().to_string_lossy().to_lowercase();
            let script = n.ends_with(".py") || n.ends_with(".pyw") || n.ends_with(".sh");
            if script && (all || n.contains("launcher") || d == root) && e.metadata().map(|m| m.len() < 2 << 20).unwrap_or(false) {
                text.push_str(&fs::read_to_string(e.path()).unwrap_or_default()); text.push('\n');
            }
        }
    }
    let has = |f: &str| game.and_then(|g| crate::ps3::child_ci(g, f)).is_some();
    if (text.contains("big2-ps4_Shipping.elf") && text.contains("big3-ps4_Shipping.elf")) || (has("big2-ps4_Shipping.elf") && has("big3-ps4_Shipping.elf")) { return COLLS.iter().find(|c| c.port == "uncharted"); }
    if (text.contains("prototype2_ps4f.elf") && text.contains("THEORDER_EBOOT") && text.contains("boot-linked.bin")) || (has("prototype2_ps4f.elf") && has("eboot.bin")) { return COLLS.iter().find(|c| c.port == "prototype"); }
    None
}
/// A collection's settings: the port's own files, then its launcher's in %APPDATA%; and its
/// extra_env ("BB_GAME_DIR=..." ...).
fn coll_settings(root: &Path, c: &Coll) -> HashMap<String, String> {
    let mut m = port_settings(root);
    if let Ok(a) = std::env::var("APPDATA") { settings_into(&mut m, &PathBuf::from(a).join(c.settings.0).join(c.settings.1)); }
    if let Some(x) = m.get("extra_env").cloned() {
        for tok in x.split_whitespace() { if let Some((k, v)) = tok.split_once('=') { m.entry(k.to_string()).or_insert(v.trim_matches('"').trim_matches('\'').to_string()); } }
    }
    m
}
/// The collection's game folder (its sce_sys\param.sfo): from its settings, else in the port's folder.
fn coll_game(root: &Path, set: &HashMap<String, String>, c: &Coll) -> Option<PathBuf> {
    let abs = |v: &str| { let p = PathBuf::from(v); if p.is_absolute() || v.as_bytes().get(1) == Some(&b':') { p } else { root.join(p) } };
    let keys = ["game_dir".to_string(), "game_path".into(), "game".into(), "app0".into(), format!("{}_GAME_DIR", c.env)];
    if let Some(g) = keys.iter().filter_map(|k| set.get(k)).filter(|v| !v.trim().is_empty()).map(|v| abs(v)).find(|p| param_sfo(p).is_some()) { return Some(g); }
    let mut q: Vec<(PathBuf, u32)> = vec![(root.to_path_buf(), 0)];
    let mut seen = 0;
    while let Some((d, depth)) = q.pop() {
        seen += 1; if seen > 128 { break; }
        if d != root && param_sfo(&d).is_some() { return Some(d); }
        if depth < 3 {
            for e in fs::read_dir(&d).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().to_lowercase();
                if e.path().is_dir() && !["bin", "out", "_internal", "launcher", "user", "node_modules", ".git", "sce_sys", "logs"].contains(&n.as_str()) { q.insert(0, (e.path(), depth + 1)); }
            }
        }
    }
    None
}
/// Where a collection's runtime writes its log (last_run.log: the trophies won while it runs).
fn coll_logs(root: &Path, set: &HashMap<String, String>, c: &Coll) -> Vec<PathBuf> {
    let abs = |v: &str| { let p = PathBuf::from(v); if p.is_absolute() || v.as_bytes().get(1) == Some(&b':') { p } else { root.join(p) } };
    let get = |ks: &[String]| ks.iter().filter_map(|k| set.get(k)).find(|v| !v.trim().is_empty()).map(|v| abs(v));
    let data = get(&["data_dir".into(), format!("{}_DATA_DIR", c.env)]).unwrap_or_else(|| root.to_path_buf());
    let user = get(&["user_dir".into(), "saves_dir".into(), format!("{}_USER_DIR", c.env)]).unwrap_or_else(|| data.join("user"));
    let mut dirs: Vec<PathBuf> = get(&["log_dir".into(), "logs_dir".into(), format!("{}_LOG_DIR", c.env)]).into_iter().collect();
    dirs.extend([data.join("out"), data.clone(), user, root.join("data").join("out"), root.join("data"), root.join("out"), root.join("user"), root.to_path_buf(), root.join("logs")]);
    let mut v: Vec<PathBuf> = Vec::new();
    for d in dirs { let f = d.join("last_run.log"); if !v.contains(&f) { v.push(f); } }
    v
}
/// One game's list in a collection: (part, title, NP communication ID, its TRP or its exported
/// Xml folder, its picture).
#[derive(Clone)]
struct CollPart { id: &'static str, title: String, np: String, from: PathBuf, icon: PathBuf }
/// A PS4 TRP's list decrypted with whichever of the game's NP communication IDs is its own.
fn trp_conf(trp: &Path, nps: &[String], key: &[u8; 16]) -> Option<(String, String, Vec<u8>)> {
    let b = fs::read(trp).ok()?;
    let files = trp_files(&b);
    let pick = |names: &[&str]| names.iter().find_map(|n| files.iter().find(|(f, _)| f.eq_ignore_ascii_case(n)).cloned());
    if let Some((_, r)) = pick(&["TROP_01.ESFM", "TROP.ESFM"]).or_else(|| files.iter().find(|(f, _)| f.to_uppercase().ends_with(".ESFM")).cloned()) {
        for np in nps {
            let Some(d) = esfm_decrypt(&b[r.clone()], np, key) else { continue };
            let t = String::from_utf8_lossy(&d).to_string();
            if t.contains("<trophyconf") { let icon = pick(&["ICON0.PNG"]).map(|(_, r)| b[r].to_vec()).unwrap_or_default(); return Some((np.clone(), t, icon)); }
        }
        return None;
    }
    let (_, r) = pick(&["TROP_01.SFM", "TROP.SFM", "TROPCONF.SFM", "TROP_01.XML", "TROP.XML"])?;
    let icon = pick(&["ICON0.PNG"]).map(|(_, r)| b[r].to_vec()).unwrap_or_default();
    Some((nps.first().cloned().unwrap_or_default(), String::from_utf8_lossy(&b[r]).to_string(), icon))
}
/// An exported list's XML (TrophyFiles\trophyNN\Xml\TROP.XML...).
fn xml_dir_conf(dir: &Path) -> Option<String> {
    ["TROP_01.XML", "TROP.XML", "TROP_01.SFM", "TROP.SFM"].iter().find_map(|n| crate::ps3::child_ci(dir, n)).and_then(|f| fs::read_to_string(f).ok())
        .or_else(|| fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| { let n = p.file_name().map(|n| n.to_string_lossy().to_uppercase()).unwrap_or_default(); n.starts_with("TROP") && (n.ends_with(".XML") || n.ends_with(".SFM")) }).and_then(|f| fs::read_to_string(f).ok()))
        .filter(|t| t.contains("<trophyconf"))
}
/// A collection's games' lists, each told by its title (never by its place: it differs by region).
fn coll_parts(tdir: &Path, root: &Path, game: &Path, c: &Coll) -> Vec<CollPart> {
    let sys = crate::ps3::child_ci(game, "sce_sys");
    let nps = sys.as_ref().and_then(|s| crate::ps3::child_ci(s, "npbind.dat")).and_then(|f| fs::read(f).ok()).map(|b| npbind_ids(&b)).unwrap_or_default();
    let tro = sys.as_ref().and_then(|s| crate::ps3::child_ci(s, "trophy"));
    let key = trophy_key(&[game, root]);
    let mut found: Vec<(String, String, PathBuf, PathBuf)> = Vec::new();   // (np, title, from, icon)
    for slot in 0..16u32 {
        let name = format!("trophy{slot:02}");
        // (an exported one first, then the game's own)
        let xml = [tro.as_ref().map(|t| t.join(&name).join("Xml")), Some(root.join("TrophyFiles").join(&name).join("Xml"))].into_iter().flatten().find(|d| d.is_dir());
        if let Some(d) = xml {
            let Some(t) = xml_dir_conf(&d) else { continue };
            let title = xml_unescape(tag(&t, "title-name").unwrap_or("").trim());
            let icon = d.parent().map(|p| p.join("Icons").join("ICON0.PNG")).filter(|p| p.is_file()).unwrap_or_default();
            found.push((tag(&t, "npcommid").unwrap_or("").trim().to_string(), title, d, icon));
            continue;
        }
        let Some(trp) = tro.as_ref().and_then(|t| crate::ps3::child_ci(t, &format!("{name}.trp"))) else { continue };
        let Some((np, t, icon)) = trp_conf(&trp, &nps, &key) else { continue };
        let pics = tdir.join("local").join("ps4").join(safe(&np));
        let _ = fs::create_dir_all(&pics);
        let ic = pics.join("ICON0.PNG");
        if !icon.is_empty() && fs::metadata(&ic).map(|m| m.len() as usize != icon.len()).unwrap_or(true) { let _ = fs::write(&ic, &icon); }
        found.push((np, xml_unescape(tag(&t, "title-name").unwrap_or("").trim()), trp, if ic.is_file() { ic } else { PathBuf::new() }));
    }
    let mut out: Vec<CollPart> = Vec::new();
    for (id, is) in c.games {
        let ok = |t: &str| { let l = letters(t); match is { TitleIs::Has(x) => l.contains(x), TitleIs::Is(x) => l == *x } };
        if let Some((np, title, from, icon)) = found.iter().find(|f| ok(&f.1)) { out.push(CollPart { id, title: title.clone(), np: np.clone(), from: from.clone(), icon: icon.clone() }); }
    }
    out
}
/// The parts read last (the set's rows: see TrophySet's parts).
static COLL_PARTS: std::sync::Mutex<Option<HashMap<String, Vec<SetPart>>>> = std::sync::Mutex::new(None);
/// How far each collection's log has been read, and what it held up to there (else it's a new log:
/// read from its start)
/// (and whose it is: the same log, after its runtime has closed, is still that game's)
static COLL_LOGS: std::sync::Mutex<Option<HashMap<PathBuf, (usize, String, &'static str)>>> = std::sync::Mutex::new(None);

pub(super) fn ps4coll_source(dirs: &[PathBuf]) -> Option<Local> {
    for d in dirs {
        let pre = coll_of(d, None);
        // (a port's launcher or runner says it's a collection; Uncharted's launcher: its game's programs)
        if pre.is_none() && crate::ps3::child_ci(d, "Uncharted.exe").is_none() { continue; }
        let set = pre.map(|c| coll_settings(d, c)).unwrap_or_else(|| port_settings(d));
        let c0 = pre.unwrap_or(&COLLS[0]);
        let Some(game) = coll_game(d, &set, c0) else { continue };
        let Some(c) = pre.or_else(|| coll_of(d, Some(&game))) else { continue };
        let set = coll_settings(d, c);
        let game = coll_game(d, &set, c).unwrap_or(game);
        let tid = param_sfo(&game).and_then(|m| m.get("TITLE_ID").cloned()).unwrap_or_default();
        return Some(Local { kind: "ps4coll".into(), id: format!("{}:{tid}", c.port), list: d.clone(), won: coll_logs(d, &set, c) });
    }
    None
}
/// The parts of a collection's set (its games' lists), as last read.
pub(super) fn ps4coll_parts(l: &Local) -> Vec<SetPart> {
    COLL_PARTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&l.id).cloned()).unwrap_or_default()
}
/// A collection's games' lists in one: each trophy's ID "<part>:<its own>". What's won: the log's
/// "trophy <id> unlocked", for the game its runtime runs (its command line; else the log's own
/// mention of it). The log is started again each time, so what was won stays in the record.
pub(super) fn ps4coll_set(tdir: &Path, l: &Local) -> Option<Vec<Trophy>> {
    let root = &l.list;
    let c = COLLS.iter().find(|c| l.id.starts_with(&format!("{}:", c.port)))?;
    let set = coll_settings(root, c);
    let game = coll_game(root, &set, c)?;
    let parts = coll_parts(tdir, root, &game, c);
    if parts.is_empty() { return None; }
    // what's newly in the log, and whose
    let mut won: HashMap<u32, i64> = HashMap::new();
    let mut whose: Option<&str> = None;
    if let Some(log) = l.won.iter().filter(|f| f.is_file()).max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok()) {
        if let Ok(b) = fs::read(log) {
            let mut logs = COLL_LOGS.lock().unwrap_or_else(|e| e.into_inner());
            let m = logs.get_or_insert_with(HashMap::new);
            let (mut at, was, mut last) = m.get(log).cloned().unwrap_or((0, String::new(), ""));
            if at > b.len() || fnv(&String::from_utf8_lossy(&b[..at])) != was { at = 0; last = ""; }
            let running: Vec<&str> = crate::focus::command_lines_in(root).iter().chain(crate::focus::command_lines_in(&game).iter()).filter_map(|x| coll_part_in(c.port, x)).collect();
            whose = match running.as_slice() { [one, rest @ ..] if rest.iter().all(|r| r == one) => Some(*one), _ => None };
            if whose.is_none() && !last.is_empty() { whose = Some(last); }
            if whose.is_none() && at == 0 { whose = coll_part_in(c.port, &String::from_utf8_lossy(&b[..b.len().min(64 << 10)])); }
            if let Some(p) = whose {
                won = ps4recomp_won("last_run.log", &b[at..]);
                m.insert(log.clone(), (b.len(), fnv(&String::from_utf8_lossy(&b)), p));
            }
        }
    }
    let mut list: Vec<Trophy> = Vec::new();
    let mut rows: Vec<SetPart> = Vec::new();
    for p in &parts {
        let pics = tdir.join("local").join("ps4").join(safe(if p.np.is_empty() { p.id } else { &p.np }));
        let mut v = if p.from.is_dir() {
            let Some(t) = xml_dir_conf(&p.from) else { continue };
            let icons = p.from.parent().map(|d| d.join("Icons")).unwrap_or_default();
            parse_tropconf(&t).into_iter().map(|(id, grade, hidden, name, desc, addon)| {
                let pic = icons.join(format!("TROP{id:03}.PNG"));
                Trophy { id: id.to_string(), name, desc, grade: if ["B", "S", "G", "P"].contains(&grade.as_str()) { grade } else { "B".into() }, hidden,
                    src: if pic.is_file() { pic.display().to_string() } else { String::new() }, addon, ..Default::default() }
            }).collect()
        } else {
            let Some(v) = ps4_trp_list(&p.from, &p.np, &trophy_key(&[&p.from]), &pics) else { continue };
            v
        };
        v.sort_by_key(|t| t.addon);
        for t in v.iter_mut() {
            if whose == Some(p.id) { if let Some(w) = t.id.parse::<u32>().ok().and_then(|i| won.get(&i)) { t.earned = Some(if *w > 0 { *w } else { now() }); } }
            t.id = format!("{}:{}", p.id, t.id);
        }
        list.extend(v);
        rows.push(SetPart { id: p.id.to_string(), title: p.title.clone(), icon: if p.icon.as_os_str().is_empty() { String::new() } else { p.icon.display().to_string() } });
    }
    COLL_PARTS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(l.id.clone(), rows);
    (!list.is_empty()).then_some(list)
}

// ----------------------------------------------------------------- KytyPS5

/// A ZArchive (.zar): its files read without unpacking it.
pub struct Zar { f: fs::File, data: (u64, u64), offsets: (u64, u64), names: Vec<u8>, nodes: Vec<u8> }
impl Zar {
    pub fn open(p: &Path) -> Option<Zar> {
        use std::io::{Read, Seek, SeekFrom};
        let mut f = fs::File::open(p).ok()?;
        let size = f.metadata().ok()?.len();
        if size <= 144 { return None; }
        let mut foot = [0u8; 144];
        f.seek(SeekFrom::Start(size - 144)).ok()?; f.read_exact(&mut foot).ok()?;
        let be32 = |o: usize| u32::from_be_bytes(foot[o..o + 4].try_into().unwrap());
        let be64 = |o: usize| u64::from_be_bytes(foot[o..o + 8].try_into().unwrap());
        if be32(140) != 0x169f52d6 || be32(136) != 0x61bf3a01 || be64(128) != size { return None; }
        let sec = |i: usize| (be64(i * 16), be64(i * 16 + 8));
        let (data, offsets, names, tree) = (sec(0), sec(1), sec(2), sec(3));
        if offsets.1 == 0 || offsets.1 % 40 != 0 || tree.1 == 0 || tree.1 % 16 != 0 || names.1 + tree.1 > 64 << 20 { return None; }
        let mut rd = |s: (u64, u64)| -> Option<Vec<u8>> { let mut b = vec![0u8; s.1 as usize]; f.seek(SeekFrom::Start(s.0)).ok()?; f.read_exact(&mut b).ok()?; Some(b) };
        let (names, nodes) = (rd(names)?, rd(tree)?);
        Some(Zar { f, data, offsets, names, nodes })
    }
    fn node(&self, i: usize) -> Option<(String, bool, u64, u64)> {
        let o = i * 16;
        let r = |k: usize| self.nodes.get(o + k..o + k + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
        let (flags, a, b, high) = (r(0)?, r(4)? as u64, r(8)? as u64, r(12)? as u64);
        let mut no = (flags & 0x7fff_ffff) as usize;
        let name = if no == 0x7fff_ffff { String::new() } else {
            let first = *self.names.get(no)?; no += 1;
            let mut len = (first & 0x7f) as usize;
            if first & 0x80 != 0 { len |= (*self.names.get(no)? as usize) << 7; no += 1; }
            String::from_utf8_lossy(self.names.get(no..no + len)?).to_string()
        };
        let file = flags & 0x8000_0000 != 0;
        Some(if file { (name, true, a + (high & 0xffff) * 4_294_967_296, b + (high >> 16) * 4_294_967_296) } else { (name, false, a, b) })
    }
    fn lookup(&self, member: &str) -> Option<(String, bool, u64, u64)> {
        let mut cur = self.node(0)?;
        for part in member.split('/').filter(|p| !p.is_empty()) {
            if cur.1 { return None; }
            let (start, count) = (cur.2 as usize, cur.3 as usize);
            cur = (start..start + count).filter_map(|i| self.node(i)).find(|n| n.0.eq_ignore_ascii_case(part))?;
        }
        Some(cur)
    }
    fn block(&mut self, idx: u64) -> Option<Vec<u8>> {
        use std::io::{Read, Seek, SeekFrom};
        let (ri, sub) = (idx / 16, (idx % 16) as usize);
        if ri * 40 >= self.offsets.1 { return None; }
        let mut rec = [0u8; 40];
        self.f.seek(SeekFrom::Start(self.offsets.0 + ri * 40)).ok()?; self.f.read_exact(&mut rec).ok()?;
        let mut off = u64::from_be_bytes(rec[0..8].try_into().ok()?);
        for i in 0..sub { off += u16::from_be_bytes([rec[8 + i * 2], rec[9 + i * 2]]) as u64 + 1; }
        let size = u16::from_be_bytes([rec[8 + sub * 2], rec[9 + sub * 2]]) as usize + 1;
        if off + size as u64 > self.data.1 { return None; }
        let mut c = vec![0u8; size];
        self.f.seek(SeekFrom::Start(self.data.0 + off)).ok()?; self.f.read_exact(&mut c).ok()?;
        if size == 65536 { return Some(c); }
        let mut out = Vec::new();
        let mut dec = ruzstd::StreamingDecoder::new(&c[..]).ok()?;
        dec.read_to_end(&mut out).ok()?;
        (out.len() == 65536).then_some(out)
    }
    pub fn read(&mut self, member: &str, max: u64) -> Option<Vec<u8>> {
        let (_, file, off, size) = self.lookup(member)?;
        if !file || size > max { return None; }
        let mut out = Vec::with_capacity(size as usize);
        let mut pos = off;
        while (out.len() as u64) < size {
            let b = self.block(pos / 65536)?;
            let within = (pos % 65536) as usize;
            let take = ((size - out.len() as u64) as usize).min(65536 - within);
            out.extend_from_slice(&b[within..within + take]);
            pos += take as u64;
        }
        Some(out)
    }
}
/// A PS5 game's file (its folder's, or its .zar's).
pub fn ps5_file(game: &Path, member: &str, max: u64) -> Option<Vec<u8>> {
    if game.is_file() && game.extension().map(|x| x.eq_ignore_ascii_case("zar")).unwrap_or(false) { return Zar::open(game)?.read(member, max); }
    let dir = if game.is_dir() { game.to_path_buf() } else { game.parent()?.to_path_buf() };
    let mut p = dir;
    for part in member.split('/') { p = crate::ps3::child_ci(&p, part)?; }
    let b = fs::read(&p).ok()?;
    ((b.len() as u64) <= max).then_some(b)
}
/// A PS5 game's Title ID and name (its sce_sys\param.json).
pub fn ps5_identity(game: &Path) -> Option<(String, String)> {
    let v: Value = serde_json::from_slice(&ps5_file(game, "sce_sys/param.json", 1 << 20)?).ok()?;
    let tid = v["titleId"].as_str()?.trim().to_uppercase();
    if !tid.starts_with("PPSA") { return None; }
    let lp = &v["localizedParameters"];
    let title = ["en-US", "en-GB"].iter().filter_map(|l| lp[*l]["titleName"].as_str()).next()
        .or_else(|| lp["defaultLanguage"].as_str().and_then(|d| lp[d]["titleName"].as_str()))
        .or_else(|| lp.as_object().and_then(|o| o.values().find_map(|x| x["titleName"].as_str()))).unwrap_or(&tid).to_string();
    Some((tid, title))
}
/// A KytyPS5 trophy package (UCP): its files.
pub fn ucp_files(b: &[u8]) -> HashMap<String, Vec<u8>> {
    let mut out = HashMap::new();
    let be32 = |o: usize| b.get(o..o + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]));
    let be64 = |o: usize| b.get(o..o + 8).map(|x| u64::from_be_bytes(x.try_into().unwrap()));
    if be32(0) != Some(0xb228c60a) || be32(4) != Some(1) || be64(8) != Some(b.len() as u64) { return out; }
    let (Some(count), Some(toc)) = (be32(16), be32(20)) else { return out };
    for i in 0..count.min(4096) as usize {
        let e = toc as usize + 32 + i * 64;
        let Some(raw) = b.get(e..e + 32) else { break };
        let name = String::from_utf8_lossy(raw).split('\0').next().unwrap_or("").to_string();
        let (Some(off), Some(size)) = (be64(e + 32), be64(e + 40)) else { break };
        if let Some(d) = b.get(off as usize..(off + size) as usize) { if !name.is_empty() { out.insert(name, d.to_vec()); } }
    }
    out
}
pub fn ucp_list(files: &HashMap<String, Vec<u8>>, pics: &Path) -> Option<Vec<Trophy>> {
    let conf: Value = serde_json::from_slice(files.get("tropconf.json")?).ok()?;
    // names: US English first, then UK, then any
    let mut metas: Vec<(String, Value)> = files.iter().filter_map(|(n, b)| Some((n.strip_prefix("tropmeta_")?.strip_suffix(".json")?.to_string(), serde_json::from_slice::<Value>(b).ok()?))).collect();
    metas.sort_by_key(|(l, _)| match l.as_str() { "en-US" => 0, "en-GB" => 1, _ => 2 });
    let _ = fs::create_dir_all(pics);
    let list: Vec<Trophy> = conf["trophies"].as_array()?.iter().filter_map(|t| {
        let id = t["id"].as_u64().or_else(|| t["id"].as_str().and_then(|s| s.parse().ok()))?;
        let meta = metas.iter().find_map(|(_, m)| m["metadata"]["trophyMetadata"].as_array()?.iter().find(|x| x["id"].as_u64() == Some(id) || x["id"].as_str() == Some(&id.to_string())).cloned());
        let grade = t["grade"].as_str().filter(|g| ["B", "S", "G", "P"].contains(g))?.to_string();
        let img = format!("trop{id:04}.png");
        let pic = pics.join(&img);
        if let Some(b) = files.get(&img) { if !pic.is_file() { let _ = fs::write(&pic, b); } }
        Some(Trophy { id: id.to_string(), name: meta.as_ref().and_then(|m| m["name"].as_str()).map(str::to_string).unwrap_or_else(|| format!("Trophy {id}")),
            desc: meta.as_ref().and_then(|m| m["detail"].as_str()).unwrap_or("").to_string(), grade, hidden: t["hidden"].as_bool() == Some(true), earned: None,
            icon: String::new(), src: if pic.is_file() { pic.display().to_string() } else { String::new() }, pct: None, auto_plat: false, addon: t["groupId"].as_u64().map(|g| g > 0).unwrap_or(false) })
    }).collect();
    (!list.is_empty()).then_some(list)
}
/// A PS5 game started by KytyPS5's shortcut: its list and its users' files.
pub(super) fn kyty_source(exe_dir: Option<&Path>, game: &Path) -> Option<Local> {
    let (tid, _) = ps5_identity(game)?;
    let root = exe_dir?.to_path_buf();
    let won: Vec<PathBuf> = fs::read_dir(root.join("_Trophies").join(&tid)).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| { let n = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default(); n.starts_with("trophies_") && n.ends_with("_0.json") }).collect();
    // (none yet: the folder the first trophy makes is watched)
    let won = if won.is_empty() { vec![root.join("_Trophies").join(&tid).join("trophies_1_0.json")] } else { won };
    Some(Local { kind: "kyty".into(), id: tid, list: game.to_path_buf(), won })
}
fn kyty_set(tdir: &Path, l: &Local) -> Option<Vec<Trophy>> {
    let files = ucp_files(&ps5_file(&l.list, "sce_sys/trophy2/trophy00.ucp", 256 << 20)?);
    let mut list = ucp_list(&files, &tdir.join("local").join("ps5").join(safe(&l.id)))?;
    // (the user who played last)
    if let Some(v) = l.won.iter().filter(|f| f.is_file()).max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok()).and_then(|f| fs::read(f).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
        let at = |id: &str| v["unlockedAt"][id].as_u64().or_else(|| v["unlockedAt"][id].as_str().and_then(|s| s.parse().ok()));
        for id in v["unlockedTrophies"].as_array().into_iter().flatten().filter_map(|x| x.as_u64()) {
            if let Some(t) = list.iter_mut().find(|t| t.id == id.to_string()) {
                let secs = at(&id.to_string()).map(|tick| (tick as i64 - 62_135_596_800_000_000) / 1_000_000).filter(|s| *s > 0);
                t.earned = Some(secs.unwrap_or_else(now));
            }
        }
    }
    Some(list)
}

pub(super) fn psport_set(tdir: &Path, l: &Local) -> Option<Vec<Trophy>> {
    match l.kind.as_str() {
        // (a game with a PS3 game's list by its name: the list alone, see source_in)
        "ps3recomp" | "ps3name" => ps3recomp_set(l),
        "ps4recomp" => ps4recomp_set(tdir, l),
        "kyty" => kyty_set(tdir, l),
        "ps4coll" => ps4coll_set(tdir, l),
        _ => None,
    }
}

#[cfg(test)]
#[path = "psports_tests.rs"]
mod tests;
