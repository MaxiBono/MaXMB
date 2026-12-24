// The songs / videos next to the one playing, their start loaded beforehand (the next one and
// the one before), so going to one of them -- at a song's end, or with Next / Previous -- starts it at
// once: its element (an <audio> or a <video>), already loaded, takes the place of the one that
// was playing. At most a few kept: the others let go of, their files too (a media element only
// paused goes on reading its file).

export function releaseMedia(el) {
  if (!el) return;
  try { el.pause(); el.removeAttribute("src"); el.load(); } catch (e) {}
}

export class MediaPool {
  // make(): a new element (an Audio, or a <video> put in the page); max: how many kept;
  // drop(el): what's done with one let go of, besides (a <video>: taken out of the page)
  constructor(make, max = 3, drop = null) { this.make = make; this.max = max; this.drop = drop; this.els = new Map(); }
  _let(el) { releaseMedia(el); if (this.drop) try { this.drop(el); } catch (e) {} }
  // these (urls) kept loaded, made when missing; any other let go of
  want(urls) {
    const keep = new Set(urls.filter(Boolean));
    for (const [u, el] of this.els) if (!keep.has(u)) { this._let(el); this.els.delete(u); }
    for (const u of keep) {
      if (this.els.has(u) || this.els.size >= this.max) continue;
      const el = this.make();
      // (only its start: enough for it to start at once, and the file isn't read on meanwhile --
      // a big file, a 200 MB song, read on and on in the background while it waits held the
      // window up; the rest is read as it plays, as for any song)
      el.preload = "metadata"; el.src = u;
      try { el.load(); } catch (e) {}
      this.els.set(u, el);
    }
  }
  // the element loaded for this url, if there's one (and it can play): taken out of the pool
  take(url) {
    const el = url ? this.els.get(url) : null;
    if (!el) return null;
    this.els.delete(url);
    if (el.error) { this._let(el); return null; }
    el.preload = "auto";
    return el;
  }
  // an element that was playing, kept for going back to it (from its start)
  put(url, el) {
    if (!url || !el || /^blob:/.test(url) || this.els.has(url) || el.error) { this._let(el); return; }
    try { el.pause(); el.currentTime = 0; el.preload = "metadata"; } catch (e) {}
    this.els.set(url, el);
    // (going on and on to the next one before the ones next to it are chosen: never more than
    // `max` kept, the oldest let go of)
    while (this.els.size > this.max) { const [u0, e0] = this.els.entries().next().value; this._let(e0); this.els.delete(u0); }
  }
  clear() { for (const el of this.els.values()) this._let(el); this.els.clear(); }
}
