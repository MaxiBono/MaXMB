//! Game recognition: Windows glue (an exe's icon and version).

use super::{encode_png, VersionInfo};
use core::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;

#[repr(C)]
struct ICONINFO { f_icon: i32, x: u32, y: u32, hbm_mask: isize, hbm_color: isize }
#[repr(C)]
struct BITMAP { ty: i32, width: i32, height: i32, width_bytes: i32, planes: u16, bits_pixel: u16, bits: *mut c_void }
#[repr(C)]
struct BITMAPINFOHEADER { size: u32, width: i32, height: i32, planes: u16, bit_count: u16, compression: u32,
    size_image: u32, xppm: i32, yppm: i32, clr_used: u32, clr_important: u32 }
#[repr(C)]
struct BITMAPINFO { header: BITMAPINFOHEADER, colors: [u32; 3] }

#[link(name = "user32")]
extern "system" {
    fn PrivateExtractIconsW(file: *const u16, idx: i32, cx: i32, cy: i32, icons: *mut isize, ids: *mut u32, n: u32, flags: u32) -> u32;
    fn DestroyIcon(h: isize) -> i32;
    fn GetIconInfo(h: isize, info: *mut ICONINFO) -> i32;
    fn GetDC(h: isize) -> isize;
    fn ReleaseDC(h: isize, dc: isize) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn GetObjectW(h: isize, n: i32, out: *mut c_void) -> i32;
    fn GetDIBits(dc: isize, bm: isize, start: u32, lines: u32, bits: *mut c_void, bi: *mut BITMAPINFO, usage: u32) -> i32;
    fn DeleteObject(h: isize) -> i32;
}
#[link(name = "version")]
extern "system" {
    fn GetFileVersionInfoSizeW(file: *const u16, handle: *mut u32) -> u32;
    fn GetFileVersionInfoW(file: *const u16, handle: u32, len: u32, data: *mut c_void) -> i32;
    fn VerQueryValueW(block: *const c_void, sub: *const u16, buf: *mut *mut c_void, len: *mut u32) -> i32;
}

fn wide(s: &std::ffi::OsStr) -> Vec<u16> { s.encode_wide().chain(std::iter::once(0)).collect() }

unsafe fn bits32(dc: isize, bm: isize, w: i32, h: i32) -> Option<Vec<u8>> {
    let mut bi = BITMAPINFO {
        header: BITMAPINFOHEADER { size: 40, width: w, height: -h, planes: 1, bit_count: 32, compression: 0,
            size_image: 0, xppm: 0, yppm: 0, clr_used: 0, clr_important: 0 },
        colors: [0; 3],
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    if GetDIBits(dc, bm, 0, h as u32, buf.as_mut_ptr() as *mut c_void, &mut bi, 0) == 0 { return None; }
    Some(buf)
}

/// The icon at `index` of an exe / dll / ico file, as a PNG: 256 px, or
/// (Windows giving a picture with no colour at that size, all black, as
/// for some Unity games) the largest smaller size that has its colours.
pub fn icon_png(file: &Path, index: i32) -> Option<Vec<u8>> {
    [256, 128, 64, 48, 32].into_iter().find_map(|sz| icon_png_at(file, index, sz))
}
fn icon_png_at(file: &Path, index: i32, size: i32) -> Option<Vec<u8>> {
    let path = wide(file.as_os_str());
    unsafe {
        let mut icon: isize = 0;
        let mut id: u32 = 0;
        let n = PrivateExtractIconsW(path.as_ptr(), index, size, size, &mut icon, &mut id, 1, 0);
        if n == 0 || n == u32::MAX || icon == 0 { return None; }
        let mut info = ICONINFO { f_icon: 0, x: 0, y: 0, hbm_mask: 0, hbm_color: 0 };
        if GetIconInfo(icon, &mut info) == 0 { DestroyIcon(icon); return None; }
        let mut bm: BITMAP = std::mem::zeroed();
        let src = if info.hbm_color != 0 { info.hbm_color } else { info.hbm_mask };
        GetObjectW(src, std::mem::size_of::<BITMAP>() as i32, &mut bm as *mut _ as *mut c_void);
        let w = bm.width;
        let h = if info.hbm_color != 0 { bm.height } else { bm.height / 2 };
        let dc = GetDC(0);
        let mut out = None;
        if w > 0 && h > 0 && info.hbm_color != 0 {
            if let Some(mut px) = bits32(dc, info.hbm_color, w, h) {
                let has_alpha = px.chunks(4).any(|c| c[3] != 0);
                let mask = if has_alpha { None } else { bits32(dc, info.hbm_mask, w, h) };
                for (i, c) in px.chunks_mut(4).enumerate() {
                    c.swap(0, 2); // BGRA -> RGBA
                    if let Some(m) = &mask { c[3] = if m[i * 4] == 0 { 255 } else { 0 }; }
                }
                if !super::blank_rgba(&px) { out = encode_png(w as u32, h as u32, &px); }
            }
        }
        ReleaseDC(0, dc);
        if info.hbm_color != 0 { DeleteObject(info.hbm_color); }
        if info.hbm_mask != 0 { DeleteObject(info.hbm_mask); }
        DestroyIcon(icon);
        out
    }
}

/// Name, company and version from the exe's version resource.
pub fn version_info(exe: &Path) -> VersionInfo {
    let path = wide(exe.as_os_str());
    let mut vi = VersionInfo::default();
    unsafe {
        let mut handle = 0u32;
        let size = GetFileVersionInfoSizeW(path.as_ptr(), &mut handle);
        if size == 0 { return vi; }
        let mut data = vec![0u8; size as usize];
        if GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr() as *mut c_void) == 0 { return vi; }
        let block = data.as_ptr() as *const c_void;
        let query = |sub: &str| -> Option<(*mut c_void, u32)> {
            let w: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();
            let mut p: *mut c_void = std::ptr::null_mut();
            let mut len = 0u32;
            if VerQueryValueW(block, w.as_ptr(), &mut p, &mut len) != 0 && !p.is_null() && len > 0 { Some((p, len)) } else { None }
        };
        let mut langs: Vec<String> = Vec::new();
        if let Some((p, len)) = query("\\VarFileInfo\\Translation") {
            let pairs = std::slice::from_raw_parts(p as *const u16, (len / 2) as usize);
            for c in pairs.chunks(2) { if c.len() == 2 { langs.push(format!("{:04x}{:04x}", c[0], c[1])); } }
        }
        langs.extend(["040904b0".to_string(), "040904e4".to_string(), "000004b0".to_string()]);
        let get = |key: &str| -> Option<String> {
            for l in &langs {
                if let Some((p, len)) = query(&format!("\\StringFileInfo\\{l}\\{key}")) {
                    let s = std::slice::from_raw_parts(p as *const u16, len as usize);
                    let end = s.iter().position(|&c| c == 0).unwrap_or(s.len());
                    let v = String::from_utf16_lossy(&s[..end]).trim().to_string();
                    if !v.is_empty() { return Some(v); }
                }
            }
            None
        };
        vi.product_name = get("ProductName");
        vi.file_description = get("FileDescription");
        vi.product_version = get("ProductVersion");
        vi.file_version = get("FileVersion");
    }
    vi
}
