//! Game recognition: looking through the source folders (games, emulators' shortcuts, PS3 games,
//! PS1 / PS2 / PSP games by their own files: discs.rs) and making their folders in content/Games.

use super::*;

/// Find games in every source folder and create a content/Games folder for
/// each new one. Returns how many were added.
/// Returns the folders made for newly found games.
// (every folder as Games in Folders: the tests use it)
#[cfg(test)]
pub fn sync(sources: &[String], games_dir: &Path, record_file: &Path, ffmpeg: Option<&Path>, progress: &dyn Fn(usize, usize)) -> Vec<PathBuf> {
    sync_modes(sources, &[], games_dir, record_file, ffmpeg, progress)
}

/// The programs lying loose in a source folder read as "Separate Apps": each
/// .exe, .lnk and .url directly in it (installers, uninstallers and the like
/// left out, as inside games' folders).
pub fn app_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.is_file())
        .filter(|p| {
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            let stem = p.file_stem().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            matches!(ext.as_str(), "exe" | "lnk" | "url") && !SKIP_EXE.iter().any(|k| stem.contains(k))
        })
        .collect();
    v.sort();
    v
}

/// `sync`, with the source folders in `apps` read as "Separate Apps" (each
/// program lying loose in it is its own entry, see `app_files`) instead of
/// "Games in Folders" (the folder is one game, or each subfolder is one).
// (Game Recognition looks only at what changed now, sync_modes_ex: this, everything, only for the tests)
#[cfg(test)]
pub fn sync_modes(sources: &[String], apps: &[String], games_dir: &Path, record_file: &Path, ffmpeg: Option<&Path>, progress: &dyn Fn(usize, usize)) -> Vec<PathBuf> {
    sync_modes_ex(sources, apps, games_dir, record_file, ffmpeg, progress, false)
}

/// What each folder Game Recognition looked through held when it last did (see dir_sig), and
/// the RPCS3 installs found in game folders: with `only_changed`, the folders that hold the same
/// as then aren't searched again.
/// Kept beside the recognized games' list (game_sources_seen.json, seen_file), so after a restart
/// Game Recognition still looks only at what changed since it last looked.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Seen { pub(super) sigs: std::collections::HashMap<String, u64>, pub(super) roots: std::collections::HashMap<String, PathBuf>, #[serde(skip)] pub(super) loaded: bool }
pub(super) static SEEN: std::sync::LazyLock<std::sync::Mutex<Seen>> = std::sync::LazyLock::new(|| std::sync::Mutex::new(Seen::default()));
/// Where what Game Recognition saw is kept: beside the recognized games' list.
fn seen_file(record_file: &Path) -> PathBuf { record_file.with_file_name("game_sources_seen.json") }
/// What it saw, read from its file the first time (this session).
fn seen_load(record_file: &Path) {
    let mut g = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if g.loaded { return; }
    if let Some(s) = fs::read_to_string(seen_file(record_file)).ok().and_then(|t| serde_json::from_str::<Seen>(&t).ok()) { g.sigs = s.sigs; g.roots = s.roots; }
    g.loaded = true;
}
fn seen_save(record_file: &Path) {
    let g = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(t) = serde_json::to_string(&*g) { let _ = crate::paths::write_whole(&seen_file(record_file), t); }
}

/// What a folder holds, as one number: each file and folder in it (not further down), its
/// name, size and date. Anything added, removed, renamed or changed in it changes it.
pub fn dir_sig(d: &Path) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut v: Vec<(String, bool, u64, u128)> = fs::read_dir(d).into_iter().flatten().flatten().map(|e| {
        let m = e.metadata().ok();
        let t = m.as_ref().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_nanos()).unwrap_or(0);
        (e.file_name().to_string_lossy().into_owned(), m.as_ref().map(|m| m.is_dir()).unwrap_or(false), m.map(|m| m.len()).unwrap_or(0), t)
    }).collect();
    v.sort();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    d.exists().hash(&mut h);
    v.hash(&mut h);
    h.finish()
}
/// An RPCS3 install's games as one number: its folder, its dev_hdd0\game (games installed from
/// .pkg files), its games.yml lists.
pub(super) fn rpcs3_sig(root: &Path) -> u64 {
    let mut s = dir_sig(root) ^ dir_sig(&crate::ps3::hdd_dir(root).join("game")).rotate_left(7) ^ dir_sig(&root.join("config")).rotate_left(13);
    s ^= dir_sig(&root.join("dev_hdd0").join("game")).rotate_left(21);
    s
}

