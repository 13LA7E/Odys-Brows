// Reads the filter lists in a thread of its own, so that no page waits for it, and hands back what `Filters.pack` makes
// of them. All it needed goes with it when it ends.
import { Filters } from './match.js';
import { withoutAnswers } from './lists.js';

const main = new Filters(), dangers = [];
onmessage = ({ data: m }) => {
  if (m.done) {
    const all = { main: main.pack(), dangers: dangers.map(([what, f]) => [what, f.pack()]) };
    postMessage(all, [all.main, ...all.dangers.map((d) => d[1])].flatMap((p) => [p.keys.buffer, p.refs.buffer, p.at.buffer, p.text.buffer]));
    return;
  }
  main.add(m.cookies ? withoutAnswers(m.text) : m.text, !!m.trusted);
  if (m.danger) { const d = new Filters(); d.add(m.text); dangers.push([m.danger, d]); }
};
