//! Part of trophies.rs. The stores' own launchers' records of the trophies won, read straight
//! from this computer (as the Achievements project reads them, PSerban93 / JokerVerse, MIT
//! License): a trophy shows the moment the launcher writes it, without waiting for the store's
//! servers.
//!
//! - GOG Galaxy: %LOCALAPPDATA%\GOG.com\Galaxy\Applications\<client ID>\Gameplay\<user>\
//!   gameplay.db (SQLite): the game's achievements (key, name, description, visible while
//!   locked, unlock_time, pictures, rarity). The game's client ID is in its goggame files, or in
//!   %ProgramData%\GOG.com\Galaxy\storage\galaxy-2.0.db (ProductAuthorizations).
//! - Ubisoft Connect: each user's %LOCALAPPDATA%\Ubisoft Game Launcher\spool\<user>\<app ID>.spool
//!   (protobuf: one record per achievement won, its ID and when) and the game's list,
//!   %ProgramData%\Ubisoft\Ubisoft Game Launcher\cache\achievements\<app ID>_<name>.zip
//!   (<language>_loc.txt: "ID<tab>name<tab>description"; <ID>.png). A game's app ID: Ubisoft
//!   Connect's record of where it installed it (the registry), else its program in Ubisoft
//!   Connect's list of games (cache\configuration\configurations), else its name there.
//! - EA app: its log, %LOCALAPPDATA%\Electronic Arts\EA Desktop\Logs\EADesktopVerbose.log (and the
//!   older part, .bak): the achievement sets it asked for (<AchievementSet Name="..._<content
//!   ID>_..." GameName=...> with each <Achievement Id Name Description HowTo ImageId Count
//!   Progress Total GrantDate/>) and each one won later (<Response><Achievement .../></Response>);
//!   where it installed each game and how it started it. Pictures: EA's own address of each one.

use super::*;

// ------------------------------------------------------------------- times

/// "2024-01-31T18:05:09+0000", "2024-01-31 18:05:09.123Z", "2024-01-31T18:05:09+01:00" (or
/// Unix seconds / milliseconds) as Unix seconds.
pub fn iso_secs(s: &str) -> Option<i64> {
    let s = s.trim();
    if s.is_empty() { return None; }
    if s.chars().all(|c| c.is_ascii_digit()) {
        let n: i64 = s.parse().ok()?;
        return (n > 0).then_some(if n > 10_000_000_000 { n / 1000 } else { n });
    }
    let base = ra_time(&s.replacen('T', " ", 1))?;
    let mut rest = s.get(19..).unwrap_or("");
    if let Some(r) = rest.strip_prefix('.') { rest = r.trim_start_matches(|c: char| c.is_ascii_digit()); }
    let rest = rest.trim();
    let sign = if rest.starts_with('+') { 1 } else if rest.starts_with('-') { -1 } else { return Some(base) };
    let digits: String = rest[1..].chars().filter(|c| c.is_ascii_digit()).collect();
    let (h, m) = (digits.get(0..2).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0), digits.get(2..4).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0));
    Some(base - sign * (h * 3600 + m * 60))
}

// --------------------------------------------------------------------- GOG

/// GOG Galaxy's folder of its games' own records.
fn galaxy_apps() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA").ok().map(|l| PathBuf::from(l).join("GOG.com").join("Galaxy").join("Applications")).filter(|p| p.is_dir())
}
/// A SQLite file opened only to read it (while its program has it open too); failing that, a
/// copy of it (and of its journal) in Windows' Temp folder.
fn open_db(f: &Path) -> Option<(rusqlite::Connection, Option<PathBuf>)> {
    use rusqlite::{Connection, OpenFlags};
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    if let Ok(c) = Connection::open_with_flags(f, flags) {
        if c.query_row("SELECT count(*) FROM sqlite_master", [], |r| r.get::<_, i64>(0)).is_ok() { return Some((c, None)); }
    }
    let tmp = std::env::temp_dir().join(format!("maxmb_db_{}_{}", std::process::id(), fnv(&f.display().to_string())));
    let _ = fs::create_dir_all(&tmp);
    let to = tmp.join("db.sqlite");
    fs::copy(f, &to).ok()?;
    for ext in ["-wal", "-shm"] {
        let side = PathBuf::from(format!("{}{ext}", f.display()));
        if side.is_file() { let _ = fs::copy(&side, PathBuf::from(format!("{}{ext}", to.display()))); }
    }
    let c = Connection::open_with_flags(&to, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()?;
    Some((c, Some(tmp)))
}
fn close_db(c: rusqlite::Connection, tmp: Option<PathBuf>) { drop(c); if let Some(t) = tmp { let _ = fs::remove_dir_all(t); } }

/// A GOG game's client ID from this computer only (its goggame files, the one kept, GOG Galaxy's
/// own list): never asked online.
pub(super) fn gog_client_here(app: Option<&AppHandle>, pid: &str, dirs: &[PathBuf]) -> Option<String> {
    if let Some(c) = gog_info(dirs).and_then(|v| v["clientId"].as_str().map(|s| s.to_string())) { return Some(c); }
    for d in dirs {
        if let Some(c) = fs::read_to_string(d.join(format!("goggame-{pid}.id"))).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v["clientId"].as_str().map(|s| s.to_string())) { return Some(c); }
    }
    if let Some(a) = app {
        let file = crate::paths::trophies_dir(a).join("schemas").join(format!("gog_client_{}.txt", safe(pid)));
        if let Ok(c) = fs::read_to_string(&file) { if !c.trim().is_empty() { return Some(c.trim().to_string()); } }
    }
    let db = std::env::var("ProgramData").ok().map(|p| PathBuf::from(p).join("GOG.com").join("Galaxy").join("storage").join("galaxy-2.0.db")).filter(|p| p.is_file())?;
    let (c, tmp) = open_db(&db)?;
    let r = c.query_row("SELECT clientId FROM ProductAuthorizations WHERE productId = ?1", [pid], |r| r.get::<_, rusqlite::types::Value>(0)).ok();
    close_db(c, tmp);
    match r? { rusqlite::types::Value::Text(t) => Some(t), rusqlite::types::Value::Integer(i) => Some(i.to_string()), _ => None }
}