/// Game Recognition (see sync_modes); `only_changed`: only the folders whose contents changed
/// since it last looked (dir_sig) are searched again -- a new game folder, one whose files
/// changed, a source whose loose files changed, an RPCS3 with a game installed --; the others
/// are left as they are.
pub fn sync_modes_ex(sources: &[String], apps: &[String], games_dir: &Path, record_file: &Path, ffmpeg: Option<&Path>, progress: &dyn Fn(usize, usize), only_changed: bool) -> Vec<PathBuf> {
    let is_apps = |s: &String| apps.iter().any(|a| a.eq_ignore_ascii_case(s));
    // one search at a time: two at once (opening the Game column while a
    // folder is being added) would each make the same games and each save
    // only its own list, leaving games twice in the Game column
    let _one = SYNC.lock().unwrap_or_else(|e| e.into_inner());
    let mut rec = load_record(record_file);
    repair(games_dir, &mut rec);
    let mut added = Vec::new();
    // what each folder held when last looked through (also before a restart), and now
    seen_load(record_file);
    let (old_sigs, old_roots) = { let g = SEEN.lock().unwrap_or_else(|e| e.into_inner()); (g.sigs.clone(), g.roots.clone()) };
    // (a recognized game whose program is gone -- broken: moved, updated under another name --: its
    // folder looked through again, whether it changed or not)
    let broken: Vec<String> = rec.entries.iter().filter(|e| Path::new(&e.folder).is_dir() && !e.exe.is_empty() && !Path::new(&e.exe).exists())
        .map(|e| e.exe.clone()).collect();
    let mut new_sigs: std::collections::HashMap<String, u64> = std::collections::HashMap::new();
    let mut new_roots: std::collections::HashMap<String, PathBuf> = std::collections::HashMap::new();
    let mut changed = |key: String, sig: u64| -> bool {
        let c = !only_changed || old_sigs.get(&key) != Some(&sig);
        new_sigs.insert(key, sig);
        c
    };
    // (a source's own loose files -- disc images, shortcuts, its programs --: looked at when it changed)
    let src_changed: std::collections::HashSet<String> = sources.iter()
        // (its way of being read in the key: changed between Games in Folders and Separate Apps, it's
        // looked through again)
        .filter(|s| changed(format!("src:{}{}", path_key(s), if is_apps(s) { "|apps" } else { "" }), dir_sig(Path::new(s)))).map(|s| path_key(s)).collect();
    // each game folder once (a source inside another source finds it twice)
    let mut seen = std::collections::HashSet::new();
    let all: Vec<(String, PathBuf)> = sources.iter().filter(|s| Path::new(s).is_dir() && !is_apps(s))
        .flat_map(|s| game_dirs(Path::new(s)).into_iter().map(move |d| (s.clone(), d)))
        .filter(|(_, d)| seen.insert(d.canonicalize().unwrap_or_else(|_| d.clone()).display().to_string().to_lowercase()))
        .collect();
    // (every game folder, for the emulators in them: see discs.rs)
    let all_dirs = all.clone();
    // (a game folder looked through again when it changed, or the RPCS3 inside it did)
    let all: Vec<(String, PathBuf)> = all.into_iter().filter(|(_, d)| {
        let k = path_key(&d.display().to_string());
        let mut sig = dir_sig(d);
        if let Some(root) = old_roots.get(&k) { sig ^= rpcs3_sig(root); new_roots.insert(k.clone(), root.to_path_buf()); }
        let again = changed(format!("dir:{k}"), sig);
        again || broken.iter().any(|x| inside(x, &k))
    }).collect();
    // PS3 games: every game inside an RPCS3 install, and PS3 game folders
    // found in a source folder themselves (or one folder down)
    // (a game inside an RPCS3 install is started by that install's RPCS3: it keeps the game's
    // trophies, saves and settings in its own dev_hdd0 -- another one would keep its trophies
    // where the system doesn't look; the others by the last RPCS3 found)
    let mut ps3_games: Vec<(String, crate::ps3::Ps3Game, Option<PathBuf>)> = Vec::new();
    // (the RPCS3 installs whose games were read)
    let mut read_roots: Vec<String> = Vec::new();
    for (src, gd) in &all {
        if let Some(rp) = crate::ps3::find_rpcs3(gd) {
            rec.rpcs3 = rp.display().to_string();
            let root = rp.parent().map(Path::to_path_buf).unwrap_or_else(|| gd.clone());
            // (its installed games watched from now on, see Seen)
            let k = path_key(&gd.display().to_string());
            if !old_roots.contains_key(&k) { new_sigs.insert(format!("dir:{k}"), dir_sig(gd) ^ rpcs3_sig(&root)); }
            new_roots.insert(k, root.clone());
            read_roots.push(path_key(&root.display().to_string()));
            for g in crate::ps3::games_in(&root) { ps3_games.push((src.clone(), g, Some(rp.clone()))); }
        } else if let Some(g) = crate::ps3::game_at(gd) {
            ps3_games.push((src.clone(), g, None));
        } else if main_exe(gd).is_none() {
            // (PS3 game folders one folder down, and disc images (.iso) in it)
            for e in fs::read_dir(gd).into_iter().flatten().flatten() {
                if let Some(g) = crate::ps3::iso_game(&e.path()).or_else(|| crate::ps3::game_at(&e.path())) { ps3_games.push((src.clone(), g, None)); }
            }
        }
    }
    // disc images (.iso) loose in a source folder itself (a folder of games: only its folders are games)
    for s in sources.iter().filter(|s| !is_apps(s) && src_changed.contains(&path_key(s))) {
        for e in fs::read_dir(s).into_iter().flatten().flatten() {
            if let Some(g) = crate::ps3::iso_game(&e.path()) { ps3_games.push((s.clone(), g, None)); }
        }
    }
    // the RPCS3 that starts the disc images and game folders found (the last one found, or one a
    // source folder is inside, as its "games" folder): the games installed in it (from .pkg files,
    // in its dev_hdd0\game, and the ones in its own list) too, when it isn't a source itself
    for s in sources.iter().filter(|s| !is_apps(s)) {
        if Path::new(&rec.rpcs3).is_file() { break; }
        for anc in Path::new(s).ancestors().skip(1).take(3) {
            if let Some(rp) = crate::ps3::child_ci(anc, "rpcs3.exe").filter(|p| p.is_file()) { rec.rpcs3 = rp.display().to_string(); break; }
        }
    }
    if !ps3_games.is_empty() || sources.iter().any(|s| Path::new(s).ancestors().skip(1).take(3).any(|a| crate::ps3::child_ci(a, "rpcs3.exe").is_some())) {
        let rp = PathBuf::from(&rec.rpcs3);
        if let Some(root) = rp.parent().filter(|_| rp.is_file()) {
            let rk = format!("rpcs3:{}", path_key(&root.display().to_string()));
            let sig = rpcs3_sig(root);
            let again = !only_changed || old_sigs.get(&rk) != Some(&sig);
            new_sigs.insert(rk, sig);
            if again && !read_roots.contains(&path_key(&root.display().to_string())) {
                // (kept with the source folder that led to it: removing that folder forgets them too)
                let src = sources.iter().find(|s| Path::new(s).starts_with(root)).cloned()
                    .or_else(|| ps3_games.first().map(|(s, _, _)| s.clone())).unwrap_or_default();
                for g in crate::ps3::games_in(root) { ps3_games.push((src.clone(), g, Some(rp.clone()))); }
            }
        }
    }
    // (a game found twice -- its RPCS3 folder is a source, and the folder it's in too --: once)
    let mut seen_ps3 = std::collections::HashSet::new();
    ps3_games.retain(|(_, g, _)| seen_ps3.insert(path_key(&crate::ps3::key(g))));
    let rpcs3 = Some(PathBuf::from(&rec.rpcs3)).filter(|p| p.is_file());
    // the programs in the "Separate Apps" folders
    let app_list: Vec<(String, PathBuf)> = sources.iter().filter(|s| is_apps(s) && Path::new(s).is_dir() && src_changed.contains(&path_key(s)))
        .flat_map(|s| app_files(Path::new(s)).into_iter().map(move |f| (s.clone(), f)))
        .collect();
    // PS1, PS2 and PSP games: their emulators' shortcuts (PCSX2, DuckStation, PPSSPP), loose in a
    // source folder or in one of its folders, and in the "Separate Apps" folders
    let mut lnks: Vec<(String, PathBuf)> = Vec::new();
    let loose_lnks = |d: &Path| -> Vec<PathBuf> {
        let mut v: Vec<PathBuf> = fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().map(|x| x.eq_ignore_ascii_case("lnk")).unwrap_or(false)).collect();
        v.sort(); v
    };
    // (every shortcut: a game's name can be any word -- "Crash Bandicoot" --)
    for s in sources.iter().filter(|s| Path::new(s).is_dir() && src_changed.contains(&path_key(s))) { for l in loose_lnks(Path::new(s)) { lnks.push((s.clone(), l)); } }
    for (s, gd) in &all { for l in loose_lnks(gd) { lnks.push((s.clone(), l)); } }
    let mut seen_lnk = std::collections::HashSet::new();
    let mut seen_game = std::collections::HashSet::new();
    let emu_games: Vec<(String, PathBuf, crate::emu::EmuLink)> = lnks.into_iter()
        .filter(|(_, l)| seen_lnk.insert(path_key(&l.display().to_string())))
        .filter_map(|(s, l)| crate::emu::read_link(&l).map(|e| (s, l, e)))
        // (one game, however many shortcuts start it)
        .filter(|(_, _, e)| seen_game.insert(path_key(&e.game.display().to_string())))
        .collect();
    // (the emulators' shortcuts in the "Separate Apps" folders: games, not programs)
    let app_list: Vec<(String, PathBuf)> = app_list.into_iter()
        .filter(|(_, f)| !emu_games.iter().any(|(_, l, _)| l == f)).collect();
    // PS1, PS2 and PSP games found by their own files (disc images, EBOOT.PBP), started by their
    // emulators found the way RPCS3 is (see discs.rs)
    let changed_dirs: std::collections::HashSet<String> = all.iter().map(|(_, d)| path_key(&d.display().to_string())).collect();
    let lnk_emus: Vec<(String, PathBuf)> = emu_games.iter().map(|(s, _, e)| (s.clone(), e.exe.clone())).collect();
    let taken: std::collections::HashSet<String> = emu_games.iter().map(|(_, _, e)| path_key(&e.game.display().to_string())).collect();
    let disc_games = super::discs::find_discs(sources, apps, &all_dirs, &changed_dirs, &src_changed, &lnk_emus, &taken, &mut rec, &old_sigs, &mut new_sigs, only_changed);
    let total = all.len() + ps3_games.len() + emu_games.len() + disc_games.len() + app_list.len();
    progress(0, total);
    let base_n = all.len();
    for (j, (src, g, own)) in ps3_games.into_iter().enumerate() {
        progress(base_n + j, total);
        let key = crate::ps3::key(&g);
        // (the same file however its address is written: "G:\Games\x" and "G:/Games/x" are one)
        let rp_for = own.as_deref().or(rpcs3.as_deref());
        if let Some(e) = rec.entries.iter().find(|e| path_key(&e.exe) == path_key(&key)) {
            // (made before: started the way it should be now, e.g. by its
            // Title ID instead of its EBOOT.BIN, which RPCS3 couldn't decrypt, or by
            // the RPCS3 it's in)
            update_ps3_launch(Path::new(&e.folder), &g, rp_for, own.is_some());
            // (its own art over what the game databases found for it before)
            if !crate::gameart::is_home(Path::new(&e.folder)) { crate::ps3::fill_media_ex(Path::new(&e.folder), &g.content, ffmpeg, true); }
            continue;
        }
        let Some(dir) = make_ps3(&g, rp_for, games_dir, ffmpeg) else { continue };
        let title = if g.title.is_empty() { g.title_id.clone() } else { g.title.clone() };
        rec.entries.push(Entry { exe: key, folder: dir.display().to_string(), title, source: src });
        added.push(dir);
    }
    for (i, (src, gd)) in all.into_iter().enumerate() {
        progress(i, total);
        let src = &src;
        {
            // a PS3 game folder (not a PC game)
            if crate::ps3::game_at(&gd).is_some() { continue; }
            let Some(exe) = main_exe(&gd) else { continue };
            let exe_s = exe.display().to_string();
            // already made (or deleted by the user): leave it alone (a Steam
            // game made before is started through Steam now)
            if let Some(e) = rec.entries.iter().find(|e| path_key(&e.exe) == path_key(&exe_s)) {
                if Path::new(&e.folder).is_dir() { upgrade_store(Path::new(&e.folder), &gd, &exe); }
                continue;
            }
            // a game the user deleted, whose program is another one now (an
            // update, a launcher added next to it): still the deleted game.
            // It only comes back when its folder is removed from the system
            // and added again (remove_source forgets it).
            let gk = path_key(&gd.display().to_string());
            if rec.entries.iter().any(|e| !Path::new(&e.folder).is_dir() && inside(&e.exe, &gk)) { continue; }
            let store = store_launch(&gd, &exe);
            let vi = version_info(&exe);
            let folder_title = gd.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let title = [vi.product_name.clone(), vi.file_description.clone()]
                .into_iter()
                .flatten()
                .map(|s| s.trim().to_string())
                .find(|s| good_name(s))
                .unwrap_or_else(|| if folder_title.is_empty() {
                    exe.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
                } else { folder_title.clone() });
            // (a launcher's game: the name the launcher gives it)
            let title = store.as_ref().and_then(|sl| sl.title.clone()).unwrap_or(title);
            let title = clean_title(&title);
            let base = safe_folder_name(&title);
            let mut dir = games_dir.join(&base);
            let mut n = 2;
            while dir.exists() { dir = games_dir.join(format!("{base} ({n})")); n += 1; }
            if fs::create_dir_all(&dir).is_err() { continue; }
            let mut meta = serde_json::Map::new();
            meta.insert("title".into(), title.clone().into());
            // the game's shortcut (a small file pointing at the .exe, like the
            // media shortcuts), started through its game.json
            // (a game a launcher installed: started through it, see store_launch)
            if let Some(sl) = &store {
                apply_store(&mut meta, &dir, &title, sl, &exe);
            } else {
                let link = format!("{}.{}", safe_folder_name(&title), crate::medialib::LINK_EXT);
                let _ = crate::medialib::write_link(&dir.join(&link), &exe);
                meta.insert("launch".into(), link.into());
            }
            // a program on this computer: PC (the game databases may say otherwise)
            meta.insert("console".into(), "PC".into());
            // the game's own folder, where it was found
            meta.insert("sourceDir".into(), gd.display().to_string().into());
            // the rest (created, size, version, console…) is filled in by the
            // library scan the first time it sees this folder
            let _ = fs::write(dir.join("game.json"), serde_json::to_string_pretty(&serde_json::Value::Object(meta)).unwrap_or_default());
            if let Some(png) = icon_png(&exe, 0) {
                if fs::write(dir.join("icon.png"), png).is_ok() { crate::gameart::mark_source(&dir, "icon", crate::gameart::SRC_LOCAL); }
            }
            rec.entries.push(Entry { exe: exe_s, folder: dir.display().to_string(), title, source: src.clone() });
            added.push(dir);
        }
    }
    let base_e = total - app_list.len() - disc_games.len() - emu_games.len();
    for (k, (src, lnk, e)) in emu_games.into_iter().enumerate() {
        progress(base_e + k, total);
        let key = e.game.display().to_string();
        // already made (or deleted by the user), by its game or by this shortcut (made as a program
        // by an older version): leave it alone (its own media brought up to date)
        if let Some(en) = rec.entries.iter().find(|x| path_key(&x.exe) == path_key(&key) || path_key(&x.exe) == path_key(&lnk.display().to_string())) {
            let d = Path::new(&en.folder);
            if d.is_dir() { emu_media(d, &e, ffmpeg, true); }
            continue;
        }
        let Some(dir) = make_emu(&lnk, &e, games_dir, ffmpeg) else { continue };
        let title = crate::library::read_meta(&dir).and_then(|m| m.get("title").and_then(|v| v.as_str()).map(str::to_string)).unwrap_or_default();
        rec.entries.push(Entry { exe: key, folder: dir.display().to_string(), title, source: src });
        added.push(dir);
    }
    let base_d = total - app_list.len() - disc_games.len();
    added.extend(super::discs::add_discs(disc_games, &mut rec, games_dir, ffmpeg, &|k| progress(base_d + k, total)));
    let base_a = total - app_list.len();
    for (k, (src, f)) in app_list.into_iter().enumerate() {
        progress(base_a + k, total);
        let key = f.display().to_string();
        // already made (or deleted by the user): leave it alone
        if rec.entries.iter().any(|e| e.exe.eq_ignore_ascii_case(&key)) { continue; }
        let ext = f.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        let stem = f.file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        // the name: a program's own (its version info), or the file's
        let title = if ext == "exe" {
            let vi = version_info(&f);
            [vi.product_name, vi.file_description].into_iter().flatten().map(|s| s.trim().to_string()).find(|s| good_name(s)).unwrap_or(stem)
        } else { stem };
        let title = clean_title(&title);
        let base = safe_folder_name(&title);
        let mut dir = games_dir.join(&base);
        let mut n = 2;
        while dir.exists() { dir = games_dir.join(format!("{base} ({n})")); n += 1; }
        if fs::create_dir_all(&dir).is_err() { continue; }
        let mut meta = serde_json::Map::new();
        meta.insert("title".into(), title.clone().into());
        // (a shortcut to the program, the .lnk or the .url, started through game.json)
        let link = format!("{}.{}", safe_folder_name(&title), crate::medialib::LINK_EXT);
        let _ = crate::medialib::write_link(&dir.join(&link), &f);
        meta.insert("launch".into(), link.into());
        meta.insert("console".into(), "PC".into());
        meta.insert("sourceDir".into(), src.clone().into());
        let _ = fs::write(dir.join("game.json"), serde_json::to_string_pretty(&serde_json::Value::Object(meta)).unwrap_or_default());
        // its icon: the program's own, or the one its shortcut shows
        let icon = match ext.as_str() {
            "exe" => icon_png(&f, 0),
            "lnk" => shortcut_icon_source(&f).and_then(|(p, i)| icon_png(&p, i)),
            _ => None,
        };
        if let Some(png) = icon {
            if fs::write(dir.join("icon.png"), png).is_ok() { crate::gameart::mark_source(&dir, "icon", crate::gameart::SRC_LOCAL); }
        }
        rec.entries.push(Entry { exe: key, folder: dir.display().to_string(), title, source: src.clone() });
        added.push(dir);
    }
    progress(total, total);
    save_record(record_file, &rec);
    // (what each folder holds now, for the next look: only_changed; kept for after a restart too)
    { let mut g = SEEN.lock().unwrap_or_else(|e| e.into_inner()); g.sigs = new_sigs; g.roots = new_roots; }
    seen_save(record_file);
    // (the recognized games whose program is gone and wasn't found again: in the log)
    let still: Vec<&Entry> = rec.entries.iter().filter(|e| Path::new(&e.folder).is_dir() && !e.exe.is_empty() && !Path::new(&e.exe).exists()).collect();
    if !still.is_empty() {
        crate::log::line("INFO", "games", &format!("{} recognized game{} whose program is gone (deleted or moved): {}", still.len(), if still.len() == 1 { "" } else { "s" },
            still.iter().take(10).map(|e| format!("\"{}\" ({})", e.title, e.exe)).collect::<Vec<_>>().join(", ")));
    }
    added
}

