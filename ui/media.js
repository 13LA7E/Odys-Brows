// Films, sound and pictures on the Downloads page: small pictures beside the rows, and the player. The
// addresses come from the shell; what is in the private folder has one only while that is open.

const KINDS = [
  ['film', /\.(mp4|m4v|mov|webm|mkv|ogv)$/i],
  ['sound', /\.(mp3|m4a|aac|ogg|oga|opus|flac|wav)$/i],
  ['picture', /\.(jpe?g|png|webp|gif|avif|bmp|svg)$/i],
];
export const kindOf = (name) => KINDS.find(([, ending]) => ending.test(name))?.[0] || '';

const el = (tag, cls, text) => {
  const node = document.createElement(tag);
  if (cls) node.className = cls;
  if (text != null) node.textContent = text;
  return node;
};

// --- Small pictures ---
const WIDE = 88, HIGH = 50;
const made = new Map(); // address -> a small picture, or '' where there is none
const waiting = [];     // addresses, the one seen last first
let working = false;

const once = (target, good, ms = 8000) => new Promise((done, fail) => {
  const off = setTimeout(() => fail(new Error('too slow')), ms);
  target.addEventListener(good, () => { clearTimeout(off); done(); }, { once: true });
  target.addEventListener('error', () => { clearTimeout(off); fail(new Error('not readable')); }, { once: true });
});

async function picture(url, kind) {
  const film = kind === 'film';
  const from = film ? el('video') : new Image();
  try {
    if (film) { from.muted = true; from.preload = 'metadata'; }
    const there = once(from, film ? 'loadedmetadata' : 'load');
    from.src = url;
    await there;
    if (film) {
      if (!from.videoWidth) return '';
      // Not the very start: that is often black.
      const seen = once(from, 'seeked');
      from.currentTime = Number.isFinite(from.duration) ? Math.min(from.duration * 0.1, 20) : 0;
      await seen;
    }
    const w = film ? from.videoWidth : from.naturalWidth, h = film ? from.videoHeight : from.naturalHeight;
    if (!w || !h) return '';
    const canvas = el('canvas');
    canvas.width = WIDE * 2; canvas.height = HIGH * 2;
    const scale = Math.max(canvas.width / w, canvas.height / h);
    canvas.getContext('2d').drawImage(from, (canvas.width - w * scale) / 2, (canvas.height - h * scale) / 2, w * scale, h * scale);
    return canvas.toDataURL('image/webp', 0.8);
  } finally {
    if (film) { from.removeAttribute('src'); from.load(); } // lets go of the file and the decoder
  }
}

/** One at a time: a long list must not start fifty decoders. */
async function work() {
  if (working) return;
  working = true;
  while (waiting.length) {
    const { url, kind } = waiting.shift();
    // Gone from the page in the meantime: not needed now.
    const box = () => document.querySelector(`.media-thumb[data-url="${CSS.escape(url)}"]`);
    if (made.has(url) || !box()) continue;
    const small = await picture(url, kind).catch(() => '');
    if (made.size > 400) made.delete(made.keys().next().value);
    made.set(url, small);
    const at = box();
    if (at && small) show(at, small);
  }
  working = false;
}

function show(box, small) {
  box.textContent = '';
  box.style.backgroundImage = `url("${small}")`;
}

const seen = new IntersectionObserver((list) => {
  for (const e of list) {
    if (!e.isIntersecting) continue;
    seen.unobserve(e.target);
    waiting.unshift({ url: e.target.dataset.url, kind: e.target.dataset.kind });
  }
  if (waiting.length) work();
});

/** The box at the start of a row: a small picture, or the file's ending in words. */
export function thumb(item, open) {
  const kind = item.play ? kindOf(item.name) : '';
  const box = el(kind ? 'button' : 'div', 'media-thumb', (/\.([a-z0-9]{1,5})$/i.exec(item.name)?.[1] || '').toUpperCase());
  box.style.cssText = `width:${WIDE}px;height:${HIGH}px;flex:none;box-sizing:border-box;border:0;padding:0;border-radius:8px;background:var(--w-field) center/cover no-repeat;color:var(--text-muted);font:inherit;font-size:11.5px;letter-spacing:.3px;display:flex;align-items:center;justify-content:center;`;
  if (!kind) { box.setAttribute('aria-hidden', 'true'); return box; }
  box.style.cursor = 'pointer';
  box.setAttribute('aria-label', `${kind === 'picture' ? 'Show' : 'Play'} ${item.name}`);
  box.addEventListener('click', open);
  if (kind === 'sound') return box;
  box.dataset.url = item.play;
  box.dataset.kind = kind;
  if (made.get(item.play)) show(box, made.get(item.play));
  else if (!made.has(item.play)) seen.observe(box);
  return box;
}

/** Nothing of these stays in memory: the private folder was closed. */
export function forget(items) {
  for (const i of items) made.delete(i.play);
}

// --- The player ---
let open = null;

export function closePlayer() { open?.end(); }

// A modal dialog lets nothing beside it answer, so it must not stay when something else comes to the front (F5).
const left = new Map(); // tab -> what was played on its page, and where it stood

/** Something else is in front (`aside`), or no longer: the player lets go of pointer and keys at once, and what plays goes on. */
export function setAside(aside) {
  if (!open) return;
  if (aside && open.box.open) { open.aside = true; open.box.close(); }
  else if (!aside && open.aside) { open.aside = false; open.box.showModal(); if (!open.box.contains(document.activeElement)) open.media.focus(); }
}
export const isPlaying = () => !!open;

