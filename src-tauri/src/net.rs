//! Web requests for the trophies, the linked accounts and Steam Friends,
//! through Windows' own curl.exe (as the game art does).
//!
//! The address, the headers and the body are handed to curl through its
//! standard input (a curl config, `-K -`), never on its command line: other
//! programs can read a program's command line, and the addresses here carry
//! keys and tokens (Steam Web API key, RetroAchievements key, store tokens).
//! Only https addresses are allowed.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

fn bare_curl() -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut c = Command::new(if cfg!(windows) { "curl.exe" } else { "curl" });
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);   // CREATE_NO_WINDOW
    }
    c
}

fn curl() -> Command {
    let mut c = bare_curl();
    // (--proto: https only, also after a redirect)
    c.args(["-sSL", "--proto", "=https", "--proto-redir", "=https", "-A", "MaXMB/2.0", "-K", "-"]);
    // (compressed answers only when this curl can read them: see can_compress)
    if can_compress() { c.arg("--compressed"); }
    c
}

/// Whether this curl can ask for compressed answers (--compressed). Windows' own curl.exe is built
/// without zlib on some Windows versions (8.4.0 on a GPD Win: "option --compressed: the installed
/// libcurl version doesn't support this", every request refused at once, so no internet ever
/// found). Asked once, from its "curl -V" features (libz, brotli or zstd).
fn can_compress() -> bool {
    static CAN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *CAN.get_or_init(|| {
        // (in the log once: which curl.exe the requests go through, and what it can do)
        match bare_curl().arg("-V").stdin(Stdio::null()).stderr(Stdio::null()).output() {
            Ok(o) => {
                let v = String::from_utf8_lossy(&o.stdout);
                let can = compress_in(&v);
                crate::log::line("INFO", "web", &format!("requests go through {}{}; compressed answers {}",
                    v.lines().next().unwrap_or("curl (no version given)").trim(),
                    v.lines().find_map(|l| l.trim().strip_prefix("Features:")).map(|f| format!(" (features:{f})")).unwrap_or_default(),
                    if can { "asked for" } else { "not asked for (it can't read them)" }));
                can
            }
            Err(e) => { crate::log::line("WARN", "web", &format!("curl.exe couldn't be started ({e}): no request can be made (it comes with Windows 10 1803 and later, in System32)")); false }
        }
    })
}

/// Whether a "curl -V" lists a way to read compressed answers.
fn compress_in(version: &str) -> bool {
    version.lines().filter_map(|l| l.trim().strip_prefix("Features:"))
        .any(|f| f.split_whitespace().any(|x| ["libz", "brotli", "zstd"].iter().any(|k| x.eq_ignore_ascii_case(k))))
}