/// A folder in content\Games for a PS1 / PS2 / PSP game an emulator's
/// shortcut starts: its name (a PSP game's own, otherwise the shortcut's), a
/// copy of the shortcut to start it, and its own media (see emu.rs).
pub(super) fn make_emu(lnk: &Path, e: &crate::emu::EmuLink, games_dir: &Path, ffmpeg: Option<&Path>) -> Option<PathBuf> {
    let own = crate::emu::own_info(&e.game);
    let stem = lnk.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let title = own.as_ref().map(|o| o.title.clone()).filter(|t| !t.is_empty()).unwrap_or_else(|| clean_title(&stem));
    let title = if title.is_empty() { stem } else { title };
    let base = safe_folder_name(&title);
    let mut dir = games_dir.join(&base);
    let mut n = 2;
    while dir.exists() { dir = games_dir.join(format!("{base} ({n})")); n += 1; }
    fs::create_dir_all(&dir).ok()?;
    let link = format!("{base}.lnk");
    if fs::copy(lnk, dir.join(&link)).is_err() { let _ = fs::remove_dir_all(&dir); return None; }
    let mut meta = serde_json::Map::new();
    meta.insert("title".into(), title.into());
    meta.insert("launch".into(), link.into());
    meta.insert("console".into(), e.emu.console().into());
    if let Some(o) = &own { if !o.title_id.is_empty() { meta.insert("titleId".into(), o.title_id.clone().into()); } }
    // (its own version, or none: never its emulator's)
    meta.insert("version".into(), own.as_ref().map(|o| o.version.clone()).unwrap_or_default().into());
    meta.insert("emuGame".into(), e.game.display().to_string().into());
    // the game's own folder, where it was found
    let src = if e.game.is_dir() { Some(e.game.clone()) } else { e.game.parent().map(Path::to_path_buf) };
    if let Some(s) = src { meta.insert("sourceDir".into(), s.display().to_string().into()); }
    fs::write(dir.join("game.json"), serde_json::to_string_pretty(&serde_json::Value::Object(meta)).unwrap_or_default()).ok()?;
    emu_media(&dir, e, ffmpeg, false);
    Some(dir)
}

