// Loads the bundled XMB sounds and plays them by role. Short nav ticks are
// pooled so rapid cursor movement doesn't cut itself off.
//
// Two independent music channels:
//   • bg     : the user's chosen background song; persists across navigation
//   • preview: a focused game's looping music; ducks the bg while it plays
// A master volume (0..1) scales everything.

import { MediaPool } from "./mediapool.js";
import { stepMark, logLine } from "./api.js";

export class AudioManager {
  constructor(manifest) {
    // (the background music's songs next to the one playing, loaded beforehand: _nearSongs)
    this._pool = new MediaPool(() => new Audio(), 3);
    this.enabled = true;
    this.musicEnabled = true;
    this.playInBackground = true;   // keep audio playing when app loses focus
    this.master = 1;                // 0..1 app-wide "System Volume" (on top of the two below)
    this.bufVol = 0.15;             // 0..1 "Buffering Sound Volume" (Sound Settings; 15 % by default)
    this.musicVol = 1;              // 0..1 "Music Volume"
    this.sfxVol = 1;                // 0..1 "Sound Effects Volume"
    this.sounds = {};
    this.bg = null; this.bgUrl = null; this.bgVol = 0.4;
    this.preview = null;

    // Sound effects play through Web Audio: each file is fetched and decoded
    // once, then every play is an instant, nearly free buffer source (HTML
    // audio elements start late on slow machines, and a pool of them per
    // sound cost dozens of loads at start). The intro's sound is decoded
    // first; the rest follow one by one.
    this.files = manifest.sounds || {};
    this.buffers = {};
    this._loading = {};
    try { this.ctx = new (window.AudioContext || window.webkitAudioContext)({ latencyHint: "interactive" }); } catch (e) { this.ctx = null; }
    this._keepAlive(true);
    // the startup sound first, then the cursor / enter / back sounds the
    // first menu needs at once, then the rest
    const first = (r) => (/boot/.test(r) ? 0 : /cursor|enter|back|ok/.test(r) ? 1 : 2);
    const order = Object.keys(this.files).sort((a, b) => first(a) - first(b));
    (async () => { for (const role of order) { try { await this.load(role); } catch (e) {} } })();
  }
  // Keeps the sound output open: Chromium switches a Web Audio output that
  // has only been silent for a few seconds to a "silent" sink, and switching
  // back when the next sound plays costs a moment (on slow computers a long
  // one), so sound effects came late every so often. An inaudible constant
  // (-120 dB) keeps the output open; stopped while a game runs.
  _keepAlive(on) {
    if (!this.ctx) return;
    if (on && !this._alive) {
      try {
        const src = this.ctx.createConstantSource ? this.ctx.createConstantSource() : null;
        if (!src) return;
        src.offset.value = 0.000001;
        src.connect(this.ctx.destination); src.start();
        this._alive = src;
      } catch (e) {}
    } else if (!on && this._alive) {
      try { this._alive.stop(); this._alive.disconnect(); } catch (e) {}
      this._alive = null;
    }
  }
  // decode one sound (once); resolves when it can be played
  load(role) {
    if (this.buffers[role]) return Promise.resolve(this.buffers[role]);
    if (this._loading[role]) return this._loading[role];
    const file = this.files[role];
    if (!file || !this.ctx) return Promise.resolve(null);
    // (roles sharing one file decode it once)
    const url = /^(\.\/|https?:|blob:|data:|asset:)/.test(file) ? file : `./assets/sounds/${file}`;
    const dec = (this._decoded ||= {});
    dec[url] ||= fetch(url).then((r) => r.arrayBuffer())
      .then((b) => this._decode(b));
    const mine = this._loading[role] = dec[url]
      .then((buf) => (this._loading[role] === mine ? (this.buffers[role] = buf) : this.load(role)))
      .catch(() => {
        // (a replacement that can't be read: the system's own sound instead)
        if (this._loading[role] !== mine) return this.load(role);
        if (this._orig && this._orig[role] && this.files[role] !== this._orig[role]) { this.setFile(role, null); return this.load(role); }
        return null;
      });
    return mine;
  }
  // Another file for one of the system's sounds (null: its own again). Used
  // for the startup sound of a Sound Effects pack / Custom Theme.
  setFile(role, url) {
    (this._orig ||= { ...this.files });
    const file = url || this._orig[role];
    if (!file || this.files[role] === file) return;
    this.files[role] = file;
    delete this.buffers[role]; delete this._loading[role];
  }
  // (decodeAudioData also returns a promise: a file that can't be decoded is caught here, not left unhandled)
  _decode(b) { return new Promise((res, rej) => { const q = this.ctx.decodeAudioData(b, res, rej); if (q && q.catch) q.catch(() => {}); }); }
  // the intro waits for its sound (up to `ms`), so picture and sound start together
  ready(role, ms = 2500) { return Promise.race([this.load(role), new Promise((r) => setTimeout(r, ms))]); }

