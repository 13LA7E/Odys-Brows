// Runs app/engine-cef/src/eme_log.js against a stand-in netflix.com page. node tools/test_eme_log.js
const fs = require('fs');
const path = require('path');
const vm = require('vm');
const source = fs.readFileSync(path.join(__dirname, '..', 'app', 'engine-cef', 'src', 'eme_log.js'), 'utf8');
let failed = 0;
const check = (name, ok, detail) => { console.log((ok ? 'PASS ' : 'FAIL ') + name + (ok ? '' : ' :: ' + detail)); if (!ok) failed++; };

function page(url, { grant = true } = {}) {
  const u = new URL(url);
  const logs = [];
  const realRequest = function (keySystem, configs) {
    return grant ? Promise.resolve({ getConfiguration: () => configs[0] }) : Promise.reject(Object.assign(new Error('Unsupported keySystem or supportedConfigurations.'), { name: 'NotSupportedError' }));
  };
  const navigator = { requestMediaKeySystemAccess: realRequest };
  const MediaSource = { isTypeSupported: (t) => !t.includes('avc1') };
  const context = vm.createContext({
    location: { protocol: u.protocol, hostname: u.hostname }, navigator, MediaSource, globalThis: undefined,
    console: { log: (t) => logs.push(t) }, Promise, JSON, Set, Error, Object,
  });
  context.globalThis = context;
  vm.runInContext(source, context);
  return { navigator, MediaSource, logs, realRequest };
}
const config = { initDataTypes: ['cenc'], persistentState: 'required', videoCapabilities: [{ contentType: 'video/mp4; codecs="avc1.4d401e"', robustness: 'SW_SECURE_CRYPTO' }], audioCapabilities: [{ contentType: 'audio/mp4; codecs="mp4a.40.2"' }] };
const tick = () => new Promise((r) => setTimeout(r, 5));

(async () => {
  let p = page('https://www.netflix.com/watch/1', { grant: false });
  let failure;
  await p.navigator.requestMediaKeySystemAccess('com.widevine.alpha', [config]).catch((e) => { failure = e; });
  await tick();
  check('the page still gets the engine\'s own failure', failure && failure.name === 'NotSupportedError', String(failure));
  check('the request is logged with codecs and robustness', p.logs.some((l) => l.includes('request com.widevine.alpha') && l.includes('avc1.4d401e') && l.includes('SW_SECURE_CRYPTO') && l.includes('"persistent":"required"')), JSON.stringify(p.logs));
  check('the refusal is logged', p.logs.some((l) => l.includes('NotSupportedError')), JSON.stringify(p.logs));
  check('an unsupported codec is logged once', (p.MediaSource.isTypeSupported('video/mp4; codecs="avc1.4d401e"') === false) && (p.MediaSource.isTypeSupported('video/mp4; codecs="avc1.4d401e"') === false) && p.logs.filter((l) => l.includes('isTypeSupported false')).length === 1, JSON.stringify(p.logs));
  check('a supported codec is not logged and still answers true', p.MediaSource.isTypeSupported('video/mp4; codecs="vp09"') === true && !p.logs.some((l) => l.includes('vp09')), JSON.stringify(p.logs));

  p = page('https://www.netflix.com/watch/1', { grant: true });
  const access = await p.navigator.requestMediaKeySystemAccess('com.widevine.alpha', [config]);
  await tick();
  check('a granted request returns the engine\'s own object and logs ok', access && typeof access.getConfiguration === 'function' && p.logs.some((l) => l.includes('answer com.widevine.alpha ok')), JSON.stringify(p.logs));

  p = page('https://example.com/');
  check('another site is left alone', p.navigator.requestMediaKeySystemAccess === p.realRequest && p.logs.length === 0, JSON.stringify(p.logs));
  p = page('https://netflix.com.evil.example/');
  check('a look-alike host is left alone', p.navigator.requestMediaKeySystemAccess === p.realRequest, 'wrapped');
  p = page('https://www.netflix.com/');
  for (let i = 0; i < 200; i++) p.MediaSource.isTypeSupported('video/mp4; codecs="avc1.' + i + '"');
  check('the log is capped', p.logs.length <= 80, String(p.logs.length));
  console.log(failed ? `\n${failed} failed` : '\nAll passed');
  process.exit(failed ? 1 : 0);
})();
