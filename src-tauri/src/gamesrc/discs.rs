//! Game Recognition's PS1, PS2, PSP, PS4, PS5 and Xbox 360 games found by their own files (disc
//! images, EBOOT.PBP, a PS4 / PS5 game's folder, an Xbox 360 game's image or package; see
//! emu/discs.rs), the way RPCS3's PS3 games are: their emulators (PCSX2, DuckStation, PPSSPP,
//! ShadPS4 -- or its launcher --, KytyPS5, Xenia) found in the game folders (or one a source folder
//! is inside, or the one an emulator shortcut starts), then each game a folder in content\Games
//! with a shortcut that starts it in its emulator.

use super::*;
use crate::emu::{self, Emu};
use std::collections::{HashMap, HashSet};

/// A game found by its own file: the source folder that led to it, its file, its console, and the
/// emulator whose own folder or list it was found in (that one starts it, as an RPCS3 its games).
pub(super) struct DiscGame { pub src: String, pub file: PathBuf, pub emu: Emu, pub own: Option<PathBuf>, pub xm: Option<emu::XmGame> }

fn slot(rec: &mut Record, e: Emu) -> &mut String {
    match e { Emu::Ps2 => &mut rec.pcsx2, Emu::Ps1 => &mut rec.duckstation, Emu::Psp => &mut rec.ppsspp,
        Emu::Ps4 => &mut rec.shadps4, Emu::Ps5 => &mut rec.kyty, Emu::X360 => &mut rec.xenia }
}
const ALL: [Emu; 6] = [Emu::Ps1, Emu::Ps2, Emu::Psp, Emu::Ps4, Emu::Ps5, Emu::X360];
fn console_emu(c: &str) -> Option<Emu> { ALL.into_iter().find(|e| e.console() == c) }

/// The emulators in a folder, and ShadPS4's launcher: the ShadPS4 it downloaded (which starts the
/// games) and the launcher itself (its folder and ShadPS4's settings are where the games are).
fn emus_in(dir: &Path) -> Vec<(Emu, PathBuf)> {
    // (Xenia Manager's Xenia versions first: the ones its games are started by, see emu/discs.rs)
    let mut v: Vec<(Emu, PathBuf)> = emu::xenia_manager_at(dir).map(|m| emu::xenia_manager_emus(&m).into_iter().map(|(_, x)| (Emu::X360, x)).collect()).unwrap_or_default();
    for (e, x) in emu::emus_at(dir) { if !v.iter().any(|(_, p)| *p == x) { v.push((e, x)); } }
    if let Some((launcher, got)) = emu::shadps4_launcher_at(dir) {
        if let Some(x) = got { if !v.iter().any(|(_, p)| *p == x) { v.push((Emu::Ps4, x)); } }
        v.push((Emu::Ps4, launcher));
    }
    v
}
fn log(msg: &str) { crate::log::line("INFO", "games", msg); }
fn warn(msg: &str) { crate::log::line("WARN", "games", msg); }

const LOOKS_VERSION: u32 = 2;
/// Where an emulator looks for its games, as one number (see dir_sig): its settings file, each
/// folder and the folders in it, its recent games.
fn looks_sig(l: &emu::EmuLooks) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    // (how its games are read: a new way looks through every emulator's places once again, its games made
    // before brought up to date -- 2: Xenia Manager's icons kept as RGB PNGs --)
    LOOKS_VERSION.hash(&mut h);
    l.ini.as_ref().and_then(|i| fs::read(i).ok()).hash(&mut h);
    for (f, d) in &l.folders {
        dir_sig(f).hash(&mut h);
        if *d > 0 {
            let mut subs: Vec<PathBuf> = fs::read_dir(f).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
            subs.sort();
            for s in subs.iter().take(500) { dir_sig(s).hash(&mut h); }
        }
    }
    for f in &l.files { (f.is_file(), fs::metadata(f).map(|m| m.len()).unwrap_or(0)).hash(&mut h); }
    h.finish()
}