/// A PS1 / PS2 / PSP game's own media (see emu.rs), or the picture its shortcut shows
/// (not the emulator's own). `over_only`: only over what the databases found before.
pub(super) fn emu_media(dir: &Path, e: &crate::emu::EmuLink, ffmpeg: Option<&Path>, over_only: bool) {
    if let Some(o) = crate::emu::own_info(&e.game) {
        crate::ps3::fill_media_ex(dir, &o.content, ffmpeg, over_only);
    } else if !over_only && crate::gameart::art_source(dir, "icon").is_none() {
        if let Some(png) = e.icon.as_ref().and_then(|(p, i)| icon_png(p, *i)) {
            if fs::write(dir.join("icon.png"), png).is_ok() { crate::gameart::mark_source(dir, "icon", crate::gameart::SRC_LOCAL); }
        }
    }
}

/// PS1 / PS2 / PSP games' shortcuts put into content\Games by hand (or made as
/// programs by an older version): their console, name and own media, once.
pub fn fill_emu_folders(games_dir: &Path, ffmpeg: Option<&Path>) {
    for e in fs::read_dir(games_dir).into_iter().flatten().flatten() {
        let d = e.path();
        if !d.is_dir() { continue; }
        let mut meta = crate::library::read_meta(&d).unwrap_or_default();
        if meta.contains_key("emuGame") || meta.contains_key("ps3Key") { continue; }
        // (its shortcut: the one it starts, or the only one in it)
        let launch = meta.get("launch").and_then(|v| v.as_str()).map(str::trim).unwrap_or("").to_string();
        let lnk = if launch.is_empty() {
            let l: Vec<PathBuf> = fs::read_dir(&d).into_iter().flatten().flatten().map(|x| x.path())
                .filter(|p| p.extension().map(|x| x.eq_ignore_ascii_case("lnk")).unwrap_or(false)).collect();
            if l.len() == 1 { l.into_iter().next() } else { None }
        } else {
            let p = d.join(&launch);
            if p.extension().map(|x| x.to_string_lossy().eq_ignore_ascii_case(crate::medialib::LINK_EXT)).unwrap_or(false) { crate::medialib::read_link(&p) } else { Some(p) }
        };
        let Some(lnk) = lnk.filter(|l| l.is_file()) else { continue };
        let Some(link) = crate::emu::read_link(&lnk) else { continue };
        let own = crate::emu::own_info(&link.game);
        let name_given = meta.get("title").and_then(|v| v.as_str()).map(|t| !t.trim().is_empty()).unwrap_or(false);
        if let Some(t) = own.as_ref().map(|o| o.title.clone()).filter(|t| !t.is_empty() && !name_given) { meta.insert("title".into(), t.into()); }
        meta.insert("console".into(), link.emu.console().into());
        if let Some(o) = &own {
            if !o.title_id.is_empty() { meta.insert("titleId".into(), o.title_id.clone().into()); }
        }
        // (its own version, or none: never its emulator's)
        if !meta.contains_key("version") { meta.insert("version".into(), own.as_ref().map(|o| o.version.clone()).unwrap_or_default().into()); }
        meta.insert("emuGame".into(), link.game.display().to_string().into());
        let src = if link.game.is_dir() { Some(link.game.clone()) } else { link.game.parent().map(Path::to_path_buf) };
        if let Some(s) = src { meta.insert("sourceDir".into(), s.display().to_string().into()); }
        // (the emulator's picture as its icon, from before: not the game's)
        if own.is_some() || link.icon.is_none() {
            let local = meta.get("artSource").and_then(|a| a.get("icon")).and_then(|v| v.as_str()) == Some(crate::gameart::SRC_LOCAL);
            if local {
                let _ = fs::remove_file(d.join("icon.png"));
                if let Some(a) = meta.get_mut("artSource").and_then(|a| a.as_object_mut()) { a.remove("icon"); }
            }
        }
        if crate::library::write_meta(&d, &meta).is_err() { continue; }
        emu_media(&d, &link, ffmpeg, false);
    }
}

