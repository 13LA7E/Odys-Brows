"""Q-19: what websites' scripts are told. "Do not track" in the header and to scripts; and
Settings > Privacy > Fingerprint protection: a drawing, a sound and the graphics card read back
the same each time on one website, differently on another one and after a restart, also inside
another website's frame; plain colours stay exact; a site with Shields off is left alone."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

SEEN = {}
plain_get = H.do_GET
def do_GET(self):
    if 'headers.html' in self.path:
        SEEN.update({k.lower(): v for k, v in self.headers.items()})
    plain_get(self)
H.do_GET = do_GET

# What a fingerprinting script does, before anything else on the page.
open(os.path.join(site, 'print.js'), 'w').write('''
const hash = (d) => { let h = 7; for (const v of d) h = (Math.imul(h, 31) + v) | 0; return h; };
const bits = (floats) => hash(new Uint32Array(Float32Array.from(floats).buffer));
function drawing() {
  const c = document.createElement('canvas'); c.width = 240; c.height = 60;
  const x = c.getContext('2d');
  x.fillStyle = '#f60'; x.fillRect(100, 1, 62, 20); x.fillStyle = '#069'; x.font = '15px sans-serif';
  x.fillText('Cwm fjordbank glyphs vext quiz', 2, 25); x.fillStyle = 'rgba(102,204,0,.7)'; x.font = '18px serif';
  x.fillText('Cwm fjordbank glyphs vext quiz', 4, 45);
  return c;
}
async function fingerprint() {
  const out = {}, c = drawing();
  out.url = hash(new TextEncoder().encode(c.toDataURL()));
  out.again = hash(new TextEncoder().encode(c.toDataURL()));
  out.fresh = hash(new TextEncoder().encode(drawing().toDataURL()));
  out.pixels = hash(c.getContext('2d').getImageData(0, 0, 240, 60).data);
  out.blob = hash(new Uint8Array(await (await new Promise((r) => c.toBlob(r))).arrayBuffer()));
  const flat = document.createElement('canvas'); flat.width = flat.height = 50;
  const f = flat.getContext('2d'); f.fillStyle = 'rgb(12,34,56)'; f.fillRect(0, 0, 50, 50);
  out.flat = [...new Set(f.getImageData(0, 0, 50, 50).data)].sort((a, b) => a - b).join();
  const a = new OfflineAudioContext(1, 5000, 44100), o = a.createOscillator(), k = a.createDynamicsCompressor();
  o.type = 'triangle'; o.frequency.value = 10000; o.connect(k); k.connect(a.destination); o.start(0);
  const b = await a.startRendering();
  out.sound = bits(b.getChannelData(0).slice(4500)); out.soundAgain = bits(b.getChannelData(0).slice(4500));
  const g = document.createElement('canvas').getContext('webgl'), i = g && g.getExtension('WEBGL_debug_renderer_info');
  out.card = i ? g.getParameter(i.UNMASKED_RENDERER_WEBGL) : 'none';
  out.cores = navigator.hardwareConcurrency; out.memory = navigator.deviceMemory;
  out.gpc = navigator.globalPrivacyControl; out.dnt = navigator.doNotTrack;
  out.native = /native code/.test(HTMLCanvasElement.prototype.toDataURL + '') && HTMLCanvasElement.prototype.toDataURL.name === 'toDataURL';
  return out;
}
window.done = fingerprint().then((r) => (window.answers = r), (e) => (window.answers = { error: String(e) }));
''')
for n in ('print', 'headers'):
    open(os.path.join(site, n + '.html'), 'w').write('<!doctype html><title>P</title><script src="/print.js"></script>')
open(os.path.join(site, 'outer.html'), 'w').write('''<!doctype html><title>Outer</title><script>
addEventListener('message', (e) => { window.inner = e.data; });</script><iframe src="http://two.test/inner.html"></iframe>''')
open(os.path.join(site, 'inner.html'), 'w').write('<!doctype html><script src="/print.js"></script><script>done.then((r) => parent.postMessage(r, "*"))</script>')

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://localhost:{SRV}/a.html\n')
ARGS = ['--urls-file=' + os.path.join(prof, 'urls.txt'), f'--host-resolver-rules=MAP *.test:80 127.0.0.1:{SRV}']
NOISY = ('url', 'pixels', 'blob', 'sound')


def save(**changes):
    settings = json.loads(ui('JSON.stringify(window.__uiState.settings)'))
    settings.update(changes)
    ui('Object.assign(window.__uiState.settings, %s); 1' % json.dumps(changes))
    bridge({'type': 'save-settings', 'settings': settings}); time.sleep(0.8)


def look(host_name, page='print', value='window.answers'):
    mark = f'{page}.html?{time.time()}'
    bridge({'type': 'navigate', 'url': f'http://{host_name}/{mark}'})
    time.sleep(0.7)   # the first page after a change may be opened twice
    wait(lambda: page_ws(mark) and ev(page_ws(mark), f'!!({value})'), 15, 0.2)
    return ev(page_ws(mark), value) or {}


def start():
    p = launch(ARGS, prof)
    wait(lambda: ui_ws() and ui('!!(window.__uiState && window.__uiState.settings)'), 30); time.sleep(2)
    return p


p = start()
try:
    plain = look('one.test', 'headers')
    check('no error in the page', 'error' not in plain and 'url' in plain, plain)
    check('asked not to track or sell: both headers', SEEN.get('sec-gpc') == '1' and SEEN.get('dnt') == '1', {k: SEEN.get(k) for k in ('sec-gpc', 'dnt')})
    check('and scripts are told the same', plain.get('gpc') is True and plain.get('dnt') == '1', (plain.get('gpc'), plain.get('dnt')))
    other = look('two.test')
    check('off as installed: two websites see the same computer', all(plain[k] == other[k] for k in NOISY), None)

    save(fingerprintProtection=True)
    one, two = look('one.test'), look('two.test')
    check('on: the drawing and the sound are not the real ones', all(one[k] != plain[k] for k in NOISY), {k: (plain[k], one[k]) for k in NOISY})
    check('and differ between websites', all(one[k] != two[k] for k in NOISY), {k: (one[k], two[k]) for k in NOISY})
    check('asked twice, the same answer', one['url'] == one['again'] == one['fresh'] and one['sound'] == one['soundAgain'])
    same = look('one.test')
    check('opened again, the same answer', all(one[k] == same[k] for k in NOISY))
    check('a plain colour is exact', one['flat'] == '12,34,56,255', one['flat'])
    check('the graphics card has no name', one['card'] in ('WebKit WebGL', 'none') , (plain['card'], one['card']))
    check('cores and memory are common sizes', one['cores'] in (1, 2, 3, 4, 8), (plain['cores'], one['cores']))
    check('functions still look like the browser\'s own', one['native'] is True)
    cost = ev(page_ws('print.html'), '''(() => { const c = document.createElement('canvas'); c.width = 3840; c.height = 2160;
      const x = c.getContext('2d', { willReadFrequently: true });
      for (let i = 0; i < 4000; i++) { x.fillStyle = `hsl(${i} 90% 50%)`; x.fillRect(Math.random() * 3800, Math.random() * 2100, 60, 60); }
      x.getImageData(0, 0, 9, 9); const t = performance.now(); x.getImageData(0, 0, 3840, 2160); return performance.now() - t; })()''')
    check('a big picture (3840 x 2160) is still read quickly', cost < 400, f'{cost:.0f} ms')
    inner = look('one.test', 'outer', 'window.inner')
    check('inside another website, the outer one decides', all(inner[k] == one[k] for k in NOISY), {k: (inner[k], one[k], two[k]) for k in NOISY})

    ui("window.odysseyBridge(JSON.stringify({type:'toggle-shields-exception',host:'one.test'}));1"); time.sleep(1)
    bare = look('one.test')
    check('Shields off for a website: the real answers', all(bare[k] == plain[k] for k in NOISY), {k: (bare[k], plain[k]) for k in NOISY})
    check('but still asked not to track', bare['gpc'] is True)
    check('the other website is still protected', look('two.test')['url'] == two['url'])

    kill(p); p = start()
    later = look('two.test')
    check('after a restart it is still on, with another answer', all(later[k] not in (two[k], plain[k]) for k in NOISY), {k: (later[k], two[k]) for k in NOISY})
    check('and the exception holds', look('one.test')['url'] == plain['url'])
    save(globalPrivacyControl=False, fingerprintProtection=False)
    SEEN.clear()
    off = look('two.test', 'headers')
    check('both switched off: nothing is sent, said or changed', 'dnt' not in SEEN and 'sec-gpc' not in SEEN and off.get('gpc') is None and off.get('dnt') is None and off['url'] == plain['url'], (SEEN.get('dnt'), SEEN.get('sec-gpc'), off))
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)

good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