/// A value inside a curl config line: in quotes, with \ and " escaped and no line breaks.
fn q(s: &str) -> String {
    let s: String = s.chars().filter(|c| *c != '\n' && *c != '\r').collect();
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

// ------------------------------------------------------------------ the log's account of requests
thread_local! {
    /// What the requests made now are for ("trophies: Celeste (Steam app 504230)"): named with each
    /// one the log tells of.
    static CTX: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
    /// The requests made since `trace_begin` (where, and what was answered), for a task's line in the log.
    static TRACE: std::cell::RefCell<Option<Vec<String>>> = const { std::cell::RefCell::new(None) };
}
/// What the requests on this thread are for, until the guard goes (the one before back then).
pub struct Ctx(String);
impl Drop for Ctx { fn drop(&mut self) { let old = std::mem::take(&mut self.0); CTX.with(|c| *c.borrow_mut() = old); } }
pub fn context(what: &str) -> Ctx { Ctx(CTX.with(|c| std::mem::replace(&mut *c.borrow_mut(), what.to_string()))) }
pub fn context_now() -> String { CTX.with(|c| c.borrow().clone()) }
/// The requests made from now on noted (see trace_take).
pub fn trace_begin() { TRACE.with(|t| *t.borrow_mut() = Some(Vec::new())); }
/// The requests made since trace_begin: "api.steampowered.com/ISteamUserStats/GetSchemaForGame/v2 (200)".
pub fn trace_take() -> Vec<String> { TRACE.with(|t| t.borrow_mut().take().unwrap_or_default()) }
/// An address as the log shows it: its host and path, without its query (keys and tokens are
/// there) and without a store user's ID (GOG's); Steam profiles' IDs shown (always public).
pub fn log_url(url: &str) -> String {
    let u = url.trim_start_matches("https://").trim_start_matches("http://");
    let u = u.split(['?', '#']).next().unwrap_or("");
    let mut out: Vec<String> = Vec::new();
    let mut hide = false;
    for seg in u.split('/') {
        out.push(if hide { "…".into() } else { seg.to_string() });
        hide = matches!(seg.to_lowercase().as_str(), "users" | "user");
    }
    out.join("/")
}
/// What an answer's status means, for the log.
pub fn status_meaning(status: u16) -> &'static str {
    match status {
        0 => "no answer (offline, or it took too long)",
        400 => "the request wasn't accepted",
        401 => "not signed in, or the sign-in ran out",
        403 => "refused: the key or sign-in isn't accepted, or the profile or game is private",
        404 => "not there",
        408 | 504 => "it took too long",
        429 => "too many requests: the site's limit was reached (Steam Web API: 100,000 a day per key; RetroAchievements: a few a second) -- asked again later",
        500..=599 => "the site had trouble",
        _ => "",
    }
}
/// A request done: noted for its task's line; a failed one written in the log with what it was for,
/// what curl itself said went wrong (see curl_trouble) and how long it took.
pub fn noted_with(url: &str, status: u16, trouble: Option<&str>, took: Option<std::time::Duration>) {
    let at = log_url(url);
    TRACE.with(|t| if let Some(v) = t.borrow_mut().as_mut() { if v.len() < 40 { v.push(format!("{at} ({})", if status == 0 { "no answer".to_string() } else { status.to_string() })); } });
    if (200..300).contains(&status) || (300..400).contains(&status) { return; }
    crate::log::line("WARN", "web", &web_line(&context_now(), &at, status, trouble, took));
}
/// A failed request's line in the log (what it was for, where, what was answered, what curl said,
/// how long it took).
fn web_line(ctx: &str, at: &str, status: u16, trouble: Option<&str>, took: Option<std::time::Duration>) -> String {
    let why = status_meaning(status);
    let code = if status == 0 { String::new() } else { format!("{status} ") };
    let mut line = format!("{}{at} answered {code}{}{}", if ctx.is_empty() { String::new() } else { format!("{ctx}: ") },
        if why.is_empty() { "" } else { "-- " }, why);
    if let Some(t) = trouble { line.push_str(&format!("; {t}")); }
    if let Some(d) = took { line.push_str(&format!(" (after {} ms)", d.as_millis())); }
    line
}

/// What curl's exit code means, for the log (its own message follows it there).
pub fn curl_code_meaning(code: i32) -> &'static str {
    match code {
        1 => "this curl.exe doesn't do that kind of address",
        2 => "curl.exe couldn't start the request (an option or setting it doesn't know)",
        3 => "the address is malformed",
        4 => "this curl.exe was built without something the request needs",
        5 => "the proxy's name couldn't be found",
        6 => "the site's name couldn't be found (offline, or the DNS not answering)",
        7 => "the site couldn't be reached (offline, a firewall, or the site down)",
        16 => "the HTTP/2 connection failed",
        18 => "the answer was cut short",
        22 => "the site answered with an error",
        23 => "the answer couldn't be written (the disk full, or the file in use)",
        26 => "what was to be sent couldn't be read",
        27 => "out of memory",
        28 => "it took too long",
        35 => "the secure connection couldn't be made (a firewall or antivirus looking into HTTPS, or the PC's date and time wrong)",
        47 => "too many redirects",
        52 => "the site answered nothing",
        55 => "sending failed (the connection dropped)",
        56 => "receiving failed (the connection dropped)",
        60 => "the site's certificate isn't trusted (the PC's date and time wrong, or HTTPS looked into by a firewall or antivirus)",
        61 => "the answer's compression isn't known",
        63 => "the file is bigger than allowed",
        77 => "the certificates couldn't be read",
        92 => "the HTTP/2 stream failed",
        _ => "",
    }
}

