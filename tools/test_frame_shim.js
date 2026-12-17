// Runs app/engine-cef/src/frame_shim.js against a stand-in page and checks what it does.
// node tools/test_frame_shim.js
const fs = require('fs');
const path = require('path');
const vm = require('vm');
const source = fs.readFileSync(path.join(__dirname, '..', 'app', 'engine-cef', 'src', 'frame_shim.js'), 'utf8');
const EXTENSION = 'fcoeoabgfenejglbffodgkkbkcdhcgfn';
let failed = 0;
const check = (name, ok, detail) => { console.log((ok ? 'PASS ' : 'FAIL ') + name + (ok ? '' : ' :: ' + detail)); if (!ok) failed++; };

function frame(url, chrome) {
  const u = new URL(url);
  const logs = [];
  const window = { chrome, location: { protocol: u.protocol, hostname: u.hostname } };
  window.window = window;
  const context = vm.createContext({ window, location: window.location, console: { log: (t) => logs.push(t) }, setTimeout, Promise, Error });
  vm.runInContext(source, context);
  return { window, logs };
}
const ask = (w, id, type) => new Promise((resolve) => {
  w.chrome.runtime.sendMessage(id, { type }, (r) => resolve({ r, err: w.chrome.runtime.lastError && w.chrome.runtime.lastError.message }));
});

(async () => {
  let f = frame('https://claude.ai/cic/new?surface=cic_sidepanel', {});
  let a = await ask(f.window, EXTENSION, 'ping');
  check('claude.ai frame: ping is answered', a.r && a.r.success === true && a.r.exists === true && !a.err, JSON.stringify(a));
  a = await ask(f.window, EXTENSION, 'has_chat_tab');
  check('claude.ai frame: another ask gets "no receiver" and is logged', a.r === undefined && /Receiving end does not exist/.test(a.err || '') && f.logs.some((l) => l.includes('has_chat_tab')), JSON.stringify([a, f.logs]));
  a = await ask(f.window, 'someotherextensionid', 'ping');
  check('claude.ai frame: ping to another extension gets no receiver', a.r === undefined && !!a.err, JSON.stringify(a));
  check('claude.ai frame: lastError is cleared after the callback', f.window.chrome.runtime.lastError === undefined, String(f.window.chrome.runtime.lastError));
  const p = await f.window.chrome.runtime.sendMessage(EXTENSION, { type: 'ping' });
  check('claude.ai frame: promise form works', p && p.exists === true, JSON.stringify(p));
  let rejected = false;
  await f.window.chrome.runtime.sendMessage(EXTENSION, { type: 'nope' }).catch(() => { rejected = true; });
  check('claude.ai frame: promise form rejects for unknown asks', rejected, 'resolved');

  f = frame('https://eu.claude.ai/x', {});
  check('a subdomain of claude.ai is covered', typeof f.window.chrome.runtime.sendMessage === 'function', 'missing');
  f = frame('https://example.com/', {});
  check('another site gets nothing', f.window.chrome.runtime === undefined, 'added');
  f = frame('https://claude.ai.evil.example/', {});
  check('a look-alike host gets nothing', f.window.chrome.runtime === undefined, 'added');
  f = frame('http://claude.ai/', {});
  check('plain http gets nothing', f.window.chrome.runtime === undefined, 'added');
  const real = () => 'real';
  f = frame('https://claude.ai/', { runtime: { sendMessage: real } });
  check('a page that already has the real one is left alone', f.window.chrome.runtime.sendMessage === real, 'replaced');
  f = frame('https://claude.ai/', undefined);
  check('a page with no chrome object at all still works', typeof f.window.chrome.runtime.sendMessage === 'function', 'missing');
  console.log(failed ? `\n${failed} failed` : '\nAll passed');
  process.exit(failed ? 1 : 0);
})();
