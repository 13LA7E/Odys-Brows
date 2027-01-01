// The scroll bar of our own pages (F3; its looks are in app.css): it shows while the page scrolls or the
// pointer is at its edge, and goes a moment later. One listener for all of them; nothing runs at rest.

const SHOWN_MS = 1200;
const EDGE = 28;
const timers = new WeakMap();

function show(e) {
  e.dataset.scrolling = '';
  clearTimeout(timers.get(e));
  timers.set(e, setTimeout(() => e.removeAttribute('data-scrolling'), SHOWN_MS));
}

const scrolls = (e) => e.scrollHeight > e.clientHeight && /auto|scroll/.test(getComputedStyle(e).overflowY);

export function watchScrollbars(root) {
  root.addEventListener('scroll', (ev) => { if (ev.target.closest?.('.page-internal')) show(ev.target); }, { capture: true, passive: true });
  root.addEventListener('pointermove', (ev) => {
    for (let e = ev.target.closest?.('.page-internal') && ev.target; e && e !== root; e = e.parentElement) {
      const right = e.getBoundingClientRect().right;
      if (ev.clientX <= right && ev.clientX > right - EDGE && scrolls(e)) { show(e); return; }
    }
  }, { passive: true });
}