/// A folder in content\Games for a PS3 game: its name, RPCS3 to start it,
/// and its icon, background, preview and music.
pub(super) fn make_ps3(g: &crate::ps3::Ps3Game, rpcs3: Option<&Path>, games_dir: &Path, ffmpeg: Option<&Path>) -> Option<PathBuf> {
    let folder_title = g.dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let title = [g.title.clone(), folder_title, g.title_id.clone()].into_iter().find(|s| !s.trim().is_empty())?;
    let base = safe_folder_name(&title);
    let mut dir = games_dir.join(&base);
    let mut n = 2;
    while dir.exists() { dir = games_dir.join(format!("{base} ({n})")); n += 1; }
    fs::create_dir_all(&dir).ok()?;
    let mut meta = serde_json::Map::new();
    meta.insert("title".into(), title.clone().into());
    if !g.version.is_empty() { meta.insert("version".into(), g.version.clone().into()); }
    meta.insert("console".into(), "PS3".into());
    if let Some(rp) = rpcs3 { set_rpcs3_launch(&mut meta, &dir, &title, rp, g); }
    if !g.title_id.is_empty() { meta.insert("titleId".into(), g.title_id.clone().into()); }
    meta.insert("sourceDir".into(), g.dir.display().to_string().into());
    let _ = fs::write(dir.join("game.json"), serde_json::to_string_pretty(&serde_json::Value::Object(meta)).unwrap_or_default());
    // (PlayStation®Home: started like the other PS3 games, but no art of its own)
    if !crate::gameart::is_home(&dir) { crate::ps3::fill_media(&dir, &g.content, ffmpeg); }
    Some(dir)
}
// A PS3 game is started by a Windows shortcut in its folder, made the way
// RPCS3's own "Create Shortcut" makes them (rpcs3_shortcut_utils): RPCS3 from
// its own folder, `--no-gui "%RPCS3_GAMEID%:<Title ID>"` (or the game's
// EBOOT.BIN when RPCS3 doesn't list it), and the game's icon (its ICON0.PNG
// as an .ico). It works on its own too (copied to the desktop, say).
pub(super) fn rpcs3_cmdline(g: &crate::ps3::Ps3Game) -> String {
    crate::ps3::rpcs3_args(g).iter().map(|a| if a.starts_with("--") { a.clone() } else { format!("\"{a}\"") }).collect::<Vec<_>>().join(" ")
}
pub(super) fn write_rpcs3_lnk(dir: &Path, title: &str, rpcs3: &Path, g: &crate::ps3::Ps3Game) -> Option<String> {
    let link = format!("{}.lnk", safe_folder_name(title));
    let ico = dir.join("icon.ico");
    let has_ico = crate::ps3::child_ci(&g.content, "ICON0.PNG").and_then(|p| write_ico(&p, &ico)).is_some() || ico.is_file();
    let work = rpcs3.parent().unwrap_or(Path::new("."));
    write_lnk(&dir.join(&link), rpcs3, &rpcs3_cmdline(g), work, if has_ico { Some(ico.as_path()) } else { None }, title).ok()?;
    Some(link)
}
pub(super) fn set_rpcs3_launch(meta: &mut serde_json::Map<String, serde_json::Value>, dir: &Path, title: &str, rpcs3: &Path, g: &crate::ps3::Ps3Game) {
    if let Some(link) = write_rpcs3_lnk(dir, title, rpcs3, g) {
        meta.insert("launch".into(), link.into());
        // (the shortcut has them; an empty list also clears an older version's)
        meta.insert("args".into(), serde_json::Value::Array(vec![]));
        meta.insert("ps3Lnk".into(), crate::ps3::rpcs3_args(g).into());
    } else {
        let link = format!("{}.{}", safe_folder_name(title), crate::medialib::LINK_EXT);
        let _ = crate::medialib::write_link(&dir.join(&link), rpcs3);
        meta.insert("launch".into(), link.into());
        meta.insert("args".into(), crate::ps3::rpcs3_args(g).into());
    }
    meta.insert("ps3Key".into(), crate::ps3::key(g).into());
}
/// A PS3 game's folder made earlier: its arguments brought up to date (and
/// RPCS3 to start it, once one has been found).
pub(super) fn update_ps3_launch(dir: &Path, g: &crate::ps3::Ps3Game, rpcs3: Option<&Path>, own: bool) {
    let Ok(t) = fs::read_to_string(dir.join("game.json")) else { return };
    let Ok(serde_json::Value::Object(mut meta)) = serde_json::from_str::<serde_json::Value>(&t) else { return };
    let want: serde_json::Value = crate::ps3::rpcs3_args(g).into();
    let launch = meta.get("launch").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let title = meta.get("title").and_then(|v| v.as_str()).unwrap_or("Game").to_string();
    // (its shortcut started another RPCS3 than the one the game is in: made again for its own)
    let other = own && meta.contains_key("ps3Lnk") && rpcs3.map(|rp| {
        let target = fs::read(dir.join(&launch)).ok().and_then(|b| parse_lnk(&b)).and_then(|l| l.target);
        target.map(|t| path_key(&t) != path_key(&rp.display().to_string())).unwrap_or(false)
    }).unwrap_or(false);
    // (its shortcut is up to date)
    if !other && meta.get("ps3Lnk") == Some(&want) && dir.join(&launch).is_file() && meta.contains_key("ps3Key") { return; }
    // the app's own link to RPCS3 with its arguments (made by an older
    // version), its shortcut, or nothing yet: a shortcut, up to date
    let ours = meta.contains_key("ps3Lnk")
        || (launch.to_lowercase().ends_with(&format!(".{}", crate::medialib::LINK_EXT))
            && crate::medialib::read_link(&dir.join(&launch)).map(|t| crate::ps3::is_rpcs3(&t)).unwrap_or(false));
    let rp = rpcs3.map(Path::to_path_buf).or_else(|| crate::medialib::read_link(&dir.join(&launch)).filter(|t| crate::ps3::is_rpcs3(t)))
        .or_else(|| meta.contains_key("ps3Lnk").then(|| parse_lnk(&fs::read(dir.join(&launch)).ok()?)?.target.map(PathBuf::from)).flatten());
    if launch.is_empty() || ours {
        let Some(rp) = rp else { return };
        if ours && launch.to_lowercase().ends_with(&format!(".{}", crate::medialib::LINK_EXT)) { let _ = fs::remove_file(dir.join(&launch)); }
        set_rpcs3_launch(&mut meta, dir, &title, &rp, g);
    } else {
        // (a launch set by hand: only its arguments brought up to date)
        if meta.get("args") == Some(&want) && meta.contains_key("ps3Key") { return; }
        meta.insert("args".into(), want);
        meta.insert("ps3Key".into(), crate::ps3::key(g).into());
    }
    let _ = crate::library::patch_meta(dir, &meta.into_iter().collect::<Vec<_>>().iter().map(|(k, v)| (k.as_str(), v.clone())).collect::<Vec<_>>());
}

