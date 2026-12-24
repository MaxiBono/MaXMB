//! Part of trophies.rs. The emulators of Ubisoft Connect, GOG Galaxy and Epic Games (offline
//! copies of their games), read as the Achievements project reads them (PSerban93 /
//! JokerVerse, MIT License; its Ubisoft-to-Steam list of games, uplay-steam.json, comes from it):
//!
//! - Ubisoft Connect emulators: Goldberg's and R1's (%APPDATA%\Goldberg UplayEmu Saves\<app ID>,
//!   %APPDATA%\R1 UplayEmu Saves\<app ID>: achievements.json / .ini, as Steam emulators write
//!   them), RUNE's (Documents\RUNE\Ubisoft Connect\achievements\<user>\<app ID>\achievements.cfg,
//!   "key" "value" blocks) and LumaPlay's (the registry: HKCU\SOFTWARE\LumaPlay\<user>\<app
//!   ID>\Achievements, one value per achievement won). The game's app ID: its emulator's .ini
//!   next to it, else its name in the Ubisoft-to-Steam list. Its list: Ubisoft Connect's own
//!   (when it's installed here too, trophies/launchers.rs), else the same game's on Steam;
//!   the names match once "Ach_" and a number at the end are taken as the achievement's number.
//! - GOG Galaxy emulators: Nemirtingas' (%APPDATA%\NemirtingasGalaxyEmu\<user>\<product ID>) and
//!   UniverseLAN's (%LOCALAPPDATA%\UniverseLAN\<product ID>\UniverseLANData\Achievements.ini, or
//!   the game's own UniverseLANData next to its UniverseLAN.ini): what's won, on GOG's list.
//! - Epic Games' emulator, Nemirtingas' (%APPDATA%\NemirtingasEpicEmu\<user>\<game's ID>): what's
//!   won, on Epic's list.

use super::*;

const UPLAY_STEAM: &str = include_str!("uplay-steam.json");

/// The Ubisoft-to-Steam list: (app ID, name, Steam app ID).
fn uplay_map() -> &'static Vec<(String, String, String)> {
    static M: std::sync::OnceLock<Vec<(String, String, String)>> = std::sync::OnceLock::new();
    M.get_or_init(|| serde_json::from_str::<Value>(UPLAY_STEAM).ok().and_then(|v| v.as_array().cloned()).unwrap_or_default().iter().filter_map(|r| {
        Some((r["uplay_id"].as_str()?.to_string(), r["uplay_name"].as_str().unwrap_or("").to_string(),
            r["steam_appid"].as_u64().map(|n| n.to_string()).unwrap_or_default()))
    }).collect())
}
/// An achievement's name as its number ("Ach_12", "SomeName_12" → "12"; others as they are), lowercase.
pub fn uplay_norm(name: &str) -> String {
    let mut v = name.trim().to_string();
    if let Some(i) = v.to_lowercase().find("ach_") { if i + 4 < v.len() { v = v[i + 4..].to_string(); } }
    if let Some((a, b)) = v.rsplit_once('_') { if !b.is_empty() && b.chars().all(|c| c.is_ascii_digit()) && a.chars().any(|c| c.is_ascii_alphabetic()) { v = b.to_string(); } }
    let v = v.to_lowercase();
    // ("012" and "12" are one)
    if v.chars().all(|c| c.is_ascii_digit()) && !v.is_empty() { let t = v.trim_start_matches('0'); if t.is_empty() { "0".into() } else { t.to_string() } } else { v }
}

/// The app ID in a Ubisoft Connect emulator's .ini next to the game (uplay_r1.ini, upc.ini,
/// LumaPlay.ini...).
pub fn uplay_id_in(dirs: &[PathBuf]) -> Option<String> {
    for d in dirs {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_lowercase();
            if !n.ends_with(".ini") || !(n.contains("uplay") || n.contains("upc") || n.contains("lumaplay")) { continue; }
            let Ok(t) = fs::read(e.path()).map(|b| String::from_utf8_lossy(&b).to_string()) else { continue };
            for (_, sec) in ini_map(&t) {
                for k in ["appid", "app_id", "uplayid", "uplay_id", "gameid", "game_id", "productid", "product_id"] {
                    if let Some(v) = sec.get(k).map(|v| v.trim().trim_matches('"').to_string()).filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit())) { return Some(v); }
                }
            }
        }
    }
    None
}

