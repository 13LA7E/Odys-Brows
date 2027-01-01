// Remembers which camera and microphone pictures and sounds a page has been given, so that the app's "Stop" ends them without loading
// the page again. What the page gets, and when, is the engine's own answer, untouched.
(() => {
  const devices = window.wrappedJSObject?.MediaDevices?.prototype, asked = devices?.getUserMedia;
  if (!asked) return; // not a page with a safe connection
  const tracks = new Set();
  const keep = exportFunction((stream) => { try { for (const t of stream.getTracks()) tracks.add(t); browser.runtime.sendMessage({ capture: true }).catch(() => {}); } catch { /* not a stream */ } }, window);
  const drop = exportFunction(() => {}, window);
  // The page's own objects, not our view of them: the engine takes nothing else.
  const plain = (x) => x?.wrappedJSObject ?? x;
  exportFunction(function getUserMedia(what) {
    const answer = plain(Reflect.apply(asked, plain(this), [plain(what)]));
    try { answer.then(keep, drop); } catch { /* the page has changed what a promise is */ }
    return answer;
  }, devices, { defineAs: 'getUserMedia' });
  browser.runtime.onMessage.addListener((m) => {
    if (m.capture !== 'stop') return;
    for (const t of tracks) try { if (t.readyState === 'live') { t.stop(); t.dispatchEvent(new window.wrappedJSObject.Event('ended')); } } catch { /* gone */ }
    tracks.clear();
  });
})();
