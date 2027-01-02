// The sheet a note is written on (H8). The text is Markdown and stays Markdown; each line is drawn as what it
// is, and its signs show only where the caret stands. Every change goes through the text and not through the
// page's own editing, so undo is exact and nothing pasted can become markup.

import { el } from './workparts.js';

const PREFIX = /^(\s*)(- \[[ xX]\] |[-*+] |\d{1,4}[.)] |> |#{1,3} )/;
const PICTURE = /^!\[([^\]]*)\]\(note:([0-9a-f]{16}\.(?:png|jpg|webp))\)\s*$/;
const INLINE = /(\*\*|~~|`|\*)(?=\S)([^\n]*?\S)\1|\[([^\]\n]{1,300})\]\((https?:\/\/[^\s)]{1,2000})\)|(https?:\/\/[^\s<>"')\]]+)/;
const KEPT = 200; // steps of undo

export const pictureLine = (name, words = '') => `![${words.replace(/[[\]\n]/g, ' ')}](note:${name})`;

/** The words of a line without its signs. */
export function plain(line) {
  return line.replace(PREFIX, '').replace(/^!\[([^\]]*)\]\([^)]*\)/, '$1').replace(/\[([^\]]*)\]\([^)]*\)/g, '$1').replace(/\*\*|~~|`/g, '').trim();
}

const mark = (text) => el('span', 'mark', text);

function inline(to, text) {
  let rest = text;
  for (let m = INLINE.exec(rest); m; m = INLINE.exec(rest)) {
    if (m.index) to.append(rest.slice(0, m.index));
    if (m[1]) {
      const e = el({ '**': 'strong', '~~': 's', '`': 'code', '*': 'em' }[m[1]]);
      if (m[1] === '`') e.textContent = m[2]; else inline(e, m[2]);
      to.append(mark(m[1]), e, mark(m[1]));
    } else {
      const a = el('a', null, m[3] || m[5]);
      a.dataset.to = m[4] || m[5];
      a.title = a.dataset.to;
      if (m[3]) to.append(mark('['), a, mark(`](${m[4]})`)); else to.append(a);
    }
    rest = rest.slice(m.index + m[0].length);
  }
  if (rest) to.append(rest);
}

/** One line as what it is. `code`: it stands between ``` signs. */
function drawLine(text, code, picture) {
  const d = el('div', 'nl');
  const pic = !code && PICTURE.exec(text);
  const m = !code && !pic && PREFIX.exec(text);
  if (code) d.classList.add('code');
  if (pic) {
    d.classList.add('pic');
    const img = el('img');
    img.alt = pic[1] || 'Picture';
    img.contentEditable = 'false';
    img.draggable = false;
    picture(pic[2], img);
    d.append(img, mark(text));
  } else if (m) {
    const sign = m[2];
    const kind = sign[0] === '#' ? `h${sign.length - 1}` : sign[0] === '>' ? 'quote' : sign.startsWith('- [') ? 'task' : /\d/.test(sign) ? 'number' : 'item';
    d.classList.add(kind);
    d.style.setProperty('--in', String(Math.min(6, Math.floor(m[1].replace(/\t/g, '  ').length / 2))));
    if (kind === 'task') {
      const on = sign[3] !== ' ';
      const box = el('span', 'box');
      box.contentEditable = 'false';
      box.setAttribute('role', 'checkbox');
      box.setAttribute('aria-checked', on);
      box.setAttribute('aria-label', plain(text) || 'Empty');
      if (on) d.classList.add('done');
      d.append(box);
    }
    const sgn = mark(m[0]);
    if (kind === 'number') sgn.className = 'count';
    d.append(sgn);
    inline(d, text.slice(m[0].length));
    if (text.length === m[0].length) d.append(el('br'));
  } else if (text) inline(d, text);
  else d.append(el('br'));
  return d;
}

/**
 * @param on.change(text)        the text is another one now
 * @param on.link(url)           a link was clicked
 * @param on.pictures(files)     pictures were pasted or dropped
 * @param on.picture(name, img)  fills in a kept picture
 */
