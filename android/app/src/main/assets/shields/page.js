// Runs apart from the page's own scripts. Tells the background page which names (.class, #id) are in the
// page, so that it can hide the empty places that ads leave, and works out the hiding rules that a browser
// cannot read by itself ("hide what contains the word …").
(() => {
  const seen = new Set();
  let fresh = [], timer = 0, on = true, work = [], again = 0;
  const send = (m) => browser.runtime.sendMessage(m).then((r) => {
    if (r === false) { on = false; watch.disconnect(); } else if (r?.work?.length) { work = r.work; ready = null; keepAtIt(); }
  }, () => {});
  const note = (n) => { if (seen.size < 50000 && !seen.has(n)) { seen.add(n); fresh.push(n); } };
  const look = (el) => {
    if (typeof el.id === 'string' && el.id) note(`#${el.id}`);
    for (const c of el.classList) note(`.${c}`);
  };
  const flush = () => { timer = 0; if (on && fresh.length) { send({ names: fresh }); fresh = []; } };
  // What comes into the page is looked at a little later and together: a busy page adds things all the time, and most
  // of them inside others that are new as well.
  let arrived = new Set(), soon = 0;
  const survey = () => {
    soon = 0;
    const list = arrived; arrived = new Set();
    for (const n of list) {
      if (!n.isConnected) continue;
      let up = n.parentElement;
      for (let i = 0; up && i < 6 && !list.has(up); i++) up = up.parentElement;
      if (up && list.has(up)) continue; // seen with the one around it
      look(n);
      if (n.firstElementChild) for (const el of n.querySelectorAll('[id],[class]')) look(el);
    }
    if (fresh.length && !timer) timer = setTimeout(flush, 40);
  };
  const watch = new MutationObserver((list) => {
    for (const m of list) for (const n of m.addedNodes) if (n.nodeType === 1) arrived.add(n);
    if (arrived.size && !soon) soon = document.readyState === 'complete' ? setTimeout(survey, 250) : setTimeout(survey, 20);
  });
  watch.observe(document, { subtree: true, childList: true });
  send({ start: true });
  // What was chosen in the reading view. A page could say it too: it only changes the size of the letters there.
  if (window === top) document.addEventListener('constellations-look', (e) => { if (typeof e.detail === 'string' && e.detail.length < 100) browser.runtime.sendMessage({ look: e.detail }).catch(() => {}); });
  // A name typed to sign in with, for sites that ask for the password on the next page.
  const NAME = /^(user|user[-_]?name|user[-_]?id|login|login[-_]?id|loginfmt|email|identifier|account)$/i;
  addEventListener('change', (e) => {
    const t = e.composedPath()[0];
    if (t?.localName !== 'input' || !/^(text|email|tel)$/.test(t.type) || !t.value || t.value.length > 200) return;
    if (/\busername\b/.test(t.autocomplete) || NAME.test(t.name) || NAME.test(t.id)) browser.runtime.sendMessage({ named: t.value }).catch(() => {});
  }, true);

  // --- Rules in steps ---
  /** "/ad(vert)?/i" as it is, anything else as plain text. */
  const test = (arg) => {
    const m = /^\/(.+)\/([imu]*)$/.exec(arg);
    if (m) { try { const r = new RegExp(m[1], m[2]); return (s) => r.test(s); } catch { return () => false; } }
    const plain = arg.replace(/^(['"])(.*)\1$/, '$2');
    return (s) => s.includes(plain);
  };
  const style = (arg, pseudo) => {
    const at = arg.indexOf(':'), name = arg.slice(0, at).trim(), t = arg.slice(at + 1).trim(), ok = /^\/.+\/$/.test(t) ? test(t) : (v) => v === t;
    return (el) => { const s = getComputedStyle(el, pseudo); return !!s && ok(s.getPropertyValue(name)); };
  };
  const STEPS = {
    css: (arg) => (els, first) => {
      if (first) return [...document.querySelectorAll(arg)];
      const s = /^\s*[>+~]/.test(arg) ? `:scope ${arg}` : /^\s/.test(arg) ? `:scope ${arg}` : null;
      return s ? els.flatMap((el) => [...(/^\s*[+~]/.test(arg) ? el.parentElement?.querySelectorAll(s.replace(':scope', ':scope > *')) || [] : el.querySelectorAll(s))]) : els.filter((el) => el.matches(arg));
    },
    'has-text': (arg) => { const ok = test(arg); return (els) => els.filter((el) => ok(el.textContent)); },
    'matches-path': (arg) => { const ok = test(arg); return (els, first) => (ok(location.pathname + location.search) ? (first ? [document.documentElement] : els) : []); },
    'matches-attr': (arg) => {
      const [n, v] = arg.split(/=(.*)/s).map((x) => x?.replace(/^(['"])(.*)\1$/, '$2')), name = /^\/.+\/$/.test(n) ? test(n) : (s) => s === n, value = v === undefined ? () => true : test(v);
      return (els) => els.filter((el) => [...el.attributes].some((a) => name(a.name) && value(a.value)));
    },
    'matches-css': (arg) => { const ok = style(arg); return (els) => els.filter(ok); },
    'matches-css-before': (arg) => { const ok = style(arg, '::before'); return (els) => els.filter(ok); },
    'matches-css-after': (arg) => { const ok = style(arg, '::after'); return (els) => els.filter(ok); },
    'min-text-length': (arg) => (els) => els.filter((el) => el.textContent.length >= +arg),
    upward: (arg) => (els) => els.map((el) => { if (!/^\d+$/.test(arg)) return el.parentElement?.closest(arg); let e = el; for (let i = +arg; i > 0 && e; i--) e = e.parentElement; return e; }).filter(Boolean),
    xpath: (arg) => (els, first) => (first ? [document] : els).flatMap((el) => { const r = document.evaluate(arg, el, null, XPathResult.ORDERED_NODE_SNAPSHOT_TYPE, null), out = []; for (let i = 0; i < r.snapshotLength; i++) if (r.snapshotItem(i).nodeType === 1) out.push(r.snapshotItem(i)); return out; }),
    others: () => (els) => { const keep = new Set(els.flatMap((el) => { const up = [el]; for (let e = el.parentElement; e; e = e.parentElement) up.push(e); return up; })); return [...document.body?.querySelectorAll('*') || []].filter((e) => !keep.has(e) && keep.has(e.parentElement) && !els.includes(e.parentElement)); },
  };
  STEPS.contains = STEPS['-abp-contains'] = STEPS['has-text']; STEPS['nth-ancestor'] = STEPS.upward;
  const ENDS = {
    remove: () => (el) => el.remove(),
    style: (arg) => (el) => { for (const p of arg.split(';')) { const m = /^\s*([\w-]+)\s*:\s*(.+?)\s*(!important)?\s*$/.exec(p); if (m && !/url\(/.test(m[2]) && el.style.getPropertyValue(m[1]) !== m[2]) el.style.setProperty(m[1], m[2], 'important'); } },
    'remove-attr': (arg) => { const n = arg.replace(/^(['"])(.*)\1$/, '$2'), ok = /^\/.+\/$/.test(n) ? test(n) : (s) => s === n; return (el) => { for (const a of [...el.attributes]) if (ok(a.name)) el.removeAttribute(a.name); }; },
    'remove-class': (arg) => { const n = arg.replace(/^(['"])(.*)\1$/, '$2'), ok = /^\/.+\/$/.test(n) ? test(n) : (s) => s === n; return (el) => { for (const c of [...el.classList]) if (ok(c)) el.classList.remove(c); }; },
  };
  const hide = (el) => { if (el.style.getPropertyValue('display') !== 'none') el.style.setProperty('display', 'none', 'important'); };
  let ready = null;
  const make = () => work.map((rule) => { const end = ENDS[rule[rule.length - 1][0]], list = end ? rule.slice(0, -1) : rule; return { steps: list.map(([k, a]) => STEPS[k]?.(a)), act: end ? end(rule[rule.length - 1][1]) : hide }; }).filter((r) => r.steps.length && r.steps.every(Boolean));
  const run = () => {
    ready ??= make();
    const began = performance.now();
    for (const r of ready) {
      try { let els = []; r.steps.forEach((s, i) => { if (!i || els.length) els = s(els, !i); }); for (const el of new Set(els)) r.act(el); } catch { r.steps = [() => []]; }
    }
    return performance.now() - began;
  };
  // Never more than a small share of the page's time.
  const later = () => { if (again) return; again = setTimeout(() => { const took = run(); again = 1; setTimeout(() => { again = 0; if (dirty) { dirty = false; later(); } }, Math.max(250, took * 20)); }, 30); dirty = false; };
  let dirty = false;
  let chores = null;
  const keepAtIt = () => { chores ??= new MutationObserver(() => { if (again) dirty = true; else later(); }); chores.observe(document, { subtree: true, childList: true, characterData: true }); later(); };
})();
