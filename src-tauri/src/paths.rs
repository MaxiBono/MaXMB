//! Content lives in the app's own folder, not in AppData.
//!
//! `content_root` resolves to:
//!   * a `content/` folder next to the executable in a real install, or
//!   * `<project>/content/` during `tauri dev` (detected via the target dir),
//!   * or an explicit `PS3XMB_CONTENT` override.
//!
//! Under it: `Games/`, `Music/`, `Photos/`, `Videos/`, `Themes/`, and a
//! `data/` folder for `settings.json`, `users.json`, `psn.json`.

use std::fs;
use std::path::{Path, PathBuf};
use tauri::AppHandle;

fn ensure(p: PathBuf) -> PathBuf {
    let _ = fs::create_dir_all(&p);
    p
}

pub fn content_root(app: &AppHandle) -> PathBuf {
    let root = content_root_(app);
    static CAPS: std::sync::Once = std::sync::Once::new();
    CAPS.call_once(|| { capital_folders(&root); original_cursor(&root); });
    root
}
/// content's own folders are named with a capital, as the others ("Cursor", "Data"): an older
/// one named in lowercase ("cursor", "data") takes it at the first start, through a passing name
/// (Windows sees the same folder). One in use (another MaXMB open) keeps its name: Windows finds
/// it all the same.
pub(crate) fn capital_folders(root: &Path) {
    for name in ["Cursor", "Data"] {
        let names: Vec<String> = fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
        if names.iter().any(|n| n == name) { continue; }
        let Some(old) = names.iter().find(|n| n.eq_ignore_ascii_case(name)) else { continue };
        let (from, tmp) = (root.join(old), root.join(format!("{name}.renaming")));
        if fs::rename(&from, &tmp).is_ok() && fs::rename(&tmp, root.join(name)).is_err() { let _ = fs::rename(&tmp, &from); }
    }
}
/// The system's own cursor set named "Original Cursor" (2.1.0's changes 27; "Original Cursors"
/// before): its folder and its .json renamed. Both there (the new one put in by an update): the old
/// one goes when it holds only the system's own cursors.
pub(crate) fn original_cursor(root: &Path) {
    let (old, new) = (root.join("Cursor").join("Original Cursors"), root.join("Cursor").join("Original Cursor"));
    if !old.is_dir() { return; }
    if !new.exists() {
        if fs::rename(&old, &new).is_err() { return; }
        let _ = fs::remove_file(new.join("Original Cursors.json"));
        let _ = fs::write(new.join("Original Cursor.json"), "{\n  \"name\": \"Original Cursor\"\n}\n");
        return;
    }
    const OWN: [&str; 7] = ["arrow.cur", "click.cur", "finger.cur", "grab.cur", "hand.cur", "pen.cur", "original cursors.json"];
    let only_own = fs::read_dir(&old).map(|rd| rd.flatten().all(|e| OWN.contains(&e.file_name().to_string_lossy().to_lowercase().as_str()))).unwrap_or(false);
    if only_own { let _ = fs::remove_dir_all(&old); }
}
fn content_root_(_app: &AppHandle) -> PathBuf {
    if let Ok(p) = std::env::var("PS3XMB_CONTENT") {
        return ensure(PathBuf::from(p));
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            let s = dir.to_string_lossy().replace('\\', "/");
            // Dev build: <project>/src-tauri/target/<profile>/exe
            if let Some(idx) = s.find("/target/") {
                let src_tauri = PathBuf::from(&s[..idx]); // <project>/src-tauri
                let project = src_tauri.parent().map(|p| p.to_path_buf()).unwrap_or(src_tauri);
                return ensure(project.join("content"));
            }
            return ensure(dir.join("content"));
        }
    }
    ensure(PathBuf::from("content"))
}

pub fn data_dir(app: &AppHandle) -> PathBuf {
    ensure(content_root(app).join("Data"))
}

