// Pictures that grow when their row or card is chosen (game and trophy icons, photo and music
// thumbnails, video pictures, avatars, the friend cards' avatar, trophy, PlayStation Plus and
// message pictures) are made beforehand at the size they're shown at when chosen, in the
// screen's own pixels, and decoded before they're put in: chosen, the picture is already the
// one shown -- it doesn't change size or sharpness as it grows, nor a moment after (the page
// decoding a bigger copy of a large picture then, and drawing the small one stretched meanwhile).
// They're made one at a time while the page has nothing else to draw (the chosen row's first),
// so scrolling through a list never waits on them.
//
// The copy is given as the picture's srcset: its src stays what the menus set (they compare it),
// and a new src clears the copy (the observer below) so the new picture is the one shown.
//
// Every copy made is saved (smooth.rs, one a picture and size: a new Antialiasing level's
// replaces it): a picture loaded is kept hidden while its saved copy is read (at most a second),
// then shown with it -- never the picture as it is first. Only a picture with no copy saved
// yet is shown as it is until its copy is made (the Information screens' kept hidden then too).
import { smoothCopyUrl, smoothKeepUrl } from "./api.js";
// (the screen the copies are made for: the page's size and pixel ratio; settled -- at start, after it
// changes size --, the copies saved for another size are deleted, smooth.rs keep)
const screenNow = () => `${innerWidth}x${innerHeight}@${Math.round((window.devicePixelRatio || 1) * 100)}`;
let keepT = 0;
function keepLater(ms) {
  clearTimeout(keepT);
  keepT = setTimeout(() => { const u = smoothKeepUrl(screenNow()); if (u) fetch(u).catch(() => {}); }, ms);
}
keepLater(5000);
window.addEventListener("resize", () => keepLater(3000));

const ux = () => (window.innerHeight || 1080) / 1080;
const vw = () => (window.innerWidth || 1920) / 100;
const vh = () => (window.innerHeight || 1080) / 100;

