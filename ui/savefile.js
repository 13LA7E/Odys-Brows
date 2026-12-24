// Hands a file our own pages made to the shell, which writes it to the downloads folder (Q-29).
// A bridge message has a size limit, so it goes in parts.

import { onMessage, send } from './bridge.js';

const PART = 720 * 1024; // a multiple of 3: the parts' base64 can be decoded one by one

const base64 = (blob) => new Promise((done, failed) => {
  const r = new FileReader();
  r.onload = () => done(r.result.slice(r.result.indexOf(',') + 1));
  r.onerror = () => failed(r.error);
  r.readAsDataURL(blob);
});

let next = 1;

/** Resolves to { path, name, size }; rejects with a sentence for the person. `turns`: the download it takes the place of. */
export async function saveFile(blob, name, turns) {
  const id = next;
  next += 1;
  const answer = new Promise((done, failed) => {
    const stop = onMessage((m) => {
      if (m.type !== 'file-saved' || m.id !== id) return;
      stop();
      if (m.error) failed(new Error(m.error)); else done(m);
    });
  });
  answer.catch(() => {}); // told to whoever awaits it below
  for (let at = 0; at === 0 || at < blob.size; at += PART) {
    const data = await base64(blob.slice(at, at + PART));
    if (!send({ type: 'save-part', id, name, first: at === 0, last: at + PART >= blob.size, turns, data })) throw new Error('Not saved.');
  }
  return answer;
}
