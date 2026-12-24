//! Part of gameart.rs: its tests (moved here unchanged).

use super::*;
#[test]
fn closest_name_wins() {
    assert!(likeness("Hollow Knight", "Hollow Knight") > 0.99);
    assert!(likeness("hollow_knight", "Hollow Knight") > 0.99);
    assert!(likeness("Hollow Knight", "Hollow Knight: Silksong") > likeness("Hollow Knight", "Knight Squad"));
    assert!(likeness("Portal 2", "Portal") < likeness("Portal 2", "Portal 2"));
    assert_eq!(url_ext("https://x/y/abc.WEBM?x=1"), "webm");
}
#[test]
fn first_in_shape_then_first() {
    let l = vec![Cand::new("a", 1920, 620), Cand::new("b", 1280, 720), Cand::new("c", 3840, 2160), Cand::new("d", 4000, 1300)];
    let f169 = |r: f64| fits(r, &[R169]);
    // the first one in the right shape (not the biggest)
    let (c, zoom) = choose(&l, &f169).unwrap();
    assert_eq!((c.url.as_str(), zoom), ("b", false));
    let (c, zoom) = choose(&l[..1], &f169).unwrap();
    assert_eq!((c.url.as_str(), zoom), ("a", true));
    let icons = vec![Cand::logo("wide", 1200, 300), Cand::logo("sq", 512, 512)];
    assert_eq!(choose(&icons, &icon_fits).unwrap().0.url, "sq");
    assert!(choose(&icons[..1], &icon_fits).unwrap().1);
    assert_eq!(console_for(&["Atari 2600".into()]).as_deref(), Some("Atari 2600"));
    assert_eq!(console_for(&["PlayStation 4".into(), "PC".into()]).as_deref(), Some("PC"));
    assert_eq!(console_for(&["PlayStation 4".into()]).as_deref(), Some("PS4"));
}
#[test]
fn trophy_banner_looked_for_once() {
    let d = std::env::temp_dir().join(format!("xmb-banner-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap();
    fs::write(d.join("game.json"), "{\"title\":\"G\"}").unwrap();
    // none yet: Steam's looked for; once Steam answered, not again
    assert!(banner_due(&d));
    banner_looked(&d);
    assert!(!banner_due(&d));
    // (Steam Game Art Scraping: one Steam had none of before, looked for again)
    assert!(banner_due_with(&d, true));
    // one dropped in (trophy.*): yours, never looked for, never replaced
    let e = d.join("e"); fs::create_dir_all(&e).unwrap(); fs::write(e.join("game.json"), "{}").unwrap();
    fs::write(e.join("Trophy.PNG"), b"x").unwrap();
    assert!(!banner_due(&e) && !may_replace(&e, "trophy", SRC_STEAM));
    // chosen in Game Information, then removed: by itself, stays removed
    let src = d.join("pic.jpg"); fs::write(&src, b"y").unwrap();
    let f = d.join("f"); fs::create_dir_all(&f).unwrap(); fs::write(f.join("game.json"), "{}").unwrap();
    set_media(&f, "trophy", Some(&src)).unwrap(); mark_source(&f, "trophy", SRC_USER);
    assert!(f.join("trophy.jpg").is_file() && !banner_due(&f));
    set_media(&f, "trophy", None).unwrap();
    assert!(!f.join("trophy.jpg").exists() && !banner_due(&f));
    // (Steam Game Art Scraping: one you removed is looked for again, as an icon or background is)
    assert!(banner_due_with(&f, true) && may_fill_with(&f, "trophy", SRC_STEAM, true));
    assert!(!may_fill_with(&f, "trophy", SRC_STEAM, false));
    // a PS3 game: its own ICON0 stays its picture there
    let g = d.join("g"); fs::create_dir_all(&g).unwrap(); fs::write(g.join("game.json"), "{\"titleId\":\"BLUS30001\"}").unwrap();
    assert!(!banner_due(&g));
    let _ = fs::remove_dir_all(&d);
}
#[test]
fn art_sources_rank() {
    let d = std::env::temp_dir().join(format!("xmb-artsrc-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap();
    fs::write(d.join("game.json"), "{\"title\":\"G\"}").unwrap();
    // nothing yet: anything goes
    assert!(may_replace(&d, "icon", SRC_LOCAL));
    // an older icon file: the program's own; the databases may replace it
    fs::write(d.join("icon.png"), b"x").unwrap();
    assert!(may_replace(&d, "icon", SRC_DB));
    mark_source(&d, "icon", SRC_DB);
    assert!(!may_replace(&d, "icon", SRC_DB) && may_replace(&d, "icon", SRC_PS3));
    mark_source(&d, "icon", SRC_PS3);
    assert!(!may_replace(&d, "icon", SRC_DB) && may_replace(&d, "icon", SRC_USER));
    // removed by you: stays removed
    mark_source(&d, "background", SRC_USER);
    assert!(!may_replace(&d, "background", SRC_PS3));
    let v: serde_json::Value = serde_json::from_str(&fs::read_to_string(d.join("game.json")).unwrap()).unwrap();
    assert_eq!(v["title"], "G");
    let _ = fs::remove_dir_all(&d);
}
#[test]
fn media_is_replaced_and_kept() {
    let d = std::env::temp_dir().join(format!("xmb_gameart_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    fs::write(d.join("icon.png"), b"old").unwrap();
    let src = d.join("new.jpg"); fs::write(&src, b"new").unwrap();
    set_media(&d, "icon", Some(&src)).unwrap();
    assert!(d.join("icon.jpg").exists() && !d.join("icon.png").exists());
    assert!(!d.join("unused").exists());
    assert!(set_media(&d, "background", Some(&d.join("icon.jpg"))).is_ok());
    set_media(&d, "icon", None).unwrap();
    assert!(current(&d, "icon").is_empty());
    assert!(set_media(&d, "music", Some(&src)).is_err());
    let _ = fs::remove_dir_all(&d);
}