// (a row's picture frame at rest: an even number of the screen's pixels across and down,
// styles.css --px2 -- the copy made at that size exactly, drawn pixel for pixel --)
const even = (v) => { const r = window.devicePixelRatio || 1; return Math.round(v * r / 2) * 2 / r; };
// The size (CSS pixels) a picture is shown at when its row / card is chosen (nw x nh: the
// picture's own size, for a photo's shape).
function chosenSize(img, nw = img.naturalWidth, nh = img.naturalHeight) {
  const b = chosenBox(img, nw, nh);
  if (!b || !img.matches(".art-frame > img.art-img") || !img.closest(".item-col .item:not(.grid-cell)")) return b;
  return [even(b[0]), even(b[1]), b[2]].slice(0, b.length);
}
// (the Information screens' pictures -- a game's, a trophy's, a game's in Trophy Collection --: the size they're shown at)
const PANEL_PICS = "img.gi2-icon, .tinfo-icon > img";
function chosenBox(img, nw, nh) {
  // (its laid-out size: not as drawn while its screen opens)
  if (img.matches(PANEL_PICS)) { const w = img.offsetWidth, h = img.offsetHeight; return w && h ? [w, h, "contain"] : null; }
  const card = 1.25 * ux();            // a friend card chosen: scale(1.25), its sizes for 1080p (styles-friends.css,
                                       // styles-profile.css: the chosen card's avatar window and trophy)
  if (img.matches(".fc-av")) return [130 * card, 128.8 * card];
  if (img.matches(".fc-trophy-ic")) return [37.5 * card, 37.5 * card];
  if (img.matches(".fc-plus img")) return [51.2 * card, 51.2 * card];
  if (img.matches(".fc-mbox img")) return [62.4 * card, 62.4 * card];
  // (and the Triangle menu's zoom over it: scale 1.26, styles-players.css .tri-zoom)
  if (img.matches("img.item-avatar")) {
    if (img.classList.contains("item-photo")) { const h = 10.4 * vh() * 1.26; return [Math.min(18.5 * vh() * 1.26, h * nw / Math.max(1, nh)), h]; }
    return [10.4 * vh() * 1.26, 10.4 * vh() * 1.26];
  }
  // (a game folder's icon: the folder chosen 28.2 x 16 vh, styles.css .item.sel .folder-frame.folder-game; the
  // icon its share of it -- 56.4% x 57.3% (.ff-bd .ff-thumb), or where a theme's folder picture puts it, its
  // own style (xmb-shared.js folderFit) --, fitted in. Read from its style, never from how it's laid out at
  // the moment: a folder made anew -- entering / leaving a folder -- isn't laid out yet as it's put in, and its
  // copy (looked for by that size) must be the same one every time, or it's made again, the icon shown
  // without it meanwhile: flashing, changing size)
  if (img.matches(FOLDER_GAME)) {
    const rx = parseFloat(img.style.width) / 100 || 0.564, ry = parseFloat(img.style.height) / 100 || 0.573;
    return [28.2 * vh() * rx, 16 * vh() * ry, "contain"];
  }
  const fr = img.parentElement;
  if (!fr || !fr.classList.contains("art-frame") || !img.classList.contains("art-img")) return null;
  // (a picture grid's square chosen: GRID_BOX_SEL, xmb-shared.js; its picture fits in it)
  if (img.closest(".grid-cell")) return [255 / 1920 * innerWidth, 190 / 1080 * innerHeight, "contain"];
  // (a trophy's picture: trophies.css, 157 px chosen)
  if (fr.classList.contains("troph-art")) { const w = 157 * ux(); return [w, w, "contain"]; }
  // (styles.css: .item.sel .art-frame...)
  if (fr.classList.contains("vid-thumb")) { const w = 19.11 * vw(); return [w, w * 211 / 367]; }
  if (fr.classList.contains("music-art")) { const w = 17.96 * vh(); return [w, w]; }
  if (fr.classList.contains("photo-thumb")) { const w = 13.3 * vh(); return [w, w]; }
  if (fr.classList.contains("yt-art")) { const w = 9 * vw(); return [w, w * 239 / 600]; }
  const ar = parseFloat(fr.style.getPropertyValue("--ar")) || 0;
  if (fr.classList.contains("ar-fit") && ar) { const w = 9.315 * vw() * ar; return [w, w / ar]; }
  const w = 16.56 * vw(); return [w, w * 9 / 16];
}

// (a game folder's icon: the game icon shown in it, folder-game ff-bd)
const FOLDER_GAME = ".folder-frame.folder-game > img.ff-thumb";
export const PRESCALED = ".fc-av, .fc-trophy-ic, .fc-plus img, .fc-mbox img, img.item-avatar, .art-frame > img.art-img, " + FOLDER_GAME + ", " + PANEL_PICS;
const made = new Map();                // "src|w|h" → the copy's URL (a promise while it's made)
const MAX = 500;

// A picture made smaller in halves, each step drawn with the smoothest filter, then to its size:
// every pixel of the picture counts in the copy (one big step leaves pixels out: jagged edges).
function shrink(src, tw, th) {
  let cur = src, w = src.width, h = src.height;
  const step = (nw, nh) => {
    const c = document.createElement("canvas"); c.width = nw; c.height = nh;
    const x = c.getContext("2d"); x.imageSmoothingEnabled = true; x.imageSmoothingQuality = "high";
    x.drawImage(cur, 0, 0, w, h, 0, 0, nw, nh);
    if (cur !== src) cur.width = cur.height = 0;
    cur = c; w = nw; h = nh;
  };
  while (w / 2 >= tw && h / 2 >= th) step(Math.round(w / 2), Math.round(h / 2));
  if (w !== tw || h !== th || cur === src) step(tw, th);
  return cur;
}

