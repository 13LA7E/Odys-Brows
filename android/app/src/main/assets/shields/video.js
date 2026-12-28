// The page's side of the app's own player. It lays the video itself over everything else on the page (the
// browser's top layer), tells the app how far it is, and does what the app's buttons say. The page sees none of it
// but its own video being played, paused and moved.
(() => {
  // Its player breaks off with an error when something else moves the video.
  if (/(^|\.)netflix\.com$/.test(location.hostname)) return;
  const EVENTS = ['timeupdate', 'play', 'playing', 'pause', 'seeked', 'seeking', 'waiting', 'ratechange', 'durationchange', 'volumechange', 'ended', 'resize', 'emptied'];
  const MARK = 'data-constellations-film';
  let styled = null, video = null, raised = new Map(), pulse = 0;
  const say = (video) => browser.runtime.sendMessage({ video }).catch(() => {});

  /** Every video below `root`, those in closed parts of the page too. */
  const videos = (root) => {
    const found = [...root.querySelectorAll('video')];
    if (!found.length) for (const el of root.querySelectorAll('*')) { const s = el.openOrClosedShadowRoot; if (s) found.push(...videos(s)); }
    return found;
  };
  const best = (root) => {
    const size = (v) => { const r = v.getBoundingClientRect(); return r.width * r.height; };
    const list = root.localName === 'video' ? [root] : [...videos(root), ...(root.openOrClosedShadowRoot ? videos(root.openOrClosedShadowRoot) : [])];
    return list.filter((v) => v.readyState > 0 || v.currentSrc).sort((a, b) => (a.paused - b.paused) || size(b) - size(a))[0];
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
    const all = [v.currentSrc, ...[...v.querySelectorAll('source')].map((s) => s.src)].filter((u) => /^https?:/i.test(u) && !/\.(m3u8|mpd)([?#]|$)/i.test(u));
    return all.find((u) => /\.mp4([?#]|$)/i.test(u)) || all[0] || '';
  };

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
    lower();
    if (aloud) say({ on: false });
  };

  document.addEventListener('fullscreenchange', async () => {
    const el = document.fullscreenElement;
    if (!el) { leave(); return; }
    if (el.localName === 'iframe' || !best(el)) return;
    if (await browser.runtime.sendMessage({ video: { may: true } }).catch(() => false) && document.fullscreenElement) take(best(document.fullscreenElement));
  });
  // So that the app knows which part of the page to ask for its video.
  document.addEventListener('playing', (e) => { if (e.target.localName === 'video') say({ here: true }); }, true);
  addEventListener('pagehide', () => leave());

  const DO = {
    take: () => { if (!take(best(document))) say({ on: false, none: true }); },
    leave: () => leave(false),
    play: () => video?.play().catch(() => tell()),
    pause: () => video?.pause(),
    to: (at) => { if (video && Number.isFinite(at)) video.currentTime = Math.max(0, at); },
    rate: (r) => { if (video && r >= .25 && r <= 4) { video.preservesPitch = true; video.playbackRate = r; } },
    sound: () => { if (video) { video.muted = false; if (!video.volume) video.volume = 1; } },
    subs: (id) => choose(String(id || '')),
    size: (q) => { if (/^\w{0,12}$/.test(q)) resize(q); },
    source: () => { const v = video || best(document); return { source: source(v), title: document.title, page: location.href, guarded: !!v?.mediaKeys }; },
    // From the page itself, so that its site sees who asks. Only its own site: elsewhere the link would open in place of the page.
    save: (url) => { if (!URL.canParse(url) || new URL(url).origin !== location.origin) { say({ refused: true }); return; } const a = document.createElement('a'); a.href = url; a.download = ''; a.click(); },
    raise: (id) => { for (const el of document.querySelectorAll('iframe')) if (browser.runtime.getFrameId(el) === id) { raise(el); if (window !== top) say({ raise: true }); } },
    lower: () => { if (!video) lower(); },
  };
  browser.runtime.onMessage.addListener((m) => { if (m.player && Object.hasOwn(DO, m.player)) { const a = DO[m.player](m.value); if (m.player === 'source') return Promise.resolve(a); } });
})();