/// GOG Galaxy's record of a game's achievements: the GOG account signed in to in Linked Accounts
/// (`who`, its user ID: the record of that account alone); none signed in, the user who played it
/// last on this computer.
pub(super) fn gog_local_db(client: &str, who: &str) -> Option<PathBuf> { gog_local_db_in(&galaxy_apps()?, client, who) }
pub(super) fn gog_local_db_in(apps: &Path, client: &str, who: &str) -> Option<PathBuf> {
    let users = apps.join(client).join("Gameplay");
    if !who.is_empty() { return Some(users.join(who).join("gameplay.db")).filter(|f| f.is_file()); }
    fs::read_dir(users).ok()?.flatten().map(|u| u.path().join("gameplay.db")).filter(|f| f.is_file())
        .max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok())
}
/// The files that change when it does (its journal too: written first).
pub(super) fn db_files(db: &Path) -> Vec<PathBuf> { vec![db.to_path_buf(), PathBuf::from(format!("{}-wal", db.display()))] }

/// The achievements in a gameplay.db.
pub fn gog_db_set(db: &Path) -> Option<Vec<Trophy>> {
    let (c, tmp) = open_db(db)?;
    let rows: Option<Vec<Trophy>> = (|| {
        let mut st = c.prepare("SELECT key, name, description, visible_while_locked, unlock_time, image_url_unlocked, rarity FROM achievement ORDER BY id ASC").ok()?;
        let txt = |v: rusqlite::types::Value| match v { rusqlite::types::Value::Text(t) => t, rusqlite::types::Value::Integer(i) => i.to_string(), rusqlite::types::Value::Real(f) => f.to_string(), _ => String::new() };
        let it = st.query_map([], |r| {
            Ok((r.get::<_, rusqlite::types::Value>(0)?, r.get::<_, rusqlite::types::Value>(1)?, r.get::<_, rusqlite::types::Value>(2)?,
                r.get::<_, rusqlite::types::Value>(3)?, r.get::<_, rusqlite::types::Value>(4)?, r.get::<_, rusqlite::types::Value>(5)?, r.get::<_, rusqlite::types::Value>(6)?))
        }).ok()?;
        let mut v = Vec::new();
        for row in it.flatten() {
            let (key, name, desc, vis, when, img, rar) = row;
            let key = txt(key); if key.is_empty() { continue; }
            let pct = match rar { rusqlite::types::Value::Real(f) => Some(f as f32), rusqlite::types::Value::Integer(i) => Some(i as f32), rusqlite::types::Value::Text(t) => t.trim().parse().ok(), _ => None }.filter(|p: &f32| p.is_finite());
            let visible = match vis { rusqlite::types::Value::Integer(i) => i != 0, rusqlite::types::Value::Text(t) => t == "1" || t.eq_ignore_ascii_case("true"), _ => true };
            v.push(Trophy { id: key, name: txt(name).trim().to_string(), desc: txt(desc).trim().to_string(), grade: grade_for(pct).into(), hidden: !visible,
                earned: iso_secs(&txt(when)), icon: String::new(), src: txt(img), pct, auto_plat: false, addon: false });
        }
        Some(v)
    })();
    close_db(c, tmp);
    rows.filter(|v| !v.is_empty())
}

/// A GOG game's achievements from GOG Galaxy's own record on this computer, if it has one.
pub(super) fn gog_local_set(app: &AppHandle, acc: &Accounts, pid: &str, dirs: &[PathBuf]) -> Option<Vec<Trophy>> {
    gog_db_set(&gog_local_db(&gog_client_here(Some(app), pid, dirs)?, &acc.gog_user_id)?)
}
/// Its files (for watching it), if it has a record here.
pub(super) fn gog_local_files(app: Option<&AppHandle>, acc: &Accounts, pid: &str, dirs: &[PathBuf]) -> Vec<PathBuf> {
    gog_client_here(app, pid, dirs).and_then(|c| gog_local_db(&c, &acc.gog_user_id)).map(|d| db_files(&d)).unwrap_or_default()
}

// ------------------------------------------------------------------ Ubisoft

fn ubi_spool_root() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA").ok().map(|l| PathBuf::from(l).join("Ubisoft Game Launcher").join("spool")).filter(|p| p.is_dir())
}
fn ubi_ach_root() -> Option<PathBuf> {
    std::env::var("ProgramData").ok().map(|p| PathBuf::from(p).join("Ubisoft").join("Ubisoft Game Launcher").join("cache").join("achievements")).filter(|p| p.is_dir())
}
fn ubi_configurations() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA").ok().map(|l| PathBuf::from(l).join("Ubisoft Game Launcher").join("cache").join("configuration").join("configurations")).filter(|p| p.is_file())
}

