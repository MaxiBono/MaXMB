//! Game recognition: shortcuts (.lnk / .url) read and written, and their icons.

use super::*;

// ------------------------------------------------------------ shortcuts ----

/// What a shortcut points at and where its icon comes from.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ShortcutInfo {
    pub target: Option<String>,
    pub icon_file: Option<String>,
    pub icon_index: i32,
    /// (.lnk) its arguments and working folder
    pub args: Option<String>,
    pub work_dir: Option<String>,
}

pub(super) fn u16_at(b: &[u8], o: usize) -> Option<u16> { b.get(o..o + 2).map(|x| u16::from_le_bytes([x[0], x[1]])) }
pub(super) fn u32_at(b: &[u8], o: usize) -> Option<u32> { b.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])) }
pub(super) fn cstr_at(b: &[u8], o: usize) -> Option<String> {
    let rest = b.get(o..)?;
    let end = rest.iter().position(|&c| c == 0)?;
    Some(rest[..end].iter().map(|&c| c as char).collect())
}
pub(super) fn wstr_at(b: &[u8], o: usize) -> Option<String> {
    let mut v = Vec::new();
    let mut i = o;
    loop {
        let c = u16_at(b, i)?;
        if c == 0 { break; }
        v.push(c);
        i += 2;
    }
    Some(String::from_utf16_lossy(&v))
}

/// Read a Windows `.lnk` file (MS-SHLLINK). Pure Rust so it works anywhere.
pub fn parse_lnk(b: &[u8]) -> Option<ShortcutInfo> {
    if u32_at(b, 0)? != 0x4C { return None; }
    let flags = u32_at(b, 0x14)?;
    let icon_index = u32_at(b, 0x38)? as i32;
    let unicode = flags & 0x80 != 0;
    let mut o = 0x4Cusize;
    if flags & 0x01 != 0 { o += 2 + u16_at(b, o)? as usize; }          // LinkTargetIDList
    let mut target = None;
    if flags & 0x02 != 0 {                                               // LinkInfo
        let size = u32_at(b, o)? as usize;
        let hsize = u32_at(b, o + 4)?;
        let li_flags = u32_at(b, o + 8)?;
        if li_flags & 1 != 0 {
            let suffix_off = u32_at(b, o + 24)? as usize;
            let (base, suffix) = if hsize >= 0x24 {
                let bu = u32_at(b, o + 28)? as usize;
                let su = u32_at(b, o + 32)? as usize;
                (if bu > 0 { wstr_at(b, o + bu) } else { cstr_at(b, o + u32_at(b, o + 16)? as usize) },
                 if su > 0 { wstr_at(b, o + su) } else { cstr_at(b, o + suffix_off) })
            } else {
                (cstr_at(b, o + u32_at(b, o + 16)? as usize), cstr_at(b, o + suffix_off))
            };
            if let Some(base) = base {
                let mut t = base;
                if let Some(sx) = suffix.filter(|s| !s.is_empty()) {
                    if !t.ends_with('\\') { t.push('\\'); }
                    t.push_str(&sx);
                }
                if !t.is_empty() { target = Some(t); }
            }
        }
        o += size;
    }
    // StringData: name, relative path, working dir, arguments, icon location
    let mut strings: [Option<String>; 5] = Default::default();
    for (i, bit) in [0x04u32, 0x08, 0x10, 0x20, 0x40].iter().enumerate() {
        if flags & bit == 0 { continue; }
        let n = u16_at(b, o)? as usize;
        o += 2;
        let s = if unicode {
            let raw = b.get(o..o + n * 2)?;
            o += n * 2;
            String::from_utf16_lossy(&raw.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())
        } else {
            let raw = b.get(o..o + n)?;
            o += n;
            raw.iter().map(|&c| c as char).collect()
        };
        strings[i] = Some(s);
    }
    // ExtraData: environment-variable versions of the target / icon path
    let mut env_target = None;
    let mut env_icon = None;
    while let Some(size) = u32_at(b, o) {
        if size < 8 { break; }
        let sig = u32_at(b, o + 4).unwrap_or(0);
        if sig == 0xA000_0001 || sig == 0xA000_0007 {
            let s = wstr_at(b, o + 8 + 260).filter(|s| !s.is_empty()).or_else(|| cstr_at(b, o + 8));
            if sig == 0xA000_0001 { env_target = s; } else { env_icon = s; }
        }
        o += size as usize;
    }
    let target = target.or(env_target).or_else(|| strings[1].clone());
    let icon_file = strings[4].clone().filter(|s| !s.is_empty()).or(env_icon);
    Some(ShortcutInfo { target, icon_file, icon_index, args: strings[3].clone(), work_dir: strings[2].clone() })
}