/// Cache folder for extracted embedded music cover art.
pub fn covers_dir(app: &AppHandle) -> PathBuf { ensure(data_dir(app).join("covers")) }
/// Small copies of photos and song covers (see thumbs.rs): the temporary
/// folder, or the system directory with "Save Cache in System Directory".
pub fn thumbs_dirs(app: &AppHandle) -> crate::thumbs::Dirs {
    crate::thumbs::Dirs { temp: temp_dir(app).join("thumbs"), app: data_dir(app).join("cache").join("thumbs") }
}
/// The media pictures' smoothed copies (see smooth.rs): the same two places.
pub fn smooth_dirs(app: &AppHandle) -> crate::thumbs::Dirs {
    crate::thumbs::Dirs { temp: temp_dir(app).join("smooth"), app: data_dir(app).join("cache").join("smooth") }
}
/// Videos converted for playback, kept in the system directory.
pub fn video_cache_app_dir(app: &AppHandle) -> PathBuf { ensure(data_dir(app).join("cache").join("video")) }
/// Icons chosen for videos ("Change Icon" in the video player).
pub fn video_icons_dir(app: &AppHandle) -> PathBuf { ensure(data_dir(app).join("video_icons")) }
/// Saved icon shading (the glossy icon images), in the system directory.
pub fn icon_shades_app_file(app: &AppHandle) -> PathBuf { ensure(data_dir(app).join("cache")).join("icon_shades.json") }
/// The same, in the temporary folder (the default).
pub fn icon_shades_temp_file(app: &AppHandle) -> PathBuf { temp_dir(app).join("icon_shades.json") }
/// The Original wave's prepared start (Wave Cache), in the system directory.
pub fn wave_cache_app_file(app: &AppHandle) -> PathBuf { ensure(data_dir(app).join("cache")).join("wave_cache.json") }
/// The same, in the temporary folder (the default).
pub fn wave_cache_temp_file(app: &AppHandle) -> PathBuf { temp_dir(app).join("wave_cache.json") }

/// Persistent folder (inside the app's own directory) for decoded song data,
/// used when "Keep Preloaded Songs Data" is on so preloaded songs survive a
/// restart instead of living in the OS temp dir.
pub fn preloaded_songs_dir(app: &AppHandle) -> PathBuf { ensure(data_dir(app).join("preloaded_songs")) }

/// Icons pulled out of shortcuts (game folders that only hold a shortcut).
pub fn shortcut_icons_dir(app: &AppHandle) -> PathBuf { ensure(data_dir(app).join("shortcut_icons")) }
/// Record of the games created from the game source folders.
pub fn game_sources_file(app: &AppHandle) -> PathBuf { data_dir(app).join("game_sources.json") }
/// The temporary place for caches: Windows' own Temp folder (%TEMP%, a
/// "MaXMB" folder in it), cleared when the system turns off with Delete
/// Temporary Files on; the kept caches stay in the system's own directory.
pub fn temp_dir(_app: &AppHandle) -> PathBuf { ensure(std::env::temp_dir().join("MaXMB")) }
/// The temporary folder of older versions (inside the system's own directory):
/// what's in it moves to the Temp folder once (see `move_old_temp`).
pub fn old_temp_dir(app: &AppHandle) -> PathBuf { data_dir(app).join("temp") }
/// Once, at start: the old temporary folder's files go to the Temp folder (moved
/// when it's on the same drive; otherwise left out, they were only temporary).
/// (also the Temp folder's "PS3 XMB" folder, from before the name MaXMB)
pub fn move_old_temp(app: &AppHandle) {
    let new = temp_dir(app);
    for old in [old_temp_dir(app), std::env::temp_dir().join("PS3 XMB")] {
        if old.is_dir() { move_tree(&old, &new); }
    }
}
fn move_tree(old: &std::path::Path, new: &std::path::Path) {
    fn mv(from: &std::path::Path, to: &std::path::Path) {
        let _ = fs::create_dir_all(to);
        for e in fs::read_dir(from).into_iter().flatten().flatten() {
            let p = e.path(); let t = to.join(e.file_name());
            if p.is_dir() { mv(&p, &t); } else if !t.exists() { let _ = fs::rename(&p, &t); }
        }
    }
    mv(old, new);
    let _ = fs::remove_dir_all(old);
}
/// The webview's own storage (WebView2 profile), also kept in the app folder.
pub fn webview_dir(app: &AppHandle) -> PathBuf { ensure(data_dir(app).join("webview")) }
/// The stores' sign-in windows (Linked Accounts): their own browser data, apart from the menus'
pub fn login_webview_dir(app: &AppHandle) -> PathBuf { ensure(data_dir(app).join("webview_login")) }
/// Trophies: their lists and pictures, kept (they're shown offline too)
pub fn trophies_dir(app: &AppHandle) -> PathBuf { ensure(data_dir(app).join("cache").join("trophies")) }
/// The signed-in Steam account's own picture (an avatar that can be chosen): kept
pub fn steam_avatar_dir(app: &AppHandle) -> PathBuf { ensure(data_dir(app).join("cache").join("steam_avatar")) }
/// Steam Friends' pictures: in the Temp folder, deleted when the system closes
pub fn friends_cache_dir(app: &AppHandle) -> PathBuf { ensure(temp_dir(app).join("friends")) }