fn varint(b: &[u8], at: &mut usize, end: usize) -> Option<u64> {
    let (mut v, mut shift) = (0u64, 0);
    while *at < end {
        let x = b[*at]; *at += 1;
        v |= ((x & 0x7f) as u64) << shift;
        if x & 0x80 == 0 { return Some(v); }
        shift += 7; if shift > 63 { return None; }
    }
    None
}
/// The first varint field `want` in a protobuf message (or one inside it).
fn proto_first(b: &[u8], want: u64, mut at: usize, end: usize, depth: u32) -> Option<u64> {
    while at < end {
        let tag = varint(b, &mut at, end)?;
        let (field, wire) = (tag >> 3, tag & 7);
        match wire {
            0 => { let v = varint(b, &mut at, end)?; if field == want { return Some(v); } }
            2 => {
                let len = varint(b, &mut at, end)? as usize;
                let (s, e) = (at, at.checked_add(len)?.min(end));
                if depth < 4 { if let Some(v) = proto_first(b, want, s, e, depth + 1) { return Some(v); } }
                at = e;
            }
            1 => at += 8,
            5 => at += 4,
            _ => return None,
        }
    }
    None
}
/// The achievements won in a .spool file: (ID, when: Unix seconds), the first time each.
pub fn spool_won(b: &[u8]) -> HashMap<String, i64> {
    let mut out: HashMap<String, i64> = HashMap::new();
    let mut at = 0;
    while at < b.len() {
        let Some(tag) = varint(b, &mut at, b.len()) else { break };
        let (field, wire) = (tag >> 3, tag & 7);
        match wire {
            2 => {
                let Some(len) = varint(b, &mut at, b.len()) else { break };
                let (s, e) = (at, (at + len as usize).min(b.len()));
                if field == 1 {
                    if let (Some(id), Some(t)) = (proto_first(b, 1, s, e, 0), proto_first(b, 2, s, e, 0)) {
                        if id > 0 && t > 0 {
                            let t = if t > 10_000_000_000 { (t / 1000) as i64 } else { t as i64 };
                            let e = out.entry(id.to_string()).or_insert(t);
                            if t < *e { *e = t; }
                        }
                    }
                }
                at = e;
            }
            0 => { if varint(b, &mut at, b.len()).is_none() { break; } }
            1 => at += 8,
            5 => at += 4,
            _ => break,
        }
    }
    out
}

