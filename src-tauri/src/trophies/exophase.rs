//! The PlayStation versions of PC games (Exophase): a PC game (Steam, Epic Games, GOG, Ubisoft
//! Connect, EA, their offline copies, the accounts' games) that also came out on PS5, PS4, PS3 or
//! PS Vita takes from that version, by its name, only:
//!
//! - its Platinum: name, description and picture, for the Platinum the system adds (none there:
//!   the system's own, as before);
//! - the grade (Bronze, Silver, Gold) of each of its trophies that has a PlayStation equivalent
//!   (the same name). Everything else stays the PC list's own; trophies without an equivalent
//!   keep their grade by how many players have them.
//!
//! Exophase: its public search (api.exophase.com/public/archive/games, as SuccessStory and others
//! use it) and the game's trophy page (each trophy an <li> with data-average; its grade in its
//! class). No account. The trophy pages answer only a browser (Cloudflare's protection refused the
//! app's own requests, 403): each is read in a hidden window of the system's browser (WebView2, the
//! menus' own browser data), never shown, never focused, no taskbar button, its sound off, nothing
//! of it reaching the app; its trophies handed back by the address it's sent to (as the sign-in
//! windows', accounts.rs), then closed. One at a time; none while a game runs; a refusal (403, 429, a challenge that never ends) leaves
//! it alone for 30 minutes. Looked for during Trophy Collection's loading screen (the sync waits
//! for them: drain), never on their own. What's found is kept (trophies\ps\<name>.json): a match
//! for good, none found 14 days; offline the kept one is used. How long each page took is in the log.
//! (No other source without a browser: PSNProfiles, PlayStationTrophies and the like are behind the
//! same protection; Sony's own lists need a PSN sign-in; PlatPrices' API a key given by hand.)

use super::*;
use std::collections::VecDeque;

/// What a PC game takes from its PlayStation version.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct PsLook {
    /// the PC game's name it was looked for by
    pub title: String,
    /// the PlayStation version's trophy page ("" none found)
    pub page: String,
    /// its name and platform there
    pub game: String,
    pub platform: String,
    /// its Platinum (none: the version has none)
    pub plat: Option<PsPlat>,
    /// its other trophies' grades, by name (name_key)
    pub grades: Vec<(String, String)>,
    /// its DLC packs' trophies, by name (name_key): not needed for the Platinum
    pub dlc: Vec<String>,
    /// when it was looked for (Unix seconds)
    pub checked: i64,
    /// how it was looked for (LOOK_V): one looked for by an older way is looked for again (2.1.0's
    /// changes 95 found every grade missing -- the page's grades weren't where it read them -- and
    /// kept "no trophies" for 14 days)
    pub v: u32,
}
const LOOK_V: u32 = 5;
/// (a match found before 5 -- without its DLC packs' trophies -- has its page read again, once; "none
/// found" before 4 -- looked for only in the first page of the search, as the PlayStation-only one it
/// tried first answered 404: a short name's PlayStation version can be past its first page, RAD -- is
/// looked for again)
const MATCH_V: u32 = 5;
const NONE_V: u32 = 4;
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct PsPlat { pub name: String, pub desc: String, pub icon: String }

/// The stores whose lists take it (the ones graded by how many players have each trophy).
pub(super) const PS_STORES: &[&str] = &["steam", "epic", "gog", "ubisoft", "ea"];
const NONE_FOR: i64 = 14 * 86400;
const SEARCH: &str = "https://api.exophase.com/public/archive/games";
const UA: &str = "User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

/// A name as compared: lower case, without ™ ® © and accents' marks, its words (letters and
/// digits) one space apart.
pub(super) fn name_key(s: &str) -> String {
    let s: String = s.chars().filter(|c| !matches!(c, '™' | '®' | '©')).flat_map(|c| c.to_lowercase()).map(plain).collect();
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}
/// A letter without its accent (the common Latin ones).
fn plain(c: char) -> char {
    match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' => 'a', 'é' | 'è' | 'ê' | 'ë' => 'e', 'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' => 'o', 'ú' | 'ù' | 'û' | 'ü' => 'u', 'ñ' => 'n', 'ç' => 'c', _ => c,
    }
}
/// A game's name as compared: name_key without a platform said in it ("(PS4)", "PS5 Edition"...).
pub(super) fn game_key(s: &str) -> String {
    let k = name_key(s);
    let plat = |w: &str| matches!(w, "ps3" | "ps4" | "ps5" | "vita" | "psvita");
    let words: Vec<&str> = k.split(' ').collect();
    // ("PS4 Edition", "PS5 Version": both words go)
    let mut out: Vec<&str> = Vec::new();
    let mut i = 0;
    while i < words.len() {
        if plat(words[i]) { i += 1; if i < words.len() && matches!(words[i], "edition" | "version") { i += 1; } continue; }
        out.push(words[i]); i += 1;
    }
    if out.is_empty() { k } else { out.join(" ") }
}
/// The order the platforms are preferred in (a game on several: the newest).
fn plat_rank(p: &str) -> usize { match p.to_lowercase().as_str() { "ps5" => 0, "ps4" => 1, "ps3" => 2, "vita" | "psvita" => 3, _ => 4 } }