  // The music channels are scaled by Music Volume x System Volume; sound effects
  // by Sound Effects Volume x System Volume. System Volume sits on top of both.
  _applyChannelVolumes() {
    if (this.bg) this.bg.volume = this.bgVol * this.musicVol * this.master;
    if (this.preview) this.preview.volume = this.previewVol * this.musicVol * this.master;
  }
  setMasterVolume(v) { this.master = Math.max(0, Math.min(1, v)); this._applyChannelVolumes(); this._bufLevel && this._bufLevel(0.1); }
  setMusicVolume(v) { this.musicVol = Math.max(0, Math.min(1, v)); this._applyChannelVolumes(); }
  // Sound effects get double headroom: the setting (0..1) maps to a 0..2 gain so
  // the default (100%) plays effects twice as loud as before. The per-sound
  // volume is still clamped to 1.0 at playback so nothing distorts.
  setSfxVolume(v) { this.sfxVol = Math.max(0, Math.min(2, v * 2)); }

  // A PS3 theme's sound effects (its Sounds option): role → file URL, or null
  // for the system's own. Roles a theme has no sound for keep the system's.
  setThemeSounds(map) {
    const key = JSON.stringify(map || null);
    if (key === this._themeKey) return;
    this._themeKey = key; this.themeBuffers = {};
    if (!map || !this.ctx) return;
    const want = this.themeBuffers;
    for (const [role, url] of Object.entries(map)) {
      fetch(url).then((r) => r.arrayBuffer()).then((b) => this._decode(b))
        .then((buf) => { if (this.themeBuffers === want) want[role] = buf; }).catch(() => {});
    }
  }

  play(role, volume = 0.6) {
    if (!this.enabled || this._inGame || this.hold) return;
    const vol = Math.max(0, Math.min(1, volume * this.sfxVol * this.master));
    // a theme's sound first; "ok" (a dialog accepted) is the Cross sound
    // without one, and "options" (an option menu opening) is silent
    const buf = (this.themeBuffers || {})[role] || this.buffers[role] || (role === "ok" ? this.buffers.enter : null);
    if (role === "options" && !buf) return;
    if (buf && this.ctx) {
      try {
        if (this.ctx.state === "suspended") this.ctx.resume().catch(() => {});
        const src = this.ctx.createBufferSource(), g = this.ctx.createGain();
        src.buffer = buf; g.gain.value = vol;
        src.connect(g).connect(this.ctx.destination);
        src.start();
        // (a handle: fadeOut(s) lowers it to nothing quickly, e.g. a skipped intro)
        const ctx = this.ctx;
        return { fadeOut: (sec = 0.6) => { try { const n = ctx.currentTime; g.gain.cancelScheduledValues(n); g.gain.setValueAtTime(g.gain.value, n);
          g.gain.linearRampToValueAtTime(0.0001, n + sec); src.stop(n + sec + 0.05); } catch (e) {} } };
      } catch (_) {}
      return;
    }
    // not decoded yet (only in the first moments): skip it rather than play late
    if (this.files[role]) this.load(role);
  }