/// A game in Ubisoft Connect's list: its achievements' file name, its names, its programs.
#[derive(Debug, Clone, Default)]
pub struct UbiBlock { pub spec: String, pub title: String, pub exes: Vec<String> }
fn unquote(s: &str) -> String { s.trim().trim_matches('"').trim().to_string() }
fn spec_key(s: &str) -> String {
    let base = s.replace('\\', "/").rsplit('/').next().unwrap_or("").to_lowercase();
    let base = base.strip_suffix(".zip").unwrap_or(&base).to_string();
    match base.split_once('_') { Some((a, b)) if a.chars().all(|c| c.is_ascii_digit()) && !a.is_empty() => b.to_string(), _ => base }
}
/// Ubisoft Connect's list of games (its "configurations" file: one YAML block per game).
pub fn ubi_blocks(text: &str) -> Vec<UbiBlock> {
    let text = text.replace('\0', "");
    let mut out = Vec::new();
    let mut starts: Vec<usize> = Vec::new();
    let mut from = 0;
    while let Some(i) = text[from..].find("version:") {
        let at = from + i;
        let line_end = text[at..].find('\n').map(|k| at + k + 1).unwrap_or(text.len());
        if text[line_end..].trim_start_matches('\r').starts_with("root:") { starts.push(at); }
        from = at + 8;
    }
    for (k, &a) in starts.iter().enumerate() {
        let block = &text[a..starts.get(k + 1).copied().unwrap_or(text.len())];
        let field = |name: &str| block.lines().find_map(|l| l.trim_start().strip_prefix(&format!("{name}:")).map(unquote)).filter(|v| !v.is_empty());
        let Some(spec) = field("achievements") else { continue };
        // (a name can be a key of the block's localizations -- "l1" --: its text, the default one first)
        let named = |v: String| ubi_localized(block, &v);
        let title = field("game_identifier").and_then(named).or_else(|| field("display_name").and_then(named))
            .or_else(|| block.split_once("root:").and_then(|(_, r)| r.lines().find_map(|l| l.trim_start().strip_prefix("name:").map(unquote))).and_then(named))
            .map(|t| t.replace(['\u{00AE}', '\u{2122}', '\u{00A9}'], "").split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default();
        let mut exes: Vec<String> = Vec::new();
        for l in block.lines() {
            if let Some(v) = l.trim_start().strip_prefix("relative:") {
                let v = unquote(v);
                if v.to_lowercase().ends_with(".exe") {
                    let n = v.replace('/', "\\").rsplit('\\').next().unwrap_or("").to_lowercase();
                    if !n.is_empty() && !exes.contains(&n) { exes.push(n); }
                }
            }
        }
        out.push(UbiBlock { spec, title, exes });
    }
    out
}
/// A name as Ubisoft Connect's list gives it: a localization key ("l1", "l2"...) becomes its text
/// in the block's localizations (default, else en-US, else the first); a key with none: no name.
fn ubi_localized(block: &str, v: &str) -> Option<String> {
    let is_key = v.len() >= 2 && (v.starts_with('l') || v.starts_with('L')) && v[1..].chars().all(|c| c.is_ascii_digit());
    if !is_key { return Some(v.to_string()); }
    let (_, locs) = block.split_once("localizations:")?;
    let find = |from: &str| from.lines().find_map(|l| l.trim_start().strip_prefix(&format!("{v}:")).map(unquote)).filter(|t| !t.is_empty());
    ["default:", "en-US:", "en:"].iter().find_map(|sec| locs.split_once(sec).and_then(|(_, r)| find(r))).or_else(|| find(locs))
}
fn ubi_blocks_here() -> Vec<UbiBlock> {
    ubi_configurations().and_then(|f| fs::read(f).ok()).map(|b| ubi_blocks(&String::from_utf8_lossy(&b))).unwrap_or_default()
}
/// The achievements' files of Ubisoft Connect's cache: (app ID, file).
fn ubi_archives(root: &Path) -> Vec<(String, PathBuf)> {
    fs::read_dir(root).into_iter().flatten().flatten().filter_map(|e| {
        let n = e.file_name().to_string_lossy().to_string();
        let (id, _) = n.split_once('_')?;
        (id.chars().all(|c| c.is_ascii_digit()) && !id.is_empty() && e.path().is_file()).then(|| (id.to_string(), e.path()))
    }).collect()
}
/// A game's Ubisoft Connect app ID: where Ubisoft Connect installed it, its program in its list,
/// else its name there.
pub fn ubisoft_appid(ach_root: &Path, blocks: &[UbiBlock], installs: &[(String, PathBuf)], dirs: &[PathBuf], exe: Option<&str>, title: &str) -> Option<String> {
    let key = |p: &Path| p.display().to_string().to_lowercase().replace('/', "\\").trim_end_matches('\\').to_string();
    for (id, inst) in installs {
        let k = key(inst);
        if !k.is_empty() && dirs.iter().any(|d| { let dk = key(d); dk == k || dk.starts_with(&format!("{k}\\")) }) { return Some(id.clone()); }
    }
    let archives = ubi_archives(ach_root);
    let id_of = |b: &UbiBlock| { let sk = spec_key(&b.spec); archives.iter().find(|(_, f)| f.file_name().map(|n| spec_key(&n.to_string_lossy()) == sk).unwrap_or(false)).map(|(id, _)| id.clone()) };
    if let Some(e) = exe.map(|e| e.to_lowercase()) {
        if let Some(id) = blocks.iter().filter(|b| b.exes.contains(&e)).find_map(id_of) { return Some(id); }
    }
    // (no name: only by its folder or its program)
    if title.trim().is_empty() { return None; }
    let want = clean_title(title);
    blocks.iter().filter(|b| !b.title.is_empty() && crate::gameart::likeness(&want, &clean_title(&b.title)) >= 0.9).find_map(id_of)
}
/// Where Ubisoft Connect installed its games (the registry): (app ID, folder).
fn ubi_installs() -> Vec<(String, PathBuf)> {
    #[cfg(windows)]
    {
        let key = r"HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\Ubisoft\Launcher\Installs";
        return reg_subkeys(key).into_iter().filter_map(|id| {
            let dir = reg_values(&format!("{key}\\{id}")).into_iter().find(|(n, _)| n.eq_ignore_ascii_case("InstallDir"))?.1;
            Some((id, PathBuf::from(dir.replace('/', "\\"))))
        }).collect();
    }
    #[allow(unreachable_code)]
    Vec::new()
}
/// A Ubisoft Connect game's trophies' files: its list (the newest of its app ID) and every
/// user's .spool.
pub fn ubisoft_local_in(spool: Option<&Path>, ach_root: &Path, appid: &str) -> Option<Local> {
    let list = ubi_archives(ach_root).into_iter().filter(|(id, _)| id == appid).map(|(_, f)| f)
        .max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok())?;
    let won: Vec<PathBuf> = spool.map(|s| fs::read_dir(s).into_iter().flatten().flatten().map(|u| u.path().join(format!("{appid}.spool"))).collect()).unwrap_or_default();
    Some(Local { kind: "ubisoft".into(), id: appid.into(), list, won })
}
pub(super) fn ubisoft_local(appid: &str) -> Option<Local> { ubisoft_local_in(ubi_spool_root().as_deref(), &ubi_ach_root()?, appid) }
/// A Ubisoft Connect game's trophies (pictures written out to `pics`).
pub fn ubisoft_set(pics: &Path, l: &Local) -> Option<Vec<Trophy>> {
    let f = fs::File::open(&l.list).ok()?;
    let mut z = zip::ZipArchive::new(f).ok()?;
    let mut texts: Vec<(String, String)> = Vec::new();
    let mut pngs: HashMap<String, Vec<u8>> = HashMap::new();
    for i in 0..z.len() {
        use std::io::Read;
        let Ok(mut e) = z.by_index(i) else { continue };
        let n = e.name().to_lowercase();
        let mut b = Vec::new();
        if n.ends_with("_loc.txt") { if e.read_to_end(&mut b).is_ok() { texts.push((n.trim_end_matches("_loc.txt").to_string(), String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_string())); } }
        else if let Some(id) = n.strip_suffix(".png").filter(|x| x.chars().all(|c| c.is_ascii_digit())) {
            if let (true, Ok(n)) = (e.read_to_end(&mut b).is_ok(), id.parse::<u64>()) { pngs.insert(n.to_string(), b); }
        }
    }
    // (English first: en-us, en-gb, then any)
    texts.sort_by_key(|(loc, _)| match loc.as_str() { "en-us" => 0, "en-gb" => 1, l if l.starts_with("en") => 2, _ => 3 });
    let mut rows: Vec<(u64, String, String)> = Vec::new();
    if let Some((_, t)) = texts.first() {
        for line in t.lines() {
            let parts: Vec<&str> = line.trim().splitn(3, '\t').collect();
            if parts.len() < 3 { continue; }
            let Ok(id) = parts[0].trim().parse::<u64>() else { continue };
            rows.push((id, parts[1].trim().to_string(), parts[2].trim().to_string()));
        }
    } else {
        let mut ids: Vec<u64> = pngs.keys().filter_map(|k| k.parse().ok()).collect(); ids.sort();
        rows = ids.into_iter().map(|i| (i, format!("Achievement {i}"), String::new())).collect();
    }
    rows.sort_by_key(|r| r.0); rows.dedup_by_key(|r| r.0);
    let mut won: HashMap<String, i64> = HashMap::new();
    // (the user who played last: their file changed last)
    if let Some(f) = l.won.iter().filter(|f| f.is_file()).max_by_key(|f| fs::metadata(f).and_then(|m| m.modified()).ok()) {
        if let Ok(b) = fs::read(f) { won = spool_won(&b); }
    }
    let _ = fs::create_dir_all(pics);
    let list: Vec<Trophy> = rows.into_iter().map(|(id, name, desc)| {
        let pic = pics.join(format!("{id}.png"));
        if let Some(b) = pngs.get(&id.to_string()) { if fs::metadata(&pic).map(|m| m.len() as usize != b.len()).unwrap_or(true) { let _ = fs::write(&pic, b); } }
        Trophy { id: id.to_string(), name, desc, grade: "B".into(), hidden: false, earned: won.get(&id.to_string()).copied(), icon: String::new(),
            src: if pic.is_file() { pic.display().to_string() } else { String::new() }, pct: None, auto_plat: false, addon: false }
    }).collect();
    (!list.is_empty()).then_some(list)
}