/// A search's games on PlayStation: (name, trophy page, platforms).
pub(super) fn parse_search(v: &Value) -> Vec<(String, String, Vec<String>)> {
    v["games"]["list"].as_array().into_iter().flatten().filter_map(|g| {
        let page = g["endpoint_awards"].as_str()?.to_string();
        let env = g["environment_slug"].as_str().unwrap_or("");
        if !page.starts_with("https://www.exophase.com/game/") || !(env == "psn" || page.contains("-psn")) { return None; }
        let plats: Vec<String> = g["platforms"].as_array().into_iter().flatten()
            .filter_map(|p| p["slug"].as_str().or(p["name"].as_str()).map(|s| s.to_lowercase())).collect();
        Some((g["title"].as_str().unwrap_or("").to_string(), page, plats))
    }).collect()
}
/// One trophy of a page: (grade "P" "G" "S" "B", name, description, picture, a DLC pack's, that
/// pack's name -- its heading on the page --).
pub(super) type PageTrophy = (String, String, String, String, bool, String);
/// A trophy page's trophies (each an <li> with data-average, up to the next one or its list's end).
pub(super) fn parse_page(html: &str) -> Vec<PageTrophy> {
    // (ASCII lower case only: the same length, so its places are the page's)
    let lower = html.to_ascii_lowercase();
    let mut starts = Vec::new();
    let mut from = 0;
    while let Some(i) = lower[from..].find("<li") {
        let a = from + i;
        let Some(e) = lower[a..].find('>') else { break };
        let attrs = &lower[a..a + e];
        if attrs.contains("data-average") { starts.push((a, a + e + 1)); }
        from = a + e + 1;
    }
    let mut out = Vec::new();
    for (n, &(a, body_at)) in starts.iter().enumerate() {
        let end = starts.get(n + 1).map(|s| s.0).unwrap_or_else(|| lower[body_at..].find("</ul>").map(|x| body_at + x).unwrap_or(lower.len()));
        let attrs = &lower[a..body_at];
        let (body, lbody) = (&html[body_at..end], &lower[body_at..end]);
        let word = |s: &str| ["platinum", "gold", "silver", "bronze"].into_iter().find(|w| has_word(s, w));
        let Some(g) = word(attrs).or_else(|| word(lbody.split("award-title").next().unwrap_or(""))) else { continue };
        let grade = match g { "platinum" => "P", "gold" => "G", "silver" => "S", _ => "B" };
        // (its name: the title's link; else the first link with text)
        let name = after(lbody, "award-title").and_then(|at| link_text(&body[at..], &lbody[at..]))
            .or_else(|| link_text(body, lbody)).unwrap_or_default();
        if name.is_empty() { continue; }
        let desc = after(lbody, "award-description").and_then(|at| {
            let (b, l) = (&body[at..], &lbody[at..]);
            let p = l.find("<p")?; let s = p + l[p..].find('>')? + 1; let e = s + l[s..].find("</p>")?;
            Some(text(&b[s..e]))
        }).unwrap_or_default();
        let icon = lbody.find("<img").and_then(|i| {
            let l = &lbody[i..]; let s = i + l.find("src=\"")? + 5; let e = s + lbody[s..].find('"')?;
            Some(body[s..e].to_string())
        }).filter(|u| u.starts_with("https://m.exophase.com/")).unwrap_or_default();
        // (a DLC pack's: the page's trophies are in groups, the game's own and each pack's)
        let dlc = attrs.contains("data-dlc=\"1\"");
        let pack = if dlc { after(attrs, "data-pack=\"").and_then(|i| { let s = i + 11; let e = s + attrs[s..].find('"')?; Some(text(&html[a + s..a + e])) }).unwrap_or_default() } else { String::new() };
        out.push((grade.to_string(), name, desc, icon, dlc, pack));
    }
    out
}
fn has_word(s: &str, w: &str) -> bool {
    s.match_indices(w).any(|(i, _)| {
        let b = s[..i].chars().next_back().map(|c| !c.is_alphanumeric()).unwrap_or(true);
        let a = s[i + w.len()..].chars().next().map(|c| !c.is_alphanumeric()).unwrap_or(true);
        b && a
    })
}
fn after(l: &str, what: &str) -> Option<usize> { l.find(what) }
/// The text of the first <a> with any (its picture's link passed over).
fn link_text(b: &str, l: &str) -> Option<String> {
    let mut from = 0;
    while let Some(i) = l[from..].find("<a") {
        let a = from + i;
        let s = a + l[a..].find('>')? + 1;
        let e = s + l[s..].find("</a>")?;
        let t = text(&b[s..e]);
        if !t.is_empty() { return Some(t); }
        from = e;
    }
    None
}
/// Markup's text: tags out, entities read, spaces as one.
fn text(s: &str) -> String {
    let mut out = String::new(); let mut tag = false;
    for c in s.chars() { match c { '<' => tag = true, '>' if tag => tag = false, _ if !tag => out.push(c), _ => {} } }
    xml_unescape(&out.replace("&nbsp;", " ").replace("&#039;", "'")).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The version chosen among the search's: the most of the PC list's trophy names on its page, then
/// the newest platform. (Its look made of it.)
pub(super) fn look_of(title: &str, page: &str, game: &str, platform: &str, list: &[PageTrophy]) -> PsLook {
    let plat = list.iter().find(|t| t.0 == "P").map(|t| PsPlat { name: t.1.clone(), desc: t.2.clone(), icon: t.3.clone() });
    let mut seen = HashSet::new();
    let grades = list.iter().filter(|t| t.0 != "P").filter_map(|t| { let k = name_key(&t.1); (!k.is_empty() && seen.insert(k.clone())).then(|| (k, t.0.clone())) }).collect();
    // (a name also among the game's own: not taken as a pack's)
    let own: HashSet<String> = list.iter().filter(|t| !t.4).map(|t| name_key(&t.1)).collect();
    let mut seen = HashSet::new();
    let dlc = list.iter().filter(|t| t.4 && t.0 != "P").map(|t| name_key(&t.1)).filter(|k| !k.is_empty() && !own.contains(k) && seen.insert(k.clone())).collect();
    PsLook { title: title.into(), page: page.into(), game: game.into(), platform: platform.into(), plat, grades, dlc, checked: now(), v: LOOK_V }
}
/// How many of the PC list's names a page has.
pub(super) fn matched(names: &HashSet<String>, list: &[PageTrophy]) -> usize {
    let on: HashSet<String> = list.iter().map(|t| name_key(&t.1)).collect();
    names.iter().filter(|n| on.contains(*n)).count()
}

/// A PC list given its PlayStation version's: the added Platinum's name, description and picture,
/// the grades of its trophies with an equivalent. Whether anything changed.
pub(super) fn ps_apply(l: &PsLook, list: &mut [Trophy]) -> bool {
    let mut ch = false;
    let grades: HashMap<&str, &str> = l.grades.iter().map(|(k, g)| (k.as_str(), g.as_str())).collect();
    // (its DLC packs' trophies: told as add-ons, as a PlayStation list's are -- shown after the game's
    // own, not needed for the Platinum --)
    let dlc: HashSet<&str> = l.dlc.iter().map(String::as_str).collect();
    for t in list.iter_mut().filter(|t| !t.auto_plat) {
        let a = dlc.contains(name_key(&t.name).as_str());
        if t.addon != a { t.addon = a; ch = true; }
    }
    if ch {
        // (the Platinum the system adds: won with the game's own trophies, as add_platinum)
        let own = || list.iter().filter(|t| !t.auto_plat && !t.addon);
        let all = own().all(|t| t.earned.is_some()) && own().next().is_some();
        let won = if all { own().filter_map(|t| t.earned).max() } else { None };
        for t in list.iter_mut().filter(|t| t.auto_plat) { t.earned = won; }
    }
    for t in list.iter_mut() {
        if t.auto_plat {
            let Some(p) = &l.plat else { continue };
            if t.name != p.name || t.desc != p.desc || t.src != p.icon {
                if t.src != p.icon { t.icon.clear(); }
                t.name = p.name.clone(); t.desc = p.desc.clone(); t.src = p.icon.clone(); ch = true;
            }
        } else if t.grade != "P" {
            if let Some(g) = grades.get(name_key(&t.name).as_str()) { if t.grade != *g { t.grade = g.to_string(); ch = true; } }
        }
    }
    ch
}
/// An added Platinum dressed as a PlayStation version's (kept as it is when the game is renamed).
pub(super) fn is_ps_plat(t: &Trophy) -> bool { t.auto_plat && t.src.starts_with("https://m.exophase.com/") }

fn look_file(tdir: &Path, title: &str) -> PathBuf { tdir.join("ps").join(format!("{}.json", fnv(&game_key(title)))) }
pub(super) fn look_kept(tdir: &Path, title: &str) -> Option<PsLook> {
    // (kept in memory -- Trophy Collection's check asks for every game each time --: read from disk
    // again only when the file's size or date changed, or it's new or gone)
    let f = look_file(tdir, title);
    let st = file_stamp(&f);
    let mem = LOOKS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&f).filter(|(k, _)| *k == st).map(|(_, v)| v.clone()));
    let v = match mem { Some(v) => v, None => {
        let v = st.and_then(|_| fs::read_to_string(&f).ok()).and_then(|t| serde_json::from_str::<PsLook>(&t).ok());
        LOOKS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(f, (st, v.clone()));
        v
    } };
    v.filter(|l| game_key(&l.title) == game_key(title))
}
/// The PlayStation versions read (by file: its size and date when read, what it held).
static LOOKS: Mutex<Option<HashMap<PathBuf, (Option<(u64, std::time::SystemTime)>, Option<PsLook>)>>> = Mutex::new(None);
/// A file's size and date (None: not there).
pub(super) fn file_stamp(f: &Path) -> Option<(u64, std::time::SystemTime)> {
    fs::metadata(f).ok().map(|m| (m.len(), m.modified().unwrap_or(std::time::UNIX_EPOCH)))
}
/// A match found is kept for good (a PlayStation version's grades and Platinum never change); none
/// found is looked for again after 14 days (one may come out).
pub(super) fn fresh(l: &PsLook) -> bool { if !l.page.is_empty() { l.v >= MATCH_V } else { l.v >= NONE_V && now() - l.checked < NONE_FOR } }

