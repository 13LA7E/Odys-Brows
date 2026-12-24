// What is put on a PDF's pages (Q-30): highlights, text, lines, pictures. They are kept in the
// page's own measure (origin at the bottom left), so they stay put when a page is turned.

const SANS = 'Arial, "Liberation Sans", Helvetica, sans-serif';
const LINE = 1.35; // pdf.js writes text lines this far apart, the first one sits one size down
const quarter = (n) => ((n % 360) + 360) % 360;

/** From the page's measure to what is seen, for one angle and size. */
export function geometry({ view: [x0, y0, x1, y1], unit = 1 }, rotation, scale = 1) {
  const s = scale * unit;
  const r = quarter(rotation);
  const flat = r % 180 === 0;
  return {
    s, r, w: (flat ? x1 - x0 : y1 - y0) * s, h: (flat ? y1 - y0 : x1 - x0) * s,
    see: (x, y) => (r === 0 ? [(x - x0) * s, (y1 - y) * s] : r === 90 ? [(y - y0) * s, (x - x0) * s] : r === 180 ? [(x1 - x) * s, (y - y0) * s] : [(y1 - y) * s, (x1 - x) * s]),
    put: (X, Y) => { const a = X / s; const b = Y / s; return r === 0 ? [x0 + a, y1 - b] : r === 90 ? [x0 + b, y0 + a] : r === 180 ? [x1 - a, y0 + b] : [x1 - b, y1 - a]; },
  };
}

const span = (points) => {
  const xs = points.map((p) => p[0]);
  const ys = points.map((p) => p[1]);
  return [Math.min(...xs), Math.min(...ys), Math.max(...xs), Math.max(...ys)];
};
/** A box seen (left, top, right, bottom) as a box of the page, and back. */
export const putBox = (g, [a, b, c, d]) => span([g.put(a, b), g.put(c, d)]);
export const seeBox = (g, [a, b, c, d]) => span([g.see(a, b), g.see(c, d)]);

// ---- highlighting words -------------------------------------------------------------

let ruler;
const measure = (text, size) => {
  ruler ||= document.createElement('canvas').getContext('2d');
  ruler.font = `${size}px ${SANS}`;
  return ruler.measureText(text).width;
};

/** The words of a page as they are seen; `corners`: bottom left, bottom right, top right, top left. */
export function seenWords(g, words) {
  return words.map(({ text, box }) => {
    const corners = [0, 2, 4, 6].map((i) => g.see(box[i], box[i + 1]));
    return { text, corners, box: span(corners) };
  });
}

/** The place in the text nearest to a point: which word item, and how far along it. */
function spot(words, x, y) {
  let best = null;
  words.forEach((w, at) => {
    const [a, b, c, d] = w.box;
    const far = Math.hypot(Math.max(a - x, 0, x - c), Math.max(b - y, 0, y - d) * 3); // the line counts more
    if (best && far >= best.far) return;
    const [p, q] = w.corners;
    const long = (q[0] - p[0]) ** 2 + (q[1] - p[1]) ** 2 || 1;
    best = { at, far, along: Math.min(1, Math.max(0, ((x - p[0]) * (q[0] - p[0]) + (y - p[1]) * (q[1] - p[1])) / long)) };
  });
  return best;
}

/** To the nearest gap between two letters. */
function letter(text, along) {
  const whole = measure(text, 100) || 1;
  let near = 0;
  for (let i = 1; i <= text.length; i += 1) {
    const edge = measure(text.slice(0, i), 100) / whole;
    if (Math.abs(edge - along) < Math.abs(near - along)) near = edge;
  }
  return near;
}

/** Whether a press here means the words, not a free box (a scanned page has none). */
export const nearWords = (words, x, y, reach) => (spot(words, x, y)?.far ?? Infinity) <= reach;