export function noteEditor(on) {
  const node = el('div', 'note-sheet');
  node.contentEditable = 'true';
  node.spellcheck = true;
  node.setAttribute('role', 'textbox');
  node.setAttribute('aria-multiline', 'true');
  node.setAttribute('aria-label', 'Note');
  let text = '';
  let sel = [0, 0];
  let keys = []; // what each drawn line was drawn from
  let back = [];
  let forth = [];
  let composing = false;
  let locked = false;

  const startOf = (at) => text.lastIndexOf('\n', at - 1) + 1;
  const endOf = (at) => { const e = text.indexOf('\n', at); return e < 0 ? text.length : e; };

  // --- between the page and the text
  const lineOf = (n) => { let x = n; while (x && x.parentNode !== node) x = x.parentNode; return x; };
  function offset(n, off) {
    if (n === node) {
      let at = 0;
      for (let i = 0; i < off && i < node.children.length; i += 1) at += node.children[i].textContent.length + 1;
      return Math.min(at, text.length);
    }
    const line = lineOf(n);
    if (!line) return text.length;
    let at = 0;
    for (let l = line.previousSibling; l; l = l.previousSibling) at += l.textContent.length + 1;
    const r = document.createRange();
    r.setStart(line, 0);
    r.setEnd(n, off);
    return Math.min(text.length, at + r.toString().length);
  }
  function spot(at) {
    let left = at;
    for (const line of node.children) {
      const n = line.textContent.length;
      if (left <= n) {
        const walk = document.createTreeWalker(line, NodeFilter.SHOW_TEXT);
        let last = null;
        for (let t = walk.nextNode(); t; t = walk.nextNode()) {
          // At the seam of two pieces the later one, so never at the end of a hidden sign.
          if (left < t.length || (left === t.length && t.parentNode.className !== 'mark')) return [t, left];
          left -= t.length;
          last = t;
        }
        const br = line.querySelector('br');
        if (br) return [line, [...line.childNodes].indexOf(br)];
        return last ? [last, last.length] : [line, 0];
      }
      left -= n + 1;
    }
    return [node, node.childNodes.length];
  }
  function read() {
    const s = document.getSelection();
    if (!s.rangeCount || !node.contains(s.anchorNode)) return sel;
    sel = [offset(s.anchorNode, s.anchorOffset), offset(s.focusNode, s.focusOffset)];
    return sel;
  }
  const range = () => [Math.min(...sel), Math.max(...sel)];
  function here() {
    const [a, b] = range();
    let at = 0;
    for (const line of node.children) {
      const end = at + line.textContent.length;
      line.classList.toggle('here', !locked && document.activeElement === node && a <= end && b >= at);
      at = end + 1;
    }
  }
  function select(a, b = a) {
    sel = [a, b];
    here();
    const s = document.getSelection();
    const [an, ao] = spot(a);
    const [fn, fo] = spot(b);
    s.setBaseAndExtent(an, ao, fn, fo);
  }

  function draw() {
    const lines = text.split('\n');
    let code = false;
    const next = lines.map((l) => { const fence = /^\s*```/.test(l); const k = (code || fence ? '`' : ' ') + l; if (fence) code = !code; return k; });
    let a = 0;
    while (a < next.length && a < keys.length && next[a] === keys[a]) a += 1;
    let z = 0;
    while (z < next.length - a && z < keys.length - a && next[next.length - 1 - z] === keys[keys.length - 1 - z]) z += 1;
    const old = [...node.children];
    old.slice(a, keys.length - z).forEach((o) => o.remove());
    const before = old[keys.length - z] || null;
    for (const k of next.slice(a, next.length - z)) node.insertBefore(drawLine(k.slice(1), k[0] === '`', on.picture), before);
    keys = next;
    node.classList.toggle('empty', !text);
  }

  // --- changes
  function change(next, a, b = a, kind = '') {
    if (next === text) { select(a, b); return; }
    const last = back.at(-1);
    const now = Date.now();
    // Letters typed in one go are one step.
    if (kind && last && last.kind === kind && now - last.time < 900 && last.end === range()[0]) { last.time = now; last.end = a; } else {
      back.push({ text, sel: [...sel], kind, time: now, end: a });
      if (back.length > KEPT) back.shift();
    }
    forth = [];
    text = next;
    draw();
    select(a, b);
    on.change(text);
  }
  const replace = (a, b, words, kind) => change(text.slice(0, a) + words + text.slice(b), a + words.length, undefined, kind);
  function step(from, to) {
    const s = from.pop();
    if (!s) return;
    to.push({ text, sel: [...sel], kind: '', time: 0 });
    text = s.text;
    draw();
    select(...s.sel);
    on.change(text);
  }

  function newLine() {
    const [a, b] = range();
    const line = text.slice(startOf(a), endOf(a));
    const m = PREFIX.exec(line);
    if (!m || a !== b || a - startOf(a) < m[0].length || m[2][0] === '#') { replace(a, b, '\n'); return; }
    // An empty one ends the list.
    if (line.length === m[0].length) { replace(startOf(a), a, ''); return; }
    const sign = m[2].startsWith('- [') ? '- [ ] ' : m[2].replace(/\d+/, (n) => String(Number(n) + 1));
    replace(a, b, `\n${m[1]}${sign}`);
  }

  function erase(e) {
    let [a, b] = range();
    if (a === b) {
      const s = startOf(a);
      const sign = PREFIX.exec(text.slice(s, endOf(a)))?.[0].length || 0;
      if (e.inputType === 'deleteContentBackward') {
        // At the start of the words the sign goes first, then the line joins the one above.
        if (sign && a - s <= sign) a = s;
        else if (a === s) a = Math.max(0, a - 1);
      }
      if (a === b) {
        const t = e.getTargetRanges()[0];
        if (t) { a = offset(t.startContainer, t.startOffset); b = offset(t.endContainer, t.endOffset); }
      }
      if (e.inputType === 'deleteContentForward' && text[a] === '\n') {
        const n = PREFIX.exec(text.slice(a + 1, endOf(a + 1)))?.[0].length || 0;
        b = a + 1 + n;
      }
    }
    replace(a, b, '', e.inputType === 'deleteContentBackward' ? 'erase' : '');
  }

  /** Takes over what the browser has changed by itself (an input method, a dictation). */
  function takeOver() {
    const now = [...node.childNodes].map((c) => c.textContent).join('\n');
    const at = document.getSelection().rangeCount ? read() : sel;
    if (now !== text) { back.push({ text, sel: [...sel], kind: '', time: 0 }); forth = []; text = now; keys = []; node.replaceChildren(); draw(); on.change(text); }
    select(...at.map((x) => Math.min(x, text.length)));
  }

  node.addEventListener('compositionstart', () => { composing = true; });
  node.addEventListener('compositionend', () => { composing = false; takeOver(); });
  node.addEventListener('input', () => { if (!composing) takeOver(); });
  node.addEventListener('beforeinput', (e) => {
    if (composing || e.isComposing) return;
    e.preventDefault();
    if (locked) return;
    read();
    const [a, b] = range();
    const t = e.inputType;
    if (t === 'insertParagraph' || t === 'insertLineBreak') newLine();
    else if (t.startsWith('delete')) erase(e);
    else if (t === 'historyUndo') step(back, forth);
    else if (t === 'historyRedo') step(forth, back);
    else if (t === 'formatBold') wrap('**');
    else if (t === 'formatItalic') wrap('*');
    else if (t.startsWith('insert')) {
      let words = (e.data ?? e.dataTransfer?.getData('text/plain') ?? '').replace(/\r\n?/g, '\n');
      if (!words) return;
      let [x, y] = [a, b];
      if (t === 'insertReplacementText' || t === 'insertFromDrop') {
        const g = e.getTargetRanges()[0];
        if (g) { x = offset(g.startContainer, g.startOffset); y = offset(g.endContainer, g.endOffset); }
      }
      // An address pasted over words makes them a link.
      if (t === 'insertFromPaste' && y > x && /^https?:\/\/\S+$/.test(words.trim()) && !text.slice(x, y).includes('\n')) words = `[${text.slice(x, y)}](${words.trim().replace(/\)/g, '%29')})`;
      replace(x, y, words, t === 'insertText' && words.length === 1 ? 'type' : '');
    }
  });

  function wrap(sign) {
    const [a, b] = range();
    const n = sign.length;
    const words = text.slice(a, b);
    if (words.includes('\n')) return;
    if (text.slice(a - n, a) === sign && text.slice(b, b + n) === sign) change(text.slice(0, a - n) + words + text.slice(b + n), a - n, b - n);
    else change(text.slice(0, a) + sign + words + sign + text.slice(b), a + n, b + n);
  }
  /** Gives every line of the selection this sign, or takes it away when all have it. */
  function lines(sign) {
    const [a, b] = range();
    const s = startOf(a);
    const e = endOf(b);
    const all = text.slice(s, e).split('\n');
    const has = (l) => (sign === '- [ ] ' ? /^\s*- \[[ xX]\] /.test(l) : l.replace(/^\s*/, '').startsWith(sign) && !(sign === '- ' && /^\s*- \[[ xX]\] /.test(l)));
    const off = all.every(has);
    const next = all.map((l) => { const m = PREFIX.exec(l); const gap = m?.[1] || ''; return gap + (off ? '' : sign) + l.slice(m?.[0].length || 0); }).join('\n');
    const end = s + next.length;
    change(text.slice(0, s) + next + text.slice(e), a === b ? end - (e - a < 0 ? 0 : e - a) : s, a === b ? undefined : end);
  }
  function toggle(at) {
    const s = startOf(at);
    const line = text.slice(s, endOf(at));
    const m = /^(\s*- \[)([ xX])\] /.exec(line);
    if (!m) return false;
    const i = s + m[1].length;
    const keep = range();
    change(`${text.slice(0, i)}${m[2] === ' ' ? 'x' : ' '}${text.slice(i + 1)}`, ...keep);
    return true;
  }
  function indent(by) {
    const [a, b] = range();
    const s = startOf(a);
    const all = text.slice(s, endOf(b)).split('\n');
    if (!all.some((l) => PREFIX.test(l))) return false;
    const next = all.map((l) => (by > 0 ? `  ${l}` : l.replace(/^(\t| {1,2})/, ''))).join('\n');
    const d = next.split('\n')[0].length - all[0].length;
    change(text.slice(0, s) + next + text.slice(endOf(b)), Math.max(s, a + d), Math.max(s, b + next.length - all.join('\n').length));
    return true;
  }

  node.addEventListener('keydown', (e) => {
    if (composing || e.isComposing || locked) return;
    const mod = e.ctrlKey || e.metaKey;
    const k = e.key.toLowerCase();
    const run = (f) => { e.preventDefault(); e.stopPropagation(); read(); f(); };
    if (mod && !e.altKey && k === 'z') run(() => (e.shiftKey ? step(forth, back) : step(back, forth)));
    else if (mod && !e.altKey && !e.shiftKey && k === 'y') run(() => step(forth, back));
    else if (mod && !e.altKey && !e.shiftKey && k === 'b') run(() => wrap('**'));
    else if (mod && !e.altKey && !e.shiftKey && k === 'i') run(() => wrap('*'));
    else if (mod && k === 'enter') run(() => toggle(sel[1]));
    else if (e.key === 'Tab' && !mod && !e.altKey) { read(); if (indent(e.shiftKey ? -1 : 1)) { e.preventDefault(); e.stopPropagation(); } }
  });
  let wasHere = null;
  node.addEventListener('mousedown', (e) => {
    wasHere = lineOf(e.target)?.classList.contains('here') ? lineOf(e.target) : null;
    if (e.target.classList?.contains('box')) e.preventDefault(); // the caret stays
  });
  node.addEventListener('click', (e) => {
    const line = lineOf(e.target);
    if (e.target.classList?.contains('box')) { if (!locked) { read(); toggle(offset(line, 0)); } return; }
    const a = e.target.closest?.('a');
    if (a && (locked || e.ctrlKey || e.metaKey || wasHere !== line)) { e.preventDefault(); on.link(a.dataset.to); }
  });
  const pictures = (e, data) => {
    const files = [...(data?.files || [])].filter((f) => f.type.startsWith('image/'));
    if (!files.length || locked) return;
    e.preventDefault();
    e.stopPropagation();
    read();
    on.pictures(files);
  };
  node.addEventListener('paste', (e) => pictures(e, e.clipboardData));
  node.addEventListener('drop', (e) => pictures(e, e.dataTransfer));
  // What is copied is the Markdown.
  for (const kind of ['copy', 'cut']) {
    node.addEventListener(kind, (e) => {
      read();
      const [a, b] = range();
      if (a === b) return;
      e.preventDefault();
      e.clipboardData.setData('text/plain', text.slice(a, b));
      if (kind === 'cut' && !locked) replace(a, b, '');
    });
  }
  document.addEventListener('selectionchange', function look() {
    if (!node.isConnected) { if (node.dataset.shown) document.removeEventListener('selectionchange', look); return; }
    node.dataset.shown = '1';
    if (!composing && document.activeElement === node) { read(); here(); }
  });
  node.addEventListener('blur', () => here());
  node.addEventListener('focus', () => { read(); here(); });

  return {
    node,
    get text() { return text; },
    set(next, lock = false) {
      text = next;
      keys = []; back = []; forth = [];
      sel = [next.length, next.length];
      locked = lock;
      node.contentEditable = lock ? 'false' : 'true';
      node.setAttribute('aria-readonly', lock);
      node.replaceChildren();
      draw();
    },
    /** At the end of the text, or where the caret was. */
    focus(end = false) { node.focus({ preventScroll: !end }); if (end) select(text.length); else select(...sel); },
    lines: (sign) => { node.focus({ preventScroll: true }); lines(sign); },
    undo: () => step(back, forth),
    redo: () => step(forth, back),
    /** A line of its own where the caret is. */
    addLine(line) {
      const at = endOf(range()[1]);
      const gap = at > 0 && text[at - 1] !== '\n' ? '\n' : '';
      change(`${text.slice(0, at)}${gap}${line}\n${text.slice(at)}`, at + gap.length + line.length + 1);
    },
  };
}
