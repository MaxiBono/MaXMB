use super::*;
#[test]
fn old_forced_addons_are_taken_out_but_your_own_entries_stay() {
    let old = r#"{"policies":{"ExtensionSettings":{
            "uBlock0@raymondhill.net":{"installation_mode":"force_installed","install_url":"https://addons.mozilla.org/firefox/downloads/latest/ublock-origin/latest.xpi"},
            "{aecec67f-0d10-4fa7-b7c7-609a2db280cf}":{"installation_mode":"normal_installed","install_url":"https://example.org/vm.xpi"},
            "other@x":{"installation_mode":"allowed"}}}}"#;
    let helper = vec![(HELPER_EXT_ID.to_string(), json!({ "installation_mode": "force_installed", "install_url": "file:///h.xpi" }))];
    let v: Value = serde_json::from_str(&merge_policies(Some(old), &helper)).unwrap();
    let es = v["policies"]["ExtensionSettings"].as_object().unwrap();
    assert!(!es.contains_key("uBlock0@raymondhill.net"));               // MaXMB's own forced entry: gone
    assert!(es.contains_key("{aecec67f-0d10-4fa7-b7c7-609a2db280cf}"));  // a different (user) entry: kept
    assert!(es.contains_key("other@x"));
    assert!(es.contains_key(HELPER_EXT_ID));
    // a fresh file gets only the helper
    let v: Value = serde_json::from_str(&merge_policies(None, &helper)).unwrap();
    assert_eq!(v["policies"]["ExtensionSettings"].as_object().unwrap().len(), 1);
}
