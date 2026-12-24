// Reads and writes PDF files for the PDF page (Q-30), with pdf.js (ui/pdfjs/).
// Anyone can have made the file, so pdf.js runs in a sealed frame: a process of its own without the
// bridge, without network and without our files. It asks for its fonts and tables by name, and hands
// back pictures of pages, words and numbers; nothing of the file runs in our interface.

const PARTS = {
  cMapUrl: ['cmaps', /^[\w-]+\.bcmap$/],
  standardFontDataUrl: ['standard_fonts', /^[\w-]+\.(pfb|ttf)$/],
  wasmUrl: ['wasm', /^[\w-]+\.wasm$/],
};

const SANS = ['Regular', 'Bold', 'Italic', 'BoldItalic'].map((s) => `LiberationSans-${s}.ttf`);

const POLICY = "default-src 'none'; script-src 'unsafe-inline' blob: 'wasm-unsafe-eval'; worker-src blob:; font-src blob: data:; img-src blob: data:";

/** Runs inside the frame. Its text is written into the page there: it can use nothing from here. */
function inside() {
  // The frame is not shown, and an unseen page is never asked to draw.
  window.requestAnimationFrame = (f) => setTimeout(() => f(performance.now()), 0);
  window.cancelAnimationFrame = (id) => clearTimeout(id);

  let port;
  let lib;
  let raw;       // the worker itself
  let worker;    // as pdf.js knows it
  let canTurn = false;
  let next = 1;
  const files = new Map();
  const waiting = new Map();
  const docs = new Map();

  const ask = (kind, name) => new Promise((done, failed) => {
    next += 1;
    waiting.set(next, { done, failed });
    port.postMessage({ wants: next, kind, name });
  });
  class Files {
    constructor(places) { Object.assign(this, places); }

    fetch({ kind, filename }) {
      const key = `${kind}/${filename}`;
      if (!files.has(key)) files.set(key, ask(kind, filename));
      return files.get(key).then((b) => b.slice());
    }
  }
  const options = (data, password) => ({
    data, password, worker, BinaryDataFactory: Files, useWorkerFetch: false,
    cMapUrl: 'cMapUrl/', cMapPacked: true, standardFontDataUrl: 'standardFontDataUrl/', wasmUrl: 'wasmUrl/',
    disableWorkerRendering: true, enableXfa: false, verbosity: 0,
  });

  const page = async (d, n) => {
    if (!d.pages.has(n)) d.pages.set(n, await d.pdf.getPage(n + 1));
    return d.pages.get(n);
  };

  const work = {
    async start({ library, back, fonts }) {
      // Fonts a file does not bring along: first the one of this computer, then ours.
      const ours = Object.fromEntries(Object.entries(fonts).map(([name, bytes]) => [name, URL.createObjectURL(new Blob([bytes], { type: 'font/ttf' }))]));
      window.FontFace = class extends FontFace {
        constructor(name, src, more) {
          super(name, typeof src === 'string' ? src.replace(/url\(standardFontDataUrl\/([\w-]+\.ttf)\)/g, (all, file) => (ours[file] ? `url(${ours[file]})` : all)) : src, more);
        }
      };
      const address = (text) => URL.createObjectURL(new Blob([text], { type: 'text/javascript' }));
      // pdf.js can copy pages but not turn them. It writes the angle of each page in one place, one
      // page after the other, so there the turn we want is added.
      const places = back.match(/\.set\("Rotate",[\w$]+\)(?=;[\w$]+\.set\("MediaBox")/g) || [];
      canTurn = places.length === 1;
      const own = 'let ourTurns=[];addEventListener("message",e=>{if(e.data?.targetName==="our turns")ourTurns=e.data.turns});';
      const turning = canTurn ? back.replace(places[0], places[0].replace(/,([\w$]+)\)/, (_, a) => `,(${a}+(ourTurns.shift()??0))%360)`)) : back;
      // In a sealed frame a worker can't be a module, so what makes it one is taken off.
      const script = turning.replace(/export\s*\{[^{}]*\};?\s*$/, '').replaceAll('import.meta.url', '"blob:"');
      const plain = `"use strict";(()=>{${own}${script}\n})();`;
      lib = await import(address(library));
      raw = new Worker(address(plain));
      await new Promise((done, failed) => {
        raw.addEventListener('message', done, { once: true }); // it says when it is ready
        raw.onerror = (e) => failed(new Error(e.message || 'The worker did not start.'));
      });
      worker = new lib.PDFWorker({ port: raw });
      return {};
    },

    async open({ data, password }) {
      let pdf;
      try {
        pdf = await lib.getDocument(options(data, password)).promise;
      } catch (e) {
        if (e?.name === 'PasswordException') return { locked: password == null ? 'yes' : 'wrong' };
        throw e;
      }
      const id = next += 1;
      docs.set(id, { pdf, password, pages: new Map() });
      const info = (await pdf.getMetadata().catch(() => null))?.info || {};
      return {
        id, count: pdf.numPages, signed: !!info.IsSignaturesPresent, sums: !!(await pdf.getCalculationOrderIds().catch(() => null))?.length,
        adobeOnly: !!info.IsXFAPresent && !info.IsAcroFormPresent,
      };
    },

    close({ id }) {
      docs.get(id)?.pdf.loadingTask.destroy();
      docs.delete(id);
      return {};
    },

    async look({ id, n }) {
      const p = await page(docs.get(id), n);
      return { view: p.view.map(Number), rotate: p.rotate, unit: p.userUnit };
    },

    async draw({ id, n, turn, scale, forms }) {
      const d = docs.get(id);
      const p = await page(d, n);
      const viewport = p.getViewport({ scale, rotation: (p.rotate + turn) % 360 });
      const canvas = document.createElement('canvas');
      canvas.width = Math.max(1, Math.round(viewport.width));
      canvas.height = Math.max(1, Math.round(viewport.height));
      await p.render({ canvas, viewport, annotationMode: forms ? lib.AnnotationMode.ENABLE_FORMS : lib.AnnotationMode.ENABLE }).promise;
      const picture = await createImageBitmap(canvas);
      canvas.width = 0;
      if (!forms) p.cleanup(); // a small picture of each of 500 pages: keep nothing
      return { picture };
    },

    /** Where the words stand, as four corners in the page's own measure. */
    async words({ id, n }) {
      const p = await page(docs.get(id), n);
      const { items, styles } = await p.getTextContent();
      const out = [];
      for (const i of items.slice(0, 50000)) {
        if (!i.str || !i.str.trim() || !(i.width > 0)) continue;
        const [a, b, c, e, x, y] = i.transform;
        const along = Math.hypot(a, b) || 1;
        const up = Math.hypot(c, e) || 1;
        const s = styles[i.fontName] || {};
        const down = Math.max(-0.35, Math.min(0, Number.isFinite(s.descent) && s.descent ? s.descent : -0.22));
        const top = Math.max(0.7, Math.min(1, Number.isFinite(s.ascent) && s.ascent ? s.ascent : 0.9));
        const at = (r, h) => [x + (a / along) * r + (c / up) * h * up, y + (b / along) * r + (e / up) * h * up];
        out.push({ text: i.str, box: [at(0, down), at(i.width, down), at(i.width, top), at(0, top)].flat() });
      }
      return { words: out };
    },

    async fields({ id, n }) {
      const p = await page(docs.get(id), n);
      const out = [];
      for (const f of await p.getAnnotations()) {
        if (f.subtype !== 'Widget' || f.hidden || f.noView) continue;
        const kind = f.fieldType === 'Tx' ? 'text' : f.fieldType === 'Ch' ? 'choice' : f.checkBox ? 'check' : f.radioButton ? 'radio' : f.fieldType === 'Sig' ? 'signature' : '';
        if (!kind) continue;
        const value = Array.isArray(f.fieldValue) ? f.fieldValue.map(String) : f.fieldValue == null ? '' : String(f.fieldValue);
        out.push({
          id: String(f.id), name: String(f.fieldName || ''), title: String(f.alternativeText || ''), kind, value, rect: f.rect.map(Number),
          on: kind === 'check' ? value !== 'Off' && value === String(f.exportValue) : kind === 'radio' ? value === String(f.buttonValue) : false,
          lines: !!f.multiLine, most: Number(f.maxLen) || 0, secret: !!f.password, fixed: !!f.readOnly,
          several: !!f.multiSelect, size: Number(f.defaultAppearanceData?.fontSize) || 0,
          options: (f.options || []).slice(0, 2000).map((o) => [String(o.exportValue), String(o.displayValue)]),
        });
      }
      return { fields: out };
    },

    /** `pages`: { id, n, turn } in their new order. `marks` and `values`: by file. */
    async save({ pages, marks, values }) {
      const ids = [...new Set(pages.map((p) => p.id))];
      const made = new Map();
      for (const id of ids) {
        const { pdf } = docs.get(id);
        const store = pdf.annotationStorage;
        (marks[id] || []).forEach((m, i) => store.setValue(`pdfjs_internal_editor_${i}`, { ...m, ...(m.bitmap ? { bitmapId: `picture_${i}` } : {}) }));
        const { named = {}, single = {} } = values[id] || {};
        for (const [key, value] of Object.entries(single)) store.setValue(key, { value });
        if (Object.keys(named).length) {
          // One field can stand in several places: all of them show what was typed.
          const all = (await pdf.getFieldObjects()) || new Map();
          const places = (name) => (all instanceof Map ? all.get(name) : all[name]) || [];
          for (const [name, { value, id: at }] of Object.entries(named)) {
            const keys = new Set([at, ...places(name).map((o) => o.id)]);
            for (const key of keys) store.setValue(key, { value });
          }
        }
        const used = store.size > 0;
        made.set(id, used ? await pdf.saveDocument() : await pdf.getData());
        if (used) for (const [key] of [...store]) store.remove(key);
      }
      const { pdf: first, password } = docs.get(ids[0]);
      const untouched = ids.length === 1 && pages.length === first.numPages && pages.every((p, i) => p.n === i && !p.turn);
      let out = made.get(ids[0]);
      if (!untouched) {
        if (!canTurn && pages.some((p) => p.turn)) throw new Error('Turning pages does not work.');
        const infos = ids.map((id, i) => {
          const mine = pages.map((p, to) => ({ ...p, to })).filter((p) => p.id === id).sort((a, b) => a.n - b.n);
          return { document: i ? made.get(id) : null, password: docs.get(id).password, includePages: mine.map((p) => p.n), pageIndices: mine.map((p) => p.to) };
        });
        const base = await lib.getDocument(options(out, password)).promise;
        raw.postMessage({ targetName: 'our turns', turns: pages.map((p) => p.turn) });
        out = await base.extractPages(infos);
        base.loadingTask.destroy();
      }
      if (!out?.length) throw new Error('Nothing was written.');
      // Nobody should find out later that the new file can't be read.
      const again = await lib.getDocument(options(out.slice(), password)).promise;
      const right = again.numPages === pages.length;
      again.loadingTask.destroy();
      if (!right) throw new Error('Pages are missing.');
      return { file: new Blob([out], { type: 'application/pdf' }) };
    },
  };

  window.addEventListener('message', (e) => {
    [port] = e.ports;
    port.onmessage = async ({ data: m }) => {
      if (m.answers) {
        const w = waiting.get(m.answers);
        waiting.delete(m.answers);
        if (m.bytes) w.done(m.bytes); else w.failed(new Error('Not there.'));
        return;
      }
      try {
        const answer = await work[m.work](m.with);
        port.postMessage({ to: m.id, answer }, answer.picture ? [answer.picture] : []);
      } catch (err) {
        port.postMessage({ to: m.id, error: `${err?.name || ''}: ${err?.message || err}` });
      }
    };
    port.postMessage({ ready: true });
  }, { once: true });
  parent.postMessage('ready', '*');
}