/// The games found by their own files (see the top of this file). `dirs`: every game
/// folder found, `changed_dirs` the ones whose contents changed (only_changed); `lnk_emus` the
/// emulators the emulators' shortcuts start; `taken` the games those shortcuts start (path_key).
#[allow(clippy::too_many_arguments)]
pub(super) fn find_discs(sources: &[String], apps: &[String], dirs: &[(String, PathBuf)], changed_dirs: &HashSet<String>,
    src_changed: &HashSet<String>, lnk_emus: &[(String, PathBuf)], taken: &HashSet<String>, rec: &mut Record,
    old_sigs: &HashMap<String, u64>, new_sigs: &mut HashMap<String, u64>, only_changed: bool) -> Vec<DiscGame> {
    let is_apps = |s: &String| apps.iter().any(|a| a.eq_ignore_ascii_case(s));
    // the emulators: in a game folder (or a folder in it), one a source folder is inside, an emulator shortcut's
    let mut found: Vec<(String, Emu, PathBuf)> = Vec::new();
    let add = |src: &str, e: Emu, exe: PathBuf, found: &mut Vec<(String, Emu, PathBuf)>| {
        let k = path_key(&exe.display().to_string());
        if !found.iter().any(|(_, _, x)| path_key(&x.display().to_string()) == k) { found.push((src.to_string(), e, exe)); }
    };
    for (s, gd) in dirs {
        for (e, x) in emus_in(gd) { add(s, e, x, &mut found); }
        for sub in fs::read_dir(gd).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            for (e, x) in emus_in(&sub) { add(s, e, x, &mut found); }
        }
    }
    for s in sources.iter().filter(|s| !is_apps(s)) {
        for anc in Path::new(s).ancestors().take(4) { for (e, x) in emus_in(anc) { add(s, e, x, &mut found); } }
    }
    for (s, x) in lnk_emus {
        if let Some(e) = emu::emu_of(x) { if x.is_file() { add(s, e, x.clone(), &mut found); } }
    }
    // the one that starts each console's games found elsewhere: the one found before while it's
    // still there, otherwise the first one found now
    let mut emus_changed = false;
    for e in ALL {
        let was = slot(rec, e).clone();
        if !was.is_empty() && Path::new(&was).is_file() { continue; }
        // (the emulator itself: never ShadPS4's launcher)
        let now = found.iter().find(|(_, x, p)| *x == e && emu::emu_of(p) == Some(e)).map(|(_, _, p)| p.display().to_string()).unwrap_or_default();
        if now != was {
            if now.is_empty() { log(&format!("{} games: the {} found before ({was}) is gone", e.console(), emu::emu_name(e))); }
            else { log(&format!("{} games: {} found ({now}); it starts the {} games found by their own files", e.console(), emu::emu_name(e), e.console())); }
            *slot(rec, e) = now;
            emus_changed = true;
        }
    }
    // (an emulator found now: every place looked through again, for the games that had none to start them)
    let all = !only_changed || emus_changed;
    // (source folder, file, the console of the emulator whose list it's in, that emulator)
    let mut cands: Vec<(String, PathBuf, Option<Emu>, Option<PathBuf>)> = Vec::new();
    // loose in a source folder
    for s in sources.iter().filter(|s| !is_apps(s) && Path::new(s).is_dir() && (all || src_changed.contains(&path_key(s)))) {
        let mut v = Vec::new();
        let mut budget = 5000;
        emu::discs_under(Path::new(s), 0, &mut budget, &mut v);
        cands.extend(v.into_iter().map(|f| (s.clone(), f, None, None)));
    }
    // in a game folder that isn't a program's (nor an emulator's, nor a PS3 game's), and two folders down in it
    for (s, gd) in dirs {
        if !(all || changed_dirs.contains(&path_key(&gd.display().to_string()))) { continue; }
        if found.iter().any(|(_, _, x)| x.starts_with(gd)) { continue; }
        // (a PS4 / PS5 game's own folder)
        if let Some(eb) = emu::sce_game_eboot(gd) { cands.push((s.clone(), eb, None, None)); continue; }
        let mut v = Vec::new();
        let mut budget = 5000;
        emu::discs_under(gd, 2, &mut budget, &mut v);
        if v.is_empty() || crate::ps3::game_at(gd).is_some() || crate::ps3::find_rpcs3(gd).is_some() || main_exe(gd).is_some() { continue; }
        cands.extend(v.into_iter().map(|f| (s.clone(), f, None, None)));
    }
    // each emulator's own folder and the folders its settings list (and its recent games)
    for (s, e, exe) in &found {
        let looks = emu::emu_looks(*e, exe);
        let k = format!("emu:{}", path_key(&exe.display().to_string()));
        let sig = looks_sig(&looks);
        let again = all || old_sigs.get(&k) != Some(&sig);
        new_sigs.insert(k, sig);
        if !again { continue; }
        let n_dirs = looks.folders.len().saturating_sub(1);
        let launcher = emu::emu_of(exe).is_none();
        if launcher { log(&format!("ShadPS4's launcher ({}): {}", exe.display(), match emu::shadps4_downloaded(exe) {
            Some(x) => format!("the ShadPS4 it downloaded ({}) starts its games", x.display()),
            None => format!("no ShadPS4 downloaded in it yet (its version folders: {}): its games are found, and made once a version is downloaded in its Version Manager",
                emu::shadps4_version_dirs(exe).iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join("; ")),
        })); }
        match &looks.ini {
            Some(ini) => log(&format!("{} ({}): looking for {} games in its own folder, the {n_dirs} other folder(s) it uses or its settings ({}) list{}, and its {} recent game(s)",
                emu::emu_name(*e), exe.display(), e.console(), ini.display(),
                if n_dirs > 0 { format!(": {}", looks.folders.iter().skip(1).map(|(f, d)| format!("{}{}", f.display(), if *d > 1 { " (and the folders in it)" } else { "" })).collect::<Vec<_>>().join("; ")) } else { String::new() },
                looks.files.len())),
            None => log(&format!("{} ({}): no settings file of its own found; looking for {} games in its own folder{}",
                emu::emu_name(*e), exe.display(), e.console(), if n_dirs > 0 { " and its memory stick's games" } else { "" })),
        }
        let mut v = Vec::new();
        let mut budget = 20000;
        for (f, d) in &looks.folders {
            if !f.is_dir() { log(&format!("{}: the folder {} isn't there (a drive not connected?): skipped", emu::emu_name(*e), f.display())); continue; }
            emu::discs_under(f, *d, &mut budget, &mut v);
        }
        if budget == 0 { warn(&format!("{}: its folders hold over 20000 files and folders: only the first 20000 were looked at", emu::emu_name(*e))); }
        // (Xenia Manager's games: whatever file each one is)
        v.extend(looks.files.iter().filter(|f| f.is_file() && (emu::is_disc_file(f) || *e == Emu::X360)).cloned());
        // (kept with the source folder that led to the emulator: removing that folder forgets them too)
        cands.extend(v.into_iter().map(|f| (s.clone(), f, Some(*e), Some(exe.clone()))));
    }
    // (a game found both loose and in an emulator's own folder or list: as the emulator's -- started by it --)
    cands.sort_by_key(|c| c.3.is_none());
    // the games among the files (a .cue's tracks and a .m3u's discs aren't games of their own), each once
    let keep: HashSet<String> = emu::games_among(cands.iter().map(|c| c.1.clone()).collect()).into_iter().map(|f| path_key(&f.display().to_string())).collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    // (the files left alone, told once per folder: a folder of another console's discs is one line)
    let mut left: std::collections::BTreeMap<(String, &str), Vec<String>> = std::collections::BTreeMap::new();
    for (src, file, listed, own) in cands {
        let k = path_key(&file.display().to_string());
        if !keep.contains(&k) || !seen.insert(k.clone()) { continue; }
        // (an emulator shortcut starts it already)
        if taken.contains(&k) { continue; }
        // (made before: its console as then, its file not read again; deleted by the user: left alone)
        if let Some(en) = rec.entries.iter().find(|x| path_key(&x.exe) == k) {
            let made = crate::library::read_meta(Path::new(&en.folder)).and_then(|m| m.get("console").and_then(|v| v.as_str()).map(str::to_string));
            let Some(e) = made.as_deref().and_then(console_emu) else { continue };
            let own = own.filter(|x| emu::emu_of(x) == Some(e));
            let xm = xm_of(e, own.as_deref(), &file);
            // (Xenia Manager's game: started by the Xenia it gives it)
            let own = xm.as_ref().map(|x| x.exe.clone()).or(own);
            out.push(DiscGame { src, file, emu: e, own, xm });
            continue;
        }
        // (one in Xenia Manager's list: an Xbox 360 game, whatever its file)
        let xm_listed = listed == Some(Emu::X360) && own.as_deref().and_then(|x| emu::xenia_manager_game(x, &file)).is_some();
        match emu::disc_console(&file, listed).or(xm_listed.then_some(Emu::X360)) {
            Some(e) => {
                // (the emulator it was found with starts it, when it's that console's)
                let own = own.filter(|x| emu::emu_of(x) == Some(e));
                let xm = xm_of(e, own.as_deref(), &file);
                // (Xenia Manager's game: started by the Xenia it gives it)
                let own = xm.as_ref().map(|x| x.exe.clone()).or(own);
                out.push(DiscGame { src, file, emu: e, own, xm });
            }
            None => {
                let why = if file.extension().map(|x| x.eq_ignore_ascii_case("chd")).unwrap_or(false) {
                    match emu::chd_kind(&file) {
                        Some(emu::ChdKind::Cd) => "compressed CDs (.chd) whose console can't be told from them (in a folder named PS1, PSX, PS2 or PSP, or in DuckStation's or PCSX2's game folders, they're taken as that console's)",
                        Some(emu::ChdKind::Dvd) => "compressed DVDs (.chd) that couldn't be read",
                        Some(_) => "compressed discs (.chd) that aren't a CD or a DVD (another console's)",
                        None => "compressed discs (.chd) that couldn't be read",
                    }
                } else if file.file_name().map(|n| n.to_string_lossy().eq_ignore_ascii_case("eboot.bin")).unwrap_or(false) {
                    "PS4 / PS5 folders that aren't a game (an update, a patch or an add-on: their param.sfo's CATEGORY isn't gd, or their param.json isn't a game's)"
                } else if file.extension().is_none() {
                    "files in a Games on Demand folder (00007000) that aren't an Xbox 360 game's package"
                } else { "files that aren't a game's (no PSP_GAME, SYSTEM.CNF or PSX.EXE in them, not an Xbox 360 disc, or they couldn't be read)" };
                let dir = file.parent().map(|p| p.display().to_string()).unwrap_or_default();
                left.entry((dir, why)).or_default().push(file.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default());
            }
        }
    }
    for ((dir, why), names) in left {
        let shown = names.iter().take(5).cloned().collect::<Vec<_>>().join(", ");
        log(&format!("{dir}: {} {why}: left alone ({shown}{})", names.len(), if names.len() > 5 { ", …" } else { "" }));
    }
    out
}

