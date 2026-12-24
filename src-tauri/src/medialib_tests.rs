//! Part of medialib.rs: its tests (moved here unchanged).

use super::*;

#[test]
fn links_are_listed_as_their_files() {
    let t = std::env::temp_dir().join(format!("xmb_ml_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t);
    let src = t.join("src/Album A"); let lib = t.join("lib"); fs::create_dir_all(&src).unwrap(); fs::create_dir_all(&lib).unwrap();
    fs::write(src.join("pic.png"), b"\x89PNG\r\n\x1a\n").unwrap();
    fs::write(lib.join("own.png"), b"\x89PNG\r\n\x1a\n").unwrap();
    let rec = t.join("rec.json"); let ix = t.join("ix.json");
    let n = sync_links("photo", &[t.join("src").display().to_string()], &lib, &rec, &|_, _| {});
    assert_eq!(n, 1);
    assert!(lib.join("src/Album A/pic.png.xmbl").exists());
    // a second recognition makes nothing new
    assert_eq!(sync_links("photo", &[t.join("src").display().to_string()], &lib, &rec, &|_, _| {}), 0);
    let ex = Extras { ffmpeg: None, covers: None };
    let items = list(&[lib.clone()], "photo", &ix, &ex, &|_, _| {});
    assert_eq!(items.len(), 2);
    let l = items.iter().find(|i| i.link.is_some()).unwrap();
    assert_eq!(l.name, "pic.png");
    assert_eq!(l.folder.as_deref(), Some("Album A"));
    assert!(l.path.ends_with("pic.png"));
    assert_eq!(remove_source("photo", &t.join("src").display().to_string(), &lib, &rec), 1);
    assert!(!lib.join("src").exists());
    let _ = fs::remove_dir_all(&t);
}

#[test]
fn old_index_entries_are_read_again() {
    let t = std::env::temp_dir().join(format!("xmb_iv_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t); fs::create_dir_all(&t).unwrap();
    let f = t.join("pic.png"); fs::write(&f, b"\x89PNG\r\n\x1a\n0000").unwrap();
    let (m, sz) = stamp(&f).unwrap();
    // what an older version kept for this file (no version: 0)
    let stale = MediaItem { name: "STALE".into(), ..Default::default() };
    let mut map = HashMap::new();
    map.insert(format!("photo|{}", f.display()), serde_json::json!({ "m": m, "s": sz, "item": stale }));
    let ix = t.join("ix.json"); fs::write(&ix, serde_json::to_string(&map).unwrap()).unwrap();
    *index() = Index::default();
    let items = list(&[t.clone()], "photo", &ix, &Extras { ffmpeg: None, covers: None }, &|_, _| {});
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "pic.png");        // read again, not the old entry
    // and kept with the new version
    let saved: serde_json::Value = serde_json::from_str(&fs::read_to_string(&ix).unwrap()).unwrap();
    assert_eq!(saved[format!("photo|{}", f.display())]["v"], INDEX_VERSION);
    let _ = fs::remove_dir_all(&t);
}
#[test]
fn same_files_are_numbered() {
    let t = std::env::temp_dir().join(format!("xmb_cp_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t);
    for d in ["A", "B", "C", "D"] { fs::create_dir_all(t.join(d)).unwrap(); }
    let png = b"\x89PNG\r\n\x1a\n0000".to_vec();
    // B's is the oldest, then A's: the same picture under the same name
    fs::write(t.join("B/pic.png"), &png).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    fs::write(t.join("A/pic.png"), &png).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    fs::write(t.join("D/pic.png"), &png).unwrap();
    // the same name but another size: a different file, left alone
    fs::write(t.join("C/pic.png"), b"\x89PNG\r\n\x1a\n1").unwrap();
    let ex = Extras { ffmpeg: None, covers: None };
    let items = list(&[t.clone()], "photo", &t.join("ix.json"), &ex, &|_, _| {});
    let name = |d: &str| items.iter().find(|i| i.folder.as_deref() == Some(d)).unwrap().name.clone();
    assert_eq!((name("B"), name("A"), name("D"), name("C")), ("pic.png".into(), "pic (2).png".into(), "pic (3).png".into(), "pic.png".into()));
    // listed by name, each copy after the one it copies
    let order: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
    assert_eq!(&order[2..], &["pic (2).png".to_string(), "pic (3).png".to_string()]);
    let _ = fs::remove_dir_all(&t);
}

/// Times the listings on a big library in XMB_BENCH (Music / Photos /
/// Videos / Games folders): the first time (nothing indexed) and again.
#[test]
fn bench_libraries() {
    let Ok(root) = std::env::var("XMB_BENCH") else { return };
    let root = PathBuf::from(root);
    let covers = root.join("covers");
    for (kind, dir) in [("music", "Music"), ("photo", "Photos"), ("video", "Videos")] {
        let ix = root.join(format!("ix_{kind}.json"));
        let _ = fs::remove_file(&ix); *index() = Index::default();
        let ex = Extras { ffmpeg: None, covers: Some(&covers) };
        let t = std::time::Instant::now();
        let a = list(&[root.join(dir)], kind, &ix, &ex, &|_, _| {});
        let cold = t.elapsed();
        *index() = Index::default();          // a new start: the index is read from disk
        let t = std::time::Instant::now();
        let b = list(&[root.join(dir)], kind, &ix, &ex, &|_, _| {});
        let warm_disk = t.elapsed();
        let t = std::time::Instant::now();
        let _ = list(&[root.join(dir)], kind, &ix, &ex, &|_, _| {});
        let warm = t.elapsed();
        let numbered = b.iter().filter(|m| m.name.contains(" (")).count();
        println!("BENCH {kind:6} {:5} files  first {:>8.1?}  next start {:>8.1?}  again {:>8.1?}  numbered as copies {}", a.len(), cold, warm_disk, warm, numbered);
    }
    let t = std::time::Instant::now();
    let g = crate::library::scan(&[root.join("Games").display().to_string()], None);
    println!("BENCH games  {:5} folders scan {:>8.1?}", g.len(), t.elapsed());
}

#[test]
fn fingerprint_follows_the_files() {
    let t = std::env::temp_dir().join(format!("xmb_fp_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t); fs::create_dir_all(t.join("A")).unwrap();
    fs::write(t.join("A/a.png"), b"\x89PNG\r\n\x1a\n00").unwrap();
    fs::write(t.join("notes.txt"), b"not a picture").unwrap();
    let dirs = [t.clone()];
    let f1 = fingerprint(&dirs, "photo");
    assert_eq!(f1, fingerprint(&dirs, "photo"), "nothing changed: the same");
    assert!(f1.starts_with("1-"));
    fs::write(t.join("other.txt"), b"still not a picture").unwrap();
    assert_eq!(f1, fingerprint(&dirs, "photo"), "a file of another kind doesn't count");
    fs::write(t.join("A/b.png"), b"\x89PNG\r\n\x1a\n01").unwrap();
    let f2 = fingerprint(&dirs, "photo");
    assert!(f2 != f1 && f2.starts_with("2-"), "a new file");
    fs::write(t.join("A/b.png"), b"\x89PNG\r\n\x1a\n0123").unwrap();
    let f3 = fingerprint(&dirs, "photo");
    assert_ne!(f3, f2, "a file changed (its size)");
    fs::rename(t.join("A/b.png"), t.join("A/c.png")).unwrap();
    assert_ne!(fingerprint(&dirs, "photo"), f3, "a file renamed");
    fs::remove_file(t.join("A/c.png")).unwrap();
    assert_eq!(fingerprint(&dirs, "photo"), f1, "back to the same files: the same");
    let _ = fs::remove_dir_all(&t);
}
#[test]
fn songs_read_without_ffmpeg_are_read_again_with_it() {
    // (needs an ffmpeg on PATH to make the WMA; skipped otherwise)
    let ff = std::path::PathBuf::from(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
    let root = std::env::temp_dir().join("xmb_wma_reread");
    let _ = fs::remove_dir_all(&root); fs::create_dir_all(&root).unwrap();
    let wma = root.join("song.wma");
    let made = std::process::Command::new(&ff).args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "sine=frequency=440:duration=2",
        "-c:a", "wmav2", "-metadata", "title=Song Title", "-metadata", "artist=Someone"]).arg(&wma).status().map(|s| s.success()).unwrap_or(false);
    if !made { return; }
    let ix = root.join("index.json");
    let without = list(&[root.clone()], "music", &ix, &Extras { ffmpeg: None, covers: None }, &|_, _| {});
    assert_eq!(without[0].title, None);
    let with = list(&[root.clone()], "music", &ix, &Extras { ffmpeg: Some(&ff), covers: None }, &|_, _| {});
    assert_eq!(with[0].title.as_deref(), Some("Song Title"));
    assert_eq!(with[0].artist.as_deref(), Some("Someone"));
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn files_gone_are_forgotten() {
    let t = std::env::temp_dir().join(format!("xmb_mlgone_{}", std::process::id()));
    let _ = fs::remove_dir_all(&t);
    fs::create_dir_all(t.join("lib")).unwrap();
    let ix = t.join("ix.json");
    for n in ["a.png", "b.png"] { image::RgbImage::new(4, 4).save(t.join("lib").join(n)).unwrap(); }
    let ex = Extras { ffmpeg: None, covers: None };
    let _ = list(&[t.join("lib")], "photo", &ix, &ex, &|_, _| {});
    // b deleted, and a file of a folder that isn't there (a drive unplugged)
    fs::remove_file(t.join("lib/b.png")).unwrap();
    with_index(&ix, |i| { let e = i.map.values().next().unwrap().clone(); i.map.insert("photo|Z:/unplugged/c.png".into(), e); });
    assert_eq!(forget_missing(&ix), 1);
    let keys: Vec<String> = with_index(&ix, |i| i.map.keys().cloned().collect());
    assert!(keys.iter().any(|k| k.ends_with("a.png")) && !keys.iter().any(|k| k.ends_with("b.png")) && keys.iter().any(|k| k.contains("unplugged")));
    let _ = fs::remove_dir_all(&t);
}
#[test]
fn videos_and_covers_read_without_ffmpeg_are_read_again_with_it() {
    // (needs an ffmpeg on PATH to make the files; skipped otherwise)
    let ff = std::path::PathBuf::from(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
    let root = std::env::temp_dir().join("xmb_ff_reread");
    let _ = fs::remove_dir_all(&root); fs::create_dir_all(&root).unwrap();
    let run = |args: &[&str]| std::process::Command::new(&ff).args(["-hide_banner", "-loglevel", "error", "-y"]).args(args).status().map(|s| s.success()).unwrap_or(false);
    // a video the built-in reader doesn't know (AVI)
    let vids = root.join("v"); fs::create_dir_all(&vids).unwrap();
    let avi = vids.join("clip.avi").to_string_lossy().to_string();
    if !run(&["-f", "lavfi", "-i", "testsrc=size=320x240:duration=3", "-c:v", "mpeg4", &avi]) { return; }
    let ix = root.join("vindex.json");
    let without = list(&[vids.clone()], "video", &ix, &Extras { ffmpeg: None, covers: None }, &|_, _| {});
    assert_eq!(without[0].duration_secs, None);
    let with = list(&[vids.clone()], "video", &ix, &Extras { ffmpeg: Some(&ff), covers: None }, &|_, _| {});
    assert_eq!(with[0].duration_secs, Some(3));
    assert_eq!((with[0].width, with[0].height), (Some(320), Some(240)));
    // a song whose cover only FFmpeg reads: no cover without it (and not
    // "none" for good), the cover with it
    let songs = root.join("s"); fs::create_dir_all(&songs).unwrap();
    let jpg = root.join("c.jpg").to_string_lossy().to_string();
    let wma = songs.join("song.wma").to_string_lossy().to_string();
    if !run(&["-f", "lavfi", "-i", "color=red:size=64x64", "-frames:v", "1", &jpg]) { return; }
    if !run(&["-f", "lavfi", "-i", "sine=duration=1", "-i", &jpg, "-map", "0", "-map", "1", "-c:a", "wmav2", "-c:v", "copy", "-disposition:v", "attached_pic", &wma]) { return; }
    let covers = root.join("covers"); fs::create_dir_all(&covers).unwrap();
    let sx = root.join("sindex.json");
    let without = list(&[songs.clone()], "music", &sx, &Extras { ffmpeg: None, covers: Some(&covers) }, &|_, _| {});
    let with = list(&[songs.clone()], "music", &sx, &Extras { ffmpeg: Some(&ff), covers: Some(&covers) }, &|_, _| {});
    if without[0].cover.is_none() { assert!(with[0].cover.is_some(), "the cover is read once FFmpeg is there"); }
    let _ = fs::remove_dir_all(&root);
}