/// What went wrong with a curl.exe run, for the log: it couldn't be started, or its exit code (what
/// it means) and its own message -- any address in it without its query (keys and tokens are
/// there, see log_url). None when it ended well.
pub fn curl_trouble(out: &std::io::Result<std::process::Output>) -> Option<String> {
    match out {
        Err(e) => Some(format!("curl.exe couldn't be started ({e})")),
        Ok(o) if o.status.success() => None,
        Ok(o) => {
            let said: String = String::from_utf8_lossy(&o.stderr).split_whitespace()
                .map(|w| if w.contains("://") { log_url(w.trim_matches(|c| c == '\'' || c == '"')) } else { w.to_string() })
                .collect::<Vec<_>>().join(" ");
            let said: String = said.chars().take(400).collect();
            let (code, mean) = match o.status.code() { Some(c) => (format!("curl.exe ended with code {c}"), curl_code_meaning(c)), None => ("curl.exe was stopped".into(), "") };
            let mut t = code;
            if !mean.is_empty() { t.push_str(&format!(": {mean}")); }
            if !said.is_empty() { t.push_str(&format!(" -- it said: \"{said}\"")); }
            Some(t)
        }
    }
}

pub struct Resp { pub status: u16, pub body: Vec<u8> }
impl Resp {
    pub fn ok(&self) -> bool { (200..300).contains(&self.status) }
    pub fn text(&self) -> String { String::from_utf8_lossy(&self.body).into_owned() }
    pub fn json(&self) -> Option<serde_json::Value> { serde_json::from_slice(&self.body).ok() }
}