/// RUNE's "key" "value" text: its blocks as nested maps.
#[derive(Debug, Clone, PartialEq)]
pub enum Kv2 { S(String), M(Vec<(String, Kv2)>) }
pub fn rune_parse(t: &str) -> Kv2 {
    let mut toks: Vec<String> = Vec::new();
    let mut it = t.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '{' | '}' => toks.push(c.to_string()),
            '"' => { let mut s = String::new(); while let Some(x) = it.next() { if x == '\\' { if let Some(y) = it.next() { s.push(y); } continue; } if x == '"' { break; } s.push(x); } toks.push(format!("\u{0}{s}")); }
            '/' if it.peek() == Some(&'/') => { while let Some(x) = it.next() { if x == '\n' { break; } } }
            c if c.is_whitespace() => {}
            c => { let mut s = c.to_string(); while let Some(&x) = it.peek() { if x.is_whitespace() || x == '{' || x == '}' || x == '"' { break; } s.push(x); it.next(); } toks.push(format!("\u{0}{s}")); }
        }
    }
    fn block(toks: &[String], i: &mut usize, depth: u32) -> Vec<(String, Kv2)> {
        let mut out = Vec::new();
        while *i < toks.len() {
            let t = &toks[*i];
            if t == "}" { *i += 1; return out; }
            let Some(k) = t.strip_prefix('\u{0}') else { *i += 1; continue };
            *i += 1;
            if *i >= toks.len() { break; }
            if toks[*i] == "{" { *i += 1; if depth < 16 { out.push((k.to_string(), Kv2::M(block(toks, i, depth + 1)))); } }
            else if let Some(v) = toks[*i].strip_prefix('\u{0}') { out.push((k.to_string(), Kv2::S(v.to_string()))); *i += 1; }
        }
        out
    }
    let mut i = 0;
    Kv2::M(block(&toks, &mut i, 0))
}
/// The achievements won in RUNE's achievements.cfg: (ID, when).
pub fn rune_won(t: &str) -> HashMap<String, i64> {
    let mut out = HashMap::new();
    let Kv2::M(root) = rune_parse(t) else { return out };
    let Some(Kv2::M(achs)) = root.iter().find(|(k, _)| k.eq_ignore_ascii_case("achievements")).map(|(_, v)| v.clone()) else { return out };
    for (id, v) in achs {
        let Kv2::M(f) = v else { continue };
        let get = |k: &str| f.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).and_then(|(_, v)| if let Kv2::S(s) = v { Some(s.trim().to_lowercase()) } else { None });
        if matches!(get("earned").as_deref(), Some("1") | Some("true") | Some("yes")) {
            let t = get("time").or_else(|| get("earned_time")).and_then(|x| x.parse::<i64>().ok()).unwrap_or(0);
            out.insert(id.trim().to_string(), if t > 10_000_000_000 { t / 1000 } else { t });
        }
    }
    out
}