  // ---- Console Startup Sound / Buffering Sound (System Settings) ----
  // the console startup sound, decoded once (both use it)
  _consoleBuf() {
    if (!this.ctx) return Promise.resolve(null);
    return (this._consoleP ||= fetch("./assets/sounds/console_startup.ogg").then((r) => r.arrayBuffer())
      .then((b) => this._decode(b)).catch(() => null));
  }
  // Console Startup Sound: plays from its start (and, should the black screen
  // last that long, on through the same 5 s - 20 s loop the Buffering Sound
  // uses); returns a handle to halve it (when the intro starts) and to end it.
  // With the Buffering Sound on it doesn't end: it settles at the Buffering
  // Sound's volume and simply carries on as that loop (one unbroken sound).
  async startupSound(volume = 0.85) {
    this._startupCancelled = false;
    const buf = await this._consoleBuf();
    // (given up on before it could start: a slow first load mustn't start it
    // late, where nothing would ever lower or end it)
    if (!buf || !this.ctx || this._startupCancelled) return null;
    try {
      if (this.ctx.state === "suspended") await this.ctx.resume().catch(() => {});
      const src = this.ctx.createBufferSource(), g = this.ctx.createGain();
      const base = Math.max(0, Math.min(1, volume * this.sfxVol * this.master));
      src.buffer = buf; g.gain.value = base;
      src.loop = true; src.loopStart = 5; src.loopEnd = Math.min(20, buf.duration);
      src.connect(g).connect(this.ctx.destination);
      const t0 = this.ctx.currentTime; src.start();
      const ctx = this.ctx, self = this;
      // the level it's heading for (and when it gets there): a later change starts
      // from there instead of cancelling a drop that's still under way
      let level = base, levelAt = 0;
      const h = {
        elapsed: () => ctx.currentTime - t0,
        // down to the Buffering Sound Volume (its slider, 15 % by default, whether
        // that sound is on or not), smoothly, as the intro starts
        half: () => {
          const n = ctx.currentTime; level = Math.max(0.0001, (self.bufVol ?? 0.15) * self.master); levelAt = n + 0.4;
          g.gain.cancelScheduledValues(n); g.gain.setValueAtTime(g.gain.value, n); g.gain.linearRampToValueAtTime(level, levelAt);
        },
        // the end, `inSec` s from now (over the last `fade` s): silent, or with
        // the Buffering Sound on, down to its 15 % and on as its loop
        fadeOutIn: (inSec, fade = 3) => {
          if (self._startup !== h) return;
          self._startup = null;
          const n = ctx.currentTime, end = n + Math.max(0.05, inSec);
          const keep = self._bufOn && !self._bufSrc;
          const to = keep ? Math.max(0.0001, self.bufVol * self.master) : 0.0001;
          g.gain.cancelScheduledValues(n); g.gain.setValueAtTime(g.gain.value, n);
          // (finish the drop to 15 % first, if it's still going on)
          const at = Math.min(Math.max(levelAt, n), end);
          if (at > n) g.gain.linearRampToValueAtTime(level, at);
          const from = Math.max(at, end - fade);
          g.gain.setValueAtTime(at > n ? level : g.gain.value, from); g.gain.linearRampToValueAtTime(to, end);
          if (keep) self._bufSrc = { src, g };
          else try { src.stop(end + 0.05); } catch (e) {}
        },
      };
      this._startup = h;
      if (this._startupCancelled) { h.fadeOutIn(0.3, 0.3); return null; }
      return h;
    } catch (e) { return null; }
  }
  // the startup sound isn't wanted any more (it took too long to load)
  cancelStartup() {
    this._startupCancelled = true;
    if (this._startup) this._startup.fadeOutIn(0.3, 0.3);
  }
  // Buffering Sound: 5 s - 20 s of the startup sound, looping for as long as
  // it's on, at 15 % of full volume (the System Volume scales it); silent
  // while a game runs (and in the background with Play Audio in Background off)
  async setBuffering(on) {
    this._bufOn = !!on;
    if (!on) {
      if (this._bufSrc) { const { src, g } = this._bufSrc; this._bufSrc = null; const n = this.ctx.currentTime;
        g.gain.cancelScheduledValues(n); g.gain.setValueAtTime(g.gain.value, n); g.gain.linearRampToValueAtTime(0.0001, n + 0.6);
        try { src.stop(n + 0.65); } catch (e) {} }
      return;
    }
    if (this._bufSrc || this._startup) return;   // (the startup sound becomes the loop)
    const buf = await this._consoleBuf();
    if (!buf || !this._bufOn || this._bufSrc || this._startup) return;
    try {
      const src = this.ctx.createBufferSource(), g = this.ctx.createGain();
      src.buffer = buf; src.loop = true; src.loopStart = 5; src.loopEnd = Math.min(20, buf.duration);
      g.gain.value = 0.0001; src.connect(g).connect(this.ctx.destination);
      src.start(0, 5);
      this._bufSrc = { src, g };
      this._bufLevel(1.5);
    } catch (e) {}
  }
  setBufferingVolume(v) { this.bufVol = Math.max(0, Math.min(1, v)); this._bufLevel(0.1); }
  // the loop's level now (15 % x System Volume; 0 in a game / the background)
  _bufLevel(ramp = 0.4) {
    if (!this._bufSrc || !this.ctx) return;
    const want = this._inGame || this._bufMuted ? 0.0001 : Math.max(0.0001, this.bufVol * this.master);
    const g = this._bufSrc.g.gain, n = this.ctx.currentTime;
    g.cancelScheduledValues(n); g.setValueAtTime(g.value, n); g.linearRampToValueAtTime(want, n + ramp);
  }

