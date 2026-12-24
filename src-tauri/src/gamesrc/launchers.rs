//! Game recognition: games of other launchers (Epic Games, GOG, Amazon Games, Battle.net) started
//! through their own launcher.

use super::*;

// ------------------------------------------------------ other launchers ----
//
// Games installed by other launchers leave their details in the game's own
// folder (and, for Epic Games, in its launcher's record of it):
//   • Epic Games: .egstore\*.mancpn (its namespace, item id and app name):
//     started through the Epic Games Launcher, as its own shortcuts do
//     (com.epicgames.launcher://apps/<ns>%3A<item>%3A<app>?action=launch);
//     an .egstore with only Epic's manifest (.manifest: its app name): by its
//     app name (com.epicgames.launcher://apps/<app>?action=launch) -- the
//     .egstore in the game's folder or in the folder of its program; the
//     Epic Games Launcher's record of it first (%ProgramData%\Epic\
//     EpicGamesLauncher\Data\Manifests\<its manifest's name>.item: the link
//     its shortcuts use), an add-on installed with it left out;
//   • GOG: goggame-<id>.info: the game's own play task (its program,
//     arguments: DOSBox and ScummVM games need theirs), as GOG Galaxy does;
//   • Amazon Games: fuel.json (its program and arguments);
//   • Battle.net: a .build.info, and the game's program (Wow.exe,
//     Overwatch.exe…): started by Battle.net (Battle.net.exe --exec="launch
//     <code>"), as Blizzard's games refuse to start on their own.
// EA app and Ubisoft Connect games start their launchers themselves when
// their program is started, so they're started from it as before.

/// How a game found in a source folder is started when a launcher installed it.
#[derive(Debug, Clone, PartialEq)]
pub struct StoreLaunch {
    pub store: &'static str,
    /// started through this link (Steam, Epic Games)...
    pub url: Option<String>,
    /// ...or this program, with these arguments (GOG, Amazon, Battle.net)
    pub program: Option<PathBuf>,
    pub args: Vec<String>,
    /// the name the launcher gives it
    pub title: Option<String>,
    pub id: String,
}

/// A command line's arguments ("a b" "c" → [a b, c]).
pub(crate) fn split_args(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut q, mut any) = (Vec::new(), String::new(), false, false);
    for c in s.chars() {
        match c {
            '"' => { q = !q; any = true; }
            c if c.is_whitespace() && !q => { if any { out.push(std::mem::take(&mut cur)); any = false; } }
            c => { cur.push(c); any = true; }
        }
    }
    if any { out.push(cur); }
    out
}
pub(super) fn json_at(p: &Path) -> Option<serde_json::Value> {
    let t = fs::read_to_string(p).ok()?;
    serde_json::from_str(t.trim_start_matches('\u{feff}')).ok()
}
pub(super) fn rel_path(dir: &Path, p: &str) -> PathBuf { dir.join(p.replace(['\\', '/'], std::path::MAIN_SEPARATOR_STR)) }

