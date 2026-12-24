//! Part of themes.rs: its tests (moved here unchanged).

use super::*;
/// A PS3 theme as it's unpacked (p3t::install): icons, sounds, background, pointers, scene.
fn fake_unpacked(root: &Path) -> PathBuf {
    let d = root.join("unpacked");
    fs::create_dir_all(d.join("icons")).unwrap(); fs::create_dir_all(d.join("sounds")).unwrap(); fs::create_dir_all(d.join("pointers")).unwrap();
    let png = |w: u32, h: u32| crate::p3t::encode_png(w, h, &vec![200u8; (w * h * 4) as usize]).unwrap();
    for i in ["icon_game", "icon_setting", "icon_music_default", "icon_music_album_default"] { fs::write(d.join("icons").join(format!("{i}.png")), png(4, 4)).unwrap(); }
    fs::write(d.join("sounds").join("se_cursor.wav"), b"RIFFcursor").unwrap();
    fs::write(d.join("sounds").join("se_decide.wav"), b"RIFFdecide").unwrap();
    fs::write(d.join("background.jpg"), b"\xff\xd8bg").unwrap();
    fs::write(d.join("pointers").join("pointer_arrow.png"), png(32, 32)).unwrap();
    fs::write(d.join("pointers").join("pointer_grab.png"), png(48, 40)).unwrap();
    // a scene with two textures (rgba), its script
    let tex = |w: usize, h: usize| { let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::fast()); std::io::Write::write_all(&mut z, &vec![9u8; w * h * 4]).unwrap(); z.finish().unwrap() };
    fs::write(d.join("tex0.z"), tex(4, 4)).unwrap(); fs::write(d.join("tex1.z"), tex(8, 2)).unwrap();
    fs::write(d.join("scene.json"), r#"{"camera":{},"actors":[],"models":[],"lights":[],"textures":[{"id":"snow","format":"rgba","width":4,"height":4,"levels":1},{"id":"glow beam","format":"rgba","width":8,"height":2,"levels":1}]}"#).unwrap();
    fs::write(d.join("script.vsmx"), b"VSMX").unwrap();
    fs::write(d.join("theme.json"), r#"{"id":"snowy-1","name":"Snowy","icons":["icon_game","icon_setting","icon_music_default","icon_music_album_default"],"background":"background.jpg",
        "sounds":{"se_cursor":"sounds/se_cursor.wav","se_decide":"sounds/se_decide.wav"},
        "pointers":{"pointer_arrow":{"file":"pointers/pointer_arrow.png","x":20,"y":5},"pointer_grab":{"file":"pointers/pointer_grab.png","x":25,"y":20}},"scene":true}"#).unwrap();
    d
}

