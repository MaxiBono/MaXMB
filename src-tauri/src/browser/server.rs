//! Internet Browser: the local server the helper extension talks to.

use super::*;

// ---------------------------------------------------------------------------
// local server the helper talks to
// ---------------------------------------------------------------------------

pub(super) const BOOT_HTML: &str = r#"<!doctype html>
<html><head><meta charset="utf-8"><meta name="color-scheme" content="dark"><title>[XMB]</title>
<style>html,body{margin:0;height:100%;background:#000;color:#ddd;font:16px/1.5 system-ui,sans-serif}
#m{display:none;position:absolute;inset:0;align-items:center;justify-content:center;text-align:center;padding:0 12%}</style>
</head><body><div id="m">The XMB browser helper isn't active in LibreWolf yet.<br><br>
Close every LibreWolf window, then open the Internet Browser again.</div>
<script>setTimeout(function(){document.getElementById("m").style.display="flex"},9000)</script>
</body></html>"#;

pub(super) fn start_server() {
    if SERVER_UP.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        let listener = match std::net::TcpListener::bind(("127.0.0.1", PORT)) {
            Ok(l) => l,
            Err(_) => {
                SERVER_UP.store(false, Ordering::SeqCst);
                return;
            }
        };
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let _ = handle_conn(stream);
            });
        }
    });
}

pub(super) fn read_request(s: &mut std::net::TcpStream) -> std::io::Result<(String, String, String)> {
    let mut buf: Vec<u8> = Vec::with_capacity(2048);
    let mut chunk = [0u8; 4096];
    let header_end;
    loop {
        let n = s.read(&mut chunk)?;
        if n == 0 {
            return Err(std::io::ErrorKind::UnexpectedEof.into());
        }
        buf.extend_from_slice(&chunk[..n]);
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            header_end = i + 4;
            break;
        }
        if buf.len() > 64 * 1024 {
            return Err(std::io::ErrorKind::InvalidData.into());
        }
    }
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut lines = head.lines();
    let first = lines.next().unwrap_or("");
    let mut parts = first.split_whitespace();
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("/").to_string();
    let len = lines
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| k.trim().eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.trim().parse::<usize>().ok())
        .unwrap_or(0)
        .min(256 * 1024);
    let mut body = buf[header_end..].to_vec();
    while body.len() < len {
        let n = s.read(&mut chunk)?;
        if n == 0 { break; }
        body.extend_from_slice(&chunk[..n]);
    }
    body.truncate(len);
    Ok((method, target, String::from_utf8_lossy(&body).to_string()))
}

pub(super) fn respond(s: &mut std::net::TcpStream, status: &str, ctype: &str, body: &str) -> std::io::Result<()> {
    let resp = format!(
        // (no Access-Control-Allow-Origin: a page -- in any browser -- can't read an answer; the helper's
        // background script, with its permission for 127.0.0.1, needs none)
        "HTTP/1.1 {status}\r\nCache-Control: no-store\r\nContent-Type: {ctype}\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    s.write_all(resp.as_bytes())
}

pub(super) fn query_param(query: &str, key: &str) -> String {
    query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v.to_string())
        .unwrap_or_default()
}

/// Whether `t` is the open session's secret (compared in constant time).
pub(super) fn token_ok(t: &str) -> bool {
    let st = sess();
    if !st.open || st.token.is_empty() || st.token.len() != t.len() { return false; }
    st.token.bytes().zip(t.bytes()).fold(0u8, |a, (x, y)| a | (x ^ y)) == 0
}