/// A Xenia Manager game: what Xenia Manager keeps for it (its name, Title ID, artwork, settings).
fn xm_of(e: Emu, own: Option<&Path>, file: &Path) -> Option<emu::XmGame> {
    if e != Emu::X360 { return None; }
    emu::xenia_manager_game(own?, file)
}

/// A Xenia Manager game's icon (its Icon.ico's largest picture) and background (Background.jpg), as
/// the game's own (a PS3 game's ICON0 / PIC1's place: see gameart.rs). `over_only`: as fill_media_ex.
fn xm_media(dir: &Path, x: &emu::XmGame, over_only: bool) {
    use crate::gameart::{art_source, mark_source, may_replace, set_media, SRC_PS3};
    let ok = |kind: &str| !(over_only && art_source(dir, kind).is_none()) && may_replace(dir, kind, SRC_PS3);
    if ok("icon") {
        let png = x.icon.as_ref().and_then(|i| fs::read(i).ok()).and_then(|b| ico_largest(&b));
        if let Some(im) = png {
            let tmp = dir.join(".xm-icon.png");
            if im.save_with_format(&tmp, image::ImageFormat::Png).is_ok() && set_media(dir, "icon", Some(&tmp)).is_ok() { mark_source(dir, "icon", SRC_PS3); }
            let _ = fs::remove_file(&tmp);
        }
    }
    if ok("background") {
        if let Some(b) = &x.background { if set_media(dir, "background", Some(b)).is_ok() { mark_source(dir, "background", SRC_PS3); } }
    }
}