/// One request. `body`: sent as is (POST). `secs`: the most it may take.
pub fn request(method: &str, url: &str, headers: &[String], body: Option<&str>, secs: u32) -> Option<Resp> {
    if !url.starts_with("https://") { return None; }
    // (Steam's community pages refuse a computer that asks too much, for a while: they're
    // asked one at a time, 1.5 s apart at least; after a refusal (429) left alone, answering 429
    // here -- 2 minutes, then twice as long after each refusal in a row, 15 at most --, so the
    // refusal can end instead of being renewed)
    let community = url.starts_with("https://steamcommunity.com/");
    if community_resting() { if community { return Some(Resp { status: 429, body: Vec::new() }); } }
    // (Steam's Web API the same once it refuses -- too many asked for, or the key's 100,000 a day
    // used up --: left alone for a while, answering 429 here, so the friends' updates every minute,
    // their levels and the trophies don't go on asking it meanwhile)
    let api = url.starts_with("https://api.steampowered.com/");
    if api && resting(&API_REST) { return Some(Resp { status: 429, body: Vec::new() }); }
    let _pace = community.then(|| {
        let g = COMMUNITY_PACE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = *g { let gap = std::time::Duration::from_millis(1500); if t.elapsed() < gap { std::thread::sleep(gap - t.elapsed()); } }
        g
    });
    let t0 = std::time::Instant::now();
    let (r, trouble) = request_now(method, url, headers, body, secs);
    if let Some(mut g) = _pace { *g = Some(std::time::Instant::now()); }
    noted_with(url, r.as_ref().map(|r| r.status).unwrap_or(0), trouble.as_deref(), Some(t0.elapsed()));
    let r = r?;
    if community { note_refusal(&COMMUNITY_REST, r.status, "Steam's community pages"); }
    if api { note_refusal(&API_REST, r.status, "Steam's Web API"); }
    Some(r)
}
type Rest = std::sync::Mutex<Option<(std::time::Instant, std::time::Duration)>>;
/// A refusal (429) starts a rest: 2 minutes, then twice as long after each refusal in a row, 15 at
/// most; an answer that's fine ends it.
fn note_refusal(rest: &Rest, status: u16, what: &str) {
    let mut g = rest.lock().unwrap_or_else(|e| e.into_inner());
    if status == 429 {
        let pause = g.as_ref().map(|(_, p)| (*p * 2).min(std::time::Duration::from_secs(900))).unwrap_or(std::time::Duration::from_secs(120));
        crate::log::line("WARN", "steam", &format!("{what} refused (too many asked for): left alone for {} minutes", pause.as_secs() / 60));
        *g = Some((std::time::Instant::now(), pause));
    } else if (200..300).contains(&status) { *g = None; }
}
fn resting(rest: &Rest) -> bool { rest.lock().unwrap_or_else(|e| e.into_inner()).map(|(t, p)| t.elapsed() < p).unwrap_or(false) }
static API_REST: Rest = std::sync::Mutex::new(None);
/// Whether Steam's Web API is being left alone now (it refused, 429).
pub fn api_resting() -> bool { resting(&API_REST) }
/// When Steam's community pages last refused, and for how long they're left alone since.
static COMMUNITY_REST: Rest = std::sync::Mutex::new(None);
static COMMUNITY_PACE: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
/// Whether Steam's community pages are being left alone now (they refused, 429).
pub fn community_resting() -> bool { resting(&COMMUNITY_REST) }
/// One curl.exe run with its settings given on its input (none of them seen by other programs):
/// what it wrote and said, or why it couldn't run.
fn run_curl(cfg: &str) -> std::io::Result<std::process::Output> {
    let mut child = curl().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    if let Some(mut i) = child.stdin.take() { i.write_all(cfg.as_bytes())?; }
    child.wait_with_output()
}
/// A request and, when it failed, what curl said about it (curl_trouble).
fn request_now(method: &str, url: &str, headers: &[String], body: Option<&str>, secs: u32) -> (Option<Resp>, Option<String>) {
    let mut cfg = format!("url = {}\nrequest = {}\nmax-time = {}\nwrite-out = \"\\n%{{http_code}}\"\n", q(url), q(method), secs.max(3));
    for h in headers { cfg.push_str(&format!("header = {}\n", q(h))); }
    if let Some(b) = body { cfg.push_str(&format!("data-binary = {}\n", q(b))); }
    let out = run_curl(&cfg);
    let trouble = curl_trouble(&out);
    let Ok(out) = out else { return (None, trouble) };
    let mut body = out.stdout;
    // (the status code is the last line, see write-out)
    let Some(cut) = body.iter().rposition(|b| *b == b'\n') else { return (None, trouble) };
    let Ok(status) = String::from_utf8_lossy(&body[cut + 1..]).trim().parse::<u16>() else { return (None, trouble) };
    body.truncate(cut);
    (Some(Resp { status, body }), trouble)
}

