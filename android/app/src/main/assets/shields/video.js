// The page's side of the app's own player. It lays the video itself over everything else on the page (the
// browser's top layer), tells the app how far it is, and does what the app's buttons say. The page sees none of it
// but its own video being played, paused and moved.
(() => {
  // Its player breaks off with an error when something else moves the video.
  if (/(^|\.)netflix\.com$/.test(location.hostname)) return;
  const EVENTS = ['timeupdate', 'play', 'playing', 'pause', 'seeked', 'seeking', 'waiting', 'ratechange', 'durationchange', 'volumechange', 'ended', 'resize', 'emptied'];
  const MARK = 'data-constellations-film', FILL = 'data-constellations-fill';
  let styled = null, video = null, raised = new Map(), pulse = 0;
  const say = (video) => browser.runtime.sendMessage({ video }).catch(() => {});

  /** Every video below `root`, those in closed parts of the page too. */
  const videos = (root) => {
    const found = [...root.querySelectorAll('video')];
    if (!found.length) for (const el of root.querySelectorAll('*')) { const s = el.openOrClosedShadowRoot; if (s) found.push(...videos(s)); }
    return found;
  };
  // Where the owner's finger was last: a video that begins below it was wanted.
  let finger = null;
  const wanted = new WeakSet(), played = new WeakSet();
  addEventListener('pointerup', (e) => { if (e.isTrusted) finger = { x: e.clientX, y: e.clientY, at: performance.now() }; }, true);
  const under = (r) => finger && performance.now() - finger.at < 5000 && finger.x >= r.left && finger.x <= r.right && finger.y >= r.top && finger.y <= r.bottom;
  const names = (v) => { const l = []; for (let el = v, i = 0; el && i < 8 && el !== document.body && el !== document.documentElement; i++, el = el.parentElement || el.getRootNode()?.host) l.push(`${el.id || ''} ${el.getAttribute?.('class') || ''}`); return l; };
  const weight = (v) => {
    if (v.srcObject) return 0; // a call, not a film
    const r = v.getBoundingClientRect();
    return constellationsFilm.weigh({
      w: r.width, h: r.height, screen: Math.min(screen.width, screen.height), length: v.duration, muted: v.muted || v.volume === 0, loop: v.loop,
      controls: v.controls, going: !v.paused && !v.ended, touched: wanted.has(v), link: !!v.closest('a[href]'), names: names(v),
    });
  };
  /** The video that the page is about, or a part of it: not the one that happens to play somewhere beside it. */
  const best = (root) => {
    const list = root.localName === 'video' ? [root] : [...videos(root), ...(root.openOrClosedShadowRoot ? videos(root.openOrClosedShadowRoot) : [])];
    return list.filter((v) => v.readyState > 0 || v.currentSrc).map((v) => [weight(v), v]).sort((a, b) => b[0] - a[0] || a[1].paused - b[1].paused)[0]?.[1];
  };

  const raise = (el) => {
    if (raised.has(el)) return;
    raised.set(el, { popover: el.getAttribute('popover'), controls: el.controls });
    if (el.localName === 'video') el.controls = false;
    // What fills the screen by itself already is on top.
    if (document.fullscreenElement === el) return;
    // How it looks there is told to the browser itself: a site that sizes its video can't undo it.
    styled ??= browser.runtime.sendMessage({ video: { style: true } }).catch(() => {});
    el.setAttribute(MARK, '');
    el.setAttribute('popover', 'manual');
    try { el.showPopover(); } catch { /* it stays where it is; the buttons still work */ }
  };
  const lower = () => {
    for (const [el, was] of raised) {
      try { el.hidePopover(); } catch { /* it was not raised */ }
      el.removeAttribute(MARK);
      if (was.popover === null) el.removeAttribute('popover'); else el.setAttribute('popover', was.popover);
      if (was.controls) el.controls = true;
    }
    raised = new Map();
  };

  const state = () => {
    const v = video, b = v.buffered;
    let ahead = 0;
    for (let i = 0; i < b.length; i++) if (b.start(i) <= v.currentTime + .5) ahead = Math.max(ahead, b.end(i));
    return { on: true, at: v.currentTime, length: Number.isFinite(v.duration) ? v.duration : 0, live: v.duration === Infinity, going: !v.paused && !v.ended, ended: v.ended, waits: !v.paused && v.readyState < 3, rate: v.playbackRate, muted: v.muted || v.volume === 0, width: v.videoWidth, height: v.videoHeight, ahead, file: source(v) };
  };

  // --- Subtitles: the video's own, or what the site's player writes over it ---

  const PLACES = '.ytp-caption-window-container, .caption-window, .jw-captions, .vjs-text-track-display, .shaka-text-container, .plyr__captions, .vp-captions, .fp-captions, .mejs__captions-layer, .bmpui-ui-subtitle-overlay, .dplayer-subtitle, .art-subtitles, .art-subtitle, .theoplayer-texttracks';
  const LIKELY = '[class*="subtitle" i], [class*="caption" i], [class*="texttrack" i], [data-testid*="subtitle" i], [data-testid*="caption" i]';
  let track = null, modes = new Map(), quiet = false, written = '', offered = '';
  /** YouTube's player, whose subtitles are only written once they are asked for. Its answers are the page's: read with care. */
  const tube = () => (/(^|\.)youtube(-nocookie)?\.com$/.test(location.hostname) ? document.getElementById('movie_player')?.wrappedJSObject : null);
  const tubes = () => {
    try { const l = tube()?.getOption('captions', 'tracklist') || []; return Array.from({ length: Math.min(l.length, 80) }, (_, i) => ({ code: String(l[i].languageCode), label: String(l[i].displayName || l[i].languageName || l[i].languageCode) })); } catch { return []; }
  };
  const tubeNow = () => { try { const c = tube()?.getOption('captions', 'track')?.languageCode; return c ? `y${String(c)}` : ''; } catch { return ''; } };
  const mine = (code) => navigator.languages.some((l) => l.split('-')[0] === String(code).split('-')[0]);
  const own = () => [...video.textTracks].filter((t) => t.kind === 'subtitles' || t.kind === 'captions');
  const plain = (s) => String(s).replace(/[ \t]+/g, ' ').replace(/\s*\n\s*/g, '\n').trim().slice(0, 500);
  const cues = () => plain([...(track.activeCues || [])].map((c) => c.getCueAsHTML?.().textContent ?? c.text ?? '').join('\n'));
  /** The part of the page around the video that belongs to its player. */
  const around = () => { let el = raised.has(video) && document.fullscreenElement?.contains(video) ? document.fullscreenElement : video; if (el === video) for (let i = 0; i < 4 && el.parentElement && el.parentElement !== document.body; i++) el = el.parentElement; return el; };
  const seen = (el) => el.checkVisibility?.({ visibilityProperty: true, opacityProperty: true }) !== false && el.innerText;
  /** Where the site writes them. Looking for it is work for the whole page, so it is done seldom; once found, the place is only read when it changes. */
  let spot = null, hunted = 0, eye = null;
  const hunt = () => {
    const box = around();
    for (const el of box.querySelectorAll(PLACES)) return el;
    // A name that sounds like it, with nothing in it but a few words.
    for (const el of box.querySelectorAll(LIKELY)) if (!el.children.length || [...el.children].every((c) => /^(SPAN|BR|DIV|P|I|B)$/.test(c.tagName))) if (!el.closest('button, a, li, menu, h1, h2, h3, [role=menu], [role=button]') && el.textContent.length < 200 && seen(el)) return el;
    return null;
  };
  const site = () => {
    if (!spot?.isConnected) {
      if (performance.now() - hunted < 2000) return '';
      hunted = performance.now();
      eye?.disconnect(); spot = hunt();
      if (!spot) return '';
      eye = new MutationObserver(() => subtitles());
      eye.observe(spot, { subtree: true, childList: true, characterData: true });
    }
    return seen(spot) ? plain(spot.innerText) : '';
  };
  /** `slow`: also which ones there are, which needs asking the site's player. */
  const subtitles = (slow = false) => {
    if (!video) return;
    const text = quiet ? '' : track ? cues() : site();
    if (slow || (text && !offered)) {
      const list = [...own().map((t, i) => ({ id: `t${i}`, label: String(t.label || t.language || `Subtitles ${i + 1}`).slice(0, 60), first: mine(t.language) })), ...tubes().map((t) => ({ id: `y${t.code}`, label: t.label.slice(0, 60), first: mine(t.code) }))].sort((a, b) => b.first - a.first);
      if (text && !track && !list.length) list.push({ id: 'page', label: 'As on the page' });
      if (list.length || offered) { const key = JSON.stringify(list); if (key !== offered && (list.length || !offered.includes('page'))) { offered = key; say({ subs: list, chosen: quiet ? '' : track ? `t${own().indexOf(track)}` : tubeNow() }); } }
    }
    if (text !== written) { written = text; say({ text }); }
  };
  /** The sizes YouTube has this video in, and the one it is set to. Sites that send pieces in their own way keep that to themselves. */
  let sized = '';
  const sizes = () => {
    try {
      const y = tube(), l = y?.getAvailableQualityLevels?.();
      if (!l?.length) return;
      const list = Array.from({ length: Math.min(l.length, 20) }, (_, i) => String(l[i])).filter((q) => q !== 'auto');
      const now = String(y.getPlaybackQuality?.() || ''), key = `${list} ${now}`;
      if (list.length && key !== sized) { sized = key; say({ sizes: list, size: now }); }
    } catch { /* not that kind of player */ }
  };
  const resize = (q) => { try { tube()?.setPlaybackQualityRange?.(q || 'auto', q || 'auto'); } catch { /* it stays as it was */ } };
  const onCue = () => subtitles();
  const follow = (t) => { track?.removeEventListener('cuechange', onCue); track = t; track?.addEventListener('cuechange', onCue); };
  const choose = (id) => {
    if (!video) return;
    quiet = !id;
    if (track) { track.mode = 'disabled'; follow(null); }
    if (/^t\d+$/.test(id)) { follow(own()[+id.slice(1)] || null); if (track) track.mode = 'hidden'; }
    const y = tube();
    try { if (y && id?.startsWith('y')) { y.loadModule('captions'); y.setOption('captions', 'track', cloneInto({ languageCode: id.slice(1) }, window)); } } catch { /* not that kind of player */ }
    subtitles(true);
  };
  /** The engine would write them too: they are read here and written by the app. */
  const begin = () => {
    for (const t of own()) { modes.set(t, t.mode); if (t.mode === 'showing' && !track) { follow(t); t.mode = 'hidden'; } }
    try { tube()?.loadModule('captions'); } catch { /* it has none */ }
  };
  const finish = () => { for (const [t, m] of modes) t.mode = t === track ? 'showing' : quiet || (track && m === 'showing') ? 'disabled' : m; follow(null); eye?.disconnect(); spot = null; hunted = 0; modes = new Map(); quiet = false; written = offered = ''; };

  /** The file of the video, when there is one. Many sites send pieces instead, and protected films can't be kept. */
  const source = (v) => {
    if (!v || v.mediaKeys) return '';
    // An empty address in the page reads as that of the page itself.
    const bare = (u) => u.split('#')[0], page = [location.href, document.baseURI].map(bare);
    const all = [v.currentSrc, ...[...v.querySelectorAll('source')].map((s) => s.src)].filter((u) => /^https?:/i.test(u) && !/\.(m3u8|mpd)([?#]|$)/i.test(u) && !page.includes(bare(u)));
    return all.find((u) => /\.mp4([?#]|$)/i.test(u)) || all[0] || '';
  };

  // --- The film of the page, as the app shows it in its pill: told when something about it changes, not while it runs ---

  let shown = null, last = '', later = 0;
  const seconds = (x) => (Number.isFinite(x) ? x : 0);
  const about = () => {
    later = 0;
    const v = video || best(document), weightNow = v ? Math.max(weight(v), video ? constellationsFilm.LEAST : 0) : 0;
    if (v !== shown) { for (const n of TOLD) { shown?.removeEventListener(n, soonAbout); v?.addEventListener(n, soonAbout); } shown = v; }
    const s = !v ? { weight: 0 } : {
      weight: played.has(v) ? weightNow : 0, at: v.currentTime, length: seconds(v.duration), live: v.duration === Infinity, going: !v.paused && !v.ended, ended: v.ended,
      muted: v.muted || v.volume === 0, rate: v.playbackRate, width: v.videoWidth, height: v.videoHeight, guarded: !!v.mediaKeys,
    };
    const key = JSON.stringify({ ...s, at: s.going ? Math.round(s.at - performance.now() / 1000 * s.rate) : Math.round(s.at || 0) });
    if (key !== last) { last = key; say({ film: s }); }
  };
  const TOLD = ['play', 'playing', 'pause', 'ended', 'seeked', 'ratechange', 'durationchange', 'volumechange', 'emptied', 'resize'];
  const soonAbout = (e) => {
    const v = e?.target;
    if (v?.localName === 'video' && (e.type === 'play' || e.type === 'playing')) { played.add(v); if (under(v.getBoundingClientRect())) wanted.add(v); }
    later ||= setTimeout(about, 250);
  };
  for (const n of TOLD) document.addEventListener(n, (e) => { if (e.target.localName === 'video') soonAbout(e); }, true);
  /** Asked for by the app when something plays that was not noticed here: in a part of the page that keeps to itself. */
  const lookAround = () => { for (const v of videos(document)) if (!v.paused || v.currentTime > 0) played.add(v); last = ''; about(); };

  // --- Held: the owner points at one video, whichever the page is about ---

  let held = null;
  /** The video below this point, also when its player's own buttons or a picture lie on it, but not what a notice covers. */
  const at = (x, y) => {
    const top = document.elementsFromPoint(x, y);
    if (!top.length || top[0].closest('input, textarea, select, [contenteditable=""], [contenteditable=true]')) return null;
    const size = (r) => r.width * r.height;
    return videos(document).filter((v) => {
      const r = v.getBoundingClientRect();
      if (!(r.width > 40 && r.height > 40 && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) || v.checkVisibility?.({ visibilityProperty: true, opacityProperty: true }) === false) return false;
      if (top.includes(v)) return true;
      // The nearest part that holds both is hardly larger than the video: then what lies on it is its player's.
      let el = v.parentElement || v.getRootNode()?.host;
      while (el && !el.contains(top[0])) el = el.parentElement || el.getRootNode()?.host;
      return !!el && el !== document.body && el !== document.documentElement && size(el.getBoundingClientRect()) <= size(r) * 2.5;
    }).sort((a, b) => size(a.getBoundingClientRect()) - size(b.getBoundingClientRect()))[0] || null;
  };
  addEventListener('contextmenu', (e) => {
    if (!e.isTrusted || video) return;
    const v = at(e.clientX, e.clientY);
    if (!v) return;
    // Neither the page's own menu nor marked text: the app asks what to do with it.
    e.preventDefault(); e.stopImmediatePropagation();
    held = v;
    const link = v.closest('a[href]') || e.target.closest?.('a[href]');
    // A video in a list stands with its name in a part of its own.
    let near = '';
    for (let el = v.parentElement, i = 0; el && i < 5 && !near && el !== document.body && el.querySelectorAll('video').length === 1; i++, el = el.parentElement) { const s = (el.querySelector('h1, h2, h3, h4, [class*="title" i]')?.innerText || el.innerText || '').trim(); if (s.length > 2 && s.length < 160) near = s; }
    const name = [v.title, v.getAttribute('aria-label'), link?.title, link?.getAttribute('aria-label'), link?.innerText, near].map((s) => String(s || '').replace(/\s+/g, ' ').trim()).find((s) => s.length > 2) || '';
    say({ held: { name: name.slice(0, 200), link: /^https?:/i.test(link?.href || '') ? link.href : '', length: seconds(v.duration), live: v.duration === Infinity, going: !v.paused && !v.ended, guarded: !!v.mediaKeys } });
  }, true);

  let told = 0, soon = 0, reading = 0;
  const tell = (e) => {
    if (!video) return;
    const wait = e?.type === 'timeupdate' ? 1000 - (performance.now() - told) : 0; // the app counts on by itself
    if (wait > 0) { soon ||= setTimeout(() => { soon = 0; tell(); }, wait); return; }
    told = performance.now();
    say(state());
  };

  const take = (v) => {
    if (!v || v === video) return !!v;
    if (video) leave(false);
    video = v;
    for (const n of EVENTS) v.addEventListener(n, tell);
    raise(v);
    if (window !== top && !document.fullscreenElement) say({ raise: true });
    begin();
    // A site can put another video in the place of this one.
    pulse = setInterval(() => { if (!video.isConnected) { const next = best(document.fullscreenElement || document); if (next) take(next); else leave(); } }, 1000);
    say({ ...state(), first: true });
    sized = ''; sizes(); subtitles(true); reading = setInterval(() => { subtitles(true); sizes(); }, 2000); // the app listens from "first" on
    return true;
  };
  const leave = (aloud = true) => {
    if (!video) return;
    clearInterval(pulse); clearInterval(reading);
    finish();
    for (const n of EVENTS) video.removeEventListener(n, tell);
    video = null;
    document.documentElement.removeAttribute(FILL);
    lower();
    if (aloud) say({ on: false });
  };

  document.addEventListener('fullscreenchange', async () => {
    const el = document.fullscreenElement;
    if (!el) { leave(); return; }
    if (el.localName === 'iframe' || !best(el)) return;
    if (await browser.runtime.sendMessage({ video: { may: true } }).catch(() => false) && document.fullscreenElement) take(best(document.fullscreenElement));
  });
  addEventListener('pagehide', () => { leave(); if (last) { last = ''; say({ film: { weight: 0 } }); } });
  addEventListener('pageshow', (e) => { if (e.persisted) lookAround(); });

  const DO = {
    take: (which) => { const v = which === 'held' ? held : best(document); if (!take(v)) say({ on: false, none: true }); else if (which === 'held') { played.add(v); wanted.add(v); v.play().catch(() => tell()); } },
    leave: () => leave(false),
    play: () => (video || shown)?.play().catch(() => (video ? tell() : about())),
    pause: () => (video || shown)?.pause(),
    turn: () => { if (held) { if (held.paused) { played.add(held); wanted.add(held); held.play().catch(() => {}); } else held.pause(); } },
    to: (at) => { const v = video || shown; if (v && Number.isFinite(at)) v.currentTime = Math.max(0, at); },
    look: lookAround,
    rate: (r) => { const video_ = video || shown; if (video_ && r >= .25 && r <= 4) { video_.preservesPitch = true; video_.playbackRate = r; } },
    sound: () => { if (video) { video.muted = false; if (!video.volume) video.volume = 1; } },
    subs: (id) => choose(String(id || '')),
    size: (q) => { if (/^\w{0,12}$/.test(q)) resize(q); },
    source: (which) => {
      const v = which === 'held' ? held : video || best(document), at = v?.currentSrc || '';
      return { source: source(v), stream: /^https?:.*\.m3u8([?#]|$)/i.test(at) ? at : '', fed: !!v && (at.startsWith('blob:') || !!v.srcObject), length: seconds(v?.duration), page: location.href, guarded: !!v?.mediaKeys };
    },
    fill: (on) => { document.documentElement.toggleAttribute(FILL, !!on); },
    // From the page itself, so that its site sees who asks. Only its own site: elsewhere the link would open in place of the page.
    save: (url) => { if (!URL.canParse(url) || new URL(url).origin !== location.origin) { say({ refused: true }); return; } const a = document.createElement('a'); a.href = url; a.download = ''; a.click(); },
    raise: (id) => { for (const el of document.querySelectorAll('iframe')) if (browser.runtime.getFrameId(el) === id) { raise(el); if (window !== top) say({ raise: true }); } },
    lower: () => { if (!video) lower(); },
  };
  browser.runtime.onMessage.addListener((m) => { if (m.player && Object.hasOwn(DO, m.player)) { const a = DO[m.player](m.value); if (m.player === 'source') return Promise.resolve(a); } });
})();
