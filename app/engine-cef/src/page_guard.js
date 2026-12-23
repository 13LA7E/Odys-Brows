// Runs in every frame of a website before the site's own scripts (page_guard.rs).
// `gpc`: tell scripts what the Sec-GPC header tells the server. `seed`: 0 is no fingerprint
// protection; otherwise a number that belongs to this website and this run of the browser.
//
// Fingerprint protection (Q-19, D-045): what a page reads back from a drawing or a sound differs by
// an invisible amount, the same amount each time it asks but another one on every website and after
// every restart, so it can't be used to recognise the computer. A single-coloured area is left
// exactly as it is. Functions are wrapped in a Proxy, so they still say "[native code]".
((gpc, seed) => {
  'use strict';
  const define = Object.defineProperty;
  const look = Object.getOwnPropertyDescriptor;
  const call = Function.prototype.call.bind(Function.prototype.call);

  if (gpc && !('globalPrivacyControl' in Navigator.prototype)) {
    const get = { get globalPrivacyControl() { return true; } };
    define(Navigator.prototype, 'globalPrivacyControl', { ...look(get, 'globalPrivacyControl'), enumerable: true, configurable: true });
  }
  if (!seed) return;

  // `after(original, self, args)` gives the answer. One that fails must never break the page.
  const wrap = (owner, name, answer) => {
    const d = owner && look(owner, name);
    if (!d) return;
    const kind = d.value ? 'value' : 'get';
    const original = d[kind];
    if (typeof original !== 'function') return;
    d[kind] = new Proxy(original, {
      apply: (target, self, args) => answer((...a) => Reflect.apply(target, self, a.length ? a : args), self, args),
    });
    define(owner, name, d);
  };
  const quietly = (work) => { try { work(); } catch { /* the page gets the plain answer */ } };

  const mix = (a, b) => {
    let h = Math.imul(a ^ b, 0x9e3779b1);
    h ^= h >>> 15;
    h = Math.imul(h, 0x85ebca6b);
    return (h ^ (h >>> 13)) >>> 0;
  };

  // --- drawings. About one pixel in eight, only at edges, changes by one step in one colour.
  const MOST = 400000; // pixels looked at in one picture: a big photo must not become slow
  const noise = (data, width, height, left, top) => {
    if (!(data instanceof Uint8ClampedArray || data instanceof Uint8Array) || width * height < 16) return;
    const pixels = new Uint32Array(data.buffer, data.byteOffset, Math.min(width * height, data.byteLength >> 2));
    const step = Math.max(1, Math.ceil((width * height) / MOST));
    for (let y = 0; y < height; y += step) {
      let before = pixels[y * width];
      for (let x = 1; x < width; x++) {
        const at = y * width + x;
        const now = pixels[at];
        if (now !== before && now >>> 24) {
          const h = mix(mix(seed, now & 0xfefefe), ((y + top) << 16) ^ (x + left));
          if ((h & 7) === 0) pixels[at] = now ^ (1 << (((h >>> 3) % 3) * 8));
        }
        before = now;
      }
    }
  };

  const make = Document.prototype.createElement;
  const context = HTMLCanvasElement.prototype.getContext;
  const plane = globalThis.CanvasRenderingContext2D?.prototype;
  const draw = plane?.drawImage;
  const read = plane?.getImageData;
  const write = plane?.putImageData;
  const sizeOf = (c) => ({ width: c.width, height: c.height });

  // The same drawing with the noise in it; the page's own canvas stays as it is.
  const copyOf = (canvas, blank) => {
    const { width, height } = sizeOf(canvas);
    if (!width || !height || width * height > 16000000) return null;
    blank.width = width;
    blank.height = height;
    const c = call(blank instanceof HTMLCanvasElement ? context : OffscreenCanvas.prototype.getContext, blank, '2d', { willReadFrequently: true });
    const P = blank instanceof HTMLCanvasElement ? { draw, read, write } : offscreen;
    call(P.draw, c, canvas, 0, 0);
    const picture = call(P.read, c, 0, 0, width, height);
    noise(picture.data, width, height, 0, 0);
    call(P.write, c, picture, 0, 0);
    return blank;
  };
  const off = globalThis.OffscreenCanvasRenderingContext2D?.prototype;
  const offscreen = off && { draw: off.drawImage, read: off.getImageData, write: off.putImageData };

  for (const name of ['toDataURL', 'toBlob']) {
    const original = HTMLCanvasElement.prototype[name];
    wrap(HTMLCanvasElement.prototype, name, (plain, self, args) => {
      let copy = null;
      // A canvas with another site's picture in it throws here, and again below, as it should.
      quietly(() => { copy = copyOf(self, call(make, document, 'canvas')); });
      return copy ? Reflect.apply(original, copy, args) : plain();
    });
  }
  if (globalThis.OffscreenCanvas && offscreen) {
    const original = OffscreenCanvas.prototype.convertToBlob;
    wrap(OffscreenCanvas.prototype, 'convertToBlob', (plain, self, args) => {
      let copy = null;
      quietly(() => { copy = copyOf(self, new OffscreenCanvas(1, 1)); });
      return copy ? Reflect.apply(original, copy, args) : plain();
    });
  }
  for (const owner of [plane, off]) {
    wrap(owner, 'getImageData', (plain, self, args) => {
      const picture = plain();
      quietly(() => noise(picture.data, picture.width, picture.height, args[0] | 0, args[1] | 0));
      return picture;
    });
  }

  // --- the graphics card
  for (const owner of [globalThis.WebGLRenderingContext?.prototype, globalThis.WebGL2RenderingContext?.prototype]) {
    wrap(owner, 'getParameter', (plain, self, args) => {
      const real = plain();
      // UNMASKED_VENDOR_WEBGL and UNMASKED_RENDERER_WEBGL say what the plain names say.
      if (args[0] === 37445 && real) return 'WebKit';
      if (args[0] === 37446 && real) return 'WebKit WebGL';
      return real;
    });
    wrap(owner, 'readPixels', (plain, self, args) => {
      const done = plain();
      quietly(() => {
        const [x, y, width, height, format, , out] = args;
        if (format === 6408 && out && out.byteOffset % 4 === 0) noise(out, width, height, x | 0, y | 0);
      });
      return done;
    });
  }

  // --- sound: louder or quieter by a few millionths
  const gain = 1 + ((mix(seed, 0x50d) % 2000) + 100) * (seed & 1 ? 1e-8 : -1e-8) * 5;
  const scale = (samples) => {
    const end = Math.min(samples.length, 200000);
    for (let i = 0; i < end; i++) samples[i] *= gain;
  };
  if (globalThis.AudioBuffer) {
    const done = new WeakMap();
    const samplesOf = AudioBuffer.prototype.getChannelData;
    const once = (buffer, channel) => {
      const seen = done.get(buffer) || new Set();
      if (seen.has(channel)) return;
      scale(call(samplesOf, buffer, channel));
      seen.add(channel);
      done.set(buffer, seen);
    };
    wrap(AudioBuffer.prototype, 'getChannelData', (plain, self, args) => {
      const samples = plain();
      quietly(() => once(self, args[0] >>> 0));
      return samples;
    });
    wrap(AudioBuffer.prototype, 'copyFromChannel', (plain, self, args) => {
      quietly(() => once(self, args[1] >>> 0));
      return plain();
    });
  }
  if (globalThis.AnalyserNode) {
    for (const name of ['getFloatFrequencyData', 'getFloatTimeDomainData']) {
      wrap(AnalyserNode.prototype, name, (plain, self, args) => {
        const done = plain();
        quietly(() => scale(args[0]));
        return done;
      });
    }
  }

  // --- the computer: only sizes that very many computers have
  wrap(Navigator.prototype, 'hardwareConcurrency', (plain) => {
    const real = plain();
    return real >= 8 ? 8 : real >= 4 ? 4 : real;
  });
  wrap(Navigator.prototype, 'deviceMemory', (plain) => Math.min(plain(), 8));
})