/// A game Epic Games installed (started through the Epic Games Launcher: its overlay, its sign-in and
/// its achievements come with it -- its program started by itself has none of them). Its .egstore
/// folder is where Epic installed it: the game's folder, or the folder its program is in, or one
/// between (a game kept in a folder of its own: Doki Doki Literature Club Plus!\DokiDokiLitClubPlus).
pub(super) fn epic_launch(gd: &Path, exe: &Path) -> Option<StoreLaunch> { epic_launch_with(gd, exe, epic_items_dir().as_deref()) }
/// Where the Epic Games Launcher keeps its record of each game it installed: one .item for each of
/// the game's .egstore manifests, by the same name (%ProgramData%\Epic\EpicGamesLauncher\Data\Manifests).
pub(crate) fn epic_items_dir() -> Option<PathBuf> {
    std::env::var("ProgramData").ok().map(|p| PathBuf::from(p).join("Epic").join("EpicGamesLauncher").join("Data").join("Manifests")).filter(|d| d.is_dir())
}
/// The link Epic's own shortcuts use for a game, from Epic's record of it (its .item): its
/// namespace, item and app name as the Epic Games Launcher knows them. An add-on installed with a
/// game in the same folder (Fortnite's "Save the World Content": no program, its main game named) is
/// not the game: None.
pub(crate) fn epic_item_link(item: &Path) -> Option<(String, String, Option<String>)> {
    let v = json_at(item)?;
    let g = |k: &str| v[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
    if g("MainGameAppName").is_some() || g("LaunchExecutable").is_none() || v["bIsExecutable"].as_bool() == Some(false) { return None; }
    let (ns, it, app) = (g("CatalogNamespace")?, g("CatalogItemId")?, g("AppName")?);
    Some((format!("com.epicgames.launcher://apps/{ns}%3A{it}%3A{app}?action=launch&silent=true"), app, g("DisplayName")))
}
pub(super) fn epic_launch_with(gd: &Path, exe: &Path, items: Option<&Path>) -> Option<StoreLaunch> {
    let mut stores: Vec<PathBuf> = vec![gd.join(".egstore")];
    for a in exe.ancestors().skip(1) {
        if !a.starts_with(gd) || a == gd { break; }
        stores.push(a.join(".egstore"));
    }
    let make = |url: String, app: String| StoreLaunch { store: "Epic Games", url: Some(url), program: None, args: vec![], title: None, id: app };
    // (its .mancpn: the link Epic's own shortcuts use)
    for st in &stores {
        for e in fs::read_dir(st).into_iter().flatten().flatten() {
            if !e.file_name().to_string_lossy().to_lowercase().ends_with(".mancpn") { continue; }
            let Some(v) = json_at(&e.path()) else { continue };
            let g = |k: &str| v[k].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
            let (Some(ns), Some(item), Some(app)) = (g("CatalogNamespace"), g("CatalogItemId"), g("AppName")) else { continue };
            return Some(make(format!("com.epicgames.launcher://apps/{ns}%3A{item}%3A{app}?action=launch&silent=true"), app));
        }
    }
    // (its manifests -- the game's, and an add-on's installed with it (Fortnite) -- in name order, as
    // read_dir doesn't promise one)
    let mut mans: Vec<PathBuf> = stores.iter().flat_map(|st| fs::read_dir(st).into_iter().flatten().flatten().map(|e| e.path()))
        .filter(|p| p.extension().map(|x| x.to_string_lossy().eq_ignore_ascii_case("manifest")).unwrap_or(false)).collect();
    mans.sort();
    // (Epic's record of it, by its manifest's name: the link its own shortcuts use, the add-ons left out)
    if let Some(items) = items {
        for m in &mans {
            let Some(stem) = m.file_stem() else { continue };
            if let Some((url, app, name)) = epic_item_link(&items.join(format!("{}.item", stem.to_string_lossy()))) { let mut sl = make(url, app); sl.title = name; return Some(sl); }
        }
    }
    // (only Epic's manifest of it: its app name -- the link by the app name alone; the manifest with a
    // program first: an add-on's has none)
    let read: Vec<(String, String)> = mans.iter().filter_map(|m| epic_manifest_app(m)).collect();
    if let Some((app, _)) = read.iter().find(|(_, exe)| !exe.trim().is_empty()).or_else(|| read.first()) {
        return Some(make(format!("com.epicgames.launcher://apps/{app}?action=launch&silent=true"), app.clone()));
    }
    None
}
/// A game's Epic Games link made again, at its start, from its folder's files and Epic's record (one
/// recognized before, with an add-on's link -- Fortnite's, after an update put one in its folder --,
/// isn't recognized again until its folder changes): the right link, written to its game.json when it
/// changed. None: not an Epic Games game, or nothing to make it from.
pub fn epic_relink(folder: &Path) -> Option<String> {
    let f = folder.join("game.json");
    let mut meta: serde_json::Map<String, serde_json::Value> = json_at(&f)?.as_object()?.clone();
    let old = meta.get("launch")?.as_str()?.to_string();
    if !old.starts_with("com.epicgames.launcher://") { return None; }
    let gd = PathBuf::from(meta.get("sourceDir")?.as_str()?);
    let exe = PathBuf::from(meta.get("sourceExe").and_then(|v| v.as_str()).unwrap_or(""));
    if !gd.is_dir() { return None; }
    let url = epic_launch(&gd, &exe)?.url?;
    if url != old {
        crate::log::line("INFO", "game", &format!("Epic Games link made again from Epic's record: {url} (it was {old})"));
        meta.insert("launch".into(), url.clone().into());
        if let Ok(t) = serde_json::to_string_pretty(&serde_json::Value::Object(meta)) { let _ = crate::paths::write_whole(&f, t); }
    }
    Some(url)
}
/// An Epic Games manifest's app name and program (its AppName and LaunchExe): the JSON kind, or the
/// binary one (its header -- 0x44BEC00C --, then its data, zlib-packed, starting with its meta:
/// sizes and versions, then the app's ID, its name, its build and its program, as strings).
pub(crate) fn epic_manifest_app(p: &Path) -> Option<(String, String)> {
    let b = fs::read(p).ok()?;
    let ok = |s: String| { let s = s.trim().to_string(); (!s.is_empty() && s.len() <= 128 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')).then_some(s) };
    if b.first().map(|c| *c == b'{').unwrap_or(false) || b.starts_with(&[0xEF, 0xBB, 0xBF]) {
        let v: serde_json::Value = serde_json::from_slice(b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&b)).ok()?;
        let app = ok(v["AppNameString"].as_str()?.to_string())?;
        return Some((app, v["LaunchExeString"].as_str().unwrap_or("").to_string()));
    }
    let u32_at = |d: &[u8], o: usize| d.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]));
    if u32_at(&b, 0)? != 0x44BE_C00C { return None; }
    let header = u32_at(&b, 4)? as usize;
    let (raw, packed) = (u32_at(&b, 8)? as usize, u32_at(&b, 12)? as usize);
    let stored = *b.get(36)?;
    let body = b.get(header..)?;
    let data: Vec<u8> = if stored & 1 != 0 {
        use std::io::Read;
        let mut out = Vec::with_capacity(raw.min(64 << 20));
        flate2::read::ZlibDecoder::new(body.get(..packed.min(body.len()))?).take(64 << 20).read_to_end(&mut out).ok()?;
        out
    } else if stored & 2 != 0 { return None; } else { body.to_vec() };
    // (an FString: its length -- negative: that many UTF-16 characters --, then its characters and a nul)
    let fstr = |o: &mut usize| -> Option<String> {
        let n = u32_at(&data, *o)? as i32; *o += 4;
        let s = if n < 0 {
            let k = (-(n as i64)) as usize * 2; let w = data.get(*o..*o + k)?; *o += k;
            String::from_utf16_lossy(&w.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
        } else {
            let k = n as usize; let w = data.get(*o..*o + k)?; *o += k;
            w.iter().map(|&c| c as char).collect()
        };
        Some(s.trim_end_matches('\0').to_string())
    };
    // (meta: its size, data version, feature level, whether it's file data, the app's ID)
    let mut o = 4 + 1 + 4 + 1 + 4;
    let app = ok(fstr(&mut o)?)?;
    let _build = fstr(&mut o)?;
    let exe = fstr(&mut o).unwrap_or_default();
    Some((app, exe))
}
pub(super) fn gog_launch(gd: &Path) -> Option<StoreLaunch> {
    for e in fs::read_dir(gd).ok()?.flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if !(n.starts_with("goggame-") && n.ends_with(".info")) { continue; }
        let Some(v) = json_at(&e.path()) else { continue };
        let tasks = v["playTasks"].as_array().cloned().unwrap_or_default();
        let Some(t) = tasks.iter().find(|t| t["isPrimary"].as_bool() == Some(true)).or_else(|| tasks.first()) else { continue };
        let id = v["gameId"].as_str().unwrap_or("").to_string();
        let title = v["name"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
        if t["type"].as_str() == Some("URLTask") {
            let Some(link) = t["link"].as_str().filter(|l| !l.is_empty()) else { continue };
            return Some(StoreLaunch { store: "GOG", url: Some(link.to_string()), program: None, args: vec![], title, id });
        }
        let Some(path) = t["path"].as_str().filter(|p| !p.is_empty()) else { continue };
        let prog = rel_path(gd, path);
        if !prog.is_file() { continue; }
        return Some(StoreLaunch { store: "GOG", url: None, program: Some(prog), args: split_args(t["arguments"].as_str().unwrap_or("")), title, id });
    }
    None
}
pub(super) fn amazon_launch(gd: &Path) -> Option<StoreLaunch> {
    let v = json_at(&gd.join("fuel.json"))?;
    let cmd = v["Main"]["Command"].as_str().filter(|c| !c.is_empty())?;
    let prog = rel_path(gd, cmd);
    if !prog.is_file() { return None; }
    let args = v["Main"]["Args"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).filter(|x| !x.is_empty()).collect()).unwrap_or_default();
    Some(StoreLaunch { store: "Amazon Games", url: None, program: Some(prog), args, title: None, id: String::new() })
}
/// Battle.net's games, by their program: the code Battle.net starts them by.
pub(super) const BNET_GAMES: &[(&str, &str)] = &[
    ("wow.exe", "WoW"), ("overwatch.exe", "Pro"), ("diablo iv.exe", "Fen"), ("d2r.exe", "OSI"), ("hearthstone.exe", "WTCG"),
    ("diablo iii64.exe", "D3"), ("diablo iii.exe", "D3"), ("starcraft ii.exe", "S2"), ("sc2_x64.exe", "S2"), ("starcraft.exe", "S1"),
    ("heroes of the storm.exe", "Hero"), ("heroesofthestorm_x64.exe", "Hero"), ("warcraft iii.exe", "W3"), ("blackops4.exe", "VIPR"),
    ("modernwarfare.exe", "ODIN"), ("blackopscoldwar.exe", "ZEUS"), ("vanguard.exe", "FORE"),
];
pub(super) fn bnet_launch(gd: &Path, exe: &Path) -> Option<StoreLaunch> {
    if !(gd.join(".build.info").is_file() || gd.join(".product.db").is_file()) { return None; }
    // (the game's program, or another one of the list in its folder)
    let mut names: Vec<String> = vec![exe.file_name()?.to_string_lossy().to_lowercase()];
    let mut exes = Vec::new(); collect_exes(gd, 0, &mut exes);
    names.extend(exes.into_iter().filter_map(|(p, _, _)| p.file_name().map(|n| n.to_string_lossy().to_lowercase())));
    let code = names.iter().find_map(|n| BNET_GAMES.iter().find(|(e, _)| e == n).map(|(_, c)| *c))?;
    // Battle.net itself: where it's installed by default, or next to the game
    let mut places = Vec::new();
    for v in ["ProgramFiles(x86)", "ProgramFiles"] { if let Ok(p) = std::env::var(v) { places.push(PathBuf::from(p).join("Battle.net")); } }
    if let Some(up) = gd.parent() { places.push(up.join("Battle.net")); }
    let client = places.into_iter().map(|d| d.join("Battle.net.exe")).find(|p| p.is_file())?;
    Some(StoreLaunch { store: "Battle.net", url: None, program: Some(client), args: vec![format!("--exec=launch {code}")], title: None, id: code.into() })
}

