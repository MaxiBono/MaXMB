//! Part of steamfriends.rs: its tests (moved here unchanged).

use super::*;
#[test]
fn a_privacy_change_is_counted_once() {
    // (the public page finds it: the list shows it at once, so the list's own check, a minute
    // later, finds nothing new; found again with nothing changed: not counted again)
    let d = std::env::temp_dir().join(format!("xmb_sfonce_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap();
    write_json(&d.join("list.json"), &json!({ "me": {}, "friends": [{ "id": "7", "private": false }, { "id": "8", "private": false }] }));
    assert!(list_private(&d, "u", "7", true));
    assert!(!list_private(&d, "u", "7", true));
    let v = read_json(&d.join("list.json")).unwrap();
    assert_eq!(v["friends"][0]["private"], json!(true));
    assert_eq!(v["friends"][1]["private"], json!(false));
    // (public again: once more, once)
    assert!(list_private(&d, "u", "7", false));
    assert!(!list_private(&d, "u", "7", false));
    // (no list kept yet: nothing to compare, nothing counted)
    let _ = fs::remove_file(d.join("list.json"));
    assert!(!list_private(&d, "u", "7", true));
    let _ = fs::remove_dir_all(&d);
}
#[test]
fn descriptions() {
    assert_eq!(strip_html("  <b>Hi</b> &amp; welcome<br>second"), "Hi & welcome");
    assert_eq!(strip_html("\n\n  just   text "), "just text");
    // entities once, numbered ones, a stray "&" and ">"
    assert_eq!(strip_html("a &amp;lt; b &#39;x&#x27; &#128512; & c > d"), "a &lt; b 'x' \u{1F600} & c > d");
    // a drawing's rows of symbols are passed over for the line that says something
    assert_eq!(strip_html("░░░▄▄▄░░░<br>▀▀▀███▀▀▀<br>hello there"), "hello there");
    assert_eq!(strip_html("░░░▄▄▄░░░<br>▀▀▀███▀▀▀"), "░░░▄▄▄░░░");
    assert_eq!(strip_html("\u{1F600}\u{1F525}"), "\u{1F600}\u{1F525}");
    assert_eq!(strip_html("<script>alert(1)</script><img src=x onerror=y>hi"), "alert(1)hi");
}
#[test]
fn odd_text() {
    // control and invisible characters, direction overrides, odd spaces
    assert_eq!(clean_text("a\u{0}b\u{7}\tc\u{200B}d\u{202E}e\u{FEFF}  f\u{3000}g\u{2800}h", 99), "ab cde f g h");
    // a pile of accents: two kept
    let z = format!("Z{}a", "\u{0301}".repeat(40));
    assert_eq!(clean_text(&z, 99), "Z\u{0301}\u{0301}a");
    assert_eq!(clean_text("\u{0301}\u{0301}x", 99), "x");
    // too long: cut at a character, not inside a joined emoji
    let long = "é".repeat(500);
    let c = clean_text(&long, COMMENT_MAX); assert_eq!(c.chars().count(), 256); assert!(c.ends_with('…'));
    let exact = "é".repeat(256); assert_eq!(clean_text(&exact, COMMENT_MAX), exact);
    let fam = format!("{}\u{1F468}\u{200D}\u{1F469}", "a".repeat(8));
    assert_eq!(clean_text(&fam, 10), format!("{}\u{1F468}…", "a".repeat(8)));
    // other alphabets, right-to-left text and emoji are kept as they are
    for t in ["こんにちは 世界", "مرحبا بالعالم", "Привет", "🎮🔥 gg", "¯\\_(ツ)_/¯", "★彡 Maxi 彡★"] { assert_eq!(clean_text(t, 99), t); }
    assert_eq!(clean_text("   \n\t ", 99), "");
}
// Without a key: the profile's public pages read as the Web API's answers are
#[test]
fn public_pages() {
    let friends = "<?xml version=\"1.0\"?><friendsList><steamID64>76561197960287930</steamID64><steamID><![CDATA[Me]]></steamID><friends>\n<friend>76561197960265731</friend>\n<friend>76561197960265738</friend>\n<friend>bad</friend></friends></friendsList>";
    assert_eq!(public_friends_of(friends).unwrap(), vec!["76561197960265731".to_string(), "76561197960265738".to_string()]);
    // (a private friends list, an error page, nothing: not a list)
    assert!(public_friends_of("<response><error>This profile is private.</error></response>").is_none() && public_friends_of("").is_none());
    assert_eq!(public_friends_of("<friendsList><friends></friends></friendsList>").unwrap().len(), 0);
    let page = |state: &str, msg: &str, extra: &str| format!("<?xml version=\"1.0\"?><profile><steamID64>76561197960265731</steamID64><steamID><![CDATA[Ann & Co]]></steamID>\
        <onlineState>{state}</onlineState><stateMessage><![CDATA[{msg}]]></stateMessage><privacyState>public</privacyState><visibilityState>3</visibilityState>\
        <avatarIcon><![CDATA[https://avatars.steamstatic.com/abc123def.jpg]]></avatarIcon><avatarFull><![CDATA[https://avatars.steamstatic.com/abc123def_full.jpg]]></avatarFull>{extra}\
        <summary><![CDATA[Hello <b>there</b>]]></summary></profile>");
    let now = 1_800_000_000;
    let on = public_profile_of(&page("in-game", "In-Game<br/>Portal 2", "<inGameInfo><gameName><![CDATA[Portal 2]]></gameName><gameLink><![CDATA[x]]></gameLink></inGameInfo>"), now).unwrap();
    assert_eq!(on["steamid"], "76561197960265731"); assert_eq!(on["personastate"], 1); assert_eq!(on["gameextrainfo"], "Portal 2");
    assert_eq!(on["avatarhash"], "abc123def"); assert_eq!(on["avatarfull"], "https://avatars.steamstatic.com/abc123def_full.jpg");
    assert_eq!(on["communityvisibilitystate"], 3); assert_eq!(on["summary"], "Hello there");
    let online = public_profile_of(&page("online", "Online", ""), now).unwrap();
    assert_eq!(online["personastate"], 1); assert_eq!(online["gameextrainfo"], ""); assert_eq!(online["lastlogoff"], 0);
    let off = public_profile_of(&page("offline", "Last Online 3 hrs, 12 mins ago", ""), now).unwrap();
    assert_eq!(off["personastate"], 0); assert_eq!(off["lastlogoff"], now - (3 * 3600 + 12 * 60));
    assert_eq!(last_online_secs("Last Online 325 days ago"), Some(325 * 86400));
    assert_eq!(last_online_secs("Last Online 1 hr, 1 min ago"), Some(3660));
    assert_eq!(last_online_secs("Offline"), None); assert_eq!(last_online_secs("Online"), None);
    // (the entry made of it: as one made of the Web API's summary)
    let d = std::env::temp_dir().join(format!("xmb_sfpub_{}", std::process::id()));
    let e = entry(&d, &serde_json::Map::new(), &on);
    assert_eq!(e["id"], "76561197960265731"); assert_eq!(e["name"], "Ann & Co"); assert_eq!(e["state"], 1); assert_eq!(e["game"], "Portal 2");
    // (a private profile: its name and picture, signed out; not a profile at all: nothing)
    let private = "<profile><steamID64>76561197960265738</steamID64><steamID><![CDATA[Bob]]></steamID><onlineState>offline</onlineState><stateMessage><![CDATA[Offline]]></stateMessage><privacyState>private</privacyState><avatarFull><![CDATA[https://avatars.steamstatic.com/ff00_full.jpg]]></avatarFull></profile>";
    let p = public_profile_of(private, now).unwrap();
    assert_eq!(p["personaname"], "Bob"); assert_eq!(p["communityvisibilitystate"], 1); assert_eq!(p["summary"], "");
    assert!(public_profile_of("<response><error>The specified profile could not be found.</error></response>", now).is_none());
    assert!(public_profile_of("", now).is_none() && public_profile_of("<profile><steamID64>", now).is_none());
    // which friends are read now: the unknown ones first, then the ones read longest ago
    let ids: Vec<String> = (1..=8).map(|i| format!("{i}")).collect();
    let mut kept = serde_json::Map::new();
    for (i, at) in [("1", 50), ("2", 10), ("3", 30)] { kept.insert(i.into(), json!({ "p": {}, "at": at })); }
    assert_eq!(keyless_pick(&ids, &kept, 3, 2), vec!["4", "5", "6", "2", "3"]);
    assert_eq!(keyless_pick(&ids[..3].to_vec(), &kept, 3, 2), vec!["2", "3"]);
    assert!(keyless_pick(&[], &kept, 3, 2).is_empty());
}
// The kept friends: saved, read back, and read when their files were damaged or deleted meanwhile
#[test]
fn kept_friends_are_saved_and_read_back() {
    let d = std::env::temp_dir().join(format!("xmb_sfkept_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    // nothing kept yet
    assert!(kept_list(&d).is_none());
    let list = json!({ "me": { "id": "1", "name": "Me", "avatarHash": "aa", "state": 1 },
        "friends": [{ "id": "2", "name": "Ann", "avatarHash": "bb", "state": 1, "game": "A Game", "lastLogoff": 5 }, { "id": "3", "name": "Bob", "avatarHash": "", "state": 0 }] });
    write_json(&d.join("list.json"), &list);
    write_json(&d.join("summaries.json"), &json!({ "2": "Hello there", "1": "Mine" }));
    fs::write(d.join("2_bb.jpg"), b"pic").unwrap();
    let v = kept_list(&d).unwrap();
    assert_eq!(v["friends"].as_array().unwrap().len(), 2);
    assert_eq!(v["friends"][0]["summary"], "Hello there");
    assert!(v["friends"][0]["avatar"].as_str().unwrap().ends_with("2_bb.jpg"));
    assert_eq!(v["me"]["summary"], "Mine");
    assert_eq!(v["friends"][1]["summary"], "");
    // a friend's picture deleted meanwhile: the friend stays, without it
    fs::remove_file(d.join("2_bb.jpg")).unwrap();
    assert_eq!(kept_list(&d).unwrap()["friends"][0]["avatar"], "");
    // the descriptions damaged, then deleted: the friends stay, without them
    fs::write(d.join("summaries.json"), b"{ \"2\": \"Hel").unwrap();
    assert_eq!(kept_list(&d).unwrap()["friends"][0]["summary"], "");
    fs::write(d.join("summaries.json"), b"[1, 2]").unwrap();
    assert_eq!(kept_list(&d).unwrap()["friends"][0]["name"], "Ann");
    fs::remove_file(d.join("summaries.json")).unwrap();
    assert_eq!(kept_list(&d).unwrap()["friends"].as_array().unwrap().len(), 2);
    // the list itself damaged in every way a file can be: read as nothing kept, or as what's left of it
    for bad in [&b"{ \"me\": { \"id\""[..], b"", b"[1, 2, 3]", b"\"text\"", b"12", b"null", b"{}", b"{ \"me\": 5, \"friends\": 7 }", b"{ \"friends\": [1, \"x\", null, {}] }", &[0xff, 0xfe, 0x00][..]] {
        fs::write(d.join("list.json"), bad).unwrap();
        let _ = kept_list(&d);
    }
    fs::remove_file(d.join("list.json")).unwrap();
    assert!(kept_list(&d).is_none());
    // its whole folder deleted
    let _ = fs::remove_dir_all(&d);
    assert!(kept_list(&d).is_none() && sums(&d).is_empty() && pics_of(&d, "2").is_empty());
}
#[test]
fn kept_files_move_with_the_option() {
    let d = std::env::temp_dir().join(format!("xmb_sfmv_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let (temp, own) = (kept_dir(&d.join("temp"), "u1"), kept_dir(&d.join("app"), "u1"));
    fs::create_dir_all(&temp).unwrap();
    fs::write(temp.join("765_aa.jpg"), b"1").unwrap(); fs::write(temp.join("list.json"), b"{}").unwrap();
    // Save Cache in System Directory turned On: what Temp kept goes to the system's folder
    move_dir(&temp, &own);
    assert!(own.join("765_aa.jpg").is_file() && own.join("list.json").is_file() && !temp.exists());
    // and back again when it's turned Off
    move_dir(&own, &temp);
    assert!(temp.join("765_aa.jpg").is_file() && !own.exists());
    let _ = fs::remove_dir_all(&d);
}
#[test]
fn kept_pictures() {
    let d = std::env::temp_dir().join(format!("xmb_sf_{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let dir = kept_dir(&d, "user-1"); fs::create_dir_all(&dir).unwrap();
    assert_eq!(kept_dir(&d, "../x"), d.join("steam_friends").join("x"));
    assert_eq!(pic_shown(&dir, "765", "aa"), "");
    fs::write(dir.join("765_aa.jpg"), b"1").unwrap();
    fs::write(dir.join("7650_aa.jpg"), b"1").unwrap();
    assert!(pic_shown(&dir, "765", "aa").ends_with("765_aa.jpg"));
    // a new hash: the one kept before is shown until the new one is there
    assert!(pic_shown(&dir, "765", "bb").ends_with("765_aa.jpg"));
    assert_eq!(pics_of(&dir, "765").len(), 1);
    // (a hash can't name a file somewhere else)
    assert!(pic_shown(&dir, "765", "../../x").ends_with("765_aa.jpg"));
    // not friends any more: their pictures deleted
    prune_pics(&dir, &["765".to_string()].into_iter().collect());
    assert!(dir.join("765_aa.jpg").exists() && !dir.join("7650_aa.jpg").exists());
    // the kept list: shown with the pictures and descriptions kept now
    write_json(&dir.join("summaries.json"), &json!({ "765": "hi" }));
    write_json(&dir.join("list.json"), &json!({ "me": { "id": "1", "avatarHash": "" }, "friends": [{ "id": "765", "avatarHash": "aa", "avatar": "gone.jpg", "summary": "old" }] }));
    let v = kept_list(&dir).unwrap();
    assert!(v["friends"][0]["avatar"].as_str().unwrap().ends_with("765_aa.jpg"));
    assert_eq!(v["friends"][0]["summary"], "hi");
    let _ = fs::remove_dir_all(&d);
}
#[test]
fn friends_from_their_page() {
    let page = r#"<div id="friends_list"><div class="friends_content"><div class="selectable friend_block_v2 persona online " data-steamid="76561198000000011" data-miniprofile="39734283">
        <a class="selectable_overlay" href="https://steamcommunity.com/profiles/76561198000000011"></a></div><div class="selectable friend_block_v2 persona offline " data-steamid="76561198000000012" data-miniprofile="1"></div>
        <div class="friend_block_v2" data-steamid="76561198000000011"></div></div></div>"#;
    assert_eq!(friends_page_ids(page), Some(vec!["76561198000000011".to_string(), "76561198000000012".to_string()]));
    assert_eq!(friends_page_ids("<html>This profile is private.</html>"), None);
}
#[test]
fn background_colours() {
    // (GetProfileItemsEquipped: the picture's address; none equipped: ""; not its answer: None)
    let v = json!({ "response": { "profile_background": { "image_large": "items/1263950/abc.jpg", "movie_webm": "items/1263950/abc.webm" } } });
    assert_eq!(equipped_bg_of(&v).as_deref(), Some("https://cdn.akamai.steamstatic.com/steamcommunity/public/images/items/1263950/abc.jpg"));
    assert_eq!(equipped_bg_of(&json!({ "response": { "profile_background": {} } })).as_deref(), Some(""));
    assert_eq!(equipped_bg_of(&json!({ "error": 1 })), None);
    // (the profile's own page: its background, an animated one's still, or none)
    let page = r#"<div class="no_header profile_page has_profile_background " style="background-image: url( 'https://cdn.akamai.steamstatic.com/steamcommunity/public/images/items/730/bg.jpg' );">"#;
    assert_eq!(page_bg_of(page).as_deref(), Some("https://cdn.akamai.steamstatic.com/steamcommunity/public/images/items/730/bg.jpg"));
    let anim = r#"<div class="profile_page has_profile_background"><div class="profile_animated_background"><video playsinline autoplay muted loop poster="https://cdn.akamai.steamstatic.com/steamcommunity/public/images/items/1/still.jpg"><source src="x.webm">"#;
    assert_eq!(page_bg_of(anim).as_deref(), Some("https://cdn.akamai.steamstatic.com/steamcommunity/public/images/items/1/still.jpg"));
    assert_eq!(page_bg_of(r#"<div class="no_header profile_page private_profile">"#).as_deref(), Some(""));
    assert_eq!(page_bg_of("<html>Sorry!</html>"), None);
    // (the largest group of like colours, not the average of them all)
    let mut px = vec![[20u8, 40, 160]; 60]; px.extend(vec![[250u8, 250, 250]; 30]); px.extend(vec![[200u8, 10, 10]; 10]);
    assert_eq!(main_color(&px).as_deref(), Some("#1428a0"));
    assert_eq!(main_color(&[]), None);
}