/// A list (a PC store's) dressed as its PlayStation version's, by what's kept; with `web`, looked for
/// (again) when there's none kept or it's old -- in the background, the list then dressed and told
/// to the page. Whether it changed.
/// The name a list's PlayStation version is looked for by (see TrophySet ps_name).
pub(super) fn look_name(s: &TrophySet) -> &str { if s.ps_name.trim().is_empty() { &s.title } else { &s.ps_name } }
pub(super) fn ps_dress(app: &AppHandle, user: &str, s: &mut TrophySet, web: bool) -> bool {
    if !PS_STORES.contains(&s.source.as_str()) || s.trophies.is_empty() { return false; }
    let tdir = crate::paths::trophies_dir(app);
    let name = look_name(s).to_string();
    let kept = look_kept(&tdir, &name);
    if web && !kept.as_ref().map(fresh).unwrap_or(false) { queue(app, user, &name, &s.folder); }
    // (the name it was matched by before -- the list's name changed since, Change Trophy List, a game
    // renamed --: its match kept while the new name finds none)
    if s.ps_title.is_empty() { s.ps_title = load_cached(app, user, &s.folder).map(|c| c.ps_title).unwrap_or_default(); }
    let found = kept.filter(|l| !l.page.is_empty());
    let (look, from) = match found {
        Some(l) => (Some(l), name.clone()),
        None if !s.ps_title.is_empty() && game_key(&s.ps_title) != game_key(&name) => (look_kept(&tdir, &s.ps_title).filter(|l| !l.page.is_empty()), s.ps_title.clone()),
        None => (None, String::new()),
    };
    let Some(l) = look else { return false };
    let mut ch = ps_apply(&l, &mut s.trophies);
    if s.ps_title != from { s.ps_title = from; ch = true; }
    ch
}