/// An .ico's largest picture. (Its pictures kept as PNG are read as any PNG -- Xenia Manager's are RGB,
/// which image's own .ico reading refuses --; one kept as a bitmap, by image's .ico reading.)
pub(super) fn ico_largest(b: &[u8]) -> Option<image::DynamicImage> {
    if b.len() < 6 || u16::from_le_bytes([b[2], b[3]]) != 1 { return None; }
    let n = u16::from_le_bytes([b[4], b[5]]) as usize;
    let mut best: Option<(u32, &[u8])> = None;
    for k in 0..n {
        let e = b.get(6 + 16 * k..22 + 16 * k)?;
        let side = |v: u8| if v == 0 { 256 } else { v as u32 };
        let (size, off) = (u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as usize, u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as usize);
        let Some(data) = b.get(off..off.saturating_add(size)) else { continue };
        let area = side(e[0]) * side(e[1]);
        if best.map(|(a, _)| area > a).unwrap_or(true) { best = Some((area, data)); }
    }
    let (_, data) = best?;
    if data.starts_with(b"\x89PNG") { return image::load_from_memory_with_format(data, image::ImageFormat::Png).ok(); }
    image::load_from_memory_with_format(b, image::ImageFormat::Ico).ok()
}

/// The games found by find_discs: a folder in content\Games for each new one (the ones made
/// before: their shortcut made again when the emulator it started is gone, their own media brought
/// up to date). Returns the folders made.
pub(super) fn add_discs(games: Vec<DiscGame>, rec: &mut Record, games_dir: &Path, ffmpeg: Option<&Path>, progress: &dyn Fn(usize)) -> Vec<PathBuf> {
    let mut added = Vec::new();
    // (the games no emulator starts yet, told once per console)
    let mut waiting: std::collections::BTreeMap<&str, (Emu, Vec<String>)> = std::collections::BTreeMap::new();
    for (k, g) in games.into_iter().enumerate() {
        progress(k);
        let key = g.file.display().to_string();
        let exe = g.own.clone().or_else(|| Some(PathBuf::from(slot(rec, g.emu).as_str())).filter(|p| p.is_file()));
        if let Some(en) = rec.entries.iter().find(|x| path_key(&x.exe) == path_key(&key)) {
            let d = PathBuf::from(&en.folder);
            if d.is_dir() {
                if let Some(x) = &exe { repair_disc_lnk(&d, &g, x); }
                emu_media(&d, &crate::emu::EmuLink { emu: g.emu, game: g.file.clone(), icon: None, exe: exe.clone().unwrap_or_default() }, ffmpeg, true);
                // (what it hasn't got yet too -- an icon its first look couldn't read --: never in place of one
                // chosen, changed or removed in Game Settings, see gameart.rs may_replace)
                if let Some(x) = &g.xm { xm_media(&d, x, false); }
            }
            continue;
        }
        let Some(exe) = exe else {
            waiting.entry(g.emu.console()).or_insert_with(|| (g.emu, Vec::new())).1.push(g.file.display().to_string());
            continue;
        };
        let Some(dir) = make_disc(&g, &exe, games_dir, ffmpeg) else { continue };
        let title = crate::library::read_meta(&dir).and_then(|m| m.get("title").and_then(|v| v.as_str()).map(str::to_string)).unwrap_or_default();
        rec.entries.push(Entry { exe: key, folder: dir.display().to_string(), title, source: g.src });
        added.push(dir);
    }
    for (console, (e, files)) in waiting {
        let shown = files.iter().take(5).cloned().collect::<Vec<_>>().join("; ");
        log(&format!("{} {console} game(s) found with no {} to start them yet ({shown}{}): their folders in content\\Games are made once {}",
            files.len(), emu::emu_name(e), if files.len() > 5 { "; …" } else { "" },
            if e == Emu::Ps4 { "a ShadPS4 is downloaded in its launcher's Version Manager (or ShadPS4's folder is in a source folder, or a source folder is inside it)".to_string() }
            else { format!("{}'s folder is in a source folder (or a source folder is inside it)", emu::emu_name(e)) }));
    }
    added
}

