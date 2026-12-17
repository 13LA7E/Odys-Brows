// claude.ai in a frame of its own (Claude's side panel is one) does not get `chrome.runtime` from
// our engine, so the page cannot ask the extension anything and says it cannot reach it. A page
// in a tab of its own gets it. This gives such a frame `chrome.runtime.sendMessage` and answers the
// one question the extension answers with a fixed reply (`ping`: it is here). Anything else it is
// asked is written to the debug log (the type only) and gets "no receiver", as before.
(() => {
  try {
    const host = location.hostname;
    if (location.protocol !== 'https:' || !(host === 'claude.ai' || host.endsWith('.claude.ai'))) return;
    const chrome = window.chrome || (window.chrome = {});
    if (chrome.runtime && chrome.runtime.sendMessage) return;
    const EXTENSION = 'fcoeoabgfenejglbffodgkkbkcdhcgfn';
    const note = (text) => { try { console.log('[constellations] frame: ' + text); } catch { /* nothing to do */ } };
    const runtime = chrome.runtime || (chrome.runtime = {});
    runtime.sendMessage = function (...args) {
      const callback = typeof args[args.length - 1] === 'function' ? args.pop() : null;
      const [id, message] = args;
      const type = message && typeof message.type === 'string' ? message.type.slice(0, 40) : typeof message;
      const known = id === EXTENSION && type === 'ping';
      note('sendMessage ' + type + (known ? ' (answered)' : ' (no answer)'));
      const reply = { success: true, exists: true };
      const failure = 'Could not establish connection. Receiving end does not exist.';
      if (callback) {
        setTimeout(() => {
          if (known) { callback(reply); return; }
          runtime.lastError = { message: failure };
          try { callback(); } finally { delete runtime.lastError; }
        });
        return undefined;
      }
      return known ? Promise.resolve(reply) : Promise.reject(new Error(failure));
    };
  } catch { /* a page must never break because of this */ }
})();
