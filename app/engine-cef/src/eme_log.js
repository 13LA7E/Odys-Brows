// Diagnostics for Netflix (error M7701-1003 in our engine): writes to the debug log which
// protected-video configurations a netflix.com page asks for and what the engine answers, and
// which codecs it finds unsupported. Only the kinds of media (codec names, robustness levels,
// ok / error name), never anything the page plays, and only on netflix.com. It changes nothing
// about what the page is told.
(() => {
  try {
    const host = location.hostname;
    if (location.protocol !== 'https:' || !(host === 'netflix.com' || host.endsWith('.netflix.com'))) return;
    if (globalThis.__constellationsEmeLog) return;
    globalThis.__constellationsEmeLog = true;
    let budget = 80;
    const note = (text) => {
      if (budget-- <= 0) return;
      try { console.log('[constellations] eme: ' + String(text).slice(0, 1500)); } catch { /* nothing to do */ }
    };
    const caps = (list) => (Array.isArray(list) ? list.map((c) => String(c && c.contentType) + (c && c.robustness ? ' @' + c.robustness : '')) : undefined);
    const summary = (config) => JSON.stringify({
      init: config.initDataTypes, persistent: config.persistentState, identifier: config.distinctiveIdentifier,
      sessions: config.sessionTypes, video: caps(config.videoCapabilities), audio: caps(config.audioCapabilities),
    });
    const nav = navigator;
    if (typeof nav.requestMediaKeySystemAccess === 'function') {
      const real = nav.requestMediaKeySystemAccess.bind(nav);
      nav.requestMediaKeySystemAccess = function (keySystem, configs) {
        const list = Array.isArray(configs) ? configs : [];
        note('request ' + keySystem + ' ' + list.map(summary).join(' || '));
        const answer = real(keySystem, configs);
        Promise.resolve(answer).then(
          (access) => { try { note('answer ' + keySystem + ' ok ' + summary(access.getConfiguration())); } catch { /* ignore */ } },
          (e) => note('answer ' + keySystem + ' ' + (e && e.name) + ': ' + String((e && e.message) || '').slice(0, 120)),
        );
        return answer;
      };
    }
    if (globalThis.MediaSource && typeof MediaSource.isTypeSupported === 'function') {
      const real = MediaSource.isTypeSupported.bind(MediaSource);
      const seen = new Set();
      MediaSource.isTypeSupported = function (type) {
        const ok = real(type);
        if (!ok && !seen.has(type)) { seen.add(type); note('isTypeSupported false ' + type); }
        return ok;
      };
    }
    if (globalThis.MediaKeySystemAccess && MediaKeySystemAccess.prototype.createMediaKeys) {
      const real = MediaKeySystemAccess.prototype.createMediaKeys;
      MediaKeySystemAccess.prototype.createMediaKeys = function (...args) {
        const answer = real.apply(this, args);
        Promise.resolve(answer).then(() => note('createMediaKeys ok'), (e) => note('createMediaKeys ' + (e && e.name) + ': ' + String((e && e.message) || '').slice(0, 120)));
        return answer;
      };
    }
    if (globalThis.MediaKeySession && MediaKeySession.prototype.generateRequest) {
      const real = MediaKeySession.prototype.generateRequest;
      MediaKeySession.prototype.generateRequest = function (...args) {
        const answer = real.apply(this, args);
        Promise.resolve(answer).then(() => note('generateRequest ok ' + args[0]), (e) => note('generateRequest ' + (e && e.name) + ': ' + String((e && e.message) || '').slice(0, 120)));
        return answer;
      };
    }
    note('watching this page');
  } catch { /* a page must never break because of this */ }
})();