/// Whether a list's PlayStation version is to be looked for (none kept for its name, or "none found"
/// that's due again): Trophy Collection's loading screen then shows.
pub(super) fn due(app: &AppHandle, s: &TrophySet) -> bool { due_by(app, &s.source, !s.trophies.is_empty(), look_name(s)) }
/// The same, by what's needed of a list (its source, whether it has trophies, its look name).
pub(super) fn due_by(app: &AppHandle, source: &str, has: bool, name: &str) -> bool {
    PS_STORES.contains(&source) && has && !resting()
        && !look_kept(&crate::paths::trophies_dir(app), name).map(|l| fresh(&l)).unwrap_or(false)
}
struct Job { app: AppHandle, user: String, title: String, folder: String }
static QUEUE: Mutex<Option<VecDeque<Job>>> = Mutex::new(None);
/// Exophase refused (until then nothing is asked).
static REST: Mutex<Option<Instant>> = Mutex::new(None);
static PACE: Mutex<Option<Instant>> = Mutex::new(None);

fn resting() -> bool { REST.lock().unwrap_or_else(|e| e.into_inner()).map(|t| Instant::now() < t).unwrap_or(false) }
fn queue(app: &AppHandle, user: &str, title: &str, folder: &str) {
    if resting() { return; }
    let mut q = QUEUE.lock().unwrap_or_else(|e| e.into_inner());
    let q = q.get_or_insert_with(VecDeque::new);
    if q.iter().any(|j| j.folder == folder || game_key(&j.title) == game_key(title)) { return; }
    q.push_back(Job { app: app.clone(), user: user.into(), title: title.into(), folder: folder.into() });
}
/// How many games' PlayStation versions are to be looked for.
pub(super) fn pending() -> usize { QUEUE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|q| q.len()).unwrap_or(0) }
/// The games queued looked for, one by one, on the sync's own thread (Trophy Collection's loading
/// screen waits for them: the lists it opens on are dressed already). `step` after each; `stop`:
/// the sync cancelled (the rest stay queued, looked for at the next sync). How many were looked for.
pub(super) fn drain(step: &dyn Fn(), stop: &dyn Fn() -> bool) -> usize {
    let mut n = 0;
    loop {
        if stop() { break; }
        let Some(j) = QUEUE.lock().unwrap_or_else(|e| e.into_inner()).as_mut().and_then(|q| q.pop_front()) else { break };
        if resting() { QUEUE.lock().unwrap_or_else(|e| e.into_inner()).as_mut().map(|q| q.clear()); break; }
        run_job(&j);
        n += 1;
        step();
    }
    n
}
fn run_job(j: &Job) {
    let tdir = crate::paths::trophies_dir(&j.app);
    if look_kept(&tdir, &j.title).map(|l| fresh(&l)).unwrap_or(false) { return; }
    let names: HashSet<String> = STATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|s| s.sets.get(&j.folder).cloned())
        .or_else(|| load_cached(&j.app, &j.user, &j.folder))
        .map(|s| s.trophies.iter().filter(|t| !t.auto_plat).map(|t| name_key(&t.name)).filter(|k| !k.is_empty()).collect()).unwrap_or_default();
    let _ctx = net::context(&format!("PlayStation version: {}", j.title));
    let old = look_kept(&tdir, &j.title).filter(|l| !l.page.is_empty());
    let Some(look) = old.and_then(|o| reread(&j.app, &o, &names)).or_else(|| lookup(&j.app, &j.title, &names)) else { return };
    let f = look_file(&tdir, &j.title);
    let _ = fs::create_dir_all(f.parent().unwrap_or(&tdir));
    if let Ok(t) = serde_json::to_string(&look) { let _ = fs::write(&f, t); }
    // (every list of this game's name -- its copies -- dressed now; none found: a list keeps the
    // match it had under another name, ps_dress)
    let user_now = STATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.user.clone()).unwrap_or_default();
    if user_now != j.user { return; }
    let key = game_key(&j.title);
    let sets: Vec<TrophySet> = STATE.lock().unwrap_or_else(|e| e.into_inner()).as_ref()
        .map(|s| s.sets.values().filter(|x| PS_STORES.contains(&x.source.as_str()) && game_key(look_name(x)) == key).cloned().collect()).unwrap_or_default();
    for mut s in sets {
        if !ps_dress(&j.app, &j.user, &mut s, false) { continue; }
        save_set(&j.app, &j.user, &s);
        let folder = s.folder.clone();
        let pics = s.trophies.iter().any(|t| t.icon.is_empty() && !t.src.is_empty());
        if let Some(st) = STATE.lock().unwrap_or_else(|e| e.into_inner()).as_mut() { st.sets.insert(folder.clone(), s); }
        if pics { fetch_icons(&j.app, &j.user, &folder); }
    }
}
/// The browser's page handing its trophies back: every trophy's <li> made again with only what's
/// read of it (its class, its picture, its name and description), so parse_page reads it as the
/// page's. A challenge page (Cloudflare's "Just a moment..."): waited for, the page it goes to
/// read. A page done loading with no trophies (after 4 s): "" handed back.
const PAGE_SCRIPT: &str = r#"(function(){try{
if(location.hostname.indexOf("exophase.com")<0)return;
window.open=function(){return null;};
document.addEventListener("play",function(e){try{e.target.muted=true;e.target.pause();}catch(x){}},true);
var t0=Date.now(),sent=false,raw="";
var GR=/(^|[^a-z])(platinum|gold|silver|bronze)([^a-z]|$)/i;
var grade=function(x){var els=[x].concat(Array.prototype.slice.call(x.querySelectorAll("*")));
 for(var i=0;i<els.length;i++){var e=els[i],a=e.attributes;for(var j=0;j<a.length;j++){var n=a[j].name;
  if(n==="class"||n==="src"||n==="alt"||n==="title"||n==="data-original-title"||n.indexOf("data-")===0){var m=GR.exec(a[j].value);if(m)return m[2].toLowerCase();}}}
 return "";};
