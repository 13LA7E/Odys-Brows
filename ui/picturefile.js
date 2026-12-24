// What a picture file holds besides the picture (Q-29): the hidden details, and a JPEG without them.
// Works on bytes only; nothing here draws or sends anything.

const text = (bytes, at, n) => String.fromCharCode(...bytes.subarray(at, at + n));

/** The TIFF block with a picture's Exif details, in a JPEG, PNG or WebP. */
function exifBlock(bytes) {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  if (bytes[0] === 0xff && bytes[1] === 0xd8) {
    for (let at = 2; at + 4 <= bytes.length && bytes[at] === 0xff && bytes[at + 1] !== 0xda;) {
      const size = view.getUint16(at + 2);
      if (bytes[at + 1] === 0xe1 && text(bytes, at + 4, 6) === 'Exif\0\0') return bytes.subarray(at + 10, at + 2 + size);
      at += 2 + size;
    }
  } else if (text(bytes, 1, 3) === 'PNG') {
    for (let at = 8; at + 12 <= bytes.length;) {
      const size = view.getUint32(at);
      if (text(bytes, at + 4, 4) === 'eXIf') return bytes.subarray(at + 8, at + 8 + size);
      at += 12 + size;
    }
  } else if (text(bytes, 0, 4) === 'RIFF' && text(bytes, 8, 4) === 'WEBP') {
    for (let at = 12; at + 8 <= bytes.length;) {
      const size = view.getUint32(at + 4, true);
      if (text(bytes, at, 4) === 'EXIF') {
        const block = bytes.subarray(at + 8, at + 8 + size);
        return text(block, 0, 6) === 'Exif\0\0' ? block.subarray(6) : block;
      }
      at += 8 + size + (size & 1);
    }
  }
  return null;
}

/** { place, camera, time, turned }: what the file says about where, with what and when. */
export function hiddenDetails(bytes) {
  const found = { place: false, camera: '', time: '', turned: false };
  try {
    const block = exifBlock(bytes);
    if (!block) return found;
    const view = new DataView(block.buffer, block.byteOffset, block.byteLength);
    const little = text(block, 0, 2) === 'II';
    const entries = (at) => {
      const all = new Map();
      if (!at || at + 2 > block.length) return all;
      const count = Math.min(view.getUint16(at, little), 500);
      for (let i = 0, e = at + 2; i < count && e + 12 <= block.length; i += 1, e += 12) all.set(view.getUint16(e, little), e);
      return all;
    };
    const words = (e) => {
      if (e == null) return '';
      const n = view.getUint32(e + 4, little);
      const at = n > 4 ? view.getUint32(e + 8, little) : e + 8;
      return text(block, at, Math.min(n, 80)).split('\0')[0].trim();
    };
    const main = entries(view.getUint32(4, little));
    const more = main.has(0x8769) ? entries(view.getUint32(main.get(0x8769) + 8, little)) : new Map();
    const place = main.has(0x8825) ? entries(view.getUint32(main.get(0x8825) + 8, little)) : new Map();
    found.place = place.has(2) && place.has(4); // latitude and longitude
    found.camera = words(main.get(0x0110)) || words(main.get(0x010f));
    found.time = words(more.get(0x9003)) || words(main.get(0x0132));
    found.turned = main.has(0x0112) && view.getUint16(main.get(0x0112) + 8, little) > 1;
  } catch (_) { /* damaged details: what was read so far */ }
  return found;
}

/**
 * The same JPEG, its picture untouched, without Exif, XMP, comments and whatever follows the
 * picture (phones hide a film or a second picture there). Null when the file is odd.
 */
export function withoutDetails(bytes) {
  if (bytes[0] !== 0xff || bytes[1] !== 0xd8) return null;
  const parts = [bytes.subarray(0, 2)];
  let at = 2;
  while (at + 4 <= bytes.length) {
    if (bytes[at] !== 0xff) return null;
    const kind = bytes[at + 1];
    if (kind === 0xff) { at += 1; continue; }
    if (kind === 0xd9) break;
    let end = at + 2 + ((bytes[at + 2] << 8) | bytes[at + 3]);
    if (kind === 0xda) {
      // The picture itself: up to the next marker that is not part of it.
      while (end + 1 < bytes.length && !(bytes[end] === 0xff && bytes[end + 1] !== 0 && bytes[end + 1] !== 0xff && !(bytes[end + 1] >= 0xd0 && bytes[end + 1] <= 0xd7))) end += 1;
    }
    if (end > bytes.length) return null;
    const colours = kind === 0xe2 && text(bytes, at + 4, 11) === 'ICC_PROFILE';
    const extra = (kind >= 0xe1 && kind <= 0xef && kind !== 0xee && !colours) || kind === 0xfe;
    if (!extra) parts.push(bytes.subarray(at, end));
    at = end;
  }
  if (bytes[at] !== 0xff || bytes[at + 1] !== 0xd9) return null;
  parts.push(bytes.subarray(at, at + 2));
  return new Blob(parts, { type: 'image/jpeg' });
}
