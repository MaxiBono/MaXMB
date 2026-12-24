//! Part of themes.rs: its custom p3t tests (moved here unchanged).

use super::*;
#[test]
fn a_custom_theme_keeps_the_ps3_background_it_was_made_with() {
    let root = std::env::temp_dir().join(format!("xmb-cp3t-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let themes = root.join("Themes"); let cache = root.join("cache"); let p3 = root.join("p3t-unpacked");
    fs::create_dir_all(&themes).unwrap(); fs::create_dir_all(p3.join("scene")).unwrap();
    fs::write(p3.join("theme.json"), r#"{"id":"abc","name":"Rain","background":"bg.png","scene":{"file":"scene/scene.json"},"icons":[]}"#).unwrap();
    fs::write(p3.join("bg.png"), b"png").unwrap(); fs::write(p3.join("scene/scene.json"), b"{}").unwrap();
    let files = p3t_folder_files(&p3);
    assert!(files.iter().any(|(r, _)| r == "p3t/scene/scene.json") && files.iter().any(|(r, _)| r == "p3t/theme.json"), "{files:?}");
    let settings = json!({ "wallpaper": null, "p3t": { "background": true, "overlay": true } });
    create_custom(&themes, "Mine", &settings, &files).unwrap();
    let list = list_custom(&themes, &cache);
    assert_eq!(list.len(), 1);
    let t = &list[0];
    assert_eq!(t["settings"]["p3t"]["background"], true);
    let key = format!("{}|p3t", t["key"].as_str().unwrap());
    assert_eq!(t["p3t"]["key"], key.as_str());
    assert!(t["p3t"]["background"].as_str().unwrap().ends_with("bg.png") && Path::new(t["p3t"]["background"].as_str().unwrap()).is_file());
    assert!(t["p3t"]["scene"].is_object());
    // a Custom Theme made without one has none
    create_custom(&themes, "Plain", &json!({}), &[]).unwrap();
    let list = list_custom(&themes, &cache);
    assert!(list.iter().any(|t| t["name"] == "Plain" && t["p3t"].is_null() && t["ps3Overlay"].is_null()));
    // one made with a PS3 Overlay in use: its own copy, drawn from its ps3overlay folder
    let ov = root.join("PS3 Overlay").join("Snow");
    fs::create_dir_all(ov.join("Images")).unwrap();
    fs::write(ov.join("scene.json"), b"{}").unwrap(); fs::write(ov.join("Images").join("a.png"), b"png").unwrap();
    fs::write(ov.join("Snow.json"), r#"{"name":"Snow","textures":["Images/a.png"]}"#).unwrap();
    let files = folder_files(&ov, "ps3overlay");
    assert!(files.iter().any(|(r, _)| r == "ps3overlay/Images/a.png"), "{files:?}");
    create_custom(&themes, "Snowy", &json!({}), &files).unwrap();
    let list = list_custom(&themes, &cache);
    let s = list.iter().find(|t| t["name"] == "Snowy").unwrap();
    assert_eq!(s["ps3Overlay"]["name"], "Snow");
    assert!(s["ps3Overlay"]["scene"] == true && Path::new(s["ps3Overlay"]["images"][0].as_str().unwrap()).is_file());
    assert!(s["cursor"].is_null());
    // one made with a Browser Cursor set in use: its own copy, in its cursor folder, read as a set
    let cs = root.join("Cursors").join("Paw");
    fs::create_dir_all(&cs).unwrap();
    fs::write(cs.join("arrow.cur"), b"cur").unwrap(); fs::write(cs.join("Paw.json"), r#"{"name":"Paw","tips":{"arrow":[3,4]}}"#).unwrap();
    create_custom(&themes, "Pawed", &json!({}), &folder_files(&cs, "cursor")).unwrap();
    let list = list_custom(&themes, &cache);
    let c = Path::new(list.iter().find(|t| t["name"] == "Pawed").unwrap()["cursor"].as_str().unwrap()).to_path_buf();
    assert!(c.join("arrow.cur").is_file() && c.join("Paw.json").is_file());
    assert!(collect_cursors(&c).contains_key("arrow"));
    let _ = fs::remove_dir_all(&root);
}