// How much a picture of nw x nh is made smaller to be shown at its chosen size (the target
// size, or null: no box known for it).
function scaleFor(img, nw, nh) {
  const box = chosenSize(img, nw, nh); if (!box) return null;
  const dpr = window.devicePixelRatio || 1;
  // (the picture fills its box -- cover -- or fits in it -- contain --, its shape kept)
  let fit = box[2] || "fill"; if (!box[2]) try { fit = getComputedStyle(img).objectFit; } catch (e) {}
  return (fit === "contain" ? Math.min : Math.max)(box[0] * dpr / nw, box[1] * dpr / nh);
}
// The copy of the picture `src` (nw x nh) at the size `img` shows it at chosen: its URL, or null
// (no copy needed -- already that size or smaller --, or none could be made).
// A media picture of the lists and the Information screens (game icons and banners, trophies, covers, photos,
// videos, avatars -- not the system's own pictures --): its copy's edges smoothed (Display Settings >
// Antialiasing: the smoothing in pixels, 0 (at first) to 2), at its chosen size; a picture already that
// size gets a smoothed copy too (photos, covers: made at their row's size).
let SMOOTH_PX = 0;
export function setSmoothing(px) {
  const v = Math.max(0, Math.min(2, Number.isFinite(+px) ? +px : 0));
  if (v === SMOOTH_PX) return;
  SMOOTH_PX = v;
  // (every such picture shown made again at the new level: its old copy shown until the new one's in.
  // Display Settings > Antialiasing gives it only the number kept with ✕, xmb-settings.js)
  for (const t of document.querySelectorAll(GAME_PICS)) if (t.isConnected && t.complete && t.naturalWidth) { waiting.add(t); }
  idleLater();
}
// Display Settings > Antialiasing smooths only the games' icons: their rows (a game section's, a Custom
// Section's, Game Settings > Game Information's), the one shown in a game folder and a game's Information screen; every other picture
// (trophies, trophy banners, covers, photos, videos, avatars) gets only its smaller copy, sharp.
const GAME_PICS = ".art-frame.game-icon > img.art-img, img.gi2-icon, " + FOLDER_GAME;
function smoothed(img, src) {
  if (!(SMOOTH_PX > 0) || /^(\.\/)?assets\//.test(src)) return false;
  return img.matches(GAME_PICS);
}
// (the level a picture's copy is made at: Antialiasing's for a game icon, 0 for the others)
const lvFor = (img, src) => String(smoothed(img, src) ? SMOOTH_PX : 0);
// A Gaussian of `sigma` of the copy's own pixels over a canvas, on premultiplied colour (a see-through edge
// keeps its colour), each way in turn.
// (the icon's outline softened too as the level goes up, so it fades into what's behind like the rest of
// the icon, never a sharp edge around a soft picture: up to 0.5 the outline stays as it is (past its edge
// the edge itself), from 1.0 past its edge is nothing; between, part of each)
function gauss(c, sigma) {
  const out = Math.max(0, Math.min(1, (sigma - 0.5) / 0.5)), keep = 1 - out;
  const x = c.getContext("2d"), W = c.width, H = c.height;
  if (!W || !H) return;
  const d = x.getImageData(0, 0, W, H), p = d.data, r = Math.ceil(sigma * 3), k = [];
  let sum = 0;
  for (let i = -r; i <= r; i++) { const v = Math.exp(-(i * i) / (2 * sigma * sigma)); k.push(v); sum += v; }
  for (let i = 0; i < k.length; i++) k[i] /= sum;
  let f = new Float32Array(W * H * 4);
  for (let i = 0; i < W * H; i++) { const a = p[i * 4 + 3] / 255; f[i * 4] = p[i * 4] * a; f[i * 4 + 1] = p[i * 4 + 1] * a; f[i * 4 + 2] = p[i * 4 + 2] * a; f[i * 4 + 3] = p[i * 4 + 3]; }
  const n = k.length;
  for (const horiz of [true, false]) {
    const o = new Float32Array(f.length), len = horiz ? W : H, step = horiz ? 4 : W * 4;
    for (let y = 0; y < H; y++) for (let xx = 0; xx < W; xx++) {
      let a0 = 0, a1 = 0, a2 = 0, a3 = 0;
      const at = horiz ? xx : y, q0 = (y * W + xx) * 4;
      if (at >= r && at < len - r) {
        // (inside: every sample in the picture, nothing to check)
        for (let j = 0, q = q0 - r * step; j < n; j++, q += step) { const w = k[j]; a0 += f[q] * w; a1 += f[q + 1] * w; a2 += f[q + 2] * w; a3 += f[q + 3] * w; }
      } else {
        // (by the edge: past it, the edge itself, weighed by keep)
        for (let j = -r; j <= r; j++) {
          const t = at + j, past = t < 0 || t >= len, c = t < 0 ? 0 : t >= len ? len - 1 : t;
          const q = q0 + (c - at) * step, w = past ? k[j + r] * keep : k[j + r];
          a0 += f[q] * w; a1 += f[q + 1] * w; a2 += f[q + 2] * w; a3 += f[q + 3] * w;
        }
      }
      o[q0] = a0; o[q0 + 1] = a1; o[q0 + 2] = a2; o[q0 + 3] = a3;
    }
    f = o;
  }
  for (let i = 0; i < W * H; i++) { const a = f[i * 4 + 3], m = a > 0 ? 255 / a : 0; p[i * 4 + 3] = a; p[i * 4] = f[i * 4] * m; p[i * 4 + 1] = f[i * 4 + 1] * m; p[i * 4 + 2] = f[i * 4 + 2] * m; }
  x.putImageData(d, 0, 0);
}

// The copy: its URL; false: none needed (already that size or smaller); null: none could be made
// -- or, `make` false, none saved yet (only the saved one read, never made then).
const looking = new Map();             // the same key → the saved copy being read
const unsaved = new Set();             // the keys read with none saved (not read again to make them)
const savedAt = new Map();             // "src|w|h" → the level its saved copy is at (as read or saved here)
// A picture's copy: its size, level and key; false: none needed (`at`: for which box, noted in
// noneAt), null: can't tell (no box yet).
const noneAt = new Set();              // "src|box" where a picture was found to need no copy
function copyPlan(img, src, nw, nh, note = true) {
  if (!src || /^data:/.test(src) || /\.gif(\?|#|$)/i.test(src) || !nw || !nh) return false;
  const s = scaleFor(img, nw, nh), soft = smoothed(img, src);
  if (s === null) return null;
  // (already that size, or smaller -- nothing to gain making it bigger --: as it is; a media picture about that
  // size: a smoothed copy at its own size)
  if (!(s < 0.97 || (soft && s <= 1.03))) { if (note) { if (noneAt.size > MAX * 4) noneAt.clear(); noneAt.add(`${src}|${s.toFixed(4)}|${soft ? 1 : 0}`); } return false; }
  const k = s < 0.97 ? s : 1;
  const tw = Math.max(1, Math.round(nw * k)), th = Math.max(1, Math.round(nh * k));
  const lv = soft ? SMOOTH_PX : 0, base = `${src}|${tw}|${th}`;
  return { tw, th, soft, lv, base, key: `${base}|${lv}` };
}
// A picture put in again (its row made anew, going back to a section) whose copy is still here: given
// it at once, before it's drawn -- never hidden a moment, nor shown as it is (Instant Picture
// Loading) --; or one already found to need none at this size. Whether it was.
function fromMemory(t, src) {
  if (!t.complete || !t.naturalWidth) return false;
  const nw = t.naturalWidth, nh = t.naturalHeight;
  // (seen before needing none at this very box: as it is, at once)
  const s = scaleFor(t, nw, nh);
  if (s !== null && noneAt.has(`${src}|${s.toFixed(4)}|${smoothed(t, src) ? 1 : 0}`)) { t._psLoad = src; shown(t); return true; }
  // (noted only once it's laid out: not from here, as it's put in)
  const c = copyPlan(t, src, nw, nh, false);
  if (!c) return false;
  const u = made.get(c.key);
  if (typeof u !== "string") return false;
  t._psLoad = src;
  t.dataset.psFor = src; t.dataset.psLv = lvFor(t, src); t.dataset.psW = nw; t.dataset.psH = nh;
  t.srcset = u; shown(t);
  return true;
}
function copyOf(img, src, nw, nh, make = true) {
  const c = copyPlan(img, src, nw, nh);
  if (!c) return Promise.resolve(false);
  const { tw, th, soft, lv, base, key } = c;
  const lvN = Math.round(lv * 100), disk = smoothCopyUrl(src, tw, th, lvN, screenNow());
  let p = made.get(key);
  if (p) {
    // (a level gone back to whose copy is still here: saved again, in the place of the other level's)
    if (typeof p === "string" && disk && savedAt.has(base) && savedAt.get(base) !== lvN) {
      savedAt.set(base, lvN);
      fetch(p).then((r) => r.blob()).then((b) => fetch(disk, { method: "POST", body: b, headers: { "Content-Type": "image/png" } })).catch(() => {});
    }
    return Promise.resolve(p);
  }
  if (made.size > MAX) { for (const [k, v] of made) { if (typeof v === "string") URL.revokeObjectURL(v); made.delete(k); if (made.size <= MAX / 2) break; } }
  if (savedAt.size > MAX * 4) savedAt.clear();
  // (the saved one: read, as a picture of its own)
  let saved = make && unsaved.has(key) ? Promise.resolve(null) : looking.get(key);
  if (!saved) {
    saved = !disk ? Promise.resolve(null) : fetch(disk).then((r) => r.ok ? r.blob() : null).then((b) => b && b.size ? URL.createObjectURL(b) : null).catch(() => null);
    looking.set(key, saved);
    saved.then((u) => {
      looking.delete(key);
      if (u) savedAt.set(base, lvN);
      if (u && !made.has(key)) made.set(key, u); else if (!u && disk) { if (unsaved.size > MAX) unsaved.clear(); unsaved.add(key); }
    });
  }
  if (!make) return saved.then((u) => { const m = made.get(key); return typeof m === "string" ? m : (m || u || null); });
  p = saved.then((u) => u || makeCopy(src, tw, th, soft ? lv : 0).then((b) => {
    if (!b) return null;
    // (saved for the next time, in the place of the one before)
    if (disk) { unsaved.delete(key); savedAt.set(base, lvN); fetch(disk, { method: "POST", body: b, headers: { "Content-Type": "image/png" } }).catch(() => {}); }
    return URL.createObjectURL(b);
  }));
  made.set(key, p);
  p.then((u) => { if (u) made.set(key, u); else made.delete(key); });
  return p;
}
// The copy itself (its PNG), drawn from the picture: smaller to tw x th, smoothed by `soft` pixels.
function makeCopy(src, tw, th, soft) {
  // (read as a file: a picture from the app's file address can be drawn and saved, see avatarEdge)
  return fetch(src).then((r) => { if (!r.ok) throw new Error(String(r.status)); return r.blob(); })
    // (a moving picture -- a GIF -- stays as it is: a copy would stand still)
    .then((b) => { if (/gif/i.test(b.type)) throw new Error("animated"); return b; })
    .then((b) => createImageBitmap(b)).then((bm) => {
      const c = shrink(bm, tw, th); bm.close && bm.close();
      if (soft > 0) gauss(c, soft);
      return new Promise((res) => c.toBlob((b) => { c.width = c.height = 0; res(b || null); }, "image/png"));
    }).catch(() => null);
}

// Puts the picture's copy in (made now if needed; `make` false: only a copy made or saved already).
// Resolves false when, `make` false, there's none yet (the picture left as it is).
export function prescale(img, make = true) {
  const src = img.getAttribute("src"), lv = src ? lvFor(img, src) : "0";
  if (!src || (img.dataset.psFor === src && img.dataset.psLv === lv)) { shown(img); return Promise.resolve(true); }
  if (!img.complete || !img.naturalWidth) return Promise.resolve(true);
  // (the picture's own size, not its copy's: srcset's picture is the one loaded)
  const own = img.dataset.psFor === src && img.dataset.psW ? [+img.dataset.psW, +img.dataset.psH] : [img.naturalWidth, img.naturalHeight];
  return copyOf(img, src, own[0], own[1], make).then((u) => {
    if (!img.isConnected || img.getAttribute("src") !== src) return true;
    if (u === null && !make) return false;
    if (!u) {
      // (no copy at this level: the picture as it is)
      if (img.dataset.psFor === src) { delete img.dataset.psFor; img.removeAttribute("srcset"); }
      shown(img); return true;
    }
    img.dataset.psFor = src; img.dataset.psLv = lv; img.dataset.psW = own[0]; img.dataset.psH = own[1];
    // (decoded before it's put in: no blank moment)
    const pre = new Image(); pre.src = u;
    return pre.decode().catch(() => {}).then(() => { if (img.getAttribute("src") === src) img.srcset = u; shown(img); return true; });
  });
}
// (an Information screen's picture: kept hidden until its smoothed copy is in -- never the picture as it is first)
function shown(img) { if (img.classList.contains("ps-hold")) img.classList.remove("ps-hold"); }

// Whether a loaded picture is already at least as big as it's shown chosen (a bigger one would
// show nothing more).
export function bigEnough(img) {
  if (!img || !img.complete || !img.naturalWidth) return false;
  const s = scaleFor(img, img.naturalWidth, img.naturalHeight);
  return s !== null && s <= 1.03;
}

// Another picture put in a shown <img> with nothing else shown meanwhile: the new picture loaded,
// its copy at the chosen size made and decoded, then the two put in together -- the picture
// doesn't go blank, nor change a second time when its copy comes (a song's full cover swapped for
// its small copy and back, xmb.js _coverSwap). `still()`: whether it's still wanted.
export function swapPicture(img, url, still = () => true) {
  if (!img || !url) return;
  img._swapTo = url;
  const wanted = () => img._swapTo === url && img.isConnected && still();
  const pre = new Image(); pre.decoding = "async";
  const put = (u, nw, nh) => {
    if (!wanted()) return;
    if (u) { img.dataset.psFor = url; img.dataset.psLv = lvFor(img, url); img.dataset.psW = nw; img.dataset.psH = nh; img.srcset = u; }
    else { delete img.dataset.psFor; img.removeAttribute("srcset"); }
    img.src = url;
  };
  pre.onload = () => {
    if (!wanted()) return;
    const nw = pre.naturalWidth, nh = pre.naturalHeight;
    copyOf(img, url, nw, nh).then((u) => {
      const d = new Image(); d.src = u || url;
      d.decode().catch(() => {}).then(() => put(u, nw, nh));
    });
  };
  pre.onerror = () => { if (wanted()) put(null, 0, 0); };
  pre.src = url;
}

// The pictures waiting for their copy: the chosen row's / card's first, the others one by one
// when the page is idle (a copy is drawn on the page's own thread: never in a frame of a scroll).
const waiting = new Set();
let idleOn = false;
const chosenFirst = (t) => !!t.closest(".item.sel, .item.item-anchor");
function runIdle(dl) {
  idleOn = false;
  // (one chosen meanwhile: its own first)
  for (const t of waiting) if (t.isConnected && chosenFirst(t)) { waiting.delete(t); prescale(t); }
  for (const t of waiting) {
    if (dl && dl.timeRemaining && dl.timeRemaining() < 4 && !dl.didTimeout) break;
    waiting.delete(t);
    if (t.isConnected) prescale(t);
  }
  if (waiting.size) idleLater();
}
function idleLater() {
  if (idleOn) return; idleOn = true;
  if (window.requestIdleCallback) requestIdleCallback(runIdle, { timeout: 400 }); else setTimeout(runIdle, 50);
}
// every such picture, as it's loaded: hidden while its copy made or saved before is read (at most
// a second), then shown with it; with none yet, shown as it is and its copy made -- at once for the
// chosen row's / card's, when the page is idle for the others -- (an Information screen's: made at
// once, kept hidden until it's in). (A picture the page has already: there as it's put in, before its
// load is told -- drawn in between --, so hidden as it's put in, below.)
function hold(t) { t.classList.add("ps-hold"); clearTimeout(t._psHoldT); t._psHoldT = setTimeout(() => shown(t), 1000); }
const hasCopy = (t, src) => t.dataset.psFor === src && t.dataset.psLv === lvFor(t, src);
function loaded(t) {
  const src = t.getAttribute("src");
  // (its copy put in with it: swapPicture; already caught)
  if (!src || hasCopy(t, src) || t._psLoad === src) return;
  if (fromMemory(t, src)) return;
  t._psLoad = src;
  const panel = t.matches(PANEL_PICS);
  // (an Information screen's picture with nothing to smooth -- not a game icon, or Antialiasing at 0 --:
  // shown at once, its smaller copy put in when it's made; one to smooth: hidden until it's in)
  if (!panel || smoothed(t, src)) hold(t);
  // (after the row has taken the picture's shape: its frame's --ar, set as it loads; an Information
  // screen's picture: laid out)
  (panel ? requestAnimationFrame : (f) => setTimeout(f, 0))(() => {
    if (!t.isConnected || t.getAttribute("src") !== src) { shown(t); return; }
    if (panel) { prescale(t); return; }
    prescale(t, false).then((done) => {
      if (done) return;
      shown(t);
      if (chosenFirst(t)) prescale(t); else { waiting.add(t); idleLater(); }
    });
  });
}
document.addEventListener("load", (e) => {
  const t = e.target;
  if (t && t.tagName === "IMG" && t.matches(PRESCALED)) loaded(t);
}, true);
// (one that couldn't be loaded: not kept hidden)
document.addEventListener("error", (e) => {
  const t = e.target;
  if (t && t.tagName === "IMG" && t.classList.contains("ps-hold")) shown(t);
}, true);
// A picture put in or given a new src: loaded already, at once; otherwise hidden until it is (and
// its copy read) -- not drawn as it is in the moment before its load is told.
function added(t) {
  const src = t.getAttribute("src");
  if (!src || hasCopy(t, src) || t._psLoad === src || !t.matches(PRESCALED)) return;
  if (t.complete && t.naturalWidth) loaded(t); else if (!t.complete && (!t.matches(PANEL_PICS) || smoothed(t, src))) hold(t);
}
// a new src: the copy of the old picture goes; a picture put in (or a new src) the page has already: caught at once
new MutationObserver((recs) => {
  for (const r of recs) {
    const t = r.target;
    if (r.type === "childList") {
      for (const n of r.addedNodes) {
        if (n.nodeType !== 1) continue;
        if (n.tagName === "IMG") added(n);
        else if (n.firstElementChild) for (const i of n.querySelectorAll("img")) added(i);
      }
      continue;
    }
    if (t.dataset && t.dataset.psFor !== undefined && t.getAttribute("src") !== t.dataset.psFor) { delete t.dataset.psFor; delete t.dataset.psLv; delete t.dataset.psW; delete t.dataset.psH; t.removeAttribute("srcset"); }
    if (t.tagName === "IMG") added(t);
  }
}).observe(document.documentElement, { subtree: true, childList: true, attributes: true, attributeFilter: ["src"] });
// (the friend card's trophy picture, shown when a card is chosen: decoded from the start)
try { const t = new Image(); t.src = "./assets/icons/system/trophy_level.png"; t.decode().catch(() => {}); } catch (e) {}