/// The game's name: its own (a PSP, PS4 or PS5 game's, a PS1 Classic's, an Xbox 360 Games on Demand
/// package's), or its file's (its folder's, for an EBOOT.PBP, an eboot.bin or a default.xex).
fn disc_title(file: &Path, own: Option<&crate::emu::OwnInfo>) -> String {
    if let Some(t) = own.map(|o| o.title.trim().to_string()).filter(|t| !t.is_empty()) { return t; }
    let stem = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    // (an EBOOT.PBP, a PS4 / PS5 game's eboot.bin, an extracted Xbox 360 game's default.xex: its folder's)
    let own_name = stem.eq_ignore_ascii_case("EBOOT") || (stem.eq_ignore_ascii_case("default") && file.extension().map(|x| x.eq_ignore_ascii_case("xex")).unwrap_or(false));
    let stem = if own_name { file.parent().and_then(Path::file_name).map(|n| n.to_string_lossy().to_string()).unwrap_or(stem) } else { stem };
    let t = clean_title(&stem);
    if t.is_empty() { stem } else { t }
}

/// The shortcut that starts a game in its emulator (its own icon when it has one: ICON0.PNG as an .ico).
fn write_disc_lnk(dir: &Path, title: &str, g: &DiscGame, exe: &Path, own: Option<&crate::emu::OwnInfo>) -> std::io::Result<String> {
    let link = format!("{}.lnk", safe_folder_name(title));
    let ico = dir.join("icon.ico");
    let has_ico = own.and_then(|o| crate::ps3::child_ci(&o.content, "ICON0.PNG")).and_then(|p| write_ico(&p, &ico)).is_some() || ico.is_file();
    let work = exe.parent().unwrap_or(Path::new("."));
    write_lnk(&dir.join(&link), exe, &emu::disc_args(g.emu, exe, &g.file), work, if has_ico { Some(ico.as_path()) } else { None }, title)?;
    Ok(link)
}