#[test]
fn a_ps3_themes_parts_each_in_its_own_place() {
    let root = std::env::temp_dir().join(format!("xmb-parts-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let un = fake_unpacked(&root);
    let r = PartRoots { icon: root.join("Icon"), sound: root.join("Sound Effects"), photos: root.join("Photos"), cursor: root.join("Cursor"), overlay: root.join("PS3 Overlay") };
    for d in [&r.icon, &r.sound, &r.photos, &r.cursor, &r.overlay] { fs::create_dir_all(d).unwrap(); }
    // the Icon Set: its icons (not the ones a PS3 theme never shows), named after the theme
    let d = extract_part(&un, "icons", "Snowy: Winter", &r).unwrap();
    assert_eq!(d.file_name().unwrap(), "Snowy Winter");
    let l = list_icon_themes(&r.icon);
    assert_eq!((l.len(), l[0]["name"].as_str()), (1, Some("Snowy: Winter")));
    assert!(l[0]["icons"]["icon_game.png"].is_string() && l[0]["icons"]["icon_music_default.png"].is_null());
    // (its album picture too, for Theme Folders only: the Music folders' with it on)
    assert!(l[0]["icons"]["icon_music_album_default.png"].is_string());
    assert_eq!(l[0]["folderOnly"], json!(["icon_music_album_default.png"]));
    // (extracted again: the same set, not a second one)
    extract_part(&un, "icons", "Snowy: Winter", &r).unwrap();
    assert_eq!(list_icon_themes(&r.icon).len(), 1);
    // the sounds, by the system's names
    extract_part(&un, "sounds", "Snowy", &r).unwrap();
    let s = list_sound_packs(&r.sound);
    assert_eq!(s[0]["sounds"].as_object().unwrap().keys().cloned().collect::<Vec<_>>(), vec!["cursor", "enter"]);
    // the background, a photo (the same again: not twice)
    let p = extract_part(&un, "background", "Snowy", &r).unwrap();
    assert_eq!(p, r.photos.join("Snowy.jpg"));
    assert_eq!(extract_part(&un, "background", "Snowy", &r).unwrap(), p);
    // the mouse pointers, as cursors with their tips
    extract_part(&un, "pointers", "Snowy", &r).unwrap();
    let c = list_cursor_sets(&r.cursor);
    assert_eq!(c[0]["cursors"].as_object().unwrap().len(), 2);
    let cur = fs::read(c[0]["cursors"]["arrow"].as_str().unwrap()).unwrap();
    assert_eq!(&cur[0..6], &[0, 0, 2, 0, 1, 0]);
    assert_eq!((cur[6], cur[7], u16::from_le_bytes([cur[10], cur[11]]), u16::from_le_bytes([cur[12], cur[13]])), (32, 32, 20, 5));
    // the overlay: its scene and its pictures
    let o = extract_part(&un, "overlay", "Snowy", &r).unwrap();
    assert!(o.join("scene.json").is_file() && o.join("script.vsmx").is_file());
    let ov = list_ps3_overlays(&r.overlay);
    assert_eq!(ov[0]["images"].as_array().unwrap().len(), 2);
    let first = ov[0]["images"][0].as_str().unwrap().to_string();
    assert!(first.ends_with("00-snow.png"), "{first}");
    // (a picture deleted: none in its place; changed: its mark changes)
    let st = ov[0]["stamp"].as_str().unwrap().to_string();
    fs::remove_file(ov[0]["images"][1].as_str().unwrap()).unwrap();
    let ov2 = list_ps3_overlays(&r.overlay);
    assert!(ov2[0]["images"][1].is_null() && ov2[0]["images"][0].is_string());
    assert_ne!(ov2[0]["stamp"].as_str().unwrap(), st);
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn sets_renamed_and_deleted() {
    let root = std::env::temp_dir().join(format!("xmb-setnames-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let icons = root.join("Icon");
    let a = icons.join("Old Set");
    fs::create_dir_all(&a).unwrap();
    fs::write(a.join("icon_game.png"), b"x").unwrap();
    fs::write(a.join("Old Set.json"), r#"{"name":"Old Set","author":"me"}"#).unwrap();
    fs::create_dir_all(icons.join("Taken")).unwrap();
    // renamed: its folder and its .json (the file named after the folder too); a name taken: numbered
    let n = rename_set(&a, &icons, "Taken").unwrap();
    assert_eq!(n.file_name().unwrap(), "Taken (2)");
    let v: Value = serde_json::from_str(&fs::read_to_string(n.join("Taken (2).json")).unwrap()).unwrap();
    assert_eq!((v["name"].as_str(), v["author"].as_str()), (Some("Taken"), Some("me")));
    assert!(!n.join("Old Set.json").exists() && !a.exists());
    assert_eq!(list_icon_themes(&icons)[0]["name"], "Taken");
    // a set with no .json: one made
    let b = icons.join("Plain"); fs::create_dir_all(&b).unwrap(); fs::write(b.join("icon_game.png"), b"x").unwrap();
    let nb = rename_set(&b, &icons, "Fancy").unwrap();
    assert!(nb.join("Fancy.json").is_file());
    // nothing outside its folder
    assert!(rename_set(&root, &icons, "x").is_err() && delete_set(&root, &icons).is_err());
    delete_set(&nb, &icons).unwrap();
    assert!(!nb.exists());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_custom_theme_renamed() {
    let root = std::env::temp_dir().join(format!("xmbctr-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let themes = root.join("Themes"); let cache = root.join("cache");
    fs::create_dir_all(&themes).unwrap(); fs::create_dir_all(&cache).unwrap();
    let pic = root.join("bg.png"); fs::write(&pic, b"\x89PNGfake").unwrap();
    let p = create_custom(&themes, "First", &json!({"wallpaper": "file:media/bg.png"}), &[("media/bg.png".into(), pic.clone())]).unwrap();
    let n = rename_custom(&p, &themes, "Second: Edition").unwrap();
    assert_eq!(n.file_name().unwrap(), "Second Edition.zip");
    assert!(!p.exists());
    let l = list_custom(&themes, &cache);
    assert_eq!(l.len(), 1);
    assert_eq!(l[0]["name"], "Second: Edition");
    assert_eq!(l[0]["settings"]["wallpaper"], "file:media/bg.png");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn cursor_sets_written_for_the_browser() {
    let root = std::env::temp_dir().join(format!("xmb-cursors-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let set = root.join("Cursor").join("Mine");
    fs::create_dir_all(&set).unwrap();
    // an animated arrow, a picture for the pen (its tip in the .json), a cursor for "Finger" (any case)
    fs::write(set.join("arrow.ani"), b"RIFFani").unwrap();
    fs::write(set.join("pen.png"), crate::p3t::encode_png(16, 24, &vec![255u8; 16 * 24 * 4]).unwrap()).unwrap();
    fs::write(set.join("Finger.cur"), b"curfile").unwrap();
    fs::write(set.join("notes.txt"), b"x").unwrap();
    fs::write(set.join("Mine.json"), r#"{"name":"Mine","tips":{"pen":[3,20]}}"#).unwrap();
    let l = list_cursor_sets(&root.join("Cursor"));
    assert_eq!((l.len(), l[0]["name"].as_str(), l[0]["cursors"].as_object().unwrap().len()), (1, Some("Mine"), 3));
    let out = root.join("out");
    let own: Vec<(&str, &[u8])> = CURSOR_NAMES.iter().map(|n| (*n, &b"own"[..])).collect();
    write_cursor_set(Some(&set), &out, &own);
    assert_eq!(fs::read(out.join("arrow.ani")).unwrap(), b"RIFFani");
    assert_eq!(fs::read(out.join("finger.cur")).unwrap(), b"curfile");
    let pen = fs::read(out.join("pen.cur")).unwrap();
    assert_eq!((pen[6], pen[7], u16::from_le_bytes([pen[10], pen[11]]), u16::from_le_bytes([pen[12], pen[13]])), (16, 24, 3, 20));
    assert_eq!(fs::read(out.join("grab.cur")).unwrap(), b"own");
    // back to the system's own: no animated one left behind
    write_cursor_set(None, &out, &own);
    assert!(!out.join("arrow.ani").exists());
    assert_eq!(fs::read(out.join("arrow.cur")).unwrap(), b"own");
    assert!(cur_from_rgba(300, 10, &vec![0; 300 * 40], 0, 0).is_none());
    // a set named as the usual ones are (Windows' names): each known by its name
    let win = root.join("Cursor").join("Aero");
    fs::create_dir_all(&win).unwrap();
    for f in ["Normal Select.ani", "Link Select.cur", "Text Select.cur", "Move.cur", "Help Select.cur", "Busy.ani", "Working in Background.ani", "Handwriting.cur", "readme.txt"] { fs::write(win.join(f), b"c").unwrap(); }
    let c = collect_cursors(&win);
    let name = |k: &str| c.get(k).and_then(|v| v.as_str()).map(|p| Path::new(p).file_name().unwrap().to_string_lossy().to_string());
    assert_eq!((name("arrow"), name("finger"), name("pen"), name("hand"), name("click"), name("grab")),
        (Some("Normal Select.ani".into()), Some("Link Select.cur".into()), Some("Text Select.cur".into()), Some("Move.cur".into()), None, None));
    assert_eq!((cursor_role_of("aero_arrow"), cursor_role_of("Grabbing"), cursor_role_of("hand_pressed"), cursor_role_of("Help")), (Some("arrow"), Some("grab"), Some("hand"), None));
    // (one named as the browser's wins over one named the usual way)
    fs::write(win.join("arrow.cur"), b"mine").unwrap();
    assert_eq!(name_of(&collect_cursors(&win), "arrow"), Some("arrow.cur".into()));
    // a set's cursor scheme (.crs) first: every cursor it gives, Windows' others too, whatever
    // the files are named (its "Path" in any letters' case); the browser's it doesn't give: by name
    let paw = root.join("Cursor").join("Blue Paw");
    fs::create_dir_all(&paw).unwrap();
    for f in ["Busy.ani", "Normal select.ani", "Link select.ani", "move.cur", "Help select.ani", "Vertical resize.ani", "Odd.cur", "grab.cur", "Grabbing.cur"] { fs::write(paw.join(f), b"c").unwrap(); }
    fs::write(paw.join("blue-paw.crs"), "\u{feff}[Wait]\r\nPath=Busy.ani\r\n\r\n[Arrow]\r\nPath=normal SELECT.ani\r\n\r\n[Hand]\r\nPath=Link select.ani\r\n\r\n[SizeAll]\r\nPath=move.cur\r\n\r\n[IBeam]\r\nPath=Odd.cur\r\n\r\n[Help]\r\nPath=Help select.ani\r\n\r\n[SizeNS]\r\nPath=Vertical resize.ani\r\n\r\n[Pin]\r\nPath=missing.ani\r\n").unwrap();
    let c = collect_cursors(&paw);
    assert_eq!((name_of(&c, "arrow"), name_of(&c, "finger"), name_of(&c, "hand"), name_of(&c, "pen")),
        (Some("Normal select.ani".into()), Some("Link select.ani".into()), Some("move.cur".into()), Some("Odd.cur".into())));
    assert_eq!((name_of(&c, "wait"), name_of(&c, "help"), name_of(&c, "sizens"), name_of(&c, "pin")), (Some("Busy.ani".into()), Some("Help select.ani".into()), Some("Vertical resize.ani".into()), None));
    assert_eq!(name_of(&c, "grab"), Some("grab.cur".into()), "not in its scheme: the browser's name first, then the closest");
    // (the ones neither its scheme nor the browser's names give: the closest name, never a file
    // the scheme already gave to another)
    assert_eq!(name_of(&c, "click"), None);
    fs::write(paw.join("Pressed.cur"), b"c").unwrap();
    assert_eq!(name_of(&collect_cursors(&paw), "click"), Some("Pressed.cur".into()));
    // (a file named as one of the browser's: that one too, even when the scheme gave it to another
    // of Windows' -- "Pen.ani", the handwriting one, is the pen too)
    let paw2 = root.join("Cursor").join("Paw 2");
    fs::create_dir_all(&paw2).unwrap();
    for f in ["Normal select.ani", "Pen.ani", "Odd.cur"] { fs::write(paw2.join(f), b"c").unwrap(); }
    fs::write(paw2.join("p.crs"), "[Arrow]\r\nPath=Normal select.ani\r\n[NWPen]\r\nPath=Pen.ani\r\n[Crosshair]\r\nPath=Odd.cur\r\n").unwrap();
    let c = collect_cursors(&paw2);
    assert_eq!((name_of(&c, "pen"), name_of(&c, "nwpen"), name_of(&c, "cross")), (Some("Pen.ani".into()), Some("Pen.ani".into()), Some("Odd.cur".into())));
    // an install file (.inf) next: what the .crs doesn't give (its [Strings] filled in, %10% Windows' folder)
    let gta = root.join("Cursor").join("GTA");
    fs::create_dir_all(&gta).unwrap();
    for f in ["Night_32.ani", "Night_256.ani", "night-text_32.ani", "Night - Link_32.ani", "night-move_32.ani", "night-busy_32.ani", "Night - Precision_32.ani"] { fs::write(gta.join(f), b"c").unwrap(); }
    fs::write(gta.join("install.inf"), "[Version]\r\nsignature=\"$CHICAGO$\"\r\n[Scheme.Reg]\r\nHKCU,\"Control Panel\\Cursors\",\"Arrow\",,\"%10%\\Cursors\\253534\\Night_32.ani\"\r\n\
HKCU,\"Control Panel\\Cursors\",\"IBeam\",0x00020000,\"%10%\\%CUR_DIR%\\%text%\"\r\nHKCU,\"Control Panel\\Cursors\",\"Hand\",,\"%10%\\Cursors\\253534\\NIGHT - LINK_32.ani\"\r\n\
HKCU,\"Control Panel\\Cursors\",\"Wait\",,\"%10%\\Cursors\\253534\\night-busy_32.ani\" ; busy\r\nHKCU,\"Control Panel\\Cursors\",\"Crosshair\",,\"%10%\\Cursors\\253534\\Night - Precision_32.ani\"\r\n\
HKCU,\"Control Panel\\Cursors\",,,\"GTA set\"\r\nHKCU,\"Control Panel\\Cursors\\Schemes\",\"GTA set\",,\"%10%\\Cursors\\253534\\Night_32.ani,x\"\r\n\
[Strings]\r\nCUR_DIR = \"Cursors\\253534\"\r\ntext = \"night-text_32.ani\"\r\n").unwrap();
    let c = collect_cursors(&gta);
    assert_eq!((name_of(&c, "arrow"), name_of(&c, "pen"), name_of(&c, "finger"), name_of(&c, "wait"), name_of(&c, "cross"), name_of(&c, "hand")),
        (Some("Night_32.ani".into()), Some("night-text_32.ani".into()), Some("Night - Link_32.ani".into()), Some("night-busy_32.ani".into()),
         Some("Night - Precision_32.ani".into()), Some("night-move_32.ani".into())), "the .inf, then the closest name (move: the hand)");
    // (with a .crs too: the .crs first, the .inf for the rest)
    fs::write(gta.join("a.crs"), "[Arrow]\r\nPath=Night_256.ani\r\n").unwrap();
    let c = collect_cursors(&gta);
    assert_eq!((name_of(&c, "arrow"), name_of(&c, "pen")), (Some("Night_256.ani".into()), Some("night-text_32.ani".into())));
    // each set listed has a .json of its own with its name (one written, named as its folder)
    let l = list_cursor_sets(&root.join("Cursor"));
    assert!(gta.join("GTA.json").is_file() && paw.join("Blue Paw.json").is_file());
    assert_eq!(l.iter().find(|s| s["dir"].as_str() == Some(&gta.display().to_string())).map(|s| s["name"].clone()), Some(json!("GTA")));
    assert_eq!(fs::read_to_string(set.join("Mine.json")).unwrap(), r#"{"name":"Mine","tips":{"pen":[3,20]}}"#, "its own kept");
    // no scheme: the browser's names for the ones named so, the closest name for the rest
    let mix = root.join("Cursor").join("Mix");
    fs::create_dir_all(&mix).unwrap();
    for f in ["arrow.cur", "finger.cur", "Text Select.cur", "Grabbing.cur", "Normal Select.ani"] { fs::write(mix.join(f), b"c").unwrap(); }
    let c = collect_cursors(&mix);
    assert_eq!((name_of(&c, "arrow"), name_of(&c, "finger"), name_of(&c, "pen"), name_of(&c, "grab"), name_of(&c, "hand"), name_of(&c, "click")),
        (Some("arrow.cur".into()), Some("finger.cur".into()), Some("Text Select.cur".into()), Some("Grabbing.cur".into()), None, None));
    let out2 = root.join("out2");
    write_cursor_set(Some(&paw), &out2, &own);
    assert!(out2.join("wait.ani").is_file() && out2.join("help.ani").is_file() && out2.join("sizens.ani").is_file() && !out2.join("pin.ani").exists());
    // (another set: the scheme's extra ones gone with it)
    write_cursor_set(None, &out2, &own);
    assert!(!out2.join("wait.ani").exists() && out2.join("arrow.cur").is_file());
    let _ = fs::remove_dir_all(&root);
}
fn name_of(c: &serde_json::Map<String, Value>, k: &str) -> Option<String> { c.get(k).and_then(|v| v.as_str()).map(|p| Path::new(p).file_name().unwrap().to_string_lossy().to_string()) }

#[test]
fn custom_roundtrip() {
    let root = std::env::temp_dir().join(format!("xmbct-{}", std::process::id()));
    let themes = root.join("Themes"); let cache = root.join("cache");
    fs::create_dir_all(&themes).unwrap(); fs::create_dir_all(&cache).unwrap();
    let pic = root.join("bg.png"); fs::write(&pic, b"\x89PNGfake").unwrap();
    let p = create_custom(&themes, "My: Theme", &json!({"wallpaper": "file:media/bg.png", "iconColor": "#ff0000"}),
        &[("media/bg.png".into(), pic.clone()), ("icons/icon_game.png".into(), pic.clone())]).unwrap();
    assert!(p.file_name().unwrap().to_string_lossy().ends_with(".zip"));
    let l = list_custom(&themes, &cache);
    assert_eq!(l.len(), 1);
    assert_eq!(l[0]["name"], "My: Theme");
    assert_eq!(l[0]["settings"]["iconColor"], "#ff0000");
    assert!(l[0]["icons"]["icon_game.png"].is_string());
    let dir = PathBuf::from(l[0]["dir"].as_str().unwrap());
    assert_eq!(fs::read(dir.join("media/bg.png")).unwrap(), b"\x89PNGfake");
    let _ = fs::remove_dir_all(&root);
}
#[test]
fn sound_packs() {
    let root = std::env::temp_dir().join(format!("xmbsnd-{}", std::process::id()));
    let packs = root.join("Sound Effects"); let themes = root.join("Themes"); let cache = root.join("cache");
    let a = packs.join("Mine"); let b = packs.join("Empty");
    for d in [&a, &b, &themes, &cache] { fs::create_dir_all(d).unwrap(); }
    fs::write(a.join("pack.json"), r#"{"name": "My Sounds"}"#).unwrap();
    for f in ["cursor.wav", "Enter.ogg", "enter.mp3", "back.mp3", "coldboot.ogg", "ok.wav", "unknown.ogg", "cursor.txt"] { fs::write(a.join(f), f).unwrap(); }
    fs::write(b.join("pack.json"), r#"{"name": "Nothing"}"#).unwrap();
    let l = list_sound_packs(&packs);
    assert_eq!(l.len(), 1, "{l:#?}");
    assert_eq!(l[0]["name"], "My Sounds");
    let s = l[0]["sounds"].as_object().unwrap();
    let mut keys: Vec<&str> = s.keys().map(|k| k.as_str()).collect(); keys.sort();
    assert_eq!(keys, ["back", "coldboot", "cursor", "enter", "ok"]);
    assert!(s["enter"].as_str().unwrap().ends_with("Enter.ogg"));
    // a Custom Theme with them: listed back under "sounds"
    let files: Vec<(String, PathBuf)> = s.iter().map(|(k, v)| { let p = PathBuf::from(v.as_str().unwrap());
        (format!("sounds/{k}.{}", p.extension().unwrap().to_string_lossy()), p) }).collect();
    create_custom(&themes, "Loud", &json!({}), &files).unwrap();
    let c = list_custom(&themes, &cache);
    let cs = c[0]["sounds"].as_object().unwrap();
    assert_eq!(cs.len(), 5);
    assert_eq!(fs::read(cs["cursor"].as_str().unwrap()).unwrap(), b"cursor.wav");
    let _ = fs::remove_dir_all(&root);
}
/// Makes Custom Themes from the dummy files in XMB_DUMMY (when set) and
/// reads them and the dummy Icon Themes back, writing what was listed to
/// XMB_DUMMY/listing.json.
#[test]
fn dummy_packs() {
    let Ok(root) = std::env::var("XMB_DUMMY") else { return };
    let root = PathBuf::from(root);
    let (src, themes, cache) = (root.join("src"), root.join("Themes"), root.join("cache"));
    let f = |n: &str| src.join(n);
    create_custom(&themes, "Blue Night", &json!({
        "backgroundColor": "#102040", "wallpaper": "file:media/bg_blue.png", "wallpaperFit": "zoom",
        "iconColor": "#80c0ff", "iconStyle": "default", "waveColor": "#4080ff", "dotColor": "#ffffff",
        "wavesEnabled": true, "dotsEnabled": true, "font": "file:font/font.otf", "fontSize": 110, "textColor": "#e0f0ff",
        "waveParams": { "spline:speed": 1.5 } }),
        &[("media/bg_blue.png".into(), f("bg_blue.png")), ("font/font.otf".into(), f("font.otf")),
          ("icons/icon_game.png".into(), f("icons/icon_game.png")), ("icons/Music Player/mp_play.png".into(), f("icons/mp_play.png"))]).unwrap();
    create_custom(&themes, "Plain Purple", &json!({
        "backgroundColor": "#6a1b9a", "iconColor": "auto", "iconStyle": "glossy", "wavesEnabled": false, "dotsEnabled": false }), &[]).unwrap();
    create_custom(&themes, "Shuffle Show", &json!({
        "backgroundColor": "auto", "iconStyle": "flat", "iconColor": "#ffcc00", "bgShuffle": "pl:Mine", "bgInterval": 5,
        "bgPlaylists": [{ "name": "Mine", "items": ["file:media/bg_red.png", "file:media/bg_green.png"] }] }),
        &[("media/bg_red.png".into(), f("bg_red.png")), ("media/bg_green.png".into(), f("bg_green.png"))]).unwrap();
    // the same name again: a second file, not an overwrite
    create_custom(&themes, "Plain Purple", &json!({ "backgroundColor": "#4a148c" }), &[]).unwrap();
    let custom = list_custom(&themes, &cache);
    let icons = list_icon_themes(&root.join("Icon"));
    assert_eq!(custom.len(), 4, "{custom:#?}");
    // the same name twice: the first one made keeps it
    let pp: Vec<(&str, &str)> = custom.iter().filter(|t| t["name"].as_str().unwrap().starts_with("Plain Purple"))
        .map(|t| (t["name"].as_str().unwrap(), t["file"].as_str().unwrap())).collect();
    assert!(pp.contains(&("Plain Purple", themes.join("Plain Purple.zip").to_str().unwrap()))
        && pp.contains(&("Plain Purple (2)", themes.join("Plain Purple (2).zip").to_str().unwrap())), "{pp:?}");
    let blue = custom.iter().find(|t| t["name"] == "Blue Night").unwrap();
    assert!(blue["icons"]["icon_game.png"].is_string() && blue["icons"]["mp:mp_play.png"].is_string(), "{blue}");
    let bdir = PathBuf::from(blue["dir"].as_str().unwrap());
    assert!(bdir.join("media/bg_blue.png").is_file() && bdir.join("font/font.otf").is_file());
    let show = custom.iter().find(|t| t["name"] == "Shuffle Show").unwrap();
    assert_eq!(show["settings"]["bgPlaylists"][0]["items"].as_array().unwrap().len(), 2);
    assert_eq!(icons.len(), 3, "{icons:#?}");
    let red = icons.iter().find(|t| t["name"] == "Dummy Red Icons").unwrap();
    for k in ["icon_game.png", "mp:mp_play.png", "mp:mp_pause.png", "vp:pause.png", "vp:play.png", "pv:zoom_in.png"] {
        assert!(red["icons"][k].is_string(), "{k} missing in {red}");
    }
    let only = icons.iter().find(|t| t["name"] == "Dummy Players Only").unwrap();
    assert_eq!(only["icons"].as_object().unwrap().len(), 3);
    let jpg = icons.iter().find(|t| t["name"] == "Dummy Jpg").unwrap();
    assert!(jpg["icons"]["icon_video.png"].as_str().unwrap().ends_with(".jpg"));
    // listing again uses what was unpacked (and keeps it)
    assert_eq!(list_custom(&themes, &cache).len(), 4);
    fs::write(root.join("listing.json"), serde_json::to_vec_pretty(&json!({ "custom": custom, "icon": icons })).unwrap()).unwrap();
}
/// A full Custom Theme as the app sends it (XMB_CT_JSON: { name, settings,
/// files } from Create Custom Theme, paths relative to XMB_CT_BASE), plus a
/// background, font and icons: made, listed back and checked.
#[test]
fn custom_full_with_sounds() {
    let (Ok(js), Ok(base)) = (std::env::var("XMB_CT_JSON"), std::env::var("XMB_CT_BASE")) else { return };
    let v: Value = serde_json::from_str(&fs::read_to_string(js).unwrap()).unwrap();
    let root = std::env::temp_dir().join(format!("xmbfull-{}", std::process::id()));
    let (themes, cache) = (root.join("Themes"), root.join("cache"));
    fs::create_dir_all(&themes).unwrap(); fs::create_dir_all(&cache).unwrap();
    let pic = root.join("bg.png"); fs::write(&pic, b"\x89PNGbg").unwrap();
    let font = root.join("f.otf"); fs::write(&font, b"OTTOfont").unwrap();
    let mut settings = v["settings"].clone();
    settings["wallpaper"] = json!("file:media/bg.png"); settings["font"] = json!("file:font/f.otf");
    let mut files: Vec<(String, PathBuf)> = v["files"].as_object().unwrap().iter()
        .map(|(k, p)| (k.clone(), Path::new(&base).join(p.as_str().unwrap().trim_start_matches("./")))).collect();
    files.push(("media/bg.png".into(), pic)); files.push(("font/f.otf".into(), font.clone()));
    files.push(("icons/icon_game.png".into(), root.join("bg.png"))); files.push(("icons/Music Player/mp_play.png".into(), root.join("bg.png")));
    let zip = create_custom(&themes, v["name"].as_str().unwrap(), &settings, &files).unwrap();
    let l = list_custom(&themes, &cache);
    assert_eq!(l.len(), 1);
    let t = &l[0];
    let sounds = t["sounds"].as_object().unwrap();
    let mut names: Vec<&str> = sounds.keys().map(|k| k.as_str()).collect(); names.sort();
    println!("zip: {} ({} bytes)\nsounds: {names:?}\nicons: {:?}\nsettings: {}", zip.display(), fs::metadata(&zip).unwrap().len(),
        t["icons"].as_object().unwrap().keys().collect::<Vec<_>>(), t["settings"].as_object().unwrap().len());
    for (k, p) in v["files"].as_object().unwrap() {
        let name = k.trim_start_matches("sounds/").rsplit_once('.').unwrap().0;
        let orig = fs::read(Path::new(&base).join(p.as_str().unwrap().trim_start_matches("./"))).unwrap();
        assert_eq!(fs::read(sounds[name].as_str().unwrap()).unwrap(), orig, "{name}");
    }
    assert!(t["icons"]["icon_game.png"].is_string() && t["icons"]["mp:mp_play.png"].is_string());
    let dir = PathBuf::from(t["dir"].as_str().unwrap());
    assert!(dir.join("media/bg.png").is_file() && dir.join("font/f.otf").is_file());
    assert_eq!(t["settings"]["wallpaper"], "file:media/bg.png");
    let _ = fs::remove_dir_all(&root);
}
/// Extracts the unpacked themes in P3T_TEST_OUT (when set) to P3T_EXTRACT_OUT.
#[test]
fn extract_real() {
    let (Ok(dir), Ok(out)) = (std::env::var("P3T_TEST_OUT"), std::env::var("P3T_EXTRACT_OUT")) else { return };
    for e in fs::read_dir(dir).unwrap().flatten() {
        if e.path().join("theme.json").is_file() {
            let p = extract_p3t(&e.path(), Path::new(&out), &e.file_name().to_string_lossy()).unwrap();
            assert!(p.join("textures").is_dir());
        }
    }
}