/// The files Ubisoft Connect emulators keep a game's achievements in.
pub fn uplay_saves(id: &str) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let names = ["achievements.json", "achievements.ini", "Achievements.ini", "achiev.ini", "stats.ini"];
    if let Ok(a) = std::env::var("APPDATA") {
        for root in ["Goldberg UplayEmu Saves", "R1 UplayEmu Saves"] {
            let d = PathBuf::from(&a).join(root).join(id);
            for sub in [PathBuf::new(), "remote".into(), "Stats".into(), "achievements".into()] {
                for n in names { let f = d.join(&sub).join(n); if f.is_file() && !v.contains(&f) { v.push(f); } }
            }
        }
    }
    for docs in documents_dir().into_iter().chain(std::env::var("USERPROFILE").ok().map(|h| PathBuf::from(h).join("Documents"))) {
        let base = docs.join("RUNE").join("Ubisoft Connect").join("achievements");
        for u in fs::read_dir(&base).into_iter().flatten().flatten() {
            let f = u.path().join(id).join("achievements.cfg");
            if f.is_file() && !v.contains(&f) { v.push(f); }
        }
    }
    v
}
/// LumaPlay's records of a game (the registry): (user's key, values: name, won).
fn lumaplay(id: &str) -> Vec<(String, Vec<(String, bool)>)> {
    #[cfg(windows)]
    {
        let root = r"HKEY_CURRENT_USER\SOFTWARE\LumaPlay";
        return reg_subkeys(root).into_iter().filter_map(|u| {
            let key = format!("{root}\\{u}\\{id}\\Achievements");
            let vals = reg_values(&key);
            if vals.is_empty() { return None; }
            Some((key, vals.into_iter().filter(|(n, _)| !n.eq_ignore_ascii_case("(Default)")).map(|(n, v)| {
                let t = v.split_whitespace().next().unwrap_or("").to_lowercase();
                let on = if let Some(h) = t.strip_prefix("0x") { u64::from_str_radix(h, 16).map(|x| x > 0).unwrap_or(false) } else { t.parse::<i64>().map(|x| x > 0).unwrap_or(matches!(t.as_str(), "true" | "yes" | "unlocked" | "earned")) };
                (n, on)
            }).collect()))
        }).collect();
    }
    #[allow(unreachable_code)]
    { let _ = id; Vec::new() }
}
/// A registry key's values as a stamp (they changed: read again), for "reg:" files.
pub(super) fn reg_stamp(p: &Path) -> Option<SystemTime> {
    let k = p.to_string_lossy().strip_prefix("reg:")?.to_string();
    #[cfg(windows)]
    { let v = reg_values(&k); let h = fnv(&format!("{v:?}")); return Some(UNIX_EPOCH + Duration::from_secs(u64::from_str_radix(&h[..h.len().min(12)], 16).unwrap_or(0))); }
    #[allow(unreachable_code)]
    { let _ = k; None }
}

/// A game played with a Ubisoft Connect emulator: its app ID (its .ini, else its name when an
/// emulator has files of it), its list (Ubisoft Connect's when it's here), its files.
pub(super) fn uplay_emu_source(dirs: &[PathBuf], title: &str) -> Option<Local> {
    let by_ini = uplay_id_in(dirs);
    let id = by_ini.clone().or_else(|| {
        let want = clean_title(title);
        uplay_map().iter().filter(|(_, n, _)| crate::gameart::likeness(&want, &clean_title(n)) >= 0.9).map(|(i, ..)| i.clone())
            .find(|i| !uplay_saves(i).is_empty() || !lumaplay(i).is_empty())
    })?;
    let mut won = uplay_saves(&id);
    for (key, _) in lumaplay(&id) { won.push(PathBuf::from(format!("reg:{key}"))); }
    if by_ini.is_none() && won.is_empty() { return None; }
    let list = ubisoft_local(&id).map(|l| l.list).unwrap_or_default();
    Some(Local { kind: "uplayemu".into(), id, list, won })
}
/// What a Ubisoft Connect emulator's files say is won, by the achievements' numbers.
fn uplay_emu_won(l: &Local) -> HashMap<String, i64> {
    let mut won: HashMap<String, i64> = HashMap::new();
    let mut add = |k: &str, t: i64| { let e = won.entry(uplay_norm(k)).or_insert(t); if *e == 0 || (t > 0 && t < *e) { *e = t; } };
    for f in &l.won {
        let s = f.to_string_lossy();
        if s.starts_with("reg:") { continue; }
        if f.extension().map(|e| e.eq_ignore_ascii_case("cfg")).unwrap_or(false) {
            if let Ok(b) = fs::read(f) { for (k, t) in rune_won(&String::from_utf8_lossy(&b)) { add(&k, t); } }
        } else { for (k, t) in parse_emu(f) { add(&k, t); } }
    }
    for (_, vals) in lumaplay(&l.id) { for (n, on) in vals { if on { add(&n, 0); } } }
    won
}
pub(super) fn uplay_emu_set(tdir: &Path, l: &Local, web: bool) -> Option<Vec<Trophy>> {
    let won = uplay_emu_won(l);
    let when = |id: &str| won.get(&uplay_norm(id)).map(|t| if *t > 0 { *t } else { now() });
    // Ubisoft Connect's own list, when it's here
    if l.list.is_file() {
        let mut list = ubisoft_set(&tdir.join("local").join("ubisoft").join(safe(&l.id)), &Local { kind: "ubisoft".into(), id: l.id.clone(), list: l.list.clone(), won: vec![] })?;
        for t in list.iter_mut() { t.earned = when(&t.id); }
        return Some(list);
    }
    // else the same game's on Steam
    let steam = uplay_map().iter().find(|(i, ..)| *i == l.id).map(|(.., s)| s.clone()).filter(|s| !s.is_empty())?;
    let list = steam_web_schema(tdir, &steam, web);
    if list.is_empty() { return None; }
    Some(list.into_iter().map(|a| Trophy { earned: when(&a.api), grade: grade_for(a.pct).into(), id: a.api, name: a.name, desc: a.desc, hidden: a.hidden,
        icon: String::new(), src: a.icon, pct: a.pct, auto_plat: false, addon: false }).collect())
}

