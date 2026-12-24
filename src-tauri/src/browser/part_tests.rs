//! Tests of the Internet Browser's parts (setup, server, launch, pickers and the root's state and
//! commands). The ones that need the app itself (an AppHandle) or Windows are left to the app.

use super::*;
use std::net::{TcpListener, TcpStream};

/// The session and the keys are shared by the whole browser: one test at a time touches them.
static ONE: Mutex<()> = Mutex::new(());
fn one() -> MutexGuard<'static, ()> { ONE.lock().unwrap_or_else(|e| e.into_inner()) }

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("xmb-browser-parts-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A fresh session (closed, nothing queued).
fn reset() {
    *sess() = Session::default();
    LAUNCHING.store(false, Ordering::SeqCst);
}

// ------------------------------------------------------------------ setup ---

#[test]
fn crc32_and_fnv64() {
    assert_eq!(crc32(b""), 0);
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926); // the standard check value
    assert_eq!(crc32(b"The quick brown fox jumps over the lazy dog"), 0x414F_A339);
    let a = fnv64(&[b"ab"]);
    assert_eq!(a, fnv64(&[b"ab"]));
    assert_ne!(a, fnv64(&[b"a", b"b"])); // the parts are kept apart
    assert_ne!(a, fnv64(&[b"ba"]));
    assert_ne!(fnv64(&[]), fnv64(&[b""]));
}

#[test]
fn file_urls() {
    assert_eq!(file_url(Path::new("/home/x/h.xpi")), "file:///home/x/h.xpi");
    assert_eq!(file_url(Path::new("C:\\MaXMB\\content\\Browser\\h.xpi")), "file:///C:/MaXMB/content/Browser/h.xpi");
}

#[test]
fn policies_merged() {
    let helper = vec![(HELPER_EXT_ID.to_string(), json!({ "installation_mode": "force_installed", "install_url": "file:///h.xpi" }))];
    // nothing there, not JSON, not an object: a file of its own
    for existing in [None, Some("not json"), Some("[1,2]"), Some(r#"{"policies":5}"#), Some(r#"{"policies":{"ExtensionSettings":3}}"#)] {
        let v: Value = serde_json::from_str(&merge_policies(existing, &helper)).unwrap();
        assert_eq!(v["policies"]["DisableDeveloperTools"], json!(true), "{existing:?}");
        assert_eq!(v["policies"]["ExtensionSettings"].as_object().unwrap().len(), 1, "{existing:?}");
    }
    // your own settings stay; old user add-ons are written again from the current files
    let old = r#"{"other":1,"policies":{"Homepage":{"URL":"x"},"ExtensionSettings":{
        "xmb-user-0@ps3xmb.local":{"install_url":"file:///gone.xpi"},"mine@x":{"installation_mode":"allowed"}}}}"#;
    let mut entries = helper.clone();
    entries.push(("xmb-user-0@ps3xmb.local".into(), json!({ "install_url": "file:///new.xpi" })));
    let v: Value = serde_json::from_str(&merge_policies(Some(old), &entries)).unwrap();
    assert_eq!(v["other"], json!(1));
    assert_eq!(v["policies"]["Homepage"]["URL"], json!("x"));
    let es = v["policies"]["ExtensionSettings"].as_object().unwrap();
    assert_eq!(es["xmb-user-0@ps3xmb.local"]["install_url"], json!("file:///new.xpi"));
    assert!(es.contains_key("mine@x") && es.contains_key(HELPER_EXT_ID));
    // a forced entry of the same id but another address isn't MaXMB's old one: kept
    let (id, _) = OLD_FORCED[0];
    let theirs = format!(r#"{{"policies":{{"ExtensionSettings":{{"{id}":{{"installation_mode":"force_installed","install_url":"https://other"}}}}}}}}"#);
    let v: Value = serde_json::from_str(&merge_policies(Some(&theirs), &helper)).unwrap();
    assert!(v["policies"]["ExtensionSettings"].get(id).is_some());
}