var esc=function(s){return String(s||"").replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;").replace(/"/g,"&quot;");};
var send=function(h){if(sent)return;sent=true;location.replace("https://maxmb.invalid/exophase?d="+encodeURIComponent(h));};
var go=function(){
 if(/just a moment|attention required/i.test(document.title||"")){setTimeout(go,300);return;}
 var li=document.querySelectorAll("li[data-average]");
 if(li.length){var out=[];
  var groups=[],gs=[],base=-1;
  for(var i=0;i<li.length;i++){var p=li[i].parentElement,k=groups.indexOf(p);if(k<0){groups.push(p);k=groups.length-1;}gs.push(k);}
  var head=function(p){var fb="";for(var e=p,n=0;e&&e!==document.body&&n<4;e=e.parentElement,n++){for(var s=e.previousElementSibling;s;s=s.previousElementSibling){
   if(s.querySelector&&s.querySelector("li[data-average]"))return fb;
   var hs=/^H[1-6]$/.test(s.tagName)?[s]:(s.querySelectorAll?s.querySelectorAll("h1,h2,h3,h4,h5,h6"):[]);
   if(hs.length){var t=(hs[hs.length-1].textContent||"").replace(/\s+/g," ").trim();if(t)return t.slice(0,120);}
   // (a list's column titles -- "Trophy Points Rarity" --: not its name)
   if(!fb){var x=(s.textContent||"").replace(/\s+/g," ").trim();if(x&&!/^trophy\b.*\brarity\b/i.test(x))fb=x.slice(0,120);}}}return fb;};
  for(var i=0;i<li.length;i++){var x=li[i];
  var ti=x.querySelector(".award-title a")||x.querySelector("a");var de=x.querySelector(".award-description p")||x.querySelector(".award-description");var im=x.querySelector("img");
  var g=grade(x);if(!g&&!raw)raw=x.outerHTML.slice(0,1500);
  if(g==="platinum"&&base<0)base=gs[i];
  out.push({g:g,gr:gs[i],h:'<img src="'+esc(im&&im.src)+'"><div class="award-title"><a>'+esc(ti&&ti.textContent)+'</a></div><div class="award-description"><p>'+esc(de&&de.textContent)+'</p></div></li>'});}
  if(base<0)base=0;
  // (a group for every trophy: not packs -- the page's lists made some other way --, all the game's own)
  if(li.length>2&&groups.length===li.length)gs=gs.map(function(){return base;});
  // (the page's trophies in groups -- a list each --: the game's own, the one with its Platinum, else
  // the first; every other group a DLC pack's, its heading kept as its name)
  out=out.map(function(o,i){var d=gs[i]!==base;return '<li class="award '+(o.g||"")+'" data-average="1"'+(d?' data-dlc="1" data-pack="'+esc(head(groups[o.gr]))+'"':"")+'>'+o.h;});
  send(out.join("")+(raw?'<!--raw '+esc(raw).replace(/--/g,"- -")+' raw-->':""));return;}
 if(document.readyState==="complete"&&Date.now()-t0>4000){send("");return;}
 setTimeout(go,300);};