/// Write a Windows shortcut (`.lnk`, MS-SHLLINK): `target` started with
/// `args` from `work_dir`, with `icon` (an .ico) and `name` (its comment).
/// Pure Rust (the target found through its LinkInfo path, as Windows does
/// for shortcuts without an item list).
pub fn write_lnk(path: &Path, target: &Path, args: &str, work_dir: &Path, icon: Option<&Path>, name: &str) -> std::io::Result<()> {
    let w16 = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(|c| c.to_le_bytes()).collect() };
    let tgt = target.display().to_string();
    let mut flags: u32 = 0x02 | 0x10 | 0x80;                        // LinkInfo, WorkingDir, Unicode
    if !name.is_empty() { flags |= 0x04; }
    if !args.is_empty() { flags |= 0x20; }
    if icon.is_some() { flags |= 0x40; }
    let mut b: Vec<u8> = Vec::new();
    b.extend_from_slice(&0x4Cu32.to_le_bytes());
    b.extend_from_slice(&[0x01, 0x14, 0x02, 0x00, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46]);
    b.extend_from_slice(&flags.to_le_bytes());
    b.extend_from_slice(&0x20u32.to_le_bytes());                    // FILE_ATTRIBUTE_ARCHIVE
    b.extend_from_slice(&[0u8; 24]);                                // times
    b.extend_from_slice(&0u32.to_le_bytes());                       // size
    b.extend_from_slice(&0i32.to_le_bytes());                       // icon index
    b.extend_from_slice(&1u32.to_le_bytes());                       // SW_SHOWNORMAL
    b.extend_from_slice(&[0u8; 12]);                                // hotkey, reserved
    // LinkInfo: VolumeID (a fixed drive) and the local path, ANSI and Unicode
    let ansi: Vec<u8> = tgt.chars().map(|c| if (c as u32) < 128 { c as u8 } else { b'?' }).chain(std::iter::once(0)).collect();
    let mut wide = w16(&tgt); wide.extend_from_slice(&[0, 0]);
    let vol: Vec<u8> = { let mut v = Vec::new(); v.extend_from_slice(&0x11u32.to_le_bytes()); v.extend_from_slice(&3u32.to_le_bytes());
        v.extend_from_slice(&0u32.to_le_bytes()); v.extend_from_slice(&0x10u32.to_le_bytes()); v.push(0); v };
    let hsize = 0x24usize;
    let vol_off = hsize;
    let base_off = vol_off + vol.len();
    let suffix_off = base_off + ansi.len();
    // (the Unicode strings on an even offset, as Windows writes them)
    let pad = (suffix_off + 1) % 2;
    let base_u_off = suffix_off + 1 + pad;
    let suffix_u_off = base_u_off + wide.len();
    let li_size = suffix_u_off + 2;
    for v in [li_size, hsize, 1, vol_off, base_off, 0, suffix_off, base_u_off, suffix_u_off] { b.extend_from_slice(&(v as u32).to_le_bytes()); }
    b.extend_from_slice(&vol); b.extend_from_slice(&ansi); b.push(0); if pad == 1 { b.push(0); }
    b.extend_from_slice(&wide); b.extend_from_slice(&[0, 0]);
    // StringData
    let mut put = |s: &str| { b.extend_from_slice(&(s.encode_utf16().count() as u16).to_le_bytes()); b.extend_from_slice(&w16(s)); };
    if !name.is_empty() { put(name); }
    put(&work_dir.display().to_string());
    if !args.is_empty() { put(args); }
    if let Some(i) = icon { put(&i.display().to_string()); }
    b.extend_from_slice(&0u32.to_le_bytes());                       // terminal block
    fs::write(path, b)
}

/// An .ico (one 256 x 256 picture, PNG inside) of a picture, fitted in the
/// square (a PS3 game's ICON0.PNG is 320 x 176).
pub fn write_ico(png_path: &Path, ico: &Path) -> Option<()> {
    let img = image::open(png_path).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    let k = 256.0 / w.max(h) as f32;
    let (nw, nh) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
    let small = image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Lanczos3);
    let mut sq = image::RgbaImage::new(256, 256);
    image::imageops::overlay(&mut sq, &small, ((256 - nw) / 2) as i64, ((256 - nh) / 2) as i64);
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(sq).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).ok()?;
    let mut b = vec![0u8, 0, 1, 0, 1, 0];
    b.extend_from_slice(&[0, 0, 0, 0]);                             // 256 x 256, no palette
    b.extend_from_slice(&1u16.to_le_bytes()); b.extend_from_slice(&32u16.to_le_bytes());
    b.extend_from_slice(&(png.len() as u32).to_le_bytes()); b.extend_from_slice(&22u32.to_le_bytes());
    b.extend_from_slice(&png);
    fs::write(ico, b).ok()
}