/// One request whose answer's headers are wanted too (how old a store's answer is: Age, Date,
/// Cache-Control...): curl writes them before the answer (dump-header), the last block of
/// them (after any redirect) being the answer's. Their names in lower case.
pub fn request_with_headers(method: &str, url: &str, headers: &[String], secs: u32) -> Option<(Resp, Vec<(String, String)>)> {
    if !url.starts_with("https://") { return None; }
    let mut cfg = format!("url = {}\nrequest = {}\nmax-time = {}\ndump-header = \"-\"\nwrite-out = \"\\n%{{http_code}}\"\n", q(url), q(method), secs.max(3));
    for h in headers { cfg.push_str(&format!("header = {}\n", q(h))); }
    let t0 = std::time::Instant::now();
    let out = run_curl(&cfg);
    let trouble = curl_trouble(&out);
    let Ok(out) = out else { noted_with(url, 0, trouble.as_deref(), Some(t0.elapsed())); return None };
    let mut all = out.stdout;
    let cut = all.iter().rposition(|b| *b == b'\n');
    let status = cut.and_then(|c| String::from_utf8_lossy(&all[c + 1..]).trim().parse::<u16>().ok());
    noted_with(url, status.unwrap_or(0), trouble.as_deref(), Some(t0.elapsed()));
    let (cut, status) = (cut?, status?);
    all.truncate(cut);
    let (head, body) = split_headers(&all);
    Some((Resp { status, body }, head))
}
/// The headers' blocks at the start of what curl wrote (one per answer: a redirect's, then the
/// last one), and what follows them: the last block's headers, and the answer.
fn split_headers(all: &[u8]) -> (Vec<(String, String)>, Vec<u8>) {
    let mut at = 0usize;
    let mut last: Vec<(String, String)> = Vec::new();
    while all[at..].starts_with(b"HTTP/") {
        let Some(end) = all[at..].windows(4).position(|w| w == b"\r\n\r\n").map(|p| at + p + 4)
            .or_else(|| all[at..].windows(2).position(|w| w == b"\n\n").map(|p| at + p + 2)) else { break };
        last = String::from_utf8_lossy(&all[at..end]).lines().skip(1).filter_map(|l| {
            let (k, v) = l.split_once(':')?; Some((k.trim().to_lowercase(), v.trim().to_string()))
        }).collect();
        at = end;
    }
    (last, all[at..].to_vec())
}

pub fn get_json(url: &str, headers: &[String]) -> Option<serde_json::Value> {
    let r = request("GET", url, headers, None, 25)?;
    if r.ok() { r.json() } else { None }
}
pub fn post_json(url: &str, headers: &[String], body: &str) -> Option<serde_json::Value> {
    let r = request("POST", url, headers, Some(body), 25)?;
    if r.ok() { r.json() } else { None }
}

/// A picture saved to `to` (its folder must exist); false when it couldn't be.
pub fn download(url: &str, to: &Path) -> bool {
    if !url.starts_with("https://") { return false; }
    let part = to.with_extension("part");
    let cfg = format!("url = {}\noutput = {}\nmax-time = 40\nmax-filesize = 8000000\nfail\nwrite-out = \"%{{http_code}}\"\n", q(url), q(&part.display().to_string()));
    let t0 = std::time::Instant::now();
    let out = run_curl(&cfg);
    let trouble = curl_trouble(&out);
    let Ok(out) = out else { noted_with(url, 0, trouble.as_deref(), Some(t0.elapsed())); return false };
    noted_with(url, String::from_utf8_lossy(&out.stdout).trim().parse::<u16>().unwrap_or(0), trouble.as_deref(), Some(t0.elapsed()));
    let ok = out.status.success() && std::fs::metadata(&part).map(|m| m.len() > 0).unwrap_or(false);
    if ok { let _ = std::fs::rename(&part, to); } else { let _ = std::fs::remove_file(&part); }
    ok && to.is_file()
}

/// Percent-encoding for a value in an address.
pub fn enc(s: &str) -> String {
    s.bytes().map(|b| match b {
        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    }).collect()
}
pub fn dec(s: &str) -> String {
    let b = s.as_bytes(); let mut out = Vec::with_capacity(b.len()); let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) { out.push(v); i += 3; continue; }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] }); i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