// ---------------------------------------------------------------------- EA

fn ea_logs() -> Option<PathBuf> {
    std::env::var("LOCALAPPDATA").ok().map(|l| PathBuf::from(l).join("Electronic Arts").join("EA Desktop").join("Logs")).filter(|p| p.is_dir())
}
/// The EA app's log (its older part first).
pub fn ea_log_files(logs: &Path) -> Vec<PathBuf> {
    ["EADesktopVerbose.bak", "EADesktopVerbose.log"].iter().map(|n| logs.join(n)).filter(|f| f.is_file()).collect()
}
fn xml_attrs(s: &str) -> HashMap<String, String> {
    let mut m = HashMap::new(); let mut rest = s;
    while let Some(eq) = rest.find("=\"") {
        let name = rest[..eq].rsplit(|c: char| c.is_whitespace() || c == '<').next().unwrap_or("").to_string();
        let v0 = eq + 2;
        let Some(len) = rest[v0..].find('"') else { break };
        if !name.is_empty() { m.insert(name, xml_unescape(&rest[v0..v0 + len])); }
        rest = &rest[v0 + len + 1..];
    }
    m
}
/// An EA achievement set (the last one the log has of it).
#[derive(Debug, Clone, Default)]
pub struct EaSet { pub name: String, pub content: String, pub game: String, pub list: Vec<Trophy>, pub install: String }
/// The content ID in a set's name ("<x>_<content ID>_<y>").
fn ea_content(set: &str) -> String { set.split('_').nth(1).filter(|p| p.chars().all(|c| c.is_ascii_digit()) && !p.is_empty()).unwrap_or("").to_string() }
fn ea_trophy(a: &HashMap<String, String>) -> Option<(String, Trophy)> {
    let image = a.get("ImageId").map(|s| s.trim().trim_start_matches("achieve:").to_string()).unwrap_or_default();
    let (set_of_img, id_of_img) = image.rsplit_once('-').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or_default();
    let id = a.get("Id").cloned().filter(|s| !s.trim().is_empty()).unwrap_or(id_of_img);
    if id.is_empty() { return None; }
    let num = |k: &str| a.get(k).and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0);
    let won = num("Count") > 0.0 || (num("Total") > 0.0 && num("Progress") >= num("Total"));
    let when = a.get("GrantDate").map(|s| s.trim()).filter(|s| !s.starts_with("0000")).and_then(iso_secs);
    let desc = a.get("Description").cloned().filter(|s| !s.trim().is_empty()).or_else(|| a.get("HowTo").cloned()).unwrap_or_default();
    Some((set_of_img, Trophy { id, name: a.get("Name").cloned().unwrap_or_default().trim().to_string(), desc: desc.trim().to_string(), grade: "B".into(), hidden: false,
        earned: won.then(|| when.unwrap_or_else(now)), icon: String::new(),
        src: if image.is_empty() { String::new() } else { format!("https://achievements.gameservices.ea.com/achievements/icons/{image}-208.png") }, pct: None, auto_plat: false, addon: false }))
}
/// The achievement sets in the EA app's log, with what was won after each was written.
pub fn ea_sets(text: &str) -> Vec<EaSet> {
    let mut sets: Vec<(usize, EaSet)> = Vec::new();
    let mut from = 0;
    while let Some(i) = text[from..].find("<AchievementSet") {
        let at = from + i;
        let Some(he) = text[at..].find('>') else { break };
        let head = &text[at..at + he];
        let Some(end) = text[at..].find("</AchievementSet>") else { break };
        let body = &text[at + he + 1..at + end];
        let a = xml_attrs(head);
        let name = a.get("Name").cloned().unwrap_or_default();
        if !name.is_empty() {
            let mut list = Vec::new(); let mut r = body;
            while let Some(k) = r.find("<Achievement ") {
                let Some(e) = r[k..].find("/>") else { break };
                if let Some((_, t)) = ea_trophy(&xml_attrs(&r[k..k + e])) { list.push(t); }
                r = &r[k + e + 2..];
            }
            let s = EaSet { content: ea_content(&name), game: a.get("GameName").cloned().unwrap_or_default(), name: name.clone(), list, install: String::new() };
            sets.retain(|(_, x)| x.name != name);
            sets.push((at, s));
        }
        from = at + end + 17;
    }
    // each one won later (<Response><Achievement .../></Response>), after the set's last copy
    let mut from = 0;
    while let Some(i) = text[from..].find("<Response") {
        let at = from + i;
        let Some(end) = text[at..].find("</Response>") else { break };
        let body = &text[at..at + end];
        if let Some(k) = body.find("<Achievement ") {
            if let Some(e) = body[k..].find("/>") {
                if let Some((set, t)) = ea_trophy(&xml_attrs(&body[k..k + e])) {
                    if let Some(earned) = t.earned {
                        if let Some((_, s)) = sets.iter_mut().find(|(o, s)| s.name == set && *o < at) {
                            match s.list.iter_mut().find(|x| x.id == t.id) {
                                Some(x) => { if x.earned.map(|w| earned < w).unwrap_or(true) { x.earned = Some(earned); } }
                                None => s.list.push(t),
                            }
                        }
                    }
                }
            }
        }
        from = at + end + 11;
    }
    // where each game was installed ("installPath":"…","masterTitleId":"<content ID>")
    let mut installs: HashMap<String, String> = HashMap::new();
    for line in text.lines() {
        if let (Some(p), Some(m)) = (line.find("\"installPath\":\""), line.find("\"masterTitleId\":")) {
            let v = &line[p + 15..];
            let path = v.split('"').next().unwrap_or("").replace("\\\\", "\\");
            let id: String = line[m + 16..].trim_start_matches('"').chars().take_while(|c| c.is_ascii_digit()).collect();
            if !id.is_empty() && !path.is_empty() { installs.insert(id, path); }
        }
    }
    sets.into_iter().map(|(_, mut s)| { if let Some(p) = installs.get(&s.content) { s.install = p.clone(); } s }).collect()
}
fn ea_text(files: &[PathBuf]) -> String {
    files.iter().filter_map(|f| fs::read(f).ok()).map(|b| String::from_utf8_lossy(&b).replace('\0', "")).collect::<Vec<_>>().join("\n")
}
/// The sets in the EA app's log, read once while it stays the same (it can be large, and every
/// PC game's source is looked for in it).
fn ea_sets_here(files: &[PathBuf]) -> Vec<EaSet> {
    static KEPT: Mutex<Option<(String, Vec<EaSet>)>> = Mutex::new(None);
    let sig: String = files.iter().map(|f| { let m = fs::metadata(f).ok(); format!("{}:{:?}:{}", f.display(), m.as_ref().and_then(|m| m.modified().ok()), m.map(|m| m.len()).unwrap_or(0)) }).collect::<Vec<_>>().join("|");
    let mut k = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((s, v)) = k.as_ref() { if *s == sig { return v.clone(); } }
    let v = ea_sets(&ea_text(files));
    *k = Some((sig, v.clone()));
    v
}
/// A game's EA achievement set: where the EA app installed it, else its name.
pub fn ea_set_for(sets: &[EaSet], dirs: &[PathBuf], title: &str) -> Option<String> {
    let key = |p: &str| p.to_lowercase().replace('/', "\\").trim_end_matches('\\').to_string();
    for s in sets.iter().filter(|s| !s.install.is_empty()) {
        let k = key(&s.install);
        if dirs.iter().any(|d| { let dk = key(&d.display().to_string()); dk == k || dk.starts_with(&format!("{k}\\")) }) { return Some(s.content.clone()); }
    }
    if title.trim().is_empty() { return None; }
    let want = clean_title(title);
    sets.iter().filter(|s| !s.game.is_empty() && crate::gameart::likeness(&want, &clean_title(&s.game)) >= 0.9).map(|s| s.content.clone()).next()
}
pub(super) fn ea_local(content: &str) -> Option<Local> {
    let logs = ea_logs()?;
    let files = ea_log_files(&logs);
    if files.is_empty() { return None; }
    Some(Local { kind: "ea".into(), id: content.into(), list: logs.join("EADesktopVerbose.log"), won: files })
}
pub fn ea_set(l: &Local) -> Option<Vec<Trophy>> {
    let logs = l.list.parent()?.to_path_buf();
    let s = ea_sets_here(&ea_log_files(&logs)).into_iter().find(|s| s.content == l.id)?;
    (!s.list.is_empty()).then_some(s.list)
}

