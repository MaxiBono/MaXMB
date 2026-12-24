//! Internet Browser: finding LibreWolf and its profile, the helper extension, policies, user.js,
//! userChrome.css, the cursors, the remembered window geometry and the .xpi packer.

use super::*;

// ---------------------------------------------------------------------------
// discovery
// ---------------------------------------------------------------------------

/// The portable build the WinUpdater unpacks into content/Browser/LibreWolf
/// first, then common install locations.
pub(super) fn find_librewolf(app: &AppHandle) -> Option<PathBuf> {
    let exe = if cfg!(windows) { "librewolf.exe" } else { "librewolf" };
    let bdir = crate::paths::browser_dir(app);
    let mut cands: Vec<PathBuf> = vec![
        bdir.join("LibreWolf").join(exe),
        bdir.join("librewolf").join(exe),
        bdir.join(exe),
    ];
    if cfg!(windows) {
        for var in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Ok(base) = std::env::var(var) {
                cands.push(PathBuf::from(base).join("LibreWolf").join(exe));
            }
        }
    } else {
        for p in ["/usr/bin/librewolf", "/usr/local/bin/librewolf", "/opt/librewolf/librewolf"] {
            cands.push(PathBuf::from(p));
        }
    }
    cands.into_iter().find(|p| p.is_file())
}

/// The profile LibreWolf runs on: the portable launcher's Profiles\Default
/// (where you configure LibreWolf), or the older in-app profile if that's the
/// only one that has ever been used.
pub(super) fn profile_dir(app: &AppHandle) -> PathBuf {
    let b = crate::paths::browser_dir(app);
    let portable = b.join("Profiles").join("Default");
    let legacy = b.join("profile");
    if portable.is_dir() {
        portable
    } else if legacy.join("prefs.js").is_file() {
        legacy
    } else {
        portable
    }
}

/// True while a LibreWolf instance holds the profile (it keeps parent.lock open
/// exclusively on Windows).
pub(super) fn profile_in_use(prof: &Path) -> bool {
    if !cfg!(windows) {
        return false;
    }
    let lock = prof.join("parent.lock");
    match std::fs::OpenOptions::new().read(true).write(true).open(&lock) {
        Ok(_) => false,
        Err(e) => e.kind() != std::io::ErrorKind::NotFound,
    }
}

/// The LibreWolf binary (the app no longer runs LibreWolf's WinUpdater: it
/// popped up a window on the first launch of every day).
pub(super) fn ensure_browser_binary(app: &AppHandle) -> Result<PathBuf, String> {
    find_librewolf(app).ok_or_else(|| "LibreWolf not found".to_string())
}

// ---------------------------------------------------------------------------
// setup: helper extension, policies, user.js, userChrome.css, cursors
// ---------------------------------------------------------------------------