/// One value of an address's query (?a=1&b=2).
pub fn query_val(url: &str, key: &str) -> Option<String> {
    let q = url.split_once('?')?.1.split('#').next()?;
    q.split('&').find_map(|kv| { let (k, v) = kv.split_once('=')?; (k == key).then(|| dec(v)) })
}
pub fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { s.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' }); }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn helpers() {
        assert_eq!(q("a\"b\\c\nd"), "\"a\\\"b\\\\cd\"");
        assert_eq!(b64(b"ab:cd"), "YWI6Y2Q=");
        assert_eq!(b64(b"abc"), "YWJj");
        assert_eq!(query_val("https://x/y?code=A%2BB&z=1", "code").as_deref(), Some("A+B"));
        assert_eq!(enc("a b/c"), "a%20b%2Fc");
        assert!(request("GET", "http://example.com", &[], None, 5).is_none());
        // (the log: no query -- keys --, no GOG user's ID; a Steam profile's shown, always public)
        assert_eq!(log_url("https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?key=SECRET&steamid=76561198000000001"), "api.steampowered.com/IPlayerService/GetOwnedGames/v1/");
        assert_eq!(log_url("https://steamcommunity.com/profiles/76561198000000001/games?xml=1"), "steamcommunity.com/profiles/76561198000000001/games");
        assert_eq!(log_url("https://gameplay.gog.com/clients/123/users/4567/achievements"), "gameplay.gog.com/clients/123/users/…/achievements");
        assert!(status_meaning(429).contains("limit"));
        // a refusal starts a rest, longer at each one in a row (15 minutes at most); a fine answer ends it
        let rest: Rest = std::sync::Mutex::new(None);
        assert!(!resting(&rest));
        note_refusal(&rest, 429, "test");
        assert!(resting(&rest));
        assert_eq!(rest.lock().unwrap().unwrap().1.as_secs(), 120);
        for _ in 0..6 { note_refusal(&rest, 429, "test"); }
        assert_eq!(rest.lock().unwrap().unwrap().1.as_secs(), 900, "never more than 15 minutes");
        note_refusal(&rest, 500, "test");
        assert!(resting(&rest), "a server error doesn't end it");
        note_refusal(&rest, 200, "test");
        assert!(!resting(&rest), "a fine answer ends it");
    }
}