// ------------------------------------------------------- a game in the system

/// A PC game's trophies from Ubisoft Connect's or the EA app's records here (its folder, its
/// program, else its name; no name given: only by its folder or its program).
pub(super) fn launcher_source(dirs: &[PathBuf], exe: Option<&str>, title: &str) -> Option<Local> {
    if let Some(root) = ubi_ach_root() {
        if let Some(id) = ubisoft_appid(&root, &ubi_blocks_here(), &ubi_installs(), dirs, exe, title) { if let Some(l) = ubisoft_local(&id) { return Some(l); } }
    }
    if let Some(logs) = ea_logs() {
        let sets = ea_sets_here(&ea_log_files(&logs));
        if let Some(id) = ea_set_for(&sets, dirs, title) { return ea_local(&id); }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_with_their_offsets() {
        assert_eq!(iso_secs("2024-01-31T18:05:09+0000"), Some(1706724309));
        assert_eq!(iso_secs("2024-01-31T19:05:09+01:00"), Some(1706724309));
        assert_eq!(iso_secs("2024-01-31 18:05:09.123Z"), Some(1706724309));
        assert_eq!(iso_secs("2024-01-31T13:05:09-0500"), Some(1706724309));
        assert_eq!(iso_secs("1706724309"), Some(1706724309));
        assert_eq!(iso_secs("1706724309000"), Some(1706724309));
        assert_eq!(iso_secs(""), None);
    }

    #[test]
    fn gog_galaxys_own_record_of_a_game() {
        let root = std::env::temp_dir().join(format!("xmb_gogdb_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let db = root.join("Applications").join("53185464000000000").join("Gameplay").join("46988000000000").join("gameplay.db");
        fs::create_dir_all(db.parent().unwrap()).unwrap();
        {
            let c = rusqlite::Connection::open(&db).unwrap();
            c.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE database_info (key TEXT, value TEXT);
                CREATE TABLE achievement (id INTEGER PRIMARY KEY, key TEXT, name TEXT, description TEXT, visible_while_locked INTEGER, unlock_time TEXT,
                image_url_locked TEXT, image_url_unlocked TEXT, changed INTEGER, rarity REAL, rarity_level_description TEXT, rarity_level_slug TEXT);
                INSERT INTO achievement VALUES (1, 'ACH_A', 'First', 'Do it', 1, '2024-01-31T18:05:09+0000', 'l', 'https://x/a.png', 0, 52.5, '', '');
                INSERT INTO achievement VALUES (2, 'ACH_B', 'Secret', 'Hidden', 0, NULL, 'l', 'https://x/b.png', 0, 4.1, '', '');").unwrap();
            // (GOG Galaxy still has it open, writing to its journal)
            let t = gog_db_set(&db).unwrap();
            assert_eq!(t.len(), 2);
            assert_eq!((t[0].id.as_str(), t[0].earned, t[0].grade.as_str(), t[0].hidden), ("ACH_A", Some(1706724309), "B", false));
            assert_eq!((t[1].earned, t[1].grade.as_str(), t[1].hidden, t[1].src.as_str()), (None, "G", true, "https://x/b.png"));
            // won now: read at once
            c.execute("UPDATE achievement SET unlock_time = '2025-12-11T10:00:00+0000' WHERE key = 'ACH_B'", []).unwrap();
            assert_eq!(gog_db_set(&db).unwrap()[1].earned, Some(1765447200));
        }
        assert_eq!(gog_local_db_in(&root.join("Applications"), "53185464000000000", ""), Some(db.clone()));
        assert!(gog_local_db_in(&root.join("Applications"), "1", "").is_none());
        // (a GOG account signed in: its own record alone, never another user's on this computer)
        assert_eq!(gog_local_db_in(&root.join("Applications"), "53185464000000000", "46988000000000"), Some(db.clone()));
        assert!(gog_local_db_in(&root.join("Applications"), "53185464000000000", "51234000000000").is_none());
        let _ = fs::remove_dir_all(&root);
    }

    fn pv(v: u64) -> Vec<u8> { let mut o = Vec::new(); let mut v = v; loop { let b = (v & 0x7f) as u8; v >>= 7; if v == 0 { o.push(b); break; } o.push(b | 0x80); } o }
    fn rec(id: u64, t: u64) -> Vec<u8> {
        // field 1 (a message): field 1 the ID, field 2 when, with something else between
        let mut m = pv(1 << 3); m.extend(pv(id)); m.extend(pv((3 << 3) | 2)); m.extend(pv(2)); m.extend(b"xy"); m.extend(pv(2 << 3)); m.extend(pv(t));
        let mut o = pv((1 << 3) | 2); o.extend(pv(m.len() as u64)); o.extend(m); o
    }

    #[test]
    fn ubisoft_connects_own_records() {
        let root = std::env::temp_dir().join(format!("xmb_ubi_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (spool, ach) = (root.join("spool"), root.join("achievements"));
        fs::create_dir_all(spool.join("user-a")).unwrap(); fs::create_dir_all(&ach).unwrap();
        // the .spool: two won (one twice: the first time kept; one in milliseconds), something else
        let mut sp = pv(2 << 3); sp.extend(pv(7));
        sp.extend(rec(1, 1_700_000_100)); sp.extend(rec(1, 1_700_000_000)); sp.extend(rec(3, 1_765_000_000_000));
        assert_eq!(spool_won(&sp), HashMap::from([("1".to_string(), 1_700_000_000), ("3".to_string(), 1_765_000_000)]));
        fs::write(spool.join("user-a").join("635.spool"), &sp).unwrap();
        // the list: names in English and French, pictures
        let zf = ach.join("635_achievements_ac.zip");
        {
            use std::io::Write;
            let mut z = zip::ZipWriter::new(fs::File::create(&zf).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("fr-FR_loc.txt", o).unwrap(); z.write_all("1\tPremier\tFaire\n".as_bytes()).unwrap();
            z.start_file("en-US_loc.txt", o).unwrap(); z.write_all("\u{feff}001\tFirst\tDo it\n2\tSecond\tThen\n3\tThird\tLast\tagain\n".as_bytes()).unwrap();
            z.start_file("1.png", o).unwrap(); z.write_all(b"png1").unwrap();
            z.finish().unwrap();
        }
        let cfg = "version: 2.0\r\nroot:\r\n  name: Assassin's Creed\r\n  achievements: 635_ACHIEVEMENTS_AC.zip\r\n  start_game:\r\n    online:\r\n      executables:\r\n        - working_directory:\r\n            register: x\r\n          path:\r\n            relative: \"AssassinsCreed_Dx10.exe\"\r\nversion: 2.0\r\nroot:\r\n  name: Other\r\n  display_name: Far Cry\r\n  achievements: 420_farcry.zip\r\n";
        let blocks = ubi_blocks(cfg);
        assert_eq!(blocks.len(), 2);
        assert_eq!((blocks[0].title.as_str(), blocks[0].exes.as_slice()), ("Assassin's Creed", &["assassinscreed_dx10.exe".to_string()][..]));
        assert_eq!(blocks[1].title, "Far Cry");
        // a name given as a localization key (Watch_Dogs 2: "l1"): its text, without its marks
        let wd = "version: 2.0\nroot:\n  name: l1\n  display_name: l1\n  achievements: 2688_wd2.zip\nlocalizations:\n  default:\n    l1: \"Watch_Dogs\u{00AE} 2\"\n    l2: Other\n  fr-FR:\n    l1: Watch_Dogs 2 FR\n";
        assert_eq!(ubi_blocks(wd)[0].title, "Watch_Dogs 2");
        assert_eq!(ubi_blocks("version: 2.0\nroot:\n  name: l3\n  achievements: 1_x.zip\n")[0].title, "", "a key with no text: no name");
        // its app ID: where it was installed, its program, its name
        let game = root.join("Games").join("AC");
        assert_eq!(ubisoft_appid(&ach, &blocks, &[("635".into(), root.join("Games").join("AC"))], &[game.join("bin")], None, "x").as_deref(), Some("635"));
        assert_eq!(ubisoft_appid(&ach, &blocks, &[], &[game.clone()], Some("AssassinsCreed_Dx10.exe"), "x").as_deref(), Some("635"));
        assert_eq!(ubisoft_appid(&ach, &blocks, &[], &[game.clone()], None, "Assassin's Creed").as_deref(), Some("635"));
        assert!(ubisoft_appid(&ach, &blocks, &[], &[game.clone()], None, "Far Cry").is_none(), "no list of its own here");
        assert!(ubisoft_appid(&ach, &blocks, &[], &[game.clone()], None, "").is_none(), "no name: by its folder or program only");
        let l = ubisoft_local_in(Some(&spool), &ach, "635").unwrap();
        let t = ubisoft_set(&root.join("pics"), &l).unwrap();
        assert_eq!(t.iter().map(|t| (t.id.as_str(), t.name.as_str(), t.earned)).collect::<Vec<_>>(),
            vec![("1", "First", Some(1_700_000_000)), ("2", "Second", None), ("3", "Third", Some(1_765_000_000))]);
        assert_eq!(t[2].desc, "Last\tagain");
        assert_eq!(fs::read(&t[0].src).unwrap(), b"png1");
        assert!(t[1].src.is_empty());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn the_ea_apps_log() {
        let log = r#"2025-12-01 [info] {"installPath":"C:\\Program Files\\EA Games\\Mass Effect Legendary Edition","masterTitleId":"196244","offerId":"Origin.OFR.50.0004088"}
<AchievementSet Name="51_196244_50844" GameName="Mass Effect&#8482; Legendary Edition" Platform="PC">
  <Achievement Id="1" Name="Long Service Medal" Description="Complete the trilogy" HowTo="" ImageId="achieve:51_196244_50844-1" Count="0" Progress="0" Total="0" GrantDate="0000-00-00T00:00:00"/>
  <Achievement Id="2" Name="Lift Mastery" Description="" HowTo="Lift 50 enemies" ImageId="achieve:51_196244_50844-2" Count="1" Progress="0" Total="0" GrantDate="2025-11-30T20:00:00Z"/>
</AchievementSet>
2025-12-02 noise
<Response status="ok">
  <Achievement Id="1" Name="Long Service Medal" Description="Complete the trilogy" ImageId="achieve:51_196244_50844-1" Count="1" GrantDate="2025-12-02T10:00:00Z"/>
</Response>
<Response status="ok">
  <Achievement Id="9" Name="Elsewhere" ImageId="achieve:51_111_1-9" Count="1" GrantDate="2025-12-02T10:00:00Z"/>
</Response>"#;
        let sets = ea_sets(log);
        assert_eq!(sets.len(), 1);
        let s = &sets[0];
        assert_eq!((s.content.as_str(), s.game.as_str(), s.install.as_str()), ("196244", "Mass Effect™ Legendary Edition", "C:\\Program Files\\EA Games\\Mass Effect Legendary Edition"));
        assert_eq!(s.list.iter().map(|t| (t.id.as_str(), t.earned)).collect::<Vec<_>>(), vec![("1", Some(1764669600)), ("2", Some(1764532800))]);
        assert_eq!(s.list[1].desc, "Lift 50 enemies", "its How To when it has no description");
        assert_eq!(s.list[0].src, "https://achievements.gameservices.ea.com/achievements/icons/51_196244_50844-1-208.png");
        // the game: where the EA app installed it, else its name
        assert_eq!(ea_set_for(&sets, &[PathBuf::from("C:\\Program Files\\EA Games\\Mass Effect Legendary Edition\\Game")], "x").as_deref(), Some("196244"));
        assert_eq!(ea_set_for(&sets, &[], "Mass Effect Legendary Edition").as_deref(), Some("196244"));
        assert!(ea_set_for(&sets, &[], "Dead Space").is_none());
        assert!(ea_set_for(&sets, &[], "").is_none(), "no name: by its folder only");
        // a Response before the set's last copy isn't newer than it
        let older = format!("<Response><Achievement Id=\"2\" ImageId=\"achieve:51_196244_50844-2\" Count=\"1\" GrantDate=\"2020-01-01T00:00:00Z\"/></Response>\n{log}");
        assert_eq!(ea_sets(&older)[0].list[1].earned, Some(1764532800));
    }
}