pub fn settings_file(app: &AppHandle) -> PathBuf { data_dir(app).join("settings.json") }
pub fn users_file(app: &AppHandle) -> PathBuf { data_dir(app).join("users.json") }
pub fn psn_file(app: &AppHandle) -> PathBuf { data_dir(app).join("psn.json") }

/// Your own PSN avatars, read at startup (any picture, any file name).
pub fn psn_avatars_dir(app: &AppHandle) -> PathBuf { ensure(content_root(app).join("Avatars").join("PSN")) }
pub fn games_dir(app: &AppHandle) -> PathBuf { ensure(content_root(app).join("Games")) }
pub fn music_dir(app: &AppHandle) -> PathBuf { ensure(content_root(app).join("Music")) }
pub fn photos_dir(app: &AppHandle) -> PathBuf { ensure(content_root(app).join("Photos")) }
pub fn videos_dir(app: &AppHandle) -> PathBuf { ensure(content_root(app).join("Videos")) }
pub fn subtitles_dir(app: &AppHandle) -> PathBuf { ensure(content_root(app).join("Subtitles")) }
pub fn themes_dir(app: &AppHandle) -> PathBuf { ensure(content_root(app).join("Themes")) }
/// Icon Themes: one folder each, with the replacement icons and a .json naming it.
pub fn icon_themes_dir(app: &AppHandle) -> PathBuf { ensure(content_root(app).join("Icon")) }
/// Sound Effects packs (a folder each: sounds named like the system's, and a .json with the pack's name).
pub fn sound_effects_dir(app: &AppHandle) -> PathBuf { ensure(content_root(app).join("Sound Effects")) }
/// The browser's cursor sets (a folder each: cursors named like the browser's own, and a .json with the set's name).
pub fn cursor_dir(app: &AppHandle) -> PathBuf { ensure(content_root(app).join("Cursor")) }
/// PS3 Overlays extracted from PS3 themes (a folder each: its scene, its pictures in Images, a .json with its name).
pub fn ps3_overlay_dir(app: &AppHandle) -> PathBuf { ensure(content_root(app).join("PS3 Overlay")) }
/// Where the PS3 themes (.p3t) are unpacked (made again when needed).
pub fn p3t_cache_dir(app: &AppHandle) -> PathBuf { ensure(data_dir(app).join("cache").join("p3t")) }
/// Where Custom Themes (.zip) are unpacked.
pub fn custom_theme_cache_dir(app: &AppHandle) -> PathBuf { ensure(data_dir(app).join("cache").join("custom_themes")) }
/// Where extracted PS3 themes go (Extract Theme). (It was called
/// "ThemeExtraction": a folder by that name is renamed, when there's no
/// "Themes Extracted" yet.)
pub fn theme_extraction_dir(app: &AppHandle) -> PathBuf {
    let dir = content_root(app).join("Themes Extracted");
    let old = content_root(app).join("ThemeExtraction");
    if !dir.exists() && old.is_dir() { let _ = fs::rename(&old, &dir); }
    ensure(dir)
}
/// Fonts the user can pick in Theme Settings > Font (.ttf / .otf / .woff / .woff2).
pub fn fonts_dir(app: &AppHandle) -> PathBuf { ensure(content_root(app).join("Fonts")) }
/// Holds the bundled LibreWolf (content/Browser/librewolf), the managed profile,
/// the generated helper extension, policies.json, and any user-dropped .xpi.
pub fn browser_dir(app: &AppHandle) -> PathBuf { ensure(content_root(app).join("Browser")) }

/// Create the whole content tree on first run.
pub fn ensure_content_tree(app: &AppHandle) {
    games_dir(app); music_dir(app); photos_dir(app); videos_dir(app); subtitles_dir(app); themes_dir(app); icon_themes_dir(app); sound_effects_dir(app); cursor_dir(app); ps3_overlay_dir(app);
    browser_dir(app);
    // the old (unused) BrowserScripts folder is removed when it's empty
    let _ = fs::remove_dir(content_root(app).join("BrowserScripts"));
    data_dir(app);
    retire_backgrounds_folder(app);
    // the old ThemeExtraction folder gets its new name at start
    if content_root(app).join("ThemeExtraction").is_dir() { theme_extraction_dir(app); }
    remove_old_controls_txt(app);
}