/// Read a `.url` internet shortcut (`IconFile=` / `IconIndex=` / `URL=`).
pub fn parse_url_file(text: &str) -> ShortcutInfo {
    let mut info = ShortcutInfo::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        match k.trim().to_ascii_lowercase().as_str() {
            "iconfile" => info.icon_file = Some(v.trim().to_string()),
            "iconindex" => info.icon_index = v.trim().parse().unwrap_or(0),
            "url" => info.target = Some(v.trim().to_string()),
            _ => {}
        }
    }
    info
}

/// Expand `%VAR%` parts of a path.
pub(super) fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        let after = &rest[a + 1..];
        match after.find('%') {
            Some(b) => {
                let name = &after[..b];
                match std::env::var(name) {
                    Ok(v) if !name.is_empty() => out.push_str(&v),
                    _ => { out.push('%'); out.push_str(name); out.push('%'); }
                }
                rest = &after[b + 1..];
            }
            None => { out.push('%'); rest = after; }
        }
    }
    out.push_str(rest);
    out
}

/// Where a shortcut's icon should be read from: (file, index).
pub fn shortcut_icon_source(shortcut: &Path) -> Option<(PathBuf, i32)> {
    let ext = shortcut.extension()?.to_string_lossy().to_lowercase();
    if ext == "exe" { return Some((shortcut.to_path_buf(), 0)); }   // a program: its own icon
    let info = match ext.as_str() {
        "lnk" => parse_lnk(&fs::read(shortcut).ok()?)?,
        "url" => parse_url_file(&fs::read_to_string(shortcut).ok()?),
        _ => return None,
    };
    let dir = shortcut.parent().unwrap_or(Path::new(""));
    let resolve = |s: &str| {
        let p = PathBuf::from(expand_env(s.trim().trim_matches('"')));
        if p.is_absolute() { p } else { dir.join(p) }
    };
    if let Some(f) = info.icon_file.as_deref().filter(|s| !s.trim().is_empty()) {
        return Some((resolve(f), info.icon_index));
    }
    let t = info.target.as_deref().filter(|t| !t.contains("://"))?;
    Some((resolve(t), 0))
}

/// Whether a picture has nothing to show: every visible pixel black (what
/// Windows gives for some programs' icons at 256 px), or nothing visible.
pub fn blank_rgba(px: &[u8]) -> bool {
    px.chunks(4).all(|c| c.len() < 4 || c[3] < 8 || (c[0] < 6 && c[1] < 6 && c[2] < 6))
}
/// A game's icon.png that's blank (a black square from a program's icon,
/// made before this was checked): deleted, so the program's icon is made
/// again (and properly). Only small pictures are looked at (a blank one is a
/// few KB).
pub fn drop_blank_icon(dir: &Path) {
    let f = dir.join("icon.png");
    let Ok(m) = fs::metadata(&f) else { return };
    if m.len() > 24_000 { return; }
    let Ok(img) = image::open(&f) else { return };
    if blank_rgba(img.to_rgba8().as_raw()) { let _ = fs::remove_file(&f); }
}
/// A game's icon.png made from its program's icon (artSource "local") by an older version, off
/// centre in its picture: centred (center_png), once a session.
pub fn center_local_icon(dir: &Path) {
    static DONE: std::sync::Mutex<Option<std::collections::HashSet<PathBuf>>> = std::sync::Mutex::new(None);
    let f = dir.join("icon.png");
    if !DONE.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(Default::default).insert(f.clone()) { return; }
    if crate::gameart::art_source(dir, "icon").as_deref() != Some(crate::gameart::SRC_LOCAL) { return; }
    let Ok(b) = fs::read(&f) else { return };
    if b.len() > 400_000 { return; }
    let c = center_png(b.clone());
    if c != b { let tmp = dir.join(".icon.centred.png"); if fs::write(&tmp, &c).is_ok() { let _ = fs::rename(&tmp, &f); } }
}
/// Icon of a program or shortcut (.exe / .lnk / .url), cached as a PNG. None if it can't be read.
pub fn shortcut_icon(shortcut: &Path, cache_dir: &Path) -> Option<String> {
    let meta = fs::metadata(shortcut).ok()?;
    let mut h = DefaultHasher::new();
    // (v2: what's drawn in it centred -- the ones kept before are made again)
    "centred".hash(&mut h);
    shortcut.hash(&mut h);
    meta.len().hash(&mut h);
    meta.modified().ok().hash(&mut h);
    let out = cache_dir.join(format!("{:016x}.png", h.finish()));
    // (one kept blank, from before: made again)
    if out.exists() {
        let blank = fs::metadata(&out).map(|m| m.len() <= 24_000).unwrap_or(false)
            && image::open(&out).map(|i| blank_rgba(i.to_rgba8().as_raw())).unwrap_or(false);
        if !blank { return Some(out.display().to_string()); }
    }
    let (src, idx) = shortcut_icon_source(shortcut)?;
    let png = icon_png(&src, idx)?;
    fs::create_dir_all(cache_dir).ok()?;
    fs::write(&out, png).ok()?;
    Some(out.display().to_string())
}