/// A folder in content\Games for a game found by its own file: its name, the shortcut that starts
/// it in its emulator, and its own media (see emu.rs).
fn make_disc(g: &DiscGame, exe: &Path, games_dir: &Path, ffmpeg: Option<&Path>) -> Option<PathBuf> {
    let own = crate::emu::own_info(&g.file);
    // (a Xenia Manager game: the name it gives it)
    let title = match g.xm.as_ref().map(|x| x.title.clone()).filter(|t| !t.is_empty()) { Some(t) => t, None => disc_title(&g.file, own.as_ref()) };
    let base = safe_folder_name(&title);
    let mut dir = games_dir.join(&base);
    let mut n = 2;
    while dir.exists() { dir = games_dir.join(format!("{base} ({n})")); n += 1; }
    if let Err(e) = fs::create_dir_all(&dir) { warn(&format!("{}: its folder {} couldn't be made: {e}", g.file.display(), dir.display())); return None; }
    let link = match write_disc_lnk(&dir, &title, g, exe, own.as_ref()) {
        Ok(l) => l,
        Err(e) => { warn(&format!("{}: its shortcut to {} couldn't be written in {}: {e}", g.file.display(), exe.display(), dir.display())); let _ = fs::remove_dir_all(&dir); return None; }
    };
    let mut meta = serde_json::Map::new();
    meta.insert("title".into(), title.clone().into());
    meta.insert("launch".into(), link.into());
    meta.insert("console".into(), g.emu.console().into());
    if let Some(o) = &own { if !o.title_id.is_empty() { meta.insert("titleId".into(), o.title_id.clone().into()); } }
    if let Some(x) = g.xm.as_ref().filter(|x| !x.title_id.is_empty() && !meta.contains_key("titleId")) { meta.insert("titleId".into(), x.title_id.clone().into()); }
    // (its own version, or none: never its emulator's)
    meta.insert("version".into(), own.as_ref().map(|o| o.version.clone()).unwrap_or_default().into());
    meta.insert("emuGame".into(), g.file.display().to_string().into());
    // (its shortcut is the app's: made again when its emulator moves)
    meta.insert("emuLnk".into(), true.into());
    if let Some(s) = g.file.parent() { meta.insert("sourceDir".into(), s.display().to_string().into()); }
    if let Err(e) = fs::write(dir.join("game.json"), serde_json::to_string_pretty(&serde_json::Value::Object(meta)).unwrap_or_default()) {
        warn(&format!("{}: its game.json couldn't be written in {}: {e}", g.file.display(), dir.display()));
        let _ = fs::remove_dir_all(&dir);
        return None;
    }
    emu_media(&dir, &crate::emu::EmuLink { emu: g.emu, game: g.file.clone(), icon: None, exe: exe.to_path_buf() }, ffmpeg, false);
    if let Some(x) = &g.xm { xm_media(&dir, x, false); }
    log(&format!("{} game found by its own file: {} → content\\Games\\{} (\"{title}\"), started by {} {}",
        g.emu.console(), g.file.display(), dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), exe.display(), emu::disc_args(g.emu, exe, &g.file)));
    Some(dir)
}