// --------------------------------------------------------- GOG and Epic

/// The files GOG Galaxy emulators keep a product's achievements in.
pub fn gog_emu_files(pid: &str, dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut v = Vec::new();
    let names = ["achievements.json", "achievements.ini", "Achievements.ini"];
    let mut push = |f: PathBuf| { if f.is_file() && !v.contains(&f) { v.push(f); } };
    if let Ok(a) = std::env::var("APPDATA") {
        for u in fs::read_dir(PathBuf::from(a).join("NemirtingasGalaxyEmu")).into_iter().flatten().flatten() {
            for n in names { push(u.path().join(pid).join(n)); }
        }
    }
    if let Ok(l) = std::env::var("LOCALAPPDATA") {
        let d = PathBuf::from(l).join("UniverseLAN").join(pid);
        for n in names { push(d.join("UniverseLANData").join(n)); push(d.join(n)); }
    }
    // (UniverseLAN kept with the game: next to its UniverseLAN.ini)
    for d in dirs {
        if crate::ps3::child_ci(d, "UniverseLAN.ini").is_some() { for n in names { push(d.join("UniverseLANData").join(n)); } }
    }
    v
}
/// The files Epic Games' emulator keeps a game's achievements in (by its namespace or its ID).
pub fn epic_emu_files(ids: &[&str]) -> Vec<PathBuf> {
    let mut v = Vec::new();
    if let Ok(a) = std::env::var("APPDATA") {
        for u in fs::read_dir(PathBuf::from(a).join("NemirtingasEpicEmu")).into_iter().flatten().flatten() {
            for id in ids.iter().filter(|i| !i.is_empty()) {
                for n in ["achievements.json", "achievements.ini"] { let f = u.path().join(id).join(n); if f.is_file() && !v.contains(&f) { v.push(f); } }
            }
        }
    }
    v
}
/// Whether a copy of a game is played with a store's emulator -- its folders (or the ones just under
/// them) hold one --: its trophies are that emulator's, never the store account's. `store`: "steam",
/// "epic" or "gog". (Steam: Goldberg / GSE's steam_settings, the emulators' own .ini -- CODEX, RUNE,
/// SmartSteamEmu, ALI213, Hoodlum, DARKSiDERS, OnlineFix, TENOKE, ColdClient --; CreamAPI and
/// GreenLuma unlock a game in Steam itself: Steam's. Epic Games: Nemirtingas' Epic emulator. GOG:
/// Nemirtingas' Galaxy emulator, UniverseLAN.)
pub fn copy_has_emu(store: &str, dirs: &[PathBuf]) -> bool {
    // (looked at again after a minute at most: the watch asks every moment)
    static SEEN: Mutex<Option<HashMap<String, (Instant, bool)>>> = Mutex::new(None);
    let k = format!("{store}|{dirs:?}");
    if let Some((at, v)) = SEEN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&k).copied()) { if at.elapsed() < Duration::from_secs(60) { return v; } }
    let v = copy_has_emu_now(store, dirs);
    let mut g = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let m = g.get_or_insert_with(HashMap::new);
    if m.len() > 512 { m.clear(); }
    m.insert(k, (Instant::now(), v));
    v
}
fn copy_has_emu_now(store: &str, dirs: &[PathBuf]) -> bool {
    let (files, folders, prefix): (&[&str], &[&str], &str) = match store {
        "steam" => (&["steam_emu.ini", "SmartSteamEmu.ini", "ALI213.ini", "valve.ini", "SteamConfig.ini", "hlm.ini", "ds.ini", "steam_api.ini",
            "OnlineFix.ini", "ColdClientLoader.ini", "tenoke.ini", "Plugins/x86_64/tenoke.ini", "Plugins/tenoke.ini"], &["steam_settings", "SmartSteamEmu"], ""),
        "epic" => (&[], &["nepice_settings"], "nemirtingasepicemu"),
        "gog" => (&["UniverseLAN.ini"], &["ngalaxye_settings"], "nemirtingasgalaxyemu"),
        _ => return false,
    };
    for d in dirs {
        let mut look = vec![d.clone()];
        for e in fs::read_dir(d).into_iter().flatten().flatten().take(64) { if e.path().is_dir() { look.push(e.path()); } }
        for l in &look {
            if files.iter().any(|f| if f.contains('/') { l.join(f).is_file() } else { crate::ps3::child_ci(l, f).map(|p| p.is_file()).unwrap_or(false) }) { return true; }
            if folders.iter().any(|f| crate::ps3::child_ci(l, f).map(|p| p.is_dir()).unwrap_or(false)) { return true; }
            if !prefix.is_empty() && fs::read_dir(l).into_iter().flatten().flatten().take(256).any(|e| e.file_name().to_string_lossy().to_lowercase().starts_with(prefix)) { return true; }
        }
    }
    false
}
/// What emulators' files say is won, put on a store's list (by the achievements' keys).
pub fn emu_won_onto(list: &mut [Trophy], files: &[PathBuf]) {
    let mut won: HashMap<String, i64> = HashMap::new();
    for f in files { for (k, t) in parse_emu(f) { let e = won.entry(k.to_lowercase()).or_insert(t); if *e == 0 || (t > 0 && t < *e) { *e = t; } } }
    for t in list.iter_mut() {
        if t.earned.is_some() { continue; }
        if let Some(w) = won.get(&t.id.to_lowercase()) { t.earned = Some(if *w > 0 { *w } else { now() }); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ubisoft_emulators() {
        assert_eq!([uplay_norm("Ach_12"), uplay_norm("ACH_SomeName_007"), uplay_norm("12"), uplay_norm("012"), uplay_norm("BOSS_KILL")], ["12", "7", "12", "12", "boss_kill"]);
        assert!(uplay_map().iter().any(|(i, n, s)| i == "4" && n == "Assassin's Creed II" && s == "33230"));
        let cfg = "\"achievements\"\n{\n  \"1\" { \"earned\" \"1\" \"time\" \"1700000000\" }\n  \"2\" { \"earned\" \"0\" }\n  // a comment\n  \"3\" { \"earned\" \"true\" \"time\" \"1765000000000\" }\n}";
        assert_eq!(rune_won(cfg), HashMap::from([("1".to_string(), 1700000000), ("3".to_string(), 1765000000)]));
        let root = std::env::temp_dir().join(format!("xmb_uplayemu_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root); fs::create_dir_all(&root).unwrap();
        fs::write(root.join("uplay_r1.ini"), "[Uplay]\nAppId=635\nUsername=x\n").unwrap();
        assert_eq!(uplay_id_in(&[root.clone()]).as_deref(), Some("635"));
        fs::write(root.join("uplay_r1.ini"), "[Settings]\nGameId = \"4\"\n").unwrap();
        assert_eq!(uplay_id_in(&[root.clone()]).as_deref(), Some("4"));
        assert!(uplay_id_in(&[root.join("nothing")]).is_none());
        // on a store's list: by its keys (any case), a won one stays as it was
        let f = root.join("achievements.json");
        fs::write(&f, r#"{"ACH_A": {"earned": true, "earned_time": 1700000000}, "ach_b": {"earned": true, "earned_time": 0}}"#).unwrap();
        let mk = |id: &str, e: Option<i64>| Trophy { id: id.into(), earned: e, ..Default::default() };
        let mut l = vec![mk("ach_a", None), mk("ACH_B", None), mk("ACH_C", None), mk("ACH_D", Some(5))];
        emu_won_onto(&mut l, &[f]);
        assert_eq!(l[0].earned, Some(1700000000));
        assert!(l[1].earned.unwrap() > 1_700_000_000, "won, no time: now");
        assert_eq!((l[2].earned, l[3].earned), (None, Some(5)));
        let _ = fs::remove_dir_all(&root);
    }
}