  // ---- background music (persistent) ----
  /** Start/replace the background song. No-op if that same song is already
   *  playing, so it survives cursor navigation without restarting. */
  // While the first menu is made behind the black startup screen, sounds and
  // music wait (hold); release() starts the music that was asked for meanwhile
  release() {
    this.hold = false;
    const f = this._pendingMusic; this._pendingMusic = null; if (f) f();
  }
  setMusic(url, volume = 0.4) {
    if (this.hold) { this._pendingMusic = () => this.setMusic(url, volume); return; }
    this.bgVol = volume;
    if (url && this.bgUrl === url && this.bg && !this.bg.paused) return;
    this.stopMusic();
    if (!url || !this.musicEnabled) return;
    this.bgUrl = url;
    const a = new Audio(url);
    a.loop = true; a.volume = volume * this.musicVol * this.master;
    // (a game's own music is playing: this waits until it stops, see stopPreview)
    if (!this.preview) a.play().catch(() => {});
    this.bg = a;
    this._bgNote("song");
  }
  // (the background music box: a song started, a music key pressed -- bgmbox.js --)
  _bgNote(kind) { try { this.onBg && this.onBg(kind); } catch (e) {} }
  // The music keys (F7 / F8 / F9) on the background music: "playpause" pauses it, or continues
  // it where it was; "prev" goes back to the song's start, or (in its first 3 seconds) to the
  // song before, as the Music Player's Previous; "next" the next song (one song alone: from its
  // start). A song paused this way stays paused (a game or the app in the background and back
  // don't start it again) until it's continued, or another song is chosen.
  bgControl(id) {
    const r = this._bgControl(id);
    // (the background music box: the Music Player's button for what was done)
    if (this.bg) this._bgNote(id === "playpause" ? (this.bg.paused ? "pause" : "play") : id);
    // (what it started: done once it's playing -- or it can't, or a while has gone by --, so the
    // menus can show the clock meanwhile; a song on a drive that has to wake up takes seconds)
    const a = this.bg;
    if (!r || !a || a.paused || this.preview || this._inGame) return null;
    if (a.readyState >= 3) return null;
    return new Promise((res) => {
      const done = () => { clearTimeout(t); for (const e of ["playing", "error", "pause", "ended"]) a.removeEventListener(e, done); res(); };
      const t = setTimeout(done, 15000);
      for (const e of ["playing", "error", "pause", "ended"]) a.addEventListener(e, done);
    });
  }
  _bgControl(id) {
    const a = this.bg;
    if (!a) return false;
    if (id === "playpause") {
      if (a.paused) { this._bgUserPaused = false; if (!this.preview && !this._inGame) a.play().catch(() => {}); return true; }
      this._bgUserPaused = true; a.pause();
      return false;
    }
    const q = this._queue && this._queue.length ? this._queue : null;
    this._bgUserPaused = false;
    if (id === "prev" && (!q || a.currentTime > 3)) { a.currentTime = 0; if (a.paused && !this.preview) a.play().catch(() => {}); return true; }
    if (!q) { a.currentTime = 0; if (a.paused && !this.preview) a.play().catch(() => {}); return true; }
    // (the song left is kept, loaded, for going back to it: see _nearSongs)
    if (id === "next") { this._leave(a); this._advanceQueue(); return true; }
    // (the song before: in the queue's order, round to its end; one that can't play skipped going
    // back too, never forward again to the one Previous was pressed on)
    this._leave(a); this._qi = (this._qi - 1 + q.length) % q.length; this._playQueueTrack(0, -1);
    return true;
  }
  stopMusic() {
    if (this.hold) this._pendingMusic = null;
    this._bgUserPaused = false;
    if (this.bg) { this._release(this.bg); this.bg = null; }
    this.bgUrl = null; this._queue = null; this._nextOrder = null;
    clearTimeout(this._nearT); this._pool.clear();
  }
  // the queue's song that was playing, left for another: kept loaded (from its start) for going
  // back to it with Previous, while it's still next to the one playing (_nearSongs)
  _leave(a) {
    const u = a && a.getAttribute("src");
    if (a && u && this._queue && this._queue.includes(u)) this._pool.put(u, a); else this._release(a);
  }
  // the songs next to the one playing (the next one, and the one before), loaded beforehand a
  // moment after it starts, so the next one -- at its end, or with Next / Previous -- starts at
  // once, with no wait between them (mediapool.js)
  _nearSongs() {
    const q = this._queue; if (!q || q.length < 2) { this._pool.clear(); return; }
    const n = q.length, i = this._qi;
    let next = q[(i + 1) % n];
    // (the last of a shuffled round: the next round's order, chosen now, so its first is known)
    if (i + 1 >= n && this._shuffleQ) {
      if (!this._nextOrder) {
        const last = q[n - 1], o = this._shuffled(q);
        if (o.length > 1 && o[0] === last) [o[0], o[1]] = [o[1], o[0]];
        this._nextOrder = o;
      }
      next = this._nextOrder[0];
    }
    const near = [next, q[(i - 1 + n) % n]];
    this._pool.want(near);
    stepMark("background music: next songs loading beforehand");
    // (one of them in a format the webview can't play -- WMA, ATRAC, DSD --, already decoded before:
    // its WAV looked for, never decoded here, and loaded beforehand in its place)
    if (this.wavFor) for (const u of near) {
      const w = /xmb_decode_[0-9a-f]+\.wav/i.test(u || "") ? null : this.wavFor(u);
      if (w) w.then((to) => { if (to && to !== u && this.remapQueue((x) => (x === u ? to : x))) logLine("info", "Background music: a song coming up found already decoded: loaded beforehand from its WAV."); }).catch(() => {});
    }
  }
  // A song left for another (a music key, a new list, the next game's own music): paused, its
  // file let go of too. Only paused, it went on being read in the background (preload "auto")
  // while the next one loaded, each skipped song one more file read at once -- what made the
  // menus slow to answer after pressing the music keys (a song that ended has nothing left to read)
  _release(a) {
    try { a.pause(); a.removeAttribute("src"); a.load(); } catch (e) {}
  }
  // Play a list of songs as the background music, advancing on end and looping.
  // With shuffle, the order is randomised and reshuffled each time through.
  setBgQueue(urls, { shuffle = false, volume = 0.4 } = {}) {
    if (this.hold) { this._pendingMusic = () => this.setBgQueue(urls, { shuffle, volume }); return; }
    this.bgVol = volume;
    this.stopMusic();
    if (!urls || !urls.length || !this.musicEnabled) return;
    this._shuffleQ = !!shuffle;
    this._queue = shuffle ? this._shuffled(urls) : urls.slice();
    this._qi = 0;
    this._playQueueTrack();
  }
  // The background music's songs played from other addresses from now on (a song's decoded WAV
  // in place of its file: Preload All Songs, the WAVs found on disk, one decoded now): the queue,
  // and the next round's order, changed in place -- the song playing goes on, nothing reshuffled.
  remapQueue(fn) {
    if (!this._queue) return 0;
    let n = 0;
    const m = (arr) => arr && arr.map((u) => { const v = fn(u) || u; if (v !== u) n++; return v; });
    this._queue = m(this._queue);
    if (this._nextOrder) this._nextOrder = m(this._nextOrder);
    // (the ones loaded beforehand: from their new addresses)
    if (n && this.bg) { clearTimeout(this._nearT); this._nearT = setTimeout(() => this._nearSongs(), 200); }
    return n;
  }
  _shuffled(a) { a = a.slice(); for (let i = a.length - 1; i > 0; i--) { const j = Math.floor(Math.random() * (i + 1)); [a[i], a[j]] = [a[j], a[i]]; } return a; }
  // advance to the next queue track and loop back to the start at the end. `skips`
  // guards against a whole queue of unplayable files spinning forever.
  _advanceQueue(skips = 0) {
    if (!this._queue || !this._queue.length) return;
    this._qi++;
    if (this._qi >= this._queue.length) {
      this._qi = 0;
      if (this._shuffleQ) {
        // a fresh order, but never starting with the song that just played
        const last = this._queue[this._queue.length - 1];
        if (this._nextOrder) { this._queue = this._nextOrder; this._nextOrder = null; }
        else {
          this._queue = this._shuffled(this._queue);
          if (this._queue.length > 1 && this._queue[0] === last) [this._queue[0], this._queue[1]] = [this._queue[1], this._queue[0]];
        }
      }
    }
    this._playQueueTrack(skips);
  }
  // dir: the way the queue was gone through to it (-1: Previous), the way a song that can't play is
  // skipped (before it starts)
  _playQueueTrack(skips = 0, dir = 1) {
    if (!this._queue || !this._queue.length || !this.musicEnabled || this._inGame) return;
    if (skips > this._queue.length) return; // every track failed: give up quietly
    const url = this._queue[this._qi];
    // (loaded beforehand, when it was next to the one playing: it starts at once)
    const a = this._pool.take(url) || new Audio(url); a.volume = this.bgVol * this.musicVol * this.master; a.preload = "auto";
    // (the ones next to it loaded a moment after it starts, not while it's still loading)
    clearTimeout(this._nearT);
    this._nearT = setTimeout(() => { if (this.bg === a) this._nearSongs(); }, 1500);
    // (an element played again -- kept loaded, then chosen again -- answers only for this time)
    let done = false, started = false; const tok = a._qtok = {};
    const file = () => { try { return decodeURIComponent(String(url).split("?")[0]).split(/[\\/]/).pop(); } catch (e) { return String(url); } };
    let retried = false, retrying = false;
    const next = (failed, why) => {
      if (done || this.bg !== a || a._qtok !== tok) return;
      // (its WAV being looked for: the other signs of the same failure -- the element's error, its
      // play() refused -- wait for it, not skipping it meanwhile)
      if (retrying) return;
      // (a song in a format the webview can't play -- WMA, ATRAC, DSD --: its WAV, already decoded or
      // decoded now within 2 seconds, played in its place; not done by then, its decoding is stopped,
      // what it had made deleted, and it's skipped -- decoded only when asked for: Preload All
      // Songs, or played in the Music Player)
      if (failed && !retried && !started && this.decodeFor) {
        const dec = this.decodeFor(url, 2000);
        if (dec) {
          retried = true; retrying = true;
          Promise.race([dec.catch(() => null), new Promise((r) => setTimeout(() => r(null), 2500))]).then((u) => {
            retrying = false;
            if (done || this.bg !== a || a._qtok !== tok) return;
            if (!u) { next(true, `${why}; not decoded yet, and not within 2 seconds: Preload All Songs, or play it in the Music Player`); return; }
            this.remapQueue((x) => (x === url ? u : x));
            logLine("info", `Background music: "${file()}" played from its decoded WAV (the webview can't play its own format).`);
            try { a.src = u; a.load(); } catch (e) {}
            if (!this.preview && !this._inGame && !this._bgUserPaused) a.play().catch(() => {});
          });
          return;
        }
      }
      done = true;
      if (failed) logLine("warn", `Background music: "${file()}" skipped, it couldn't be played (${why}); ${dir < 0 && !started ? "the song before it" : "the next song"} instead (${this._queue.length} in the list).`);
      // (one that ended: kept for going back to it; one that couldn't play: let go of)
      if (failed) this._release(a); else this._leave(a);
      // (one that couldn't play, reached with Previous: the song before it, not the one after --
      // which went straight back to the song Previous was pressed on, from its start)
      if (failed && dir < 0 && !started) { this._qi = (this._qi - 1 + this._queue.length) % this._queue.length; this._playQueueTrack(skips + 1, -1); return; }
      this._advanceQueue(failed ? skips + 1 : 0);
    };
    // advance on normal end, and SKIP on any load/decode error or a stall so one
    // bad file can't freeze the whole queue (the T10 "stops after a few songs").
    const ERR = { 1: "its reading was stopped", 2: "a read error", 3: "it couldn't be decoded", 4: "its format isn't supported or the file wasn't found" };
    a.addEventListener("playing", () => { if (a._qtok === tok) started = true; });
    a.addEventListener("ended", () => next(false));
    // (an error of the file it was given before its WAV, arriving late: the element no longer has one)
    a.addEventListener("error", () => { if (retried && !a.error) return; next(true, ERR[a.error?.code] || "an error"); });
    a.addEventListener("stalled", () => { if (!done && a.networkState === a.NETWORK_NO_SOURCE) next(true, "no playable file"); });
    this.bg = a; this.bgUrl = "__queue__";
    this._bgNote("song");
    // a game's own music is playing (the song before just ended as it
    // started): the next song waits until it stops, never on top of it
    if (this.preview) return;
    // (only a song that can't be played is skipped: its start stopped by a pause -- the window left
    // with Play Audio in Background off, a game's music, a player opened, the music paused --
    // made play() fail too, and a song that could play was skipped, the queue going on without
    // it; it plays when the music continues. A file that can't be played also fires "error")
    a.play().catch((e) => {
      const n = e && e.name;
      if (n === "NotSupportedError") next(true, "its format isn't supported");
      else if (n !== "AbortError") logLine("info", `Background music: "${file()}" didn't start (${n || e}); not skipped.`);
    });
  }
  // "Play Audio in Background" = Off: pause the bg/preview channels when the app
  // loses focus, and resume them when it returns.
  suspendForBackground() {
    if (this.playInBackground) return;
    this._bufMuted = true; this._bufLevel();
    this._bgSuspend = [];
    for (const a of [this.bg, this.preview]) if (a && !a.paused) { a.pause(); this._bgSuspend.push(a); }
  }
  resumeFromBackground() {
    if (this._inGame) return;          // a game is running: silent until the user is back
    this._bufMuted = false; this._bufLevel();
    for (const a of this._bgSuspend || []) a.play().catch(() => {});
    this._bgSuspend = [];
  }
  // A game was started: every sound stops (whatever Play Audio in Background
  // says) until the user comes back to the app.
  enterGame() {
    this._inGame = true; this._bufLevel(); this._keepAlive(false);
    this._gameSuspend = [];
    for (const a of [this.bg, this.preview]) if (a && !a.paused) { a.pause(); this._gameSuspend.push(a); }
  }
  leaveGame() {
    this._inGame = false; this._bufLevel(); this._keepAlive(true);
    if (this.ctx && this.ctx.state === "suspended") this.ctx.resume().catch(() => {});
    for (const a of this._gameSuspend || []) a.play().catch(() => {});
    this._gameSuspend = [];
  }
  // Pause the background song but KEEP its position, so it resumes where it left
  // off (used while a video/music-player track plays). Resume restarts playback
  // from the same spot.
  pauseBg() {
    if (this.bg && !this.bg.paused) { this.bg.pause(); this._bgWasPlaying = true; }
  }
  resumeBg() {
    if (this._bgWasPlaying && this.bg && this.musicEnabled && !this._bgUserPaused) this.bg.play().catch(() => {});
    this._bgWasPlaying = false;
  }

  // ---- game preview music (ducks the bg) ----
  // always: plays even with Background Music off (a game's own music is the
  // game's, not the background music)
  playPreview(url, volume = 0.5, always = false) {
    if (this._inGame || this.hold) return;
    this.previewVol = volume;
    this.stopPreview(true);
    if (!url || (!this.musicEnabled && !always)) return;
    if (this.bg) this.bg.pause();          // duck the background
    const a = new Audio(url);
    a.loop = true; a.volume = volume * this.musicVol * this.master;
    a.play().catch(() => {});
    this.preview = a;
  }
  stopPreview(keepBgPaused = false) {
    if (this.preview) { this._release(this.preview); this.preview = null; }
    // (not one paused with the music key: it stays paused)
    if (!keepBgPaused && this.bg && this.musicEnabled && !this._bgUserPaused) this.bg.play().catch(() => {});
  }

  /** Alias kept for callers that focus a game. */
  playMusic(url, volume = 0.5, always = false) { this.playPreview(url, volume, always); }
}