/// How a game in `gd` (found by its program `exe`) is started when a launcher
/// installed it; None: from its program.
pub fn store_launch(gd: &Path, exe: &Path) -> Option<StoreLaunch> {
    if let Some((id, name)) = steam_app(gd) {
        return Some(StoreLaunch { store: "Steam", url: Some(steam_url(&id)), program: None, args: vec![], title: Some(name).filter(|n| !n.trim().is_empty()), id });
    }
    epic_launch(gd, exe).or_else(|| gog_launch(gd)).or_else(|| amazon_launch(gd)).or_else(|| bnet_launch(gd, exe))
}

/// Set how a game's folder starts it (game.json's keys) for a launcher.
pub(super) fn apply_store(meta: &mut serde_json::Map<String, serde_json::Value>, dir: &Path, title: &str, sl: &StoreLaunch, exe: &Path) {
    if let Some(u) = &sl.url {
        meta.insert("launch".into(), u.clone().into());
        meta.remove("args");
    } else if let Some(p) = &sl.program {
        let link = format!("{}.{}", safe_folder_name(title), crate::medialib::LINK_EXT);
        let _ = crate::medialib::write_link(&dir.join(&link), p);
        meta.insert("launch".into(), link.into());
        if sl.args.is_empty() { meta.remove("args"); } else { meta.insert("args".into(), sl.args.clone().into()); }
    }
    meta.insert("store".into(), sl.store.into());
    if sl.store == "Steam" { meta.insert("steamAppId".into(), sl.id.clone().into()); }
    meta.insert("sourceExe".into(), exe.display().to_string().into());
}