if(document.readyState==="loading")document.addEventListener("DOMContentLoaded",go);else go();
}catch(e){}})();"#;
const PAGE_GRAB: &str = "https://maxmb.invalid/exophase";
static PAGE_N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
/// A trophy page read in a hidden window of the system's browser (see the top of the file): its
/// trophies, as parse_page reads them ("" none). None: not read (the window couldn't be made, or no
/// answer in 20 s -- a challenge that asks for a person --: then 30 minutes' rest).
fn page_html(app: &AppHandle, url: &str) -> Option<String> {
    // (never while a game runs: waited for, the game left alone -- in the log, how long)
    if crate::focus::in_game() {
        let left = QUEUE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|q| q.len()).unwrap_or(0) + 1;
        crate::log::line("INFO", "trophies", &format!("PlayStation versions: a game is running, the lookups wait until it closes ({left} game{} still to look for)", if left == 1 { "" } else { "s" }));
        let t = Instant::now();
        while crate::focus::in_game() { std::thread::sleep(Duration::from_secs(5)); }
        crate::log::line("INFO", "trophies", &format!("PlayStation versions: the game closed after {} s, the lookups go on", t.elapsed().as_secs()));
    }
    if resting() { return None; }
    let (tx, rx) = std::sync::mpsc::channel::<Option<String>>();
    let label = format!("exophase{}", PAGE_N.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
    let t0 = Instant::now();
    let tx2 = tx.clone();
    let w = tauri::WebviewWindowBuilder::new(app, &label, tauri::WebviewUrl::External(url.parse().ok()?))
        .title("MaXMB").visible(false).focused(false).skip_taskbar(true).inner_size(1280.0, 800.0)
        .additional_browser_args(&crate::webview_args(app))
        .data_directory(crate::paths::webview_dir(app))
        .initialization_script(PAGE_SCRIPT)
        .on_navigation(move |u| {
            let s = u.as_str();
            if s.starts_with(PAGE_GRAB) { let _ = tx2.send(Some(net::query_val(s, "d").unwrap_or_default())); return false; }
            // (only Exophase and Cloudflare's own check: nothing else opened in it)
            let host = u.host_str().unwrap_or("").to_lowercase();
            host == "exophase.com" || host.ends_with(".exophase.com") || host.ends_with("cloudflare.com")
        })
        .build();
    let w = match w { Ok(w) => w, Err(e) => { crate::log::line("WARN", "trophies", &format!("Exophase: the hidden page couldn't be opened ({e})")); return None; } };
    w.on_window_event(move |e| if let tauri::WindowEvent::Destroyed = e { let _ = tx.send(None); });
    let r = rx.recv_timeout(Duration::from_secs(20)).ok().flatten();
    let _ = w.destroy();
    let ms = t0.elapsed().as_millis();
    match &r {
        Some(h) => crate::log::line("INFO", "trophies", &format!("Exophase: {} read in a hidden page in {ms} ms ({} trophies)", net::log_url(url), h.matches("data-average").count())),
        None => {
            *REST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + Duration::from_secs(1800));
            crate::log::line("WARN", "trophies", &format!("Exophase: {} not read in a hidden page within 20 s (its protection asking for a person?): PlayStation versions not looked for during 30 minutes", net::log_url(url)));
        }
    }
    r
}
/// One request to Exophase (2 s after the last at least); None: no answer, or refused (then 30
/// minutes' rest).
fn ask(url: &str, json: bool) -> Option<net::Resp> {
    {
        let mut g = PACE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = *g { let gap = Duration::from_secs(2); if t.elapsed() < gap { std::thread::sleep(gap - t.elapsed()); } }
        *g = Some(Instant::now());
    }
    let accept = if json { "Accept: application/json" } else { "Accept: text/html" };
    let r = net::request("GET", url, &[UA.to_string(), accept.to_string()], None, 20)?;
    let body = r.text();
    let refused = matches!(r.status, 403 | 429 | 503) || (r.ok() && json && r.json().is_none())
        || body.contains("Just a moment") || body.contains("has banned you temporarily");
    if refused {
        *REST.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now() + Duration::from_secs(1800));
        crate::log::line("WARN", "trophies", &format!("Exophase refused (HTTP {}, its protection): PlayStation versions not looked for during 30 minutes", r.status));
        return None;
    }
    Some(r)
}
/// A PC game's PlayStation version looked for (None: Exophase couldn't be asked -- not kept, asked
/// again later).
fn lookup(app: &AppHandle, title: &str, names: &HashSet<String>) -> Option<PsLook> {
    let want = game_key(title);
    let none = || PsLook { title: title.into(), checked: now(), v: LOOK_V, ..Default::default() };
    if want.is_empty() { return Some(none()); }
    let q: String = title.chars().filter(|c| !matches!(c, '™' | '®' | '©')).collect();
    let q = net::enc(q.trim());
    // (Exophase's search, up to 3 pages until its PlayStation version is there: a short name ("RAD")
    // has many games like it. Its PlayStation-only archive -- /public/archive/psn -- answers 404.)
    let mut found: Vec<(String, String, Vec<String>)> = Vec::new();
    let mut asked = 0;
    let take = |v: &Value, found: &mut Vec<(String, String, Vec<String>)>| {
        for c in parse_search(v).into_iter().filter(|c| game_key(&c.0) == want) { if !found.iter().any(|f| f.1 == c.1) { found.push(c); } }
    };
    for page in 1..=3usize {
        let r = ask(&format!("{SEARCH}?q={q}&sort=added{}", if page > 1 { format!("&page={page}") } else { String::new() }), true)?;
        let Some(v) = r.ok().then(|| r.json()).flatten() else { break };
        asked += 1;
        take(&v, &mut found);
        let n = v["games"]["list"].as_array().map(|a| a.len()).unwrap_or(0);
        let pages = v["games"]["pages"].as_f64().unwrap_or(1.0) as usize;
        // (its name there for another platform only: no PlayStation version looked for further -- the
        // versions of a game come out, and are listed, together -- so a game with none costs one request)
        let other = v["games"]["list"].as_array().map(|a| a.iter().any(|g| game_key(g["title"].as_str().unwrap_or("")) == want)).unwrap_or(false);
        if !found.is_empty() || other || n == 0 || page >= pages { break; }
    }
    if asked == 0 { return None; }
    found.sort_by_key(|c| c.2.iter().map(|p| plat_rank(p)).min().unwrap_or(4));
    found.truncate(3);
    if found.is_empty() {
        crate::log::line("INFO", "trophies", &format!("PlayStation version of \"{title}\" (Exophase): none with that name"));
        return Some(none());
    }
    // (the one with the most of the PC list's trophy names; the same: the newest platform)
    let mut best: Option<(usize, String, String, String, Vec<PageTrophy>)> = None;
    let mut unreadable = 0usize;
    for (game, page, plats) in &found {
        let html = page_html(app, page)?;
        let list = parse_page(&html);
        // (its trophies there, but no grade found in them: how one of them is written, for the log)
        if let Some(i) = html.find("<!--raw ") {
            let r = &html[i + 8..]; let r = &r[..r.find(" raw-->").unwrap_or(r.len())];
            crate::log::line("INFO", "trophies", &format!("Exophase: {page}: a trophy with no grade found in it, as the page writes it: {}", xml_unescape(r).chars().take(1500).collect::<String>()));
        }
        if list.is_empty() {
            crate::log::line("INFO", "trophies", &format!("PlayStation version of \"{title}\" (Exophase): {page} has no trophies that could be read"));
            if html.contains("data-average") { unreadable += 1; }
            continue;
        }
        let n = matched(names, &list);
        let plat = plats.iter().min_by_key(|p| plat_rank(p)).map(|p| p.to_uppercase()).unwrap_or_default();
        if best.as_ref().map(|b| n > b.0).unwrap_or(true) { best = Some((n, game.clone(), page.clone(), plat, list)); }
        // (every name there: no other page asked)
        if n == names.len() && n > 0 { break; }
    }
    // (its pages had trophies, none of them read: not kept as "none", looked for again next time)
    let Some((n, game, page, plat, list)) = best else { return if unreadable > 0 { None } else { Some(none()) } };
    let look = look_of(title, &page, &game, &plat, &list);
    crate::log::line("INFO", "trophies", &format!("PlayStation version of \"{title}\" (Exophase): \"{game}\" ({plat}, {page}): {n} of {} trophies with an equivalent, {}; {}",
        names.len(), match &look.plat { Some(p) => format!("its Platinum \"{}\"", p.name), None => "no Platinum (the system's own stays)".into() }, dlc_note(&look, &list, names)));
    Some(look)
}

