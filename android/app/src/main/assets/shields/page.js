// Runs apart from the page's own scripts. Tells the background page which names (.class, #id) are in the
// page, so that it can hide the empty places that ads leave.
(() => {
  const seen = new Set();
  let fresh = [], timer = 0, on = true;
  const send = (m) => browser.runtime.sendMessage(m).then((r) => { if (r === false) { on = false; watch.disconnect(); } }, () => {});
  const note = (n) => { if (seen.size < 50000 && !seen.has(n)) { seen.add(n); fresh.push(n); } };
  const look = (el) => {
    if (typeof el.id === 'string' && el.id) note(`#${el.id}`);
    for (const c of el.classList) note(`.${c}`);
  };
  const flush = () => { timer = 0; if (on && fresh.length) { send({ names: fresh }); fresh = []; } };
  const watch = new MutationObserver((list) => {
    for (const m of list) {
      if (m.type === 'attributes') { look(m.target); continue; }
      for (const n of m.addedNodes) {
        if (n.nodeType !== 1) continue;
        look(n);
        for (const el of n.querySelectorAll('[id],[class]')) look(el);
      }
    }
    if (fresh.length && !timer) timer = setTimeout(flush, 60);
  });
  watch.observe(document, { subtree: true, childList: true, attributes: true, attributeFilter: ['class', 'id'] });
  send({ start: true });
})();
