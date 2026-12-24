// Top-left background music box (Music Settings > Background Music Box Visibility, On by
// default): the info box's look mirrored -- open on the left, from the screen's edge -- with the
// song's cover, its name over "Artist / Album" (the Music Player's order), the Music Player's own
// Play / Pause / Previous / Next button for the music key just pressed (none when it shows by
// itself), and the song's time and length.
// It slides in (as the info box grows after logging in), stays 4 s once it's there, and slides
// back out; only when a music key is pressed (F7 / F8 / F9) or the song changes in any way (the
// next one starting after one ends, a new background music chosen in Select Background Music, the
// Background Music turned On). Everywhere the background music is heard -- over the menus, the
// Photo Viewer, the Internet Browser --; never where it isn't (the Music Player, the Video Player,
// a game), nor before or during the intro, nor before a user is entered. As long as its text
// needs, up to the middle of the screen; a longer name or artist line scrolls. In the Internet
// Browser (LibreWolf's page is a window of its own over the system): its compact form, left of the
// page and clear of it, the times stacked (styles.css body.browser-open #bgmbox).

import { esc, mpIcon } from "./ui-core.js";
import { warmPlayerIcons } from "./playericons.js";
import { call } from "./api.js";
import { scanMarquees } from "./marquee.js";

const SLIDE_MS = 550;   // (the info box's own: styles.css .ib-box's width transition)
const HOLD_MS = 4000;
// (what was done: the Music Player's own button for it)
const BTN = { play: "mp_play", pause: "mp_pause", prev: "mp_prev", next: "mp_next" };
// (where nothing of it may show: before and during the intro, before a user is entered, a game)
const BLOCK = ["booting", "intro-hold", "boot-loading", "no-user", "in-game"];
// (the players, which play their own and pause the background music)
const inPlayer = () => !!document.querySelector("#musicplayer.show, #mediaview.show .vp");

const fmt = (s) => {
  if (!isFinite(s) || s < 0) s = 0;
  const h = Math.floor(s / 3600), m = Math.floor((s % 3600) / 60), c = Math.floor(s % 60);
  return h ? `${h}:${String(m).padStart(2, "0")}:${String(c).padStart(2, "0")}` : `${m}:${String(c).padStart(2, "0")}`;
};