/// For the log: its DLC packs (names, trophies) and how many of the PC list's are theirs.
fn dlc_note(look: &PsLook, list: &[PageTrophy], names: &HashSet<String>) -> String {
    if look.dlc.is_empty() { return "no DLC trophies".into(); }
    let mut packs: Vec<(String, usize)> = Vec::new();
    for t in list.iter().filter(|t| t.4) {
        let n = if t.5.is_empty() { "unnamed".to_string() } else { t.5.clone() };
        match packs.iter_mut().find(|p| p.0 == n) { Some(p) => p.1 += 1, None => packs.push((n, 1)) }
    }
    let pc = look.dlc.iter().filter(|k| names.contains(*k)).count();
    format!("DLC: {} ({pc} of the PC list's trophies theirs: not needed for the Platinum)",
        packs.iter().map(|(n, c)| format!("\"{n}\" {c} trophies")).collect::<Vec<_>>().join(", "))
}
/// A match kept from before its DLC packs were read (MATCH_V): its page read again, alone -- no search
/// -- (None: not read; then looked for as a new one).
fn reread(app: &AppHandle, old: &PsLook, names: &HashSet<String>) -> Option<PsLook> {
    let list = parse_page(&page_html(app, &old.page)?);
    if list.is_empty() { return None; }
    let look = look_of(&old.title, &old.page, &old.game, &old.platform, &list);
    crate::log::line("INFO", "trophies", &format!("PlayStation version of \"{}\" (Exophase): its page read again for its DLC packs ({}): {}", old.title, old.page, dlc_note(&look, &list, names)));
    Some(look)
}
/// The name a game's PlayStation version is looked for by. Told by its name (By Name, or a list
/// chosen in Change Trophy List): its Trophy List's name, the one its list was found by. Told by its
/// own IDs or files: the name its store gives it -- Steam's (its appmanifest), GOG's (its goggame
/// info), Epic's (the Epic Games Launcher's record), else the account's list of that store's games
/// --, so a game renamed in the system keeps being looked for by its own name; none known: its title.
pub(super) fn ps_name_for(app: &AppHandle, user: &str, g: &GameRef, src: Option<&Src>, source: &str) -> String {
    // (only a PC store's game has a PlayStation version looked for)
    if !PS_STORES.contains(&source) { return String::new(); }
    if super::is_acct(&g.folder) { return g.title.clone(); }
    let meta = super::meta_of(Path::new(&g.folder));
    if let Some(t) = meta["trophyTitle"].as_str().map(str::trim).filter(|t| !t.is_empty()) { return t.to_string(); }
    let (how, _) = super::src_notes(app, user, &g.folder);
    if how.starts_with("By Name") { return g.title.clone(); }
    if let Some(n) = STORE_NAMES.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(&g.folder).cloned()) { return n.unwrap_or_else(|| g.title.clone()); }
    let gd = meta["sourceDir"].as_str().map(PathBuf::from).filter(|d| d.is_dir());
    let exe = PathBuf::from(meta["sourceExe"].as_str().unwrap_or(""));
    let from_files = gd.and_then(|gd| crate::gamesrc::store_launch(&gd, &exe)).and_then(|sl| sl.title).filter(|t| !t.trim().is_empty());
    let from_acct = || {
        let f = match src? { Src::Steam(id, _) => format!("acct:steam:{id}"), Src::Epic(ns) => format!("acct:epic:{ns}"), Src::Gog(id, _) => format!("acct:gog:{id}"), _ => return None };
        super::acct_load(app, user).games.into_iter().find(|x| x.folder == f).map(|x| x.title).filter(|t| !t.trim().is_empty())
    };
    let n = from_files.or_else(from_acct);
    STORE_NAMES.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(g.folder.clone(), n.clone());
    n.unwrap_or_else(|| g.title.clone())
}
/// The names the stores give the games (ps_name_for), found once a session (None: none known).
static STORE_NAMES: Mutex<Option<HashMap<String, Option<String>>>> = Mutex::new(None);

#[cfg(test)]
mod kept_tests {
    use super::*;
    #[test]
    fn the_playstation_versions_from_memory_follow_their_files() {
        let tdir = std::env::temp_dir().join(format!("xmb_looks_{}", std::process::id()));
        let _ = fs::remove_dir_all(&tdir);
        assert!(look_kept(&tdir, "Game A").is_none(), "none kept");
        let f = look_file(&tdir, "Game A");
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        let w = |page: &str| fs::write(&f, serde_json::to_string(&PsLook { title: "Game A".into(), page: page.into(), ..Default::default() }).unwrap()).unwrap();
        w("p1");
        assert_eq!(look_kept(&tdir, "Game A").unwrap().page, "p1", "a new one read");
        assert_eq!(look_kept(&tdir, "Game A").unwrap().page, "p1", "the same from memory");
        assert!(look_kept(&tdir, "Game B").is_none(), "another name: not this one");
        w("page-2");
        assert_eq!(look_kept(&tdir, "Game A").unwrap().page, "page-2", "a changed one read again");
        fs::remove_file(&f).unwrap();
        assert!(look_kept(&tdir, "Game A").is_none(), "a deleted one gone");
        let _ = fs::remove_dir_all(&tdir);
    }
}
