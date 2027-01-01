(() => {
  const mend = (host) => {
    const send = host?.sendMessageToEmbedder;
    if (typeof send !== 'function' || send.mended) return host;
    const mended = (text) => send.call(host, typeof text === 'string'
      ? text.replaceAll('Emulation.clearGeolocationOverride', 'Emulation.setGeolocationOverride') : text);
    mended.mended = true;
    host.sendMessageToEmbedder = mended;
    return host;
  };
  if (window.DevToolsHost) { mend(window.DevToolsHost); return; }
  // Chromium puts it there a moment later.
  let host;
  Object.defineProperty(window, 'DevToolsHost', { configurable: true, enumerable: true, get: () => host, set: (h) => { host = mend(h); } });
})();