pub(super) fn handle_conn(mut s: std::net::TcpStream) -> std::io::Result<()> {
    let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
    let (method, target, body) = read_request(&mut s)?;
    let (path, query) = target.split_once('?').unwrap_or((target.as_str(), ""));
    let jbody = || serde_json::from_str::<Value>(&body).unwrap_or(Value::Null);
    let ok = |s: &mut std::net::TcpStream| respond(s, "204 No Content", "text/plain", "");
    // (every request of the helper's carries the session's secret, t=: what the on-screen keyboard types
    // -- passwords too -- and the page's fields are handed only to it, never to a page or another
    // program on this computer that asks; only the start page and /ping need none)
    let public = matches!(path, "/ping" | "/xmb/open");
    if !public && !token_ok(&query_param(query, "t")) {
        return respond(&mut s, "403 Forbidden", "text/plain", "no");
    }
    match (method.as_str(), path) {
        ("GET", "/ping") => respond(&mut s, "200 OK", "text/plain", "ok"),
        ("GET", "/xmb/open") => respond(&mut s, "200 OK", "text/html; charset=utf-8", BOOT_HTML),
        ("GET", "/xmb/job") => {
            let t = query_param(query, "t");
            let job = {
                let st = sess();
                if st.open && !st.token.is_empty() && st.token == t {
                    Some(json!({
                        "mode": st.mode, "value": st.value,
                        "left": st.css.0.round(), "top": st.css.1.round(),
                        "width": st.css.2.round(), "height": st.css.3.round(),
                        "tabKey": tab_code(), "padKeys": pad_codes(),
                    }))
                } else {
                    None
                }
            };
            match job {
                Some(j) => respond(&mut s, "200 OK", "application/json", &j.to_string()),
                None => respond(&mut s, "404 Not Found", "text/plain", "no job"),
            }
        }
        ("GET", "/xmb/poll") => {
            let out = {
                let mut st = sess();
                let cmds = std::mem::take(&mut st.cmds);
                json!({ "open": st.open, "cmds": cmds, "tabKey": tab_code(), "padKeys": pad_codes() })
            };
            respond(&mut s, "200 OK", "application/json", &out.to_string())
        }
        ("POST", "/xmb/focus") | ("POST", "/focus") => {
            let v = jbody();
            let mut st = sess();
            let f = v.get("focus").and_then(Value::as_bool).unwrap_or(false);
            st.focus = f;
            if f {
                st.focus_seq += 1;
                st.focus_value = v.get("value").and_then(Value::as_str).unwrap_or("").to_string();
                st.focus_replace = v.get("replace").and_then(Value::as_bool).unwrap_or(false);
                st.focus_password = v.get("password").and_then(Value::as_bool).unwrap_or(false);
            }
            drop(st);
            ok(&mut s)
        }
        ("POST", "/xmb/meta") => {
            let v = jbody();
            let mut st = sess();
            st.title = v.get("title").and_then(Value::as_str).unwrap_or("").to_string();
            st.url = v.get("url").and_then(Value::as_str).unwrap_or("").to_string();
            drop(st);
            ok(&mut s)
        }
        // the helper: a button went down on a link ("click"), the page is being
        // dragged ("grab"), or the button came back up ("normal")
        ("POST", "/xmb/cursor") => {
            let v = jbody();
            let mode = v.get("mode").and_then(Value::as_str).unwrap_or("normal").to_string();
            #[cfg(windows)]
            {
                let dir = CURSOR_DIR.lock().ok().and_then(|d| d.clone());
                // (only while the browser is up: a late message after it closed would
                // leave the browser's cursors in place for the rest of the session)
                let up = { let st = sess(); st.open && !st.hidden && !st.away && st.phase != "closed" };
                if let Some(dir) = dir { if up { win::cursor_mode(&dir, &mode); } }
            }
            #[cfg(not(windows))]
            let _ = mode;
            ok(&mut s)
        }
        // the helper: whether the page wants the pointer seen where it is
        ("POST", "/xmb/cursorvis") => {
            let v = jbody();
            sess().want_cursor = v.get("visible").and_then(Value::as_bool).unwrap_or(false);
            ok(&mut s)
        }
        ("POST", "/xmb/hover") => {
            let v = jbody();
            sess().hover = v.get("href").and_then(Value::as_str).unwrap_or("").to_string();
            ok(&mut s)
        }
        ("POST", "/xmb/fs") => {
            let v = jbody();
            sess().lw_fullscreen = v.get("fullscreen").and_then(Value::as_bool).unwrap_or(false);
            ok(&mut s)
        }
        ("POST", "/xmb/marked") => {
            sess().marked = true;
            ok(&mut s)
        }
        ("POST", "/xmb/closed") => ok(&mut s),
        _ => respond(&mut s, "404 Not Found", "text/plain", "not found"),
    }
}
