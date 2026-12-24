// A downloaded WebP or AVIF picture becomes a JPG, or a PNG when it is see-through (Q-31).
// Anyone can have made the picture, so it is read in a sealed frame: a process of its own without
// the bridge, without network and without our files. What comes back is checked to be a picture.

import { send } from './bridge.js';
import { saveFile } from './savefile.js';

const LARGEST_SIDE = 16384;
const MOST_PIXELS = 120e6;

const FRAME = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'"><script>
onmessage = async (e) => {
  const say = (m) => parent.postMessage(m, '*');
  try {
    const bitmap = await createImageBitmap(e.data);
    const { width: w, height: h } = bitmap;
    if (Math.max(w, h) > ${LARGEST_SIDE} || w * h > ${MOST_PIXELS}) return say({});
    const canvas = new OffscreenCanvas(w, h);
    const at = canvas.getContext('2d', { willReadFrequently: true });
    at.drawImage(bitmap, 0, 0);
    bitmap.close();
    let clear = false;
    for (let y = 0; y < h && !clear; y += 256) {
      const px = at.getImageData(0, y, w, Math.min(256, h - y)).data;
      for (let i = 3; i < px.length; i += 4) if (px[i] < 255) { clear = true; break; }
    }
    const blob = await canvas.convertToBlob(clear ? { type: 'image/png' } : { type: 'image/jpeg', quality: 0.92 });
    say({ ending: clear ? 'png' : 'jpg', blob });
  } catch (_) { say({}); }
};
parent.postMessage('ready', '*');
<\/script>`;

/** The picture as { ending, blob }; rejects when it can't be read. */
function turn(blob) {
  return new Promise((done, failed) => {
    const frame = document.createElement('iframe');
    frame.sandbox = 'allow-scripts';
    frame.hidden = true;
    frame.srcdoc = FRAME;
    const end = (then, what) => { clearTimeout(late); window.removeEventListener('message', heard); frame.remove(); then(what); };
    const late = setTimeout(() => end(failed, new Error('It took too long.')), 20000);
    const heard = (e) => {
      if (e.source !== frame.contentWindow) return;
      if (e.data === 'ready') { frame.contentWindow.postMessage(blob, '*'); return; }
      if (e.data?.blob instanceof Blob) end(done, { ending: e.data.ending === 'png' ? 'png' : 'jpg', blob: e.data.blob });
      else end(failed, new Error('It could not be read.'));
    };
    window.addEventListener('message', heard);
    document.body.append(frame);
  });
}

const BEGINS = { jpg: [0xff, 0xd8, 0xff], png: [0x89, 0x50, 0x4e, 0x47] };

/** Answers the shell's `turn-picture`: with the new file, or that the old one stays. */
export async function turnPicture({ id, name, url }) {
  try {
    const answer = await fetch(url);
    const { ending, blob } = await turn(await answer.blob());
    const head = new Uint8Array(await blob.slice(0, 4).arrayBuffer());
    if (!BEGINS[ending].every((b, i) => head[i] === b)) throw new Error('Not a picture.');
    await saveFile(blob, `${name}.${ending}`, id);
  } catch (_) {
    send({ type: 'picture-kept', id });
  }
}