/** The boxes, as seen, over the text from one point to another; one per line, none overlapping. */
export function overWords(words, from, to) {
  let a = spot(words, ...from);
  let b = spot(words, ...to);
  if (!a || !b) return [];
  a = { at: a.at, along: letter(words[a.at].text, a.along) };
  b = { at: b.at, along: letter(words[b.at].text, b.along) };
  if (b.at < a.at || (b.at === a.at && b.along < a.along)) [a, b] = [b, a];
  const rows = [];
  for (let i = a.at; i <= b.at; i += 1) {
    const start = i === a.at ? a.along : 0;
    const end = i === b.at ? b.along : 1;
    if (end - start < 0.001) continue;
    const [p, q, r, s] = words[i].corners;
    const on = (u, v, t) => [u[0] + (v[0] - u[0]) * t, u[1] + (v[1] - u[1]) * t];
    const box = span([on(p, q, start), on(p, q, end), on(s, r, start), on(s, r, end)]);
    const last = rows.at(-1);
    const tall = box[3] - box[1];
    const shared = last ? Math.min(last[3], box[3]) - Math.max(last[1], box[1]) : 0;
    if (last && shared > tall / 2 && box[0] - last[2] < tall * 3 && last[0] - box[2] < tall * 3) {
      last.splice(0, 4, Math.min(last[0], box[0]), Math.min(last[1], box[1]), Math.max(last[2], box[2]), Math.max(last[3], box[3]));
    } else rows.push(box);
  }
  // Where two lines stand close, overlapping boxes would leave holes in the file.
  rows.forEach((one, i) => rows.slice(i + 1).forEach((two) => {
    if (Math.min(one[2], two[2]) <= Math.max(one[0], two[0]) || Math.min(one[3], two[3]) <= Math.max(one[1], two[1])) return;
    const [upper, lower] = one[1] <= two[1] ? [one, two] : [two, one];
    const middle = (upper[3] + lower[1]) / 2;
    upper[3] = middle;
    lower[1] = middle;
  }));
  return rows.filter((b2) => b2[2] - b2[0] > 0.5 && b2[3] - b2[1] > 0.5);
}

// ---- marks ----------------------------------------------------------------------------

/** What pdf.js can write as real text: the letters its Helvetica has. */
const PLAIN = /^[\n\x20-\x7e\xa0-\xff€‚ƒ„…†‡ˆ‰Š‹ŒŽ‘’“”•–—˜™š›œžŸ]*$/;

export function textSize(value, size) {
  const lines = value.split('\n');
  return [Math.max(size / 2, ...lines.map((l) => measure(l, size))) + 1, lines.length * size * LINE];
}

/** Smooth curves through the points: [x, y] first, then [x1, y1, x2, y2, x, y] each. */
export function curves(p) {
  const out = [];
  const at = (i) => p[Math.min(p.length - 1, Math.max(0, i))];
  for (let i = 0; i < p.length - 1; i += 1) {
    const [a, b, c, d] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    out.push([b[0] + (c[0] - a[0]) / 6, b[1] + (c[1] - a[1]) / 6, c[0] - (d[0] - b[0]) / 6, c[1] - (d[1] - b[1]) / 6, c[0], c[1]]);
  }
  return out;
}

/** The box a mark takes up on the page. */
export function boxOf(m) {
  if (m.type === 'highlight') return span(m.boxes.flatMap((b) => [[b[0], b[1]], [b[2], b[3]]]));
  if (m.type !== 'ink') return m.rect;
  const [a, b, c, d] = span(m.lines.flatMap((l) => [...l, ...curves(l).flatMap((k) => [[k[0], k[1]], [k[2], k[3]]])]));
  return [a - m.width, b - m.width, c + m.width, d + m.width];
}

export function moved(m, dx, dy) {
  const box = ([a, b, c, d]) => [a + dx, b + dy, c + dx, d + dy];
  if (m.type === 'highlight') return { ...m, boxes: m.boxes.map(box) };
  if (m.type === 'ink') return { ...m, lines: m.lines.map((l) => l.map(([x, y]) => [x + dx, y + dy])) };
  return { ...m, rect: box(m.rect) };
}

/** `m` made larger or smaller, with the page point `fixed` staying where it is. */
export function scaled(m, [x, y], by) {
  const p = ([a, b]) => [x + (a - x) * by, y + (b - y) * by];
  if (m.type === 'ink') return { ...m, width: m.width * by, lines: m.lines.map((l) => l.map(p)) };
  if (m.type === 'picture') return { ...m, rect: [...p(m.rect.slice(0, 2)), ...p(m.rect.slice(2))] };
  return m;
}