export class BgmBox {
  // audio: the AudioManager (its background music); opts.on(): the setting; opts.meta(url): the song's
  // { path, title, artist, album } (xmb-media.js _bgMeta), or null
  constructor(el, audio, opts = {}) {
    this.el = el; this.audio = audio; this.opts = opts;
    this.state = "hidden";   // hidden | in (sliding in) | shown (settled, its 4 s running) | out (sliding out)
    this._covers = new Map();
    this.el.innerHTML = `<div class="bgm-box">
      <span class="bgm-art"></span>
      <span class="bgm-tx"><span class="bgm-song" data-mq-hold="400"></span><span class="bgm-sub" data-mq-hold="400"></span></span>
      <span class="bgm-tm"><span class="mp2-btn bgm-btn"><img class="mpi" alt=""></span><span class="bgm-tc"><span class="bgm-cur"></span><span class="bgm-sl">/</span><span class="bgm-tot"></span></span></span>
    </div>`;
    this.$ = {
      art: el.querySelector(".bgm-art"), song: el.querySelector(".bgm-song"), sub: el.querySelector(".bgm-sub"),
      btn: el.querySelector(".bgm-btn .mpi"), cur: el.querySelector(".bgm-cur"), tot: el.querySelector(".bgm-tot"),
      box: el.querySelector(".bgm-box"),
    };
    // (its width set for the room the window has now, after the window changes size)
    window.addEventListener("resize", () => this._fit(false));
    audio.onBg = (kind) => this.note(kind);
    // (the buttons' pictures ready beforehand, in the Icon Style in use: playericons.js)
    warmPlayerIcons(() => Object.values(BTN).map((n) => mpIcon(n)));
  }
  _blocked() {
    const b = document.body.classList;
    return BLOCK.some((c) => b.contains(c)) || inPlayer() || document.hidden;
  }
  // kind: "song" (a song started), or a music key's "play" / "pause" / "prev" / "next"
  note(kind) {
    if (this.opts.on && !this.opts.on()) return;
    // (a key pressed with the song's change in the same moment: the key's button shown)
    if (kind !== "song" || !this._kind) this._kind = kind;
    if (this._raf) return;
    this._raf = requestAnimationFrame(() => { this._raf = 0; const k = this._kind; this._kind = null; this._show(k); });
  }
  _show(kind) {
    const a = this.audio.bg;
    if (!a || this._blocked()) return;
    // (a song changing under a game's own music, or the Music Player's: not the one heard)
    if (kind === "song" && (this.audio.preview || this.audio._inGame)) return;
    const url = a.getAttribute("src") || this.audio.bgUrl || "";
    const m = (this.opts.meta && this.opts.meta(url)) || null;
    const path = m?.path || decodeURIComponent(url.split("?")[0]);
    const name = m?.title || (m?.name || path.split(/[\\/]/).pop() || "").replace(/\.[^.]+$/, "");
    const sub = (m?.artist || "") + (m?.album ? ` / ${m.album}` : "");
    this._set(this.$.song, name);
    this._set(this.$.sub, sub);
    this.$.sub.style.display = sub ? "" : "none";
    // (the Music Player's button for the music key pressed; shown by itself -- a song changing on its
    // own, the background music chosen or turned On --: no button. A song changing while it's there
    // for a key -- Next / Previous's song that couldn't start, the one after it taken --: that key's
    // button kept, until it goes away)
    if (kind === "song" && this._keyKind && (this.state === "in" || this.state === "shown")) kind = this._keyKind;
    const keyed = kind !== "song";
    this._keyKind = keyed ? kind : null;
    this.$.btn.parentElement.style.display = keyed ? "" : "none";
    // (the picture it was given last, its own record: the Icon Style redraws it in place, playericons.js)
    if (keyed) { const src = mpIcon(BTN[kind] || "mp_play"); if (this._btnSrc !== src) { this._btnSrc = src; this.$.btn.setAttribute("src", src); } }
    this._art(path);
    this._tick(false);
    // (its new length: its right edge slides there while it's on the screen; hidden, at once)
    this._fit(this.state !== "hidden");
    // in: slid in (from wherever it was), its 4 s from when it's there; already there: 4 s again
    clearTimeout(this._holdT); clearTimeout(this._slideT);
    if (this.state === "shown") { this._holdT = setTimeout(() => this._hide(), HOLD_MS); }
    else {
      this.state = "in";
      this.el.classList.add("on");
      this._slideT = setTimeout(() => { this.state = "shown"; this._holdT = setTimeout(() => this._hide(), HOLD_MS); }, SLIDE_MS);
    }
    clearInterval(this._tickT); this._tickT = setInterval(() => this._tick(), 250);
    // (a name too long for its room: it scrolls, starting a moment after the box is there)
    requestAnimationFrame(() => { try { scanMarquees(this.el); } catch (e) {} });
  }
  _set(el, text) {
    if (el.textContent === text) return false;
    el.textContent = text;
    return true;
  }
  // The box's length (it's as long as its song, artist and times need, up to half the screen): when
  // it changes -- another song, the song's details or its length arriving, the button shown or not
  // --, its right edge slides to it, as the info box grows after entering a user (the same time and
  // easing: styles.css .bgm-box). Its width held in pixels between changes, so it can slide (an
  // auto width can't); measured again with the window's size. In the Internet Browser: its compact
  // form's own fixed width.
  _fit(animate) {
    const box = this.$.box; if (!box) return;
    if (document.body.classList.contains("browser-open")) { box.style.transition = "none"; box.style.width = ""; void box.offsetWidth; box.style.transition = ""; return; }
    const w0 = box.getBoundingClientRect().width;
    box.style.transition = "none"; box.style.width = "";
    const w1 = box.getBoundingClientRect().width;
    if (!animate || !w0 || Math.abs(w1 - w0) < 0.5) { box.style.width = `${w1}px`; void box.offsetWidth; box.style.transition = ""; return; }
    box.style.width = `${w0}px`; void box.offsetWidth;
    box.style.transition = ""; box.style.width = `${w1}px`;
    // (a name that needs scrolling only once it's at its length: measured then)
    clearTimeout(this._mqT);
    this._mqT = setTimeout(() => { try { scanMarquees(this.el); } catch (e) {} }, SLIDE_MS + 30);
  }
  _hide() {
    this.state = "out"; this._keyKind = null;
    this.el.classList.remove("on");
    clearTimeout(this._slideT);
    this._slideT = setTimeout(() => { if (this.state === "out") { this.state = "hidden"; clearInterval(this._tickT); } }, SLIDE_MS);
  }
  // (as the Music Player's: the song's own cover, or the music icon)
  _art(path) {
    if (this._artFor === path) return;
    this._artFor = path;
    const put = (u) => {
      if (this._artFor !== path) return;
      this.$.art.innerHTML = u ? `<img class="bgm-cover" src="${esc(u)}" alt="">`
        : `<span class="sysicon" style="-webkit-mask-image:url('./assets/icons/theme/icon_music_default.png');mask-image:url('./assets/icons/theme/icon_music_default.png')"></span>`;
    };
    if (this._covers.has(path)) { put(this._covers.get(path)); return; }
    put(null);
    call("music_cover", { path }).then((u) => { this._covers.set(path, u || null); put(u || null); }).catch(() => this._covers.set(path, null));
  }
  // fit: its length measured again when the times' length changed (the song's length arriving, a
  // minute's digit more) -- _show measures it itself
  _tick(fit = true) {
    const a = this.audio.bg; if (!a) return;
    const d = a.duration;
    const c0 = this.$.cur.textContent.length;
    this._set(this.$.cur, fmt(a.currentTime));
    const known = isFinite(d) && d > 0;
    const t = this._set(this.$.tot, known ? fmt(d) : "");
    const n = this.el.classList.contains("bgm-nolen") !== !known;
    this.el.classList.toggle("bgm-nolen", !known);
    if (fit && (t || n || this.$.cur.textContent.length !== c0)) this._fit(this.state !== "hidden");
  }
  // The song's details arrived after it started (xmb-media.js): shown, when the box is.
  refresh() { if (this.state === "in" || this.state === "shown") { const k = this.state; this._showText(); this.state = k; } }
  _showText() {
    const a = this.audio.bg; if (!a) return;
    const url = a.getAttribute("src") || this.audio.bgUrl || "";
    const m = (this.opts.meta && this.opts.meta(url)) || null;
    if (!m) return;
    this._set(this.$.song, m.title || (m.name || "").replace(/\.[^.]+$/, ""));
    const sub = (m.artist || "") + (m.album ? ` / ${m.album}` : "");
    this._set(this.$.sub, sub); this.$.sub.style.display = sub ? "" : "none";
    this._art(m.path);
    this._fit(this.state !== "hidden");
  }
  // the setting turned off, or something that hides it: gone at once
  hideNow() { clearTimeout(this._holdT); clearTimeout(this._slideT); clearInterval(this._tickT); this.state = "hidden"; this._keyKind = null; this.el.classList.remove("on"); }
}