/// PS3 games put into content\Games by hand (a game's own folder, with
/// PS3_GAME or PARAM.SFO in it): their icon, background, preview and music,
/// and RPCS3 to start them once it's been found.
pub fn fill_ps3_folders(games_dir: &Path, record_file: &Path, ffmpeg: Option<&Path>) {
    let rec = load_record(record_file);
    let rpcs3 = Some(PathBuf::from(&rec.rpcs3)).filter(|p| p.is_file());
    let mut dirs = Vec::new();
    for e in fs::read_dir(games_dir).into_iter().flatten().flatten() {
        let p = e.path();
        if !p.is_dir() { continue; }
        if p.join("game.json").exists() || crate::ps3::game_at(&p).is_some() { dirs.push(p); continue; }
        for e2 in fs::read_dir(&p).into_iter().flatten().flatten() { if e2.path().is_dir() { dirs.push(e2.path()); } }
    }
    for d in dirs {
        let Some(g) = crate::ps3::game_at(&d) else {
            // a recognized PS3 game (its folder points at the game): its
            // preview and music need FFmpeg, so one recognized before FFmpeg
            // was there gets them now (what's already set stays)
            if let Some(ff) = ffmpeg {
                let v: serde_json::Value = fs::read_to_string(d.join("game.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
                if let Some(src) = v["sourceDir"].as_str().filter(|s| !s.is_empty() && v["titleId"].as_str().map(|t| !t.is_empty()).unwrap_or(false)) {
                    if let Some(g) = crate::ps3::iso_game(Path::new(src)).or_else(|| crate::ps3::game_at(Path::new(src))) {
                        if !crate::gameart::is_home(&d) { crate::ps3::fill_media(&d, &g.content, Some(ff)); }
                    }
                }
            }
            continue
        };
        let mut meta: serde_json::Map<String, serde_json::Value> = fs::read_to_string(d.join("game.json")).ok()
            .and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let had = !meta.is_empty();
        let mut changed = false;
        let title = meta.get("title").and_then(|v| v.as_str()).map(str::to_string)
            .unwrap_or_else(|| if g.title.is_empty() { d.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() } else { g.title.clone() });
        if !had {
            meta.insert("title".into(), title.clone().into());
            if !g.version.is_empty() { meta.insert("version".into(), g.version.clone().into()); }
            meta.insert("console".into(), "PS3".into());
            if !g.title_id.is_empty() { meta.insert("titleId".into(), g.title_id.clone().into()); }
            changed = true;
        }
        let no_launch = meta.get("launch").and_then(|v| v.as_str()).map(|s| s.trim().is_empty()).unwrap_or(true);
        if no_launch {
            if let Some(rp) = rpcs3.as_deref() { set_rpcs3_launch(&mut meta, &d, &title, rp, &g); changed = true; }
        }
        if changed {
            let _ = fs::write(d.join("game.json"), serde_json::to_string_pretty(&serde_json::Value::Object(meta)).unwrap_or_default());
        }
        if !crate::gameart::is_home(&d) { crate::ps3::fill_media(&d, &g.content, ffmpeg); }
    }
}

/// The .exe a game folder made by `sync` starts (through its shortcut, or the
/// exe path itself in older folders); for a PS3 game, its EBOOT.BIN.
pub(super) fn folder_exe(dir: &Path) -> Option<String> {
    let t = fs::read_to_string(dir.join("game.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&t).ok()?;
    if let Some(k) = v["ps3Key"].as_str().filter(|k| !k.is_empty()) { return Some(k.to_string()); }
    // (a PS1 / PS2 / PSP game started by its emulator: its game's file)
    if let Some(k) = v["emuGame"].as_str().filter(|k| !k.is_empty()) { return Some(k.to_string()); }
    // (a Steam game, started through Steam: the exe it was found by)
    if let Some(x) = v["sourceExe"].as_str().filter(|k| !k.is_empty()) { return Some(x.to_string()); }
    if let Some(eb) = v["args"].as_array().and_then(|a| a.last()).and_then(|x| x.as_str())
        .filter(|a| a.to_lowercase().ends_with("eboot.bin")) { return Some(eb.to_string()); }
    let launch = v["launch"].as_str()?.trim().to_string();
    let p = if Path::new(&launch).is_absolute() { PathBuf::from(&launch) } else { dir.join(&launch) };
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == crate::medialib::LINK_EXT { return crate::medialib::read_link(&p).map(|t| t.display().to_string()); }
    (ext == "exe").then(|| p.display().to_string())
}
/// Only what the app makes for a recognized game is in this folder.
pub(super) fn only_app_files(dir: &Path) -> bool {
    fs::read_dir(dir).into_iter().flatten().flatten().all(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        n == "game.json" || n == "unused" || n == ".download" || n.ends_with(&format!(".{}", crate::medialib::LINK_EXT))
            || ["icon.", "background.", "preview.", "music."].iter().any(|k| n.starts_with(k))
    })
}
/// Games made twice by an older version (see `sync`): the copy that isn't in
/// the list is deleted when the folder only holds what the app made, and a
/// game the list forgot is put back in it.
pub(super) fn repair(games_dir: &Path, rec: &mut Record) {
    let mut dirs = Vec::new();
    for e in fs::read_dir(games_dir).into_iter().flatten().flatten() {
        let p = e.path();
        if !p.is_dir() { continue; }
        if p.join("game.json").exists() { dirs.push(p); continue; }
        // a folder of games (By Album)
        for e2 in fs::read_dir(&p).into_iter().flatten().flatten() {
            if e2.path().join("game.json").exists() { dirs.push(e2.path()); }
        }
    }
    // (folders and programs compared however their addresses are written)
    let known = |rec: &Record, d: &Path| { let k = path_key(&d.display().to_string()); rec.entries.iter().any(|e| path_key(&e.folder) == k) };
    for d in dirs {
        if known(rec, &d) { continue; }
        let Some(exe) = folder_exe(&d) else { continue };
        let twin = rec.entries.iter().find(|e| path_key(&e.exe) == path_key(&exe)).map(|e| e.folder.clone());
        match twin {
            // (never the listed folder itself)
            Some(f) if Path::new(&f).is_dir() && path_key(&f) != path_key(&d.display().to_string()) => {
                // the same game made twice: drop the extra copy
                if only_app_files(&d) { let _ = fs::remove_dir_all(&d); }
            }
            Some(f) if Path::new(&f).is_dir() => {}
            Some(_) => {
                // its listed folder is gone (moved by the user?): this is the game now
                if let Some(e) = rec.entries.iter_mut().find(|e| path_key(&e.exe) == path_key(&exe)) { e.folder = d.display().to_string(); }
            }
            None if Path::new(&exe).exists() => {
                let title = fs::read_to_string(d.join("game.json")).ok()
                    .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
                    .and_then(|v| v["title"].as_str().map(str::to_string)).unwrap_or_default();
                rec.entries.push(Entry { exe, folder: d.display().to_string(), title, source: String::new() });
            }
            None => {}
        }
    }
}