const write = (ctx, m, s) => {
  ctx.font = `${m.size * s}px ${SANS}`;
  ctx.textBaseline = 'alphabetic';
  ctx.fillStyle = m.color;
  m.value.split('\n').forEach((l, i) => ctx.fillText(l, 0, (1 + i * LINE) * m.size * s));
};

/** Draws one mark; `g` says where the page's points are seen. */
export function drawMark(ctx, g, m) {
  ctx.save();
  if (m.type === 'highlight') {
    ctx.globalCompositeOperation = 'multiply';
    ctx.fillStyle = m.color;
    m.boxes.forEach((b) => { const [x, y, x1, y1] = seeBox(g, b); ctx.fillRect(x, y, x1 - x, y1 - y); });
  } else if (m.type === 'ink') {
    ctx.strokeStyle = m.color;
    ctx.lineWidth = m.width * g.s;
    ctx.lineCap = 'round';
    ctx.lineJoin = 'round';
    ctx.beginPath();
    m.lines.forEach((l) => {
      ctx.moveTo(...g.see(...l[0]));
      if (l.length === 1) ctx.lineTo(...g.see(...l[0]));
      curves(l).forEach((k) => ctx.bezierCurveTo(...g.see(k[0], k[1]), ...g.see(k[2], k[3]), ...g.see(k[4], k[5])));
    });
    ctx.stroke();
  } else {
    // Its own upper left corner, and the angle it was put there at.
    const [a, b, c, d] = m.rect;
    const corner = { 0: [a, d], 90: [a, b], 180: [c, b], 270: [c, d] }[m.rotation];
    ctx.translate(...g.see(...corner));
    ctx.rotate((quarter(g.r - m.rotation) * Math.PI) / 180);
    if (m.type === 'text') write(ctx, m, g.s);
    else {
      const flat = m.rotation % 180 === 0;
      ctx.drawImage(m.canvas, 0, 0, (flat ? c - a : d - b) * g.s, (flat ? d - b : c - a) * g.s);
    }
  }
  ctx.restore();
}

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));

/** A mark as pdf.js writes it; `n`: the page's number in its file, from 0. */
export async function forFile(m, n) {
  const base = { pageIndex: n, rotation: m.rotation || 0, rect: boxOf(m), color: m.color && rgb(m.color), opacity: 1 };
  if (m.type === 'highlight') {
    return { ...base, annotationType: 9, quadPoints: m.boxes.flatMap(([a, b, c, d]) => [a, d, c, d, a, b, c, b]), outlines: m.boxes.map(([a, b, c, d]) => [a, d, c, d, c, b, a, b]) };
  }
  if (m.type === 'ink') {
    const lines = m.lines.map((l) => [NaN, NaN, NaN, NaN, ...l[0], ...curves(l).flat()]);
    return { ...base, annotationType: 15, thickness: m.width, paths: { lines, points: m.lines.map((l) => l.flat()) } };
  }
  if (m.type === 'text' && PLAIN.test(m.value)) return { ...base, annotationType: 3, fontSize: m.size, value: m.value };
  let { canvas } = m;
  if (m.type === 'text') {
    // Letters the plain font does not have (other scripts, emoji) go in as a picture.
    const [w, h] = textSize(m.value, m.size);
    canvas = document.createElement('canvas');
    const sharp = Math.min(4, 4000 / Math.max(w, h));
    canvas.width = Math.ceil(w * sharp);
    canvas.height = Math.ceil(h * sharp);
    write(canvas.getContext('2d'), m, sharp);
  }
  return { ...base, annotationType: 13, bitmap: await createImageBitmap(canvas) };
}

/** A photo of a signature: the paper becomes see-through, the pen stays. */
export function withoutPaper(canvas) {
  const ctx = canvas.getContext('2d', { willReadFrequently: true });
  const all = ctx.getImageData(0, 0, canvas.width, canvas.height);
  const d = all.data;
  for (let i = 0; i < d.length; i += 4) {
    const light = (d[i] * 3 + d[i + 1] * 6 + d[i + 2]) / 10;
    d[i + 3] = Math.round(d[i + 3] * Math.min(1, Math.max(0, (215 - light) / 60)));
  }
  ctx.putImageData(all, 0, 0);
}