const text = (name) => fetch(`pdfjs/${name}`).then((r) => { if (!r.ok) throw new Error(name); return r.text(); });

async function part(kind, name) {
  const place = Object.hasOwn(PARTS, kind) && PARTS[kind];
  if (!place || !place[1].test(name)) return null;
  const r = await fetch(`pdfjs/${place[0]}/${name}`).catch(() => null);
  return r?.ok ? new Uint8Array(await r.arrayBuffer()) : null;
}

/** Starts one. Every call answers with a promise; `end()` stops everything at once. */
export async function pdfEngine() {
  const frame = document.createElement('iframe');
  frame.sandbox = 'allow-scripts';
  frame.hidden = true;
  frame.className = 'pdf-engine';
  frame.srcdoc = `<meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${POLICY}"><script>(${inside})()<` + '/script>';
  const calls = new Map();
  const { port1, port2 } = new MessageChannel();
  let id = 0;
  let over = false;
  const end = () => {
    if (over) return;
    over = true;
    port1.close();
    frame.remove();
    for (const c of calls.values()) c.failed(new Error('Stopped.'));
    calls.clear();
  };
  port1.onmessage = async ({ data: m }) => {
    if (m.wants) { port1.postMessage({ answers: m.wants, bytes: await part(m.kind, String(m.name)) }); return; }
    const c = calls.get(m.to);
    if (!c) return;
    calls.delete(m.to);
    if (m.error != null) c.failed(new Error(String(m.error))); else c.done(m.answer);
  };
  /** After `patience` milliseconds without an answer the engine is given up. */
  const call = (work, what = {}, { hand = [], patience = 120000 } = {}) => new Promise((done, failed) => {
    if (over) { failed(new Error('Stopped.')); return; }
    id += 1;
    const late = setTimeout(() => { failed(new Error('It took too long.')); end(); }, patience);
    const then = (f) => (x) => { clearTimeout(late); f(x); };
    calls.set(id, { done: then(done), failed: then(failed) });
    port1.postMessage({ id, work, with: what }, hand);
  });
  const [library, back, ...sans] = await Promise.all([text('pdf.min.mjs'), text('pdf.worker.min.mjs'), ...SANS.map((name) => part('standardFontDataUrl', name))]);
  await new Promise((done, failed) => {
    const late = setTimeout(() => failed(new Error('The PDF engine did not start.')), 20000);
    const heard = (e) => {
      if (e.source !== frame.contentWindow) return;
      clearTimeout(late);
      window.removeEventListener('message', heard);
      done();
    };
    window.addEventListener('message', heard);
    document.body.append(frame);
  });
  frame.contentWindow.postMessage('go', '*', [port2]);
  await call('start', { library, back, fonts: Object.fromEntries(SANS.map((name, i) => [name, sans[i]])) }, { patience: 30000 });
  return { call, end, get over() { return over; } };
}