/// Older versions had a separate Backgrounds folder. Backgrounds now come from
/// Photos / Videos, so move anything left in it into Photos and remove it.
fn retire_backgrounds_folder(app: &AppHandle) {
    let old = content_root(app).join("Backgrounds");
    if !old.is_dir() { return; }
    let photos = photos_dir(app);
    if let Ok(rd) = fs::read_dir(&old) {
        for e in rd.flatten() {
            let mut dest = photos.join(e.file_name());
            let mut n = 1;
            while dest.exists() {
                let stem = e.path().file_stem().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
                let ext = e.path().extension().map(|x| format!(".{}", x.to_string_lossy())).unwrap_or_default();
                dest = photos.join(format!("{stem} ({n}){ext}"));
                n += 1;
            }
            let _ = fs::rename(e.path(), dest);
        }
    }
    let _ = fs::remove_dir(&old);
}

/// Older versions wrote a CONTROLS.txt next to the content folder; the
/// controls are in the Manual now, so that copy is removed.
fn remove_old_controls_txt(app: &AppHandle) {
    let root = content_root(app);
    let Some(dir) = root.parent() else { return };
    let _ = std::fs::remove_file(dir.join("CONTROLS.txt"));
}

/// A file written whole or not at all: written beside it under a name of its own first
/// (".<name>.<process>-<n>.tmp", one per save, so saves at the same time never mix), then put in
/// its place. The disk filling up (or anything else failing) leaves the file as it was, and the
/// half-written copy is deleted; a reader never finds it cut in the middle.
pub fn write_whole(path: &std::path::Path, data: impl AsRef<[u8]>) -> std::io::Result<()> {
    use std::io::Write;
    static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.{}-{n}.tmp", std::process::id()));
    let r = (|| {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data.as_ref())?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if r.is_err() { let _ = fs::remove_file(&tmp); }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lowercase_content_folders_take_their_capital() {
        let root = std::env::temp_dir().join(format!("xmb_caps_{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("cursor").join("Original Cursors")).unwrap();
        fs::write(root.join("cursor").join("Original Cursors").join("arrow.cur"), b"c").unwrap();
        fs::create_dir_all(root.join("data")).unwrap();
        fs::write(root.join("data").join("users.json"), b"{}").unwrap();
        fs::create_dir_all(root.join("Games")).unwrap();
        capital_folders(&root);
        let names: Vec<String> = { let mut v: Vec<String> = fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect(); v.sort(); v };
        assert_eq!(names, ["Cursor", "Data", "Games"]);
        assert_eq!(fs::read(root.join("Cursor").join("Original Cursors").join("arrow.cur")).unwrap(), b"c");
        assert_eq!(fs::read(root.join("Data").join("users.json")).unwrap(), b"{}");
        // (already so: nothing done)
        capital_folders(&root);
        assert!(root.join("Data").is_dir());
        // the system's own cursor set: "Original Cursor" now, its .json too
        fs::write(root.join("Cursor").join("Original Cursors").join("Original Cursors.json"), b"{\"name\":\"Original Cursors\"}").unwrap();
        original_cursor(&root);
        let oc = root.join("Cursor").join("Original Cursor");
        assert!(!root.join("Cursor").join("Original Cursors").exists() && oc.join("arrow.cur").is_file());
        assert!(fs::read_to_string(oc.join("Original Cursor.json")).unwrap().contains("\"Original Cursor\"") && !oc.join("Original Cursors.json").exists());
        // (both there, an update having put the new one in: the old one, only the system's own, goes; one with more stays)
        fs::create_dir_all(root.join("Cursor").join("Original Cursors")).unwrap();
        fs::write(root.join("Cursor").join("Original Cursors").join("arrow.cur"), b"c").unwrap();
        original_cursor(&root);
        assert!(!root.join("Cursor").join("Original Cursors").exists());
        fs::create_dir_all(root.join("Cursor").join("Original Cursors")).unwrap();
        fs::write(root.join("Cursor").join("Original Cursors").join("mine.png"), b"c").unwrap();
        original_cursor(&root);
        assert!(root.join("Cursor").join("Original Cursors").join("mine.png").is_file());
        let _ = fs::remove_dir_all(&root);
    }
}