/** Another page is shown now, that of `view`, which is Downloads or not: the player ends, and is there again where it was once one comes back to its page. */
export function turnTo(view, downloads) {
  if (open && (!downloads || open.view !== view)) {
    const { item, elsewhere, media, view: of } = open;
    if (!window.__uiState?.privateFolder) left.set(of, { item, elsewhere, at: media.currentTime || 0, sound: media.volume, mute: media.muted, speed: media.playbackRate });
    closePlayer();
  }
  const was = downloads && !open && left.get(view);
  if (was) play(was.item, was.elsewhere, was);
}
/** The tab is closed, or the private folder is: nothing to come back to. */
export const forgetPlayer = (view) => { left.delete(view); };

/**
 * Plays or shows one file over the whole window. It is a dialog of its own, so a page drawn again underneath
 * (a download that ends) does not start the film anew.
 * `elsewhere`: what to offer when the engine can't play it, as { text, label, run }.
 */
export function play(item, elsewhere, was) {
  closePlayer();
  const view = window.__uiState?.activeTab;
  left.delete(view);
  const kind = kindOf(item.name);
  const box = el('dialog', 'media-player');
  box.setAttribute('aria-label', item.name);
  box.style.cssText = 'position:fixed;inset:0;width:100%;height:100%;max-width:none;max-height:none;margin:0;padding:0;border:0;background:#000;color:#fff;overflow:hidden;';
  const media = el(kind === 'picture' ? 'img' : 'video');
  media.style.cssText = 'position:absolute;inset:0;width:100%;height:100%;object-fit:contain;outline:0;';
  if (kind === 'picture') media.alt = item.name;
  else { media.controls = true; media.autoplay = !was; media.setAttribute('controlslist', 'nodownload noremoteplayback'); }

  const head = el('div');
  head.style.cssText = 'position:absolute;left:0;right:0;top:0;display:flex;align-items:center;gap:16px;padding:14px 20px;font-size:14px;transition:opacity .2s;';
  const name = el('div', 'media-name', item.name);
  name.style.cssText = 'flex:1;min-width:0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;text-shadow:0 0 6px #000;';
  const shut = el('button', 'media-close', 'Close');
  shut.style.cssText = 'border:0;border-radius:16px;height:32px;padding:0 14px;background:rgba(0,0,0,.6);color:#fff;font:inherit;font-size:13px;cursor:pointer;flex:none;';
  shut.addEventListener('click', () => box.close());
  head.append(name, shut);

  const fail = () => {
    if (box.querySelector('.media-failed')) return;
    media.remove();
    const note = el('div', 'media-failed');
    note.setAttribute('role', 'alert');
    note.style.cssText = 'position:absolute;inset:0;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:16px;font-size:15px;text-align:center;padding:40px;';
    note.append(el('div', null, elsewhere.text));
    if (elsewhere.label) {
      const other = el('button', null, elsewhere.label);
      other.style.cssText = `${shut.style.cssText}color:var(--accent);`;
      other.addEventListener('click', () => { box.close(); elsewhere.run(); });
      note.append(other);
    }
    box.prepend(note);
  };
  media.addEventListener('error', fail);
  // A film whose sound can be played but whose picture can't: black for ever, without an error.
  media.addEventListener('loadeddata', () => { if (kind === 'film' && !media.videoWidth) fail(); });

  // The name goes away while the film runs and the pointer rests, as the controls do.
  let rest = 0;
  const wake = () => {
    head.style.opacity = '1'; box.style.cursor = '';
    clearTimeout(rest);
    rest = setTimeout(() => { if (kind === 'film' && media.isConnected && !media.paused) { head.style.opacity = '0'; box.style.cursor = 'none'; } }, 2500);
  };
  for (const e of ['pointermove', 'keydown', 'focusin']) box.addEventListener(e, wake);
  if (kind !== 'picture') for (const e of ['play', 'pause']) media.addEventListener(e, wake);

  box.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' || kind === 'picture') return;
    const step = { ArrowLeft: -10, ArrowRight: 10 }[e.key];
    if (step && media.isConnected) { e.preventDefault(); media.currentTime = Math.max(0, media.currentTime + step); }
    if (e.key === ' ' && e.target !== shut && media.isConnected && e.target.localName !== 'button') { e.preventDefault(); if (media.paused) media.play(); else media.pause(); }
    e.stopPropagation(); // the window's own keys mean other things
  }, true);
  const me = { box, media, item, elsewhere, view, aside: false, end: () => {
    if (open !== me) return;
    open = null;
    clearTimeout(rest);
    if (kind !== 'picture') { media.pause(); media.removeAttribute('src'); media.load(); }
    if (box.open) box.close();
    box.remove();
  } };
  // Told a moment later: by then it can be aside, or back already.
  box.addEventListener('close', () => { if (!box.open && !me.aside) me.end(); });
  box.append(media, head);
  document.body.append(box);
  open = me;
  box.showModal();
  if (was && kind !== 'picture') { media.volume = was.sound; media.muted = was.mute; media.addEventListener('loadedmetadata', () => { media.currentTime = was.at; media.playbackRate = was.speed; }, { once: true }); }
  media.src = item.play;
  media.tabIndex = -1;
  if (kind !== 'picture') media.focus();
  wake();
}