/// Whether the internet can be reached (asked at most every 30 seconds): without
/// it, the trophies and Steam Friends use what's kept (trophies.rs, steamfriends.rs)
/// instead of waiting on the stores.
static LAST: std::sync::Mutex<Option<(std::time::Instant, bool)>> = std::sync::Mutex::new(None);
/// What the last check found (None: not checked yet), without checking now.
pub fn online_known() -> Option<bool> {
    #[cfg(test)] { let f = FORCED.load(std::sync::atomic::Ordering::SeqCst); if f > 0 { return Some(f == 2); } }
    LAST.lock().unwrap_or_else(|e| e.into_inner()).map(|(_, ok)| ok)
}
/// (tests: the connection as a test sets it -- 1 offline, 2 online --, never checked)
#[cfg(test)]
static FORCED: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
#[cfg(test)]
pub fn set_online_for_tests(ok: bool) { FORCED.store(if ok { 2 } else { 1 }, std::sync::atomic::Ordering::SeqCst); }
pub fn online() -> bool {
    use std::time::Duration;
    use std::time::Instant;
    #[cfg(test)] { let f = FORCED.load(std::sync::atomic::Ordering::SeqCst); if f > 0 { return f == 2; } }
    let fresh = || LAST.lock().unwrap_or_else(|e| e.into_inner()).filter(|(t, _)| t.elapsed() < Duration::from_secs(30)).map(|(_, ok)| ok);
    if let Some(ok) = fresh() { return ok; }
    // (one check at a time: callers arriving meanwhile wait for its answer instead of asking again)
    let _one = CHECKING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(ok) = fresh() { return ok; }
    // (any answer from either: a working connection. Both asked at once -- one request each, the pages
    // made for connection checks --; the first answer is enough, so a slow or blocked one doesn't
    // add its wait to the other's)
    let t0 = Instant::now();
    let asks: Vec<(&'static str, Box<dyn FnOnce() -> bool + Send>)> = vec![
        ("Google", Box::new(|| request("GET", "https://www.google.com/generate_204", &[], None, 4).map(|r| r.status > 0).unwrap_or(false))),
        ("Cloudflare", Box::new(|| request("GET", "https://www.cloudflare.com/cdn-cgi/trace", &[], None, 4).map(|r| r.status > 0).unwrap_or(false))),
    ];
    let (ok, by, failed) = first_yes(asks, Duration::from_secs(5));
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), ok));
    crate::log::line(if ok { "INFO" } else { "WARN" }, "net", &format!("connection check: {} in {} ms ({})", if ok { "online" } else { "offline" }, t0.elapsed().as_millis(),
        if ok { format!("{by} answered first{}", if failed.is_empty() { String::new() } else { format!("; no answer from {}", failed.join(", ")) }) }
        else if failed.is_empty() { "no answer from Google or Cloudflare in 5 s".into() } else { format!("no answer from {}", failed.join(" or ")) }));
    ok
}
static CHECKING: std::sync::Mutex<()> = std::sync::Mutex::new(());
/// Every ask run at once; the first yes answers (its name), else no -- with the names that said no --
/// once all said no or the wait is over. The asks still running finish on their own.
fn first_yes(asks: Vec<(&'static str, Box<dyn FnOnce() -> bool + Send>)>, wait: std::time::Duration) -> (bool, &'static str, Vec<&'static str>) {
    let until = std::time::Instant::now() + wait;
    let (tx, rx) = std::sync::mpsc::channel::<(&'static str, bool)>();
    for (name, ask) in asks {
        let tx = tx.clone();
        std::thread::spawn(move || { let _ = tx.send((name, ask())); });
    }
    drop(tx);
    let mut failed = Vec::new();
    while let Ok((name, r)) = rx.recv_timeout(until.saturating_duration_since(std::time::Instant::now())) {
        if r { return (true, name, failed); }
        failed.push(name);
    }
    (false, "", failed)
}

#[cfg(test)]
mod online_tests {
    use std::time::{Duration, Instant};
    fn ask(ms: u64, yes: bool) -> Box<dyn FnOnce() -> bool + Send> { Box::new(move || { std::thread::sleep(Duration::from_millis(ms)); yes }) }
    #[test]
    fn the_first_answer_is_enough() {
        // (a slow or blocked page doesn't hold the answer: the quick one's yes comes at once)
        let t = Instant::now();
        let (ok, by, failed) = super::first_yes(vec![("slow", ask(1500, true)), ("quick", ask(50, true))], Duration::from_secs(5));
        assert!(ok && by == "quick" && failed.is_empty() && t.elapsed() < Duration::from_millis(800), "{by} {:?}", t.elapsed());
        // (a quick no waits for the other's yes)
        let (ok, by, failed) = super::first_yes(vec![("no", ask(10, false)), ("yes", ask(200, true))], Duration::from_secs(5));
        assert!(ok && by == "yes" && failed == vec!["no"]);
        // (both no: no, as soon as both said so)
        let t = Instant::now();
        let (ok, _, failed) = super::first_yes(vec![("a", ask(10, false)), ("b", ask(30, false))], Duration::from_secs(5));
        assert!(!ok && failed.len() == 2 && t.elapsed() < Duration::from_millis(800));
        // (no answer in time: no, at the wait's end)
        let t = Instant::now();
        let (ok, _, failed) = super::first_yes(vec![("hung", ask(3000, true))], Duration::from_millis(300));
        assert!(!ok && failed.is_empty() && t.elapsed() < Duration::from_millis(1500));
    }
}

#[cfg(test)]
mod header_tests {
    #[test]
    fn the_answer_s_own_headers_and_body() {
        let all = b"HTTP/1.1 302 Found\r\nLocation: x\r\n\r\nHTTP/2 200\r\nAge: 12\r\nCache-Control: max-age=30\r\n\r\n{\"items\":[]}";
        let (h, body) = super::split_headers(all);
        assert_eq!(body, b"{\"items\":[]}");
        assert!(h.contains(&("age".to_string(), "12".to_string())) && h.contains(&("cache-control".to_string(), "max-age=30".to_string())));
        assert!(!h.iter().any(|(k, _)| k == "location"), "the redirect's headers left out");
        let (h, body) = super::split_headers(b"{\"a\":1}");
        assert!(h.is_empty() && body == b"{\"a\":1}");
    }
}

#[cfg(test)]
mod compress_tests {
    use super::*;

    #[test]
    fn compressed_answers_asked_for_only_when_curl_can_read_them() {
        // the GPD Win's own curl.exe: no zlib, --compressed refused
        let gpd = "curl 8.4.0 (Windows) libcurl/8.4.0 Schannel WinIDN\r\nRelease-Date: 2023-10-11\r\n\
Protocols: dict file ftp ftps http https imap imaps pop3 pop3s smtp smtps telnet tftp\r\n\
Features: AsynchDNS HSTS HTTPS-proxy IDN IPv6 Kerberos Largefile NTLM SPNEGO SSL SSPI threadsafe Unicode UnixSockets\r\n";
        assert!(!compress_in(gpd));
        // newer ones, with zlib (or only brotli / zstd)
        assert!(compress_in("curl 8.13.0 (Windows) libcurl/8.13.0 Schannel zlib/1.3.1 WinIDN\nFeatures: AsynchDNS HSTS IPv6 libz NTLM SSL SSPI\n"));
        assert!(compress_in("Features: alt-svc brotli HTTP2"));
        assert!(compress_in("Features: zstd"));
        // nothing to read (no curl): not asked for
        assert!(!compress_in(""));
        assert!(!compress_in("Protocols: libz"));
        // the curl here: its answer used, and the options then built from it
        let args: Vec<String> = curl().get_args().map(|a| a.to_string_lossy().to_string()).collect();
        assert_eq!(args.contains(&"--compressed".to_string()), can_compress());
        assert!(args.starts_with(&["-sSL".to_string()]) && args.contains(&"-K".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn curls_own_trouble_told_in_the_log() {
        use std::os::unix::process::ExitStatusExt;
        let out = |code: i32, err: &str| Ok(std::process::Output { status: std::process::ExitStatus::from_raw(code << 8), stdout: Vec::new(), stderr: err.as_bytes().to_vec() });
        // ended well: nothing to tell
        assert_eq!(curl_trouble(&out(0, "")), None);
        // the GPD Win's: an option this curl.exe doesn't know
        let t = curl_trouble(&out(2, "curl: option --compressed: the installed libcurl version doesn't support this\r\ncurl: try 'curl --help' for more information\r\n")).unwrap();
        assert!(t.starts_with("curl.exe ended with code 2: curl.exe couldn't start the request"), "{t}");
        assert!(t.contains("it said: \"curl: option --compressed: the installed libcurl version doesn't support this curl: try 'curl --help' for more information\""), "{t}");
        // a certificate not trusted, an address in its message without its key
        let t = curl_trouble(&out(60, "curl: (60) schannel: SEC_E_UNTRUSTED_ROOT for https://api.steampowered.com/IPlayerService/GetOwnedGames/v1/?key=SECRETKEY&steamid=1")).unwrap();
        assert!(t.contains("isn't trusted") && t.contains("api.steampowered.com/IPlayerService/GetOwnedGames/v1/") && !t.contains("SECRETKEY"), "{t}");
        // a code with no known meaning, no message; curl.exe not there at all
        assert_eq!(curl_trouble(&out(99, "")).unwrap(), "curl.exe ended with code 99");
        let t = curl_trouble(&Err(std::io::Error::new(std::io::ErrorKind::NotFound, "program not found"))).unwrap();
        assert_eq!(t, "curl.exe couldn't be started (program not found)");
        // a long message kept short
        assert!(curl_trouble(&out(7, &"x".repeat(2000))).unwrap().len() < 520);
        // the failed request's line: what it was for, what it answered, what curl said, how long it took
        assert_eq!(web_line("game art", &log_url("https://www.google.com/generate_204?x=1"), 0, Some("curl.exe ended with code 6: the site's name couldn't be found"), Some(std::time::Duration::from_millis(31))),
            "game art: www.google.com/generate_204 answered -- no answer (offline, or it took too long); curl.exe ended with code 6: the site's name couldn't be found (after 31 ms)");
        assert_eq!(web_line("", "x.com/a", 404, None, None), "x.com/a answered 404 -- not there");
    }
}