pub(super) fn fnv64(parts: &[&[u8]]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for p in parts {
        for &b in *p {
            h ^= b as u64;
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        h ^= 0xff;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

/// Helper version: bumped (monotonically) whenever the helper's content
/// changes. Firefox skips a policy install when the version is unchanged, so
/// this is what makes updates to the helper actually land.
pub(super) fn helper_version(app: &AppHandle) -> String {
    let hash = fnv64(&[
        EXT_MANIFEST_TMPL.as_bytes(), EXT_BACKGROUND_JS.as_bytes(), EXT_HELPER_JS.as_bytes(),
        CURF_CLICK, CURF_GRAB,
    ]);
    let state = crate::paths::browser_dir(app).join(".xmb_helper_state");
    let prev = std::fs::read_to_string(&state).unwrap_or_default();
    let mut it = prev.split_whitespace();
    let prev_hash = it.next().and_then(|s| u64::from_str_radix(s, 16).ok());
    let prev_patch = it.next().and_then(|s| s.parse::<u64>().ok()).unwrap_or(0);
    if prev_hash == Some(hash) && prev_patch > 0 {
        return format!("2.0.{prev_patch}");
    }
    let minutes = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() / 60).unwrap_or(1);
    let patch = minutes.max(prev_patch + 1);
    let _ = std::fs::write(&state, format!("{hash:016x} {patch}"));
    format!("2.0.{patch}")
}

/// Write the helper extension and pack it as a versioned .xpi; returns its path.
pub(super) fn build_helper(app: &AppHandle) -> Result<PathBuf, String> {
    let bdir = crate::paths::browser_dir(app);
    let version = helper_version(app);
    let ext_dir = bdir.join("xmb-ext");
    let _ = std::fs::remove_dir_all(&ext_dir); // drop files older versions shipped
    std::fs::create_dir_all(ext_dir.join("cursors")).map_err(|e| format!("helper dir: {e}"))?;
    let manifest = EXT_MANIFEST_TMPL.replace("__ID__", HELPER_EXT_ID).replace("__VERSION__", &version);
    let w = |p: PathBuf, b: &[u8]| std::fs::write(p, b).map_err(|e| format!("helper file: {e}"));
    w(ext_dir.join("manifest.json"), manifest.as_bytes())?;
    w(ext_dir.join("background.js"), EXT_BACKGROUND_JS.as_bytes())?;
    w(ext_dir.join("helper.js"), EXT_HELPER_JS.as_bytes())?;

    let xpi = bdir.join(format!("xmb-helper-{version}.xpi"));
    if !xpi.is_file() {
        pack_xpi(&ext_dir, &xpi)?;
    }
    // remove superseded packages
    if let Ok(rd) = std::fs::read_dir(&bdir) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("xmb-helper") && n.ends_with(".xpi") && e.path() != xpi {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    Ok(xpi)
}

pub(super) fn file_url(p: &Path) -> String {
    let s = p.display().to_string().replace('\\', "/");
    if s.starts_with('/') { format!("file://{s}") } else { format!("file:///{s}") }
}

/// Merge our extension entries into an existing policies.json, keeping
/// everything LibreWolf (or you) already put there.
pub(super) fn merge_policies(existing: Option<&str>, entries: &[(String, Value)]) -> String {
    let mut root: Value = existing
        .and_then(|s| serde_json::from_str::<Value>(s).ok())
        .filter(|v| v.is_object())
        .unwrap_or_else(|| json!({}));
    let obj = root.as_object_mut().expect("object");
    let pol = obj.entry("policies").or_insert_with(|| json!({}));
    if !pol.is_object() {
        *pol = json!({});
    }
    // the screenshot key (F12 by default) must not open LibreWolf's dev tools
    pol.as_object_mut().expect("object").insert("DisableDeveloperTools".into(), json!(true));
    let es = pol.as_object_mut().expect("object").entry("ExtensionSettings").or_insert_with(|| json!({}));
    if !es.is_object() {
        *es = json!({});
    }
    let es = es.as_object_mut().expect("object");
    es.retain(|k, _| !k.starts_with("xmb-user-")); // re-added below from the current files
    for (id, url) in OLD_FORCED {
        let ours = es.get(id).map(|v| v["installation_mode"] == "force_installed" && v["install_url"] == url).unwrap_or(false);
        if ours { es.remove(id); }
    }
    for (id, v) in entries {
        es.insert(id.clone(), v.clone());
    }
    serde_json::to_string_pretty(&root).unwrap_or_else(|_| "{}".into())
}

pub(super) fn user_xpis(bdir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(bdir.join("extensions")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().map(|x| x.eq_ignore_ascii_case("xpi")).unwrap_or(false) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// Replace (or append) our marked block inside a text file's content.
pub(super) fn upsert_block(existing: &str, begin: &str, end: &str, body: &str) -> String {
    let mut text = existing.to_string();
    while let Some(b) = text.find(begin) {
        match text[b..].find(end) {
            Some(rel) => {
                let mut stop = b + rel + end.len();
                if text[stop..].starts_with("\r\n") { stop += 2; } else if text[stop..].starts_with('\n') { stop += 1; }
                text.replace_range(b..stop, "");
            }
            None => { text.truncate(b); }
        }
    }
    let mut out = text.trim_end().to_string();
    if !out.is_empty() {
        out.push_str("\n\n");
    }
    out.push_str(begin);
    out.push('\n');
    out.push_str(body.trim_end());
    out.push('\n');
    out.push_str(end);
    out.push('\n');
    out
}

pub(super) const USER_JS_BODY: &str = concat!(
    "user_pref(\"xpinstall.signatures.required\", false);\n",
    "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true);\n",
    // the XMB palm / fist / click cursors are bigger than 32 px: never block them
    "user_pref(\"layout.cursor.block.enabled\", false);\n",
    "user_pref(\"layout.cursor.block.max-size\", 128);\n",
    // full screen on / off at once, without LibreWolf's fade to black (its
    // fade covers the screen with a window of its own for a moment, which the
    // pointer is then over)
    "user_pref(\"full-screen-api.transition-duration.enter\", \"0 0\");\n",
    "user_pref(\"full-screen-api.transition-duration.leave\", \"0 0\");\n",
    // sign-ins stay: LibreWolf deletes cookies and site data when it closes (its
    // "Clear history when LibreWolf closes"), so every site was signed out the
    // next time the browser opened. Only those are kept; the history, cache and
    // the rest are still cleared as LibreWolf is set to.
    "user_pref(\"privacy.clearOnShutdown.cookies\", false);\n",
    "user_pref(\"privacy.clearOnShutdown.offlineApps\", false);\n",
    "user_pref(\"privacy.clearOnShutdown.sessions\", false);\n",
    "user_pref(\"privacy.clearOnShutdown_v2.cookiesAndStorage\", false);\n",
    "user_pref(\"network.cookie.lifetimePolicy\", 0);\n"
);

// Hide the toolbars ONLY in the window the helper marked as the XMB window.
pub(super) const USER_CHROME_BODY: &str = concat!(
    ":root[titlepreface^=\"[XMB]\"] #titlebar,\n",
    ":root[titlepreface^=\"[XMB]\"] #TabsToolbar,\n",
    ":root[titlepreface^=\"[XMB]\"] #toolbar-menubar,\n",
    ":root[titlepreface^=\"[XMB]\"] #nav-bar,\n",
    ":root[titlepreface^=\"[XMB]\"] #PersonalToolbar,\n",
    ":root[titlepreface^=\"[XMB]\"] #sidebar-main,\n",
    ":root[titlepreface^=\"[XMB]\"] #sidebar-box,\n",
    ":root[titlepreface^=\"[XMB]\"] #sidebar-splitter,\n",
    ":root[titlepreface^=\"[XMB]\"] #sidebar-launcher-splitter {\n",
    "  visibility: collapse !important;\n",
    "}\n",
    ":root[titlepreface^=\"[XMB]\"] #navigator-toolbox { border: 0 !important; }\n",
    // the link under the pointer, at the bottom left: the app shows its own
    ":root[titlepreface^=\"[XMB]\"] #statuspanel,\n",
    ":root[titlepreface^=\"[XMB]\"] #statuspanel-label { display: none !important; }\n"
);

pub(super) fn ensure_setup(app: &AppHandle, bin: &Path, prof: &Path) -> Result<(), String> {
    let bdir = crate::paths::browser_dir(app);
    std::fs::create_dir_all(prof).map_err(|e| format!("profile dir: {e}"))?;

    // 1. helper extension
    let xpi = build_helper(app)?;
    let _ = std::fs::remove_file(bdir.join("xmb-helper.xpi")); // pre-versioning name

    // 2. policies.json next to the binary: MERGED, never overwritten
    let mut entries: Vec<(String, Value)> = vec![
        (HELPER_EXT_ID.into(), json!({
            "installation_mode": "force_installed",
            "install_url": file_url(&xpi),
            "private_browsing": true
        })),
    ];
    for (i, p) in user_xpis(&bdir).iter().enumerate() {
        entries.push((format!("xmb-user-{i}@ps3xmb.local"),
            json!({ "installation_mode": "force_installed", "install_url": file_url(p) })));
    }
    if let Some(bin_dir) = bin.parent() {
        let dist = bin_dir.join("distribution");
        let _ = std::fs::create_dir_all(&dist);
        let pfile = dist.join("policies.json");
        let existing = std::fs::read_to_string(&pfile).ok();
        if let Some(s) = existing.as_deref() {
            if serde_json::from_str::<Value>(s).is_err() {
                let _ = std::fs::copy(&pfile, dist.join("policies.json.bak"));
            }
        }
        let merged = merge_policies(existing.as_deref(), &entries);
        if existing.as_deref() != Some(merged.as_str()) {
            std::fs::write(&pfile, merged.as_bytes()).map_err(|e| format!("policies.json: {e}"))?;
        }
    }
    let _ = std::fs::remove_file(bdir.join("policies.json")); // old reference copy

    // 3. user.js — only our block; the rest of the file is yours
    let ujs = prof.join("user.js");
    let cur = std::fs::read_to_string(&ujs).unwrap_or_default();
    let base = if cur.trim_start().starts_with(OLD_UJS_HEADER) { "" } else { cur.as_str() };
    let next = upsert_block(base, UJS_BEGIN, UJS_END, USER_JS_BODY);
    if next != cur {
        std::fs::write(&ujs, next.as_bytes()).map_err(|e| format!("user.js: {e}"))?;
    }

    // 4. userChrome.css — scoped rule appended to whatever you already have
    let chrome = prof.join("chrome");
    let _ = std::fs::create_dir_all(&chrome);
    let ucss = chrome.join("userChrome.css");
    let cur = std::fs::read_to_string(&ucss).unwrap_or_default();
    let base = if cur.trim_start().starts_with(OLD_UCSS_HEADER) { "" } else { cur.as_str() };
    let next = upsert_block(base, UCSS_BEGIN, UCSS_END, USER_CHROME_BODY);
    if next != cur {
        let _ = std::fs::write(&ucss, next.as_bytes());
    }

    // 5. Windows cursor files
    write_cursor_files(&bdir.join("cursors"));
    Ok(())
}

/// The cursor set chosen (Theme Settings > Browser Cursor): its folder, or none (the system's own).
pub(super) static CURSOR_SET: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);
/// The browser's cursors written: the chosen set's, the system's own for what it doesn't have.
pub(super) fn write_cursor_files(cdir: &Path) {
    let set = CURSOR_SET.lock().unwrap_or_else(|e| e.into_inner()).clone().filter(|d| d.is_dir());
    crate::themes::write_cursor_set(set.as_deref(), cdir, &[
        ("arrow", CURF_ARROW), ("finger", CURF_FINGER), ("pen", CURF_PEN), ("hand", CURF_HAND), ("click", CURF_CLICK), ("grab", CURF_GRAB),
    ]);
}

// ---------------------------------------------------------------------------
// remembered window geometry (xulstore.json)
// ---------------------------------------------------------------------------

pub(super) fn read_xul_geometry(prof: &Path) -> Option<Value> {
    let v: Value = serde_json::from_str(&std::fs::read_to_string(prof.join("xulstore.json")).ok()?).ok()?;
    v.get(XUL_KEY)?.get("main-window").cloned()
}

pub(super) fn write_xul_geometry(prof: &Path, snap: &Option<Value>) {
    let p = prof.join("xulstore.json");
    let mut v: Value = std::fs::read_to_string(&p)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .filter(|v: &Value| v.is_object())
        .unwrap_or_else(|| json!({}));
    let root = v.as_object_mut().expect("object");
    let doc = root.entry(XUL_KEY).or_insert_with(|| json!({}));
    if !doc.is_object() {
        *doc = json!({});
    }
    let doc = doc.as_object_mut().expect("object");
    match snap {
        Some(m) => { doc.insert("main-window".into(), m.clone()); }
        None => { doc.remove("main-window"); }
    }
    if let Ok(s) = serde_json::to_string(&v) {
        let _ = std::fs::write(&p, s);
    }
}

// ---------------------------------------------------------------------------
// xpi packer (STORE zip) + crc32
// ---------------------------------------------------------------------------

pub(super) fn pack_xpi(ext_dir: &Path, out: &Path) -> Result<(), String> {
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    collect_files(ext_dir, ext_dir, &mut files)?;
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut body: Vec<u8> = Vec::new();
    let mut central: Vec<u8> = Vec::new();
    for (name, data) in &files {
        let crc = crc32(data);
        let offset = body.len() as u32;
        let nb = name.as_bytes();
        body.extend_from_slice(&0x04034b50u32.to_le_bytes());
        body.extend_from_slice(&20u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(&crc.to_le_bytes());
        body.extend_from_slice(&(data.len() as u32).to_le_bytes());
        body.extend_from_slice(&(data.len() as u32).to_le_bytes());
        body.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        body.extend_from_slice(&0u16.to_le_bytes());
        body.extend_from_slice(nb);
        body.extend_from_slice(data);
        central.extend_from_slice(&0x02014b50u32.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&20u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&crc.to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(data.len() as u32).to_le_bytes());
        central.extend_from_slice(&(nb.len() as u16).to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u16.to_le_bytes());
        central.extend_from_slice(&0u32.to_le_bytes());
        central.extend_from_slice(&offset.to_le_bytes());
        central.extend_from_slice(nb);
    }
    let cd_offset = body.len() as u32;
    let cd_size = central.len() as u32;
    body.extend_from_slice(&central);
    body.extend_from_slice(&0x06054b50u32.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes());
    body.extend_from_slice(&(files.len() as u16).to_le_bytes());
    body.extend_from_slice(&(files.len() as u16).to_le_bytes());
    body.extend_from_slice(&cd_size.to_le_bytes());
    body.extend_from_slice(&cd_offset.to_le_bytes());
    body.extend_from_slice(&0u16.to_le_bytes());
    std::fs::write(out, &body).map_err(|e| format!("write xpi: {e}"))
}

pub(super) fn collect_files(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> {
    let rd = std::fs::read_dir(dir).map_err(|e| format!("read {}: {e}", dir.display()))?;
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            collect_files(root, &p, out)?;
        } else {
            let rel = p.strip_prefix(root).unwrap_or(&p).to_string_lossy().replace('\\', "/");
            let data = std::fs::read(&p).map_err(|e| format!("read {}: {e}", p.display()))?;
            out.push((rel, data));
        }
    }
    Ok(())
}

pub(super) fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
        }
    }
    !crc
}