/// A game folder made by make_disc whose shortcut starts an emulator that's gone (moved, deleted):
/// made again for the one found now.
fn repair_disc_lnk(dir: &Path, g: &DiscGame, exe: &Path) {
    let Some(meta) = crate::library::read_meta(dir) else { return };
    if meta.get("emuLnk").and_then(|v| v.as_bool()) != Some(true) { return; }
    let launch = meta.get("launch").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let target = fs::read(dir.join(&launch)).ok().and_then(|b| parse_lnk(&b)).and_then(|l| l.target);
    if target.as_deref().map(|t| Path::new(t.trim().trim_matches('"')).is_file()).unwrap_or(false) { return; }
    let title = meta.get("title").and_then(|v| v.as_str()).unwrap_or("Game").to_string();
    let own = crate::emu::own_info(&g.file);
    if !launch.is_empty() { let _ = fs::remove_file(dir.join(&launch)); }
    match write_disc_lnk(dir, &title, g, exe, own.as_ref()) {
        Ok(link) => {
            let _ = crate::library::patch_meta(dir, &[("launch", link.into())]);
            log(&format!("{}: its shortcut started {} (gone): made again for {}", dir.display(), target.unwrap_or_default(), exe.display()));
        }
        Err(e) => warn(&format!("{}: its shortcut couldn't be made again for {}: {e}", dir.display(), exe.display())),
    }
}
