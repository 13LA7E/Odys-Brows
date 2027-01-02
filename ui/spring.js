// Springs (B8): nothing here has a fixed time. A spring starts from where it is at the speed it has,
// so what moves can be turned round half way. One frame loop for all of them, and none when all rest.

const running = new Set();
let asked = 0;
let last = 0;
let eachFrame = () => {};

/** `f` runs after every step, and once more when all has come to rest. */
export function onSprings(f) { eachFrame = f; }
export const springsMove = () => running.size > 0;

/** False where things only fade: reduced motion, the battery saver, a weak computer, the design boards. */
export function springy() {
  const d = document.documentElement.dataset;
  if (d.motion === 'off' || d.springs === 'off' || d.reduce === 'on') return false;
  return d.reduce === 'off' || !window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

function frame(now) {
  // The first frame moves too, and a frame that came late makes no jump.
  let left = Math.min(0.048, last ? (now - last) / 1000 : 0.008);
  last = now;
  const over = [];
  while (left > 0) {
    const dt = Math.min(0.002, left);
    for (const s of running) s.move(dt);
    left -= dt;
  }
  for (const s of [...running]) {
    if (Math.abs(s.target - s.at) < s.enough && Math.abs(s.speed) < s.enough * 10) {
      running.delete(s);
      s.at = s.target;
      s.speed = 0;
      over.push(s);
    }
    s.step(s.at);
  }
  for (const s of over) { const f = s.done; s.done = null; f?.(); }
  eachFrame();
  asked = running.size ? requestAnimationFrame(frame) : 0;
  if (!asked) last = 0;
}

export class Spring {
  /** `ratio` under 1 swings past its place once; 1 doesn't. `enough`: this near is there. */
  constructor(step, { stiff = 420, ratio = 0.72, enough = 0.002 } = {}) {
    Object.assign(this, { step, stiff, enough, damp: 2 * ratio * Math.sqrt(stiff), at: 0, target: 0, speed: 0, done: null });
  }
  move(dt) {
    this.speed += (-this.stiff * (this.at - this.target) - this.damp * this.speed) * dt;
    this.at += this.speed * dt;
  }
  /** There at once, as under a finger. */
  put(x) { running.delete(this); this.at = this.target = x; this.speed = 0; this.step(x); }
  to(target, done = null) {
    this.done = done;
    // In a window that isn't seen no frame comes, and what waits for the end would wait for ever.
    if (!springy() || document.hidden) { this.put(target); this.done = null; done?.(); eachFrame(); return; }
    this.target = target;
    running.add(this);
    asked ||= requestAnimationFrame(frame);
  }
}

const clamp = (x) => Math.max(0, Math.min(1, x));
const between = (a, b, t) => a + (b - a) * t;

/** The cards that are on their way, by name: a card that comes back takes over from the one that goes. */
const flows = new Map();

/** What a card grows out of: the middle of the Helm, or of the notch. */
function sourceOf(card) {
  const e = document.querySelector(card.matches('.shields-popover, .find-bar') ? '.notch' : '.helm');
  const r = e?.getBoundingClientRect();
  return r && r.width > 0 ? r : null;
}

function measure(flow, scale) {
  const { card } = flow;
  // Its own inline look, put back when it is there.
  card.plainLook ??= ['transform', 'border-radius'].map((p) => [p, card.style.getPropertyValue(p)]);
  for (const [p, v] of card.plainLook) card.style.setProperty(p, p === 'transform' ? 'none' : v);
  const r = card.getBoundingClientRect();
  const q = sourceOf(card);
  const local = (x) => x / scale;
  flow.w = local(r.width);
  flow.h = local(r.height);
  flow.round = Math.min(parseFloat(getComputedStyle(card).borderTopLeftRadius) || 0, flow.w / 2, flow.h / 2);
  const mid = q ? (q.top + q.bottom) / 2 : r.bottom;
  flow.from = local(mid - r.top); // where the source lies, from the card's top
  flow.down = mid < r.top; // it hangs from a bar at the top
  const half = q ? Math.min(q.width, 120) / 2 : r.width / 4;
  const centre = q ? Math.max(q.left + half, Math.min(q.right - half, (r.left + r.right) / 2)) : (r.left + r.right) / 2;
  flow.left = local(centre - half - r.left);
  flow.wide = local(half * 2);
}

/** One shape with its source first; half way it lets go. */
function draw(flow, s) {
  const { card, w, h, from, down, round } = flow;
  const free = clamp((s - 0.45) / 0.5);
  const near = between(from, down ? 0 : h, free * free * (3 - 2 * free));
  const far = between(from, down ? h : 0, s);
  const across = s < 1 ? 1 - (1 - clamp(s * 1.25)) ** 2 : 1 + (s - 1) * 0.3;
  const left = between(flow.left, 0, across);
  const wide = between(flow.wide, w, across);
  const top = Math.min(near, far);
  const sx = Math.max(0.01, wide / w);
  const sy = Math.max(0.01, Math.abs(far - near) / h);
  card.style.transform = `translate(${left}px, ${top}px) scale(${sx}, ${sy})`;
  card.style.borderRadius = `${round / sx}px / ${round / sy}px`;
  card.drawnRadius = Math.min(round, (h * sy) / 2); // for the hole in the page
  card.style.setProperty('--in', clamp((s - 0.4) / 0.45));
}

function settle(card) {
  card.classList.remove('flows');
  for (const [p, v] of card.plainLook || []) card.style.setProperty(p, v); // an empty one is taken away
  card.style.removeProperty('--in');
  delete card.plainLook;
  delete card.drawnRadius;
}

/** Lets `card` grow out of its source, or go on growing when it was on its way out. */
export function flowIn(name, card, scale = 1) {
  let flow = flows.get(name);
  if (!flow) {
    flow = { card, spring: new Spring((s) => draw(flow, s), { stiff: 340, ratio: 0.74 }) };
    flows.set(name, flow);
  } else if (flow.card !== card) { flow.card.remove(); flow.card = card; }
  card.classList.add('flows');
  measure(flow, scale);
  draw(flow, flow.spring.at);
  flow.spring.to(1, () => { flows.delete(name); settle(card); });
}

/** The way back; `done` takes the card away. */
export function flowOut(name, card, done, scale = 1) {
  let flow = flows.get(name);
  if (!flow) {
    flow = { card, spring: new Spring((s) => draw(flow, s), { stiff: 620, ratio: 1, enough: 0.04 }) };
    flow.spring.at = 1;
    flows.set(name, flow);
  }
  flow.card = card;
  card.classList.add('flows');
  measure(flow, scale);
  draw(flow, flow.spring.at);
  flow.spring.to(0, () => { flows.delete(name); done(); });
}

/** The same card was drawn anew while it moves. */
export function flowOn(name, card, scale = 1) {
  const flow = flows.get(name);
  if (!flow || flow.card === card) return;
  flow.card = card;
  card.classList.add('flows');
  measure(flow, scale);
  draw(flow, flow.spring.at);
  const { target } = flow.spring;
  if (target === 1) flow.spring.done = () => { flows.delete(name); settle(card); };
}

/** The Helm gives way a little under the mouse: pressed flat, drawn along while held, back with a swing. */
export function jelly(root) {
  const helm = () => root.querySelector('.helm');
  const set = () => {
    const h = helm();
    if (!h) return;
    const still = !springsMove() && !press.at && !pull.at;
    h.style.scale = still ? '' : `${1 - press.at * 0.008 + Math.abs(pull.at) * 0.0012} ${1 - press.at * 0.045 - Math.abs(pull.at) * 0.003}`;
    h.style.translate = still ? '' : `${pull.at}px 0`;
  };
  const press = new Spring(set, { stiff: 620, ratio: 0.5 });
  const pull = new Spring(set, { stiff: 380, ratio: 0.5 });
  let from = null;
  root.addEventListener('pointerdown', (e) => {
    const h = e.target.closest?.('.helm');
    if (e.button !== 0 || !h || e.target.closest('.helm-suggest') || h.contains(document.activeElement) && e.target.closest('.helm-input') || !springy()) return;
    from = e.clientX;
    press.to(1);
  }, true);
  const free = () => { if (from === null) return; from = null; press.to(0); pull.to(0); };
  for (const way of ['pointerup', 'pointercancel']) window.addEventListener(way, free, true);
  window.addEventListener('blur', free);
  root.addEventListener('pointermove', (e) => {
    if (from !== null) {
      if (!(e.buttons & 1)) { free(); return; }
      const d = e.clientX - from;
      pull.to(Math.sign(d) * 14 * (1 - Math.exp(-Math.abs(d) / 160))); // the further, the less it gives
    }
    const h = e.target.closest?.('.helm');
    if (h && document.documentElement.dataset.glass !== 'off') {
      const r = h.getBoundingClientRect();
      h.style.setProperty('--light-x', `${(((e.clientX - r.left) / r.width) * 100).toFixed(1)}%`);
      if (h.dataset.lit) return;
      // Dark, it is first put under the pointer; still fading, it glides there.
      if (Number(getComputedStyle(h, '::before').getPropertyValue('--light')) < 0.05) getComputedStyle(h, '::before').getPropertyValue('--light-x');
      h.dataset.lit = '1';
    }
  }, { passive: true });
  root.addEventListener('pointerout', (e) => { if (e.target.closest?.('.helm') && !e.relatedTarget?.closest?.('.helm')) dim(root); });
}

/** The pointer has left the Helm: its light fades where it is. */
export function dim(root) { delete root.querySelector('.helm')?.dataset.lit; }