/// A game made before it was started through its launcher (the app's own
/// shortcut to its .exe): started through it now.
pub(super) fn upgrade_store(dir: &Path, game_dir: &Path, exe: &Path) {
    let Ok(t) = fs::read_to_string(dir.join("game.json")) else { return };
    let Ok(serde_json::Value::Object(mut meta)) = serde_json::from_str::<serde_json::Value>(&t) else { return };
    if meta.contains_key("store") { return; }
    let launch = meta.get("launch").and_then(|v| v.as_str()).unwrap_or("").to_string();
    // (only the app's own shortcut to this exe: a launch set by hand stays)
    if !launch.to_lowercase().ends_with(&format!(".{}", crate::medialib::LINK_EXT)) { return; }
    let link = dir.join(&launch);
    if crate::medialib::read_link(&link).map(|t| !t.eq(exe)).unwrap_or(true) { return; }
    let Some(sl) = store_launch(game_dir, exe) else { return };
    let _ = fs::remove_file(&link);
    let title = meta.get("title").and_then(|v| v.as_str()).unwrap_or("Game").to_string();
    apply_store(&mut meta, dir, &title, &sl, exe);
    let _ = crate::library::patch_meta(dir, &meta.into_iter().collect::<Vec<_>>().iter().map(|(k, v)| (k.as_str(), v.clone())).collect::<Vec<_>>());
}