#[test]
fn user_add_ons_listed() {
    let d = tmp("xpis");
    assert!(user_xpis(&d).is_empty()); // no extensions folder
    let ext = d.join("extensions");
    std::fs::create_dir_all(ext.join("folder.xpi")).unwrap();
    for f in ["b.xpi", "a.XPI", "notes.txt", "c.zip"] { std::fs::write(ext.join(f), b"x").unwrap(); }
    let names: Vec<String> = user_xpis(&d).iter().map(|p| p.file_name().unwrap().to_string_lossy().to_string()).collect();
    assert_eq!(names, ["a.XPI", "b.xpi", "folder.xpi"]); // sorted, any case (a folder named so too, as before)
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn marked_blocks() {
    let (b, e) = ("// >>> begin", "// <<< end");
    assert_eq!(upsert_block("", b, e, "x\n\n"), "// >>> begin\nx\n// <<< end\n");
    let first = upsert_block("mine();\n", b, e, "one");
    assert_eq!(first, "mine();\n\n// >>> begin\none\n// <<< end\n");
    // replaced, not added again; the rest kept
    let second = upsert_block(&format!("{first}after();\n"), b, e, "two");
    assert_eq!(second, "mine();\n\nafter();\n\n// >>> begin\ntwo\n// <<< end\n");
    assert_eq!(upsert_block(&second, b, e, "two"), second); // the same again: unchanged
    // Windows line ends, two blocks, an unfinished block
    let crlf = "a\r\n// >>> begin\r\nold\r\n// <<< end\r\nb\r\n";
    assert_eq!(upsert_block(crlf, b, e, "new"), "a\r\nb\n\n// >>> begin\nnew\n// <<< end\n");
    let two = format!("{b}\n1\n{e}\nmid\n{b}\n2\n{e}\n");
    assert_eq!(upsert_block(&two, b, e, "3"), "mid\n\n// >>> begin\n3\n// <<< end\n");
    assert_eq!(upsert_block("keep\n// >>> begin\nhalf", b, e, "z"), "keep\n\n// >>> begin\nz\n// <<< end\n");
}

#[test]
fn the_profile_and_the_binary() {
    let d = tmp("profile");
    assert!(!profile_in_use(&d)); // never on other systems (Windows: parent.lock held)
    std::fs::write(d.join("parent.lock"), b"").unwrap();
    assert!(!profile_in_use(&d));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn window_geometry_kept_and_put_back() {
    let d = tmp("xul");
    assert_eq!(read_xul_geometry(&d), None);
    let snap = json!({ "width": "800", "height": "600", "sizemode": "normal" });
    write_xul_geometry(&d, &Some(snap.clone()));
    assert_eq!(read_xul_geometry(&d), Some(snap.clone()));
    // other windows' entries stay; None takes ours out
    let mut v: Value = serde_json::from_str(&std::fs::read_to_string(d.join("xulstore.json")).unwrap()).unwrap();
    v["other"] = json!({ "a": 1 });
    v[XUL_KEY]["sidebar"] = json!({ "w": 2 });
    std::fs::write(d.join("xulstore.json"), v.to_string()).unwrap();
    write_xul_geometry(&d, &None);
    assert_eq!(read_xul_geometry(&d), None);
    let v: Value = serde_json::from_str(&std::fs::read_to_string(d.join("xulstore.json")).unwrap()).unwrap();
    assert_eq!(v["other"]["a"], json!(1));
    assert_eq!(v[XUL_KEY]["sidebar"]["w"], json!(2));
    // a damaged file, or one whose window entry isn't an object
    std::fs::write(d.join("xulstore.json"), "{oops").unwrap();
    assert_eq!(read_xul_geometry(&d), None);
    write_xul_geometry(&d, &Some(snap.clone()));
    assert_eq!(read_xul_geometry(&d), Some(snap.clone()));
    std::fs::write(d.join("xulstore.json"), format!(r#"{{"{XUL_KEY}":7}}"#)).unwrap();
    write_xul_geometry(&d, &Some(snap.clone()));
    assert_eq!(read_xul_geometry(&d), Some(snap));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn xpi_packed_as_a_zip() {
    let d = tmp("xpi");
    let ext = d.join("ext");
    std::fs::create_dir_all(ext.join("cursors")).unwrap();
    let files: [(&str, &[u8]); 4] = [("manifest.json", b"{\"a\":1}"), ("helper.js", b"x();"), ("cursors/arrow.cur", CURF_ARROW), ("empty.txt", b"")];
    for (n, b) in files { std::fs::write(ext.join(n), b).unwrap(); }
    let mut got = Vec::new();
    collect_files(&ext, &ext, &mut got).unwrap();
    let mut names: Vec<&str> = got.iter().map(|(n, _)| n.as_str()).collect();
    names.sort();
    assert_eq!(names, ["cursors/arrow.cur", "empty.txt", "helper.js", "manifest.json"]);
    let out = d.join("h.xpi");
    pack_xpi(&ext, &out).unwrap();
    // read back by a real zip reader (names, contents, each one's CRC checked as it's read)
    let mut z = zip::ZipArchive::new(std::fs::File::open(&out).unwrap()).unwrap();
    assert_eq!(z.len(), 4);
    let order: Vec<String> = (0..z.len()).map(|i| z.by_index(i).unwrap().name().to_string()).collect();
    assert_eq!(order, ["cursors/arrow.cur", "empty.txt", "helper.js", "manifest.json"]);
    for (n, b) in files {
        let mut f = z.by_name(n).unwrap();
        assert_eq!(f.compression(), zip::CompressionMethod::Stored);
        let mut v = Vec::new();
        f.read_to_end(&mut v).unwrap();
        assert_eq!(v, b, "{n}");
    }
    assert!(pack_xpi(&d.join("missing"), &d.join("x.xpi")).is_err());
    assert!(collect_files(&d, &d.join("missing"), &mut Vec::new()).is_err());
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn browser_cursors_written() {
    let _g = one();
    let d = tmp("cursors");
    let out = d.join("cursors");
    *CURSOR_SET.lock().unwrap() = None;
    write_cursor_files(&out);
    for (n, b) in [("arrow", CURF_ARROW), ("finger", CURF_FINGER), ("pen", CURF_PEN), ("hand", CURF_HAND), ("click", CURF_CLICK), ("grab", CURF_GRAB)] {
        assert_eq!(std::fs::read(out.join(format!("{n}.cur"))).unwrap(), b, "{n}");
    }
    // a chosen set gives its own; what it doesn't have stays the system's
    let set = d.join("Blue");
    std::fs::create_dir_all(&set).unwrap();
    std::fs::write(set.join("arrow.cur"), b"MY ARROW").unwrap();
    *CURSOR_SET.lock().unwrap() = Some(set.clone());
    write_cursor_files(&out);
    assert_eq!(std::fs::read(out.join("arrow.cur")).unwrap(), b"MY ARROW");
    assert_eq!(std::fs::read(out.join("grab.cur")).unwrap(), CURF_GRAB);
    // a set with a link and a move cursor but no press or drag one (a Windows cursor scheme):
    // its own link cursor while pressing, its own move cursor while dragging
    std::fs::write(set.join("finger.cur"), b"MY LINK").unwrap();
    std::fs::write(set.join("hand.ani"), b"MY MOVE").unwrap();
    write_cursor_files(&out);
    assert_eq!(std::fs::read(out.join("click.cur")).unwrap(), b"MY LINK");
    assert_eq!(std::fs::read(out.join("grab.ani")).unwrap(), b"MY MOVE");
    // (one of its own: that one)
    std::fs::write(set.join("click.cur"), b"MY CLICK").unwrap();
    write_cursor_files(&out);
    assert_eq!(std::fs::read(out.join("click.cur")).unwrap(), b"MY CLICK");
    std::fs::remove_file(set.join("finger.cur")).unwrap(); std::fs::remove_file(set.join("hand.ani")).unwrap(); std::fs::remove_file(set.join("click.cur")).unwrap();
    // a set whose folder is gone: the system's own again
    *CURSOR_SET.lock().unwrap() = Some(d.join("gone"));
    write_cursor_files(&out);
    assert_eq!(std::fs::read(out.join("arrow.cur")).unwrap(), CURF_ARROW);
    *CURSOR_SET.lock().unwrap() = None;
    let _ = std::fs::remove_dir_all(&d);
}

// ----------------------------------------------------------------- server ---

/// One request through handle_conn, as the helper sends it: the whole answer.
fn ask(raw: &[u8]) -> String {
    let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    let t = std::thread::spawn(move || { let (s, _) = l.accept().unwrap(); handle_conn(s) });
    let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
    c.write_all(raw).unwrap();
    c.shutdown(std::net::Shutdown::Write).unwrap(); // all sent
    let mut out = String::new();
    c.read_to_string(&mut out).unwrap();
    t.join().unwrap().unwrap();
    out
}
fn get(path: &str) -> String { ask(format!("GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").as_bytes()) }
fn post(path: &str, body: &str) -> String {
    ask(format!("POST {path} HTTP/1.1\r\nContent-Type: application/json\r\ncontent-LENGTH: {}\r\n\r\n{body}", body.len()).as_bytes())
}
fn body_of(r: &str) -> &str { r.split_once("\r\n\r\n").unwrap().1 }

#[test]
fn query_params() {
    assert_eq!(query_param("t=abc&x=1", "t"), "abc");
    assert_eq!(query_param("x=1&t=", "t"), "");
    assert_eq!(query_param("x=1", "t"), "");
    assert_eq!(query_param("", "t"), "");
    assert_eq!(query_param("tt=1&t=2", "t"), "2");
}

#[test]
fn requests_read_and_answered() {
    // a request and its body, the body coming in pieces after the head
    let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    let big = "y".repeat(10_000);
    let big2 = big.clone();
    let t = std::thread::spawn(move || {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        c.write_all(format!("POST /a?b=c HTTP/1.1\r\nContent-Length: {}\r\n\r\n", big2.len()).as_bytes()).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        c.write_all(&big2.as_bytes()[..4000]).unwrap();
        std::thread::sleep(Duration::from_millis(50));
        c.write_all(&big2.as_bytes()[4000..]).unwrap();
        let mut out = String::new();
        c.read_to_string(&mut out).unwrap();
        out
    });
    let (mut s, _) = l.accept().unwrap();
    let (m, target, body) = read_request(&mut s).unwrap();
    assert_eq!((m.as_str(), target.as_str(), body.len()), ("POST", "/a?b=c", big.len()));
    assert_eq!(body, big);
    respond(&mut s, "200 OK", "text/plain", "hi").unwrap();
    drop(s);
    let r = t.join().unwrap();
    assert!(r.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(!r.contains("Access-Control-Allow"), "no page anywhere may read an answer");
    for h in ["Cache-Control: no-store", "Content-Type: text/plain", "Content-Length: 2", "Connection: close"] {
        assert!(r.contains(h), "{h}");
    }
    assert_eq!(body_of(&r), "hi");

    // a connection closed before the head ended; a head that never ends
    for (raw, kind) in [(&b"GET / HTTP/1.1\r\n"[..], std::io::ErrorKind::UnexpectedEof)] {
        let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = l.local_addr().unwrap().port();
        let raw = raw.to_vec();
        std::thread::spawn(move || { let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap(); c.write_all(&raw).unwrap(); });
        let (mut s, _) = l.accept().unwrap();
        assert_eq!(read_request(&mut s).unwrap_err().kind(), kind);
    }
    let l = TcpListener::bind(("127.0.0.1", 0)).unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let mut c = TcpStream::connect(("127.0.0.1", port)).unwrap();
        let _ = c.write_all(&vec![b'a'; 70 * 1024]);
        std::thread::sleep(Duration::from_millis(300));
    });
    let (mut s, _) = l.accept().unwrap();
    assert_eq!(read_request(&mut s).unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    // a body shorter than it said: what came
    let r = ask(b"POST /xmb/closed HTTP/1.1\r\nContent-Length: 50\r\n\r\n{}");
    assert!(r.starts_with("HTTP/1.1 403"), "read (and, with no session's secret, refused)");
}

#[test]
fn the_helpers_requests() {
    let _g = one();
    reset();
    assert!(get("/ping").ends_with("\r\n\r\nok"));
    let open = get("/xmb/open");
    assert!(open.contains("Content-Type: text/html; charset=utf-8") && body_of(&open) == BOOT_HTML);
    assert!(!open.contains("Access-Control-Allow-Origin"), "no page anywhere may read an answer");
    // (no session: everything but the start page and /ping refused)
    for r in [ask(b"OPTIONS /xmb/anything HTTP/1.1\r\n\r\n"), get("/nothing"), post("/xmb/nothing", "{}"), get("/xmb/marked"), get("/xmb/poll"), get("/xmb/job?t="),
              post("/xmb/focus", r#"{"focus":true}"#)] {
        assert!(r.starts_with("HTTP/1.1 403"), "{r}");
    }

    // the job: only for the session's own token, while it's open
    {
        let mut st = sess();
        st.open = true; st.token = "tok1".into(); st.mode = "url".into(); st.value = "https://x".into();
        st.css = (10.4, 20.6, 800.2, 600.5);
    }
    assert!(get("/xmb/job?t=other").starts_with("HTTP/1.1 403"));
    assert!(get("/xmb/job?t=tok").starts_with("HTTP/1.1 403") && get("/xmb/job?t=tok12").starts_with("HTTP/1.1 403"));
    assert!(get("/nothing?t=tok1").starts_with("HTTP/1.1 404") && post("/xmb/nothing?t=tok1", "{}").starts_with("HTTP/1.1 404"));
    assert!(get("/xmb/marked?t=tok1").starts_with("HTTP/1.1 404")); // only POST
    let j: Value = serde_json::from_str(body_of(&get("/xmb/job?t=tok1&z=1"))).unwrap();
    assert_eq!(j["mode"], json!("url"));
    assert_eq!(j["value"], json!("https://x"));
    assert_eq!((j["left"].as_f64(), j["top"].as_f64(), j["width"].as_f64(), j["height"].as_f64()),
        (Some(10.0), Some(21.0), Some(800.0), Some(601.0)));
    assert!(j["tabKey"].is_string() && j["padKeys"].is_array());

    // the poll hands over what's queued, once
    browser_cmd("back".into(), None);
    browser_type("hello".into(), true, false);
    // (what's typed -- a password too -- handed to no one without the session's secret: not a page in
    // any browser, not another program)
    for t in ["", "?t=", "?t=tok2", "?t=TOK1"] { assert!(get(&format!("/xmb/poll{t}")).starts_with("HTTP/1.1 403")); }
    let p: Value = serde_json::from_str(body_of(&get("/xmb/poll?t=tok1"))).unwrap();
    assert_eq!(p["open"], json!(true));
    assert_eq!(p["cmds"], json!([{ "cmd": "back", "value": null }, { "cmd": "type", "text": "hello", "replace": true, "enter": false }]));
    let p: Value = serde_json::from_str(body_of(&get("/xmb/poll?t=tok1"))).unwrap();
    assert_eq!(p["cmds"], json!([]));

    // what the helper tells
    assert!(post("/xmb/focus?t=tok1", r#"{"focus":true,"value":"abc","replace":true,"password":true}"#).starts_with("HTTP/1.1 204"));
    let s = browser_state();
    assert_eq!((s["focus"].clone(), s["focusSeq"].clone(), s["focusValue"].clone(), s["focusReplace"].clone(), s["focusPassword"].clone()),
        (json!(true), json!(1), json!("abc"), json!(true), json!(true)));
    post("/focus?t=tok1", r#"{"focus":false,"value":"zzz"}"#); // the old address too; out of a field keeps the last field's text
    let s = browser_state();
    assert_eq!((s["focus"].clone(), s["focusSeq"].clone(), s["focusValue"].clone()), (json!(false), json!(1), json!("abc")));
    post("/xmb/focus?t=tok1", "not json"); // unreadable: out of a field
    assert_eq!(browser_state()["focus"], json!(false));
    post("/xmb/meta?t=tok1", r#"{"title":"Page","url":"https://p"}"#);
    let s = browser_state();
    assert_eq!((s["title"].clone(), s["url"].clone()), (json!("Page"), json!("https://p")));
    post("/xmb/hover?t=tok1", r#"{"href":"https://link"}"#);
    assert_eq!(browser_state()["hover"], json!("https://link"));
    post("/xmb/hover?t=tok1", "{}");
    assert_eq!(browser_state()["hover"], json!(""));
    post("/xmb/cursorvis?t=tok1", r#"{"visible":true}"#);
    assert!(sess().want_cursor);
    post("/xmb/cursorvis?t=tok1", "{}");
    assert!(!sess().want_cursor);
    post("/xmb/fs?t=tok1", r#"{"fullscreen":true}"#);
    assert!(sess().lw_fullscreen);
    assert!(post("/xmb/cursor?t=tok1", r#"{"mode":"grab"}"#).starts_with("HTTP/1.1 204"));
    assert!(!sess().marked);
    post("/xmb/marked?t=tok1", "");
    assert!(sess().marked);
    assert!(post("/xmb/closed?t=tok1", "").starts_with("HTTP/1.1 204"));
    reset();
}

#[test]
fn the_server_started_once() {
    // (the helper's own port; another copy of the app holding it isn't a failure here)
    start_server();
    start_server();
    let mut ok = false;
    for _ in 0..50 {
        if let Ok(mut c) = TcpStream::connect(("127.0.0.1", PORT)) {
            c.write_all(b"GET /ping HTTP/1.1\r\n\r\n").unwrap();
            let mut out = String::new();
            let _ = c.read_to_string(&mut out);
            ok = out.ends_with("ok");
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(ok || !SERVER_UP.load(Ordering::SeqCst));
}

// ------------------------------------------------- the session's state ---

#[test]
fn keys_and_commands() {
    let _g = one();
    reset();
    // commands only while it's open
    browser_cmd("reload".into(), None);
    browser_type("x".into(), false, true);
    assert!(sess().cmds.is_empty());
    assert_eq!(browser_hwnd(), 0);
    sess().hwnd = 42;
    assert_eq!(browser_hwnd(), 0); // closed: none
    sess().open = true;
    assert_eq!(browser_hwnd(), 42);
    browser_cmd("navigate".into(), Some("https://a".into()));
    assert_eq!(sess().cmds, vec![json!({ "cmd": "navigate", "value": "https://a" })]);

    // full screen (L3), each case
    let gen = { let mut st = sess(); st.cmds.clear(); st.gen = 7; st.phase = "ready".into(); st.gen };
    browser_cmd("fullscreen".into(), None);
    assert_eq!(sess().cmds, vec![json!({ "cmd": "enterfullscreen", "value": null })]);
    sess().cmds.clear();
    sess().lw_fullscreen = true;
    toggle_fullscreen(gen);
    assert_eq!(sess().cmds, vec![json!({ "cmd": "exitfullscreen", "value": null })]);
    { let mut st = sess(); st.cmds.clear(); st.lw_fullscreen = false; st.fullscreen = true; }
    toggle_fullscreen(gen);
    { let st = sess(); assert!(!st.fullscreen && st.cmds.is_empty()); }
    set_phase("nohelper");
    assert_eq!(sess().phase, "nohelper");
    toggle_fullscreen(gen);
    assert!(sess().fullscreen); // without the helper: the window itself
    toggle_fullscreen(gen + 1); // another session's: nothing
    assert!(sess().fullscreen);
    sess().open = false;
    toggle_fullscreen(gen);
    assert!(sess().fullscreen);

    // where the page goes
    { let mut st = sess(); st.rect = (1, 2, 300, 400); }
    assert_eq!(page_rect(&sess()), (1, 2, 300, 400));

    // the pointer: nothing without a window, or hidden (and no Windows here)
    sess().hwnd = 0;
    browser_input(5.0, 5.0, Some("down".into()), 1.0);
    { let mut st = sess(); st.hwnd = 9; st.hidden = true; }
    browser_input(5.0, 5.0, Some("up".into()), -1.0);
    sess().hidden = false;
    browser_input(0.0, 0.0, None, 0.0);

    // the keys: Tab until set; zero keys left out
    if !TAB_CODE_SET.load(Ordering::SeqCst) { assert_eq!(tab_code(), "Tab"); }
    browser_set_hotkeys(0x2C, Some("KeyT".into()), Some(0x54),
        Some(vec![(0x0D, "Enter".into(), "enter".into()), (0, "".into(), "back".into()), (0x51, "KeyQ".into(), "l1".into())]),
        Some(0x7A), Some(vec![(0x76, "prev".into()), (0, "playpause".into()), (0x78, "next".into())]));
    assert_eq!(SHOT_VK.load(Ordering::SeqCst), 0x2C);
    assert_eq!(TAB_VK.load(Ordering::SeqCst), 0x54);
    assert_eq!(FS_VK.load(Ordering::SeqCst), 0x7A);
    assert_eq!(tab_code(), "KeyT");
    assert_eq!(pad_codes(), ["Enter", "KeyQ"]);
    assert_eq!(*PAD_KEYS.lock().unwrap(), vec![(0x0D, "enter".to_string()), (0x51, "l1".to_string())]);
    assert_eq!(*MUSIC_KEYS.lock().unwrap(), vec![(0x76, "prev".to_string()), (0x78, "next".to_string())]);
    // what isn't given stays as it is; an empty tab key means none
    browser_set_hotkeys(0x7B, Some(String::new()), None, None, None, None);
    assert_eq!((SHOT_VK.load(Ordering::SeqCst), TAB_VK.load(Ordering::SeqCst), tab_code()), (0x7B, 0x54, String::new()));
    assert_eq!(pad_codes(), ["Enter", "KeyQ"]);
    browser_set_hotkeys(0x7B, Some("Tab".into()), Some(0x09), Some(vec![]), Some(0x7A), Some(vec![]));
    assert!(pad_codes().is_empty() && MUSIC_KEYS.lock().unwrap().is_empty());
    reset();
}

#[test]
fn launch_state() {
    let _g = one();
    reset();
    let a = new_token();
    std::thread::sleep(Duration::from_millis(2));
    let b = new_token();
    assert!(!a.is_empty() && a.chars().all(|c| c.is_ascii_hexdigit()));
    assert_ne!(a, b);
    assert!(!session_active());
    LAUNCHING.store(true, Ordering::SeqCst);
    assert!(session_active()); // starting counts
    LAUNCHING.store(false, Ordering::SeqCst);
    sess().open = true;
    assert!(session_active());
    assert!(!picker_active());
    PICKING.store(true, Ordering::SeqCst);
    assert!(picker_active());
    PICKING.store(false, Ordering::SeqCst);
    let s = browser_state();
    assert_eq!((s["open"].clone(), s["phase"].clone()), (json!(true), json!("")));
    reset();
}

// ------------------------------------------------------- with the app itself ---

/// One request to the helper's own server (the port the app serves it on).
#[cfg(target_os = "linux")]
fn to_server(raw: &str) -> String {
    let mut c = TcpStream::connect(("127.0.0.1", PORT)).unwrap();
    c.write_all(raw.as_bytes()).unwrap();
    c.shutdown(std::net::Shutdown::Write).unwrap();
    let mut out = String::new();
    c.read_to_string(&mut out).unwrap();
    out
}

#[cfg(target_os = "linux")]
fn wait_for(what: &str, secs: u64, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(secs), "waited too long for: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The whole browser session with a real app (its AppHandle), its content folder in a folder of
/// its own, and a stand-in LibreWolf (a script that writes down how it was started). Every part
/// that needs the app: finding LibreWolf and its profile, the helper and its version, the setup
/// written to LibreWolf and its profile, launching, the watchdog, the controller thread, the
/// helper's requests, hiding, closing (the window's size put back), the cursors, the pickers'
/// pointer, the app's start and end. Needs a display (GTK): run under xvfb-run with
/// XMB_APP_TEST=1 (Linux only: on Windows it would start the real LibreWolf).
#[cfg(target_os = "linux")]
#[test]
fn a_browser_session_with_the_app() {
    use std::os::unix::fs::PermissionsExt;
    if std::env::var("XMB_APP_TEST").ok().as_deref() != Some("1") { return; }
    let _g = one();
    reset();
    let root = tmp("app");
    let content = root.join("content");
    std::env::set_var("PS3XMB_CONTENT", &content);
    let app = tauri::Builder::default().any_thread().build(tauri::generate_context!()).expect("the app");
    let h = app.handle().clone();
    let bdir = crate::paths::browser_dir(&h);
    assert_eq!(bdir, content.join("Browser"));

    // no LibreWolf: told so, nothing left open
    assert_eq!(find_librewolf(&h), None);
    assert!(ensure_browser_binary(&h).is_err());
    let st = browser_status(h.clone());
    assert_eq!((st["installed"].clone(), st["ready"].clone(), st["path"].clone()), (json!(false), json!(false), Value::Null));
    assert_eq!(browser_open(h.clone(), "home".into(), None, 0.0, 0.0, 800.0, 600.0, 0.0, 0.0, 800.0, 600.0),
        Err("LibreWolf not found".into()));
    assert_eq!(browser_state()["phase"], json!("failed"));
    assert!(!session_active());

    // the profile: the portable one, the older in-app one only when it's the one used
    assert_eq!(profile_dir(&h), bdir.join("Profiles").join("Default"));
    put_file(&bdir.join("profile").join("prefs.js"), b"//");
    assert_eq!(profile_dir(&h), bdir.join("profile"));
    std::fs::create_dir_all(bdir.join("Profiles").join("Default")).unwrap();
    let prof = profile_dir(&h);
    assert_eq!(prof, bdir.join("Profiles").join("Default"));

    // the helper's version: the same while the helper is, higher once it changes
    let v1 = helper_version(&h);
    assert!(v1.starts_with("2.0."));
    assert_eq!(helper_version(&h), v1);
    std::fs::write(bdir.join(".xmb_helper_state"), "0000000000000001 5").unwrap();
    let v2 = helper_version(&h);
    let patch = |v: &str| v.rsplit('.').next().unwrap().parse::<u64>().unwrap();
    assert!(patch(&v2) >= patch(&v1));
    put_file(&bdir.join("xmb-helper-2.0.1.xpi"), b"old");
    let xpi = build_helper(&h).unwrap();
    assert_eq!(xpi, bdir.join(format!("xmb-helper-{v2}.xpi")));
    assert!(!bdir.join("xmb-helper-2.0.1.xpi").exists()); // the older one gone
    let mut z = zip::ZipArchive::new(std::fs::File::open(&xpi).unwrap()).unwrap();
    let mut manifest = String::new();
    z.by_name("manifest.json").unwrap().read_to_string(&mut manifest).unwrap();
    assert!(manifest.contains(HELPER_EXT_ID) && manifest.contains(&v2) && !manifest.contains("__VERSION__"));
    assert!(z.by_name("helper.js").is_ok() && z.by_name("background.js").is_ok());

    // a stand-in LibreWolf, an add-on of yours, your own settings, the window's last size
    let lw = bdir.join("LibreWolf");
    let bin = lw.join("librewolf");
    put_file(&bin, b"#!/bin/sh\necho \"$@\" > \"$(dirname \"$0\")/args.txt\"\n");
    std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
    put_file(&bdir.join("extensions").join("mine.xpi"), b"x");
    put_file(&lw.join("distribution").join("policies.json"), br#"{"policies":{"Homepage":{"URL":"https://mine"}}}"#);
    put_file(&prof.join("user.js"), b"user_pref(\"mine\", 1);\n");
    let before = json!({ "screenX": "5", "screenY": "6", "width": "1000", "height": "700", "sizemode": "maximized" });
    write_xul_geometry(&prof, &Some(before.clone()));
    assert_eq!(find_librewolf(&h), Some(bin.clone()));
    assert_eq!(browser_status(h.clone())["installed"], json!(true));

    // launched
    browser_open(h.clone(), "url".into(), Some("https://example.org".into()), 10.0, 20.0, 800.0, 600.0, 11.0, 22.0, 801.0, 601.0).unwrap();
    assert!(session_active());
    let (gen, token) = { let st = sess(); (st.gen, st.token.clone()) };
    assert_eq!(browser_state()["phase"], json!("starting"));
    let pol: Value = serde_json::from_str(&std::fs::read_to_string(lw.join("distribution").join("policies.json")).unwrap()).unwrap();
    assert_eq!(pol["policies"]["Homepage"]["URL"], json!("https://mine"));
    assert_eq!(pol["policies"]["DisableDeveloperTools"], json!(true));
    let es = pol["policies"]["ExtensionSettings"].as_object().unwrap();
    assert_eq!(es[HELPER_EXT_ID]["install_url"], json!(file_url(&xpi)));
    assert_eq!(es["xmb-user-0@ps3xmb.local"]["install_url"], json!(file_url(&bdir.join("extensions").join("mine.xpi"))));
    let ujs = std::fs::read_to_string(prof.join("user.js")).unwrap();
    assert!(ujs.starts_with("user_pref(\"mine\", 1);") && ujs.contains(UJS_BEGIN) && ujs.contains("privacy.clearOnShutdown.cookies"));
    assert!(std::fs::read_to_string(prof.join("chrome").join("userChrome.css")).unwrap().contains("#nav-bar"));
    assert!(std::fs::read_to_string(prof.join("chrome").join("userChrome.css")).unwrap().contains("#statuspanel"), "the link at the bottom left: the app shows its own");
    for n in ["arrow", "finger", "pen", "hand", "click", "grab"] { assert!(bdir.join("cursors").join(format!("{n}.cur")).is_file(), "{n}"); }
    assert_eq!(read_xul_geometry(&prof), Some(json!({ "screenX": "11", "screenY": "22", "width": "801", "height": "601", "sizemode": "normal" })));
    wait_for("LibreWolf started", 5, || lw.join("args.txt").is_file());
    let args = std::fs::read_to_string(lw.join("args.txt")).unwrap();
    assert_eq!(args.trim(), format!("--profile {} --new-window http://127.0.0.1:{PORT}/xmb/open?t={token}", prof.display()));

    // the helper: its job, then the window marked: ready
    let job: Value = serde_json::from_str(body_of(&to_server(&format!("GET /xmb/job?t={token} HTTP/1.1\r\n\r\n")))).unwrap();
    assert_eq!((job["mode"].clone(), job["value"].clone(), job["left"].clone(), job["width"].clone()),
        (json!("url"), json!("https://example.org"), json!(11.0), json!(801.0)));
    assert!(to_server(&format!("POST /xmb/marked?t={token} HTTP/1.1\r\nContent-Length: 0\r\n\r\n")).starts_with("HTTP/1.1 204"));
    wait_for("ready", 3, || browser_state()["phase"] == json!("ready"));
    browser_cmd("reload".into(), None);
    let p: Value = serde_json::from_str(body_of(&to_server(&format!("GET /xmb/poll?t={token} HTTP/1.1\r\n\r\n")))).unwrap();
    assert_eq!(p["cmds"], json!([{ "cmd": "reload", "value": null }]));
    browser_visible(h.clone(), false);
    assert!(sess().hidden);
    browser_visible(h.clone(), true);
    assert!(!sess().hidden);

    // the pickers' pointer while it's up (its controller thread stopped when it goes)
    let guard = picker_pointer(&h);
    assert!(picker_active());
    std::thread::sleep(Duration::from_millis(50));
    drop(guard);
    assert!(!picker_active());

    // closed: everything back, the window's own size put back once LibreWolf has let go
    browser_close(h.clone());
    let s = browser_state();
    assert_eq!((s["open"].clone(), s["phase"].clone()), (json!(false), json!("closed")));
    assert!(sess().gen > gen && !session_active());
    assert!(get("/xmb/job?t=x").starts_with("HTTP/1.1 403"));
    assert!(get(&format!("/xmb/poll?t={token}")).starts_with("HTTP/1.1 403"), "closed: its secret no longer opens anything");
    wait_for("the window's size put back", 4, || read_xul_geometry(&prof) == Some(before.clone()));
    browser_close(h.clone()); // closed again: nothing

    // opened again while open: the first one closed first; one never marked: "no helper" after 10 s
    browser_open(h.clone(), "search".into(), Some("ps3".into()), 0.0, 0.0, 640.0, 480.0, 0.0, 0.0, 640.0, 480.0).unwrap();
    let g1 = sess().gen;
    browser_open(h.clone(), "home".into(), None, 0.0, 0.0, 640.0, 480.0, 0.0, 0.0, 640.0, 480.0).unwrap();
    assert!(sess().gen >= g1 + 2 && sess().mode == "home");
    wait_for("no helper", 13, || browser_state()["phase"] == json!("nohelper"));
    // one launch at a time
    LAUNCHING.store(true, Ordering::SeqCst);
    assert_eq!(browser_open(h.clone(), "home".into(), None, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0), Err("busy".into()));
    LAUNCHING.store(false, Ordering::SeqCst);
    // the app closing closes it; its start has nothing to undo here
    on_app_exit(&h);
    assert!(!session_active() && browser_state()["phase"] == json!("closed"));
    on_app_start(&h);
    assert_eq!(ui_marker(&h), bdir.join(".xmb_ui_active"));

    // Theme Settings > Browser Cursor
    let set = root.join("Blue Paw");
    put_file(&set.join("arrow.cur"), b"PAW");
    browser_cursor_set(h.clone(), Some(set.display().to_string()));
    assert_eq!(std::fs::read(bdir.join("cursors").join("arrow.cur")).unwrap(), b"PAW");
    browser_cursor_set(h.clone(), Some(String::new()));
    assert_eq!(std::fs::read(bdir.join("cursors").join("arrow.cur")).unwrap(), CURF_ARROW);

    // a damaged policies.json is kept aside before it's written again
    std::fs::write(lw.join("distribution").join("policies.json"), "{broken").unwrap();
    ensure_setup(&h, &bin, &prof).unwrap();
    assert_eq!(std::fs::read_to_string(lw.join("distribution").join("policies.json.bak")).unwrap(), "{broken");
    assert!(serde_json::from_str::<Value>(&std::fs::read_to_string(lw.join("distribution").join("policies.json")).unwrap()).is_ok());
    std::thread::sleep(Duration::from_millis(1700)); // (the last close's geometry thread)
    reset();
    drop(app);
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(target_os = "linux")]
fn put_file(p: &Path, b: &[u8]) { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, b).unwrap(); }

/// Another program in front while browsing (Alt+Tab, a click on it): let go of; MaXMB's or the
/// browser's own windows (its dialogs too: the same process) take it back; a moment with no window in
/// front (switching) changes nothing.
#[test]
fn another_program_in_front_lets_the_browser_go() {
    use super::{away_change, front_of, Front};
    let (own, br) = (100, 200);
    assert_eq!(front_of(0, br, own), Front::Unknown);
    assert_eq!(front_of(own, br, own), Front::Ours);         // MaXMB (its window, its on-screen keyboard)
    assert_eq!(front_of(br, br, own), Front::Ours);          // the page, or one of LibreWolf's dialogs
    assert_eq!(front_of(300, br, own), Front::Other);        // another program (your own LibreWolf too)
    assert_eq!(front_of(300, 0, own), Front::Other);         // (the browser's window not known yet)
    // Alt+Tab to another program, the switcher, another one, nothing in front, then back
    let mut away = false;
    let mut did = Vec::new();
    for fg in [br, 300, 301, 0, 302, own, own, br, 300, 0, br] {
        if let Some(a) = away_change(away, front_of(fg, br, own)) { away = a; did.push((fg, a)); }
    }
    assert_eq!(did, vec![(300, true), (own, false), (300, true), (br, false)], "let go once, taken back once, each time");
    assert!(!away);
}
