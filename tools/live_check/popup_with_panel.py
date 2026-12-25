"""Both OSes (Q-44): with an extension that has a side panel in use, a window a website opens starts at once
and the website goes on. We hold service workers at their start to help the extension's, and Chromium then
holds every opened window too, whatever our filter says: the new tab stayed blank and the page that opened it
froze under "Debugger paused in another tab" (owner report, 25 Dec 2026). Local pages, no internet."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
WITH = os.environ.get('NO_PANEL') != '1'

open(os.path.join(site, 'opener.html'), 'w').write('''<!doctype html><title>Opener</title>
<button id=window>window</button> <button id=blank>blank first</button>
<a id=link href=/child.html?link target=_blank rel=opener>link</a> <a id=apart href=/child.html?apart target=_blank>apart</a>
<script>let n = 0; setInterval(() => { document.title = 'Opener ' + (++n); }, 200);
document.getElementById('window').onclick = () => window.open('/child.html?window', 'w1', 'width=400,height=400');
document.getElementById('blank').onclick = () => { const w = window.open('', 'w2'); w.document.write('<title>Blank</title>'); setTimeout(() => { w.location = '/child.html?blank'; }, 500); };</script>''')
open(os.path.join(site, 'child.html'), 'w').write('''<!doctype html><title>...</title>child<script>document.title = 'Child ' + location.search.slice(1);</script>''')
ext = tempfile.mkdtemp(prefix='cons-ext-')
json.dump({'manifest_version': 3, 'name': 'Panel', 'version': '1.0', 'permissions': ['sidePanel'], 'side_panel': {'default_path': 'panel.html'},
           'background': {'service_worker': 'bg.js'}}, open(os.path.join(ext, 'manifest.json'), 'w'))
open(os.path.join(ext, 'bg.js'), 'w').write('self.x = 1')
open(os.path.join(ext, 'panel.html'), 'w').write('<!doctype html><title>Panel</title>panel')
titles = lambda: V('window.__uiState.tabs.map(t => t.title || "")')
count = lambda: next((int(t.split()[1]) for t in titles() if t.startswith('Opener ')), 0)

prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    if WITH:
        bridge({'type': 'load-unpacked-extension', 'path': ext}); time.sleep(3); bridge({'type': 'get-extensions'}); time.sleep(1)
        check('the extension is in use', V('window.__uiState.extensions').__str__().count("'Panel'") > 0)
    for how in ('window', 'link', 'apart', 'blank'):
        # A page of its own each time: a held one would spoil the next.
        bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/opener.html?{how}'})
        pw = wait(lambda: page_ws('opener.html?' + how), 15); time.sleep(1.2)
        first = V('window.__uiState.activeTab')
        t0 = time.time()
        try: ev(pw, "document.getElementById('%s').click()" % how, gesture=True)
        except OSError: pass            # a held page never answers
        there = wait(lambda: 'Child ' + how in titles(), 6, 0.05)
        took = round(time.time() - t0, 1)
        if os.environ.get('SHOT'):
            bridge({'type': 'show', 'view': first}); time.sleep(1); host.capture(os.environ['SHOT'] + '-' + how, 1)
        before = count(); time.sleep(1.5)
        check(f'{how}: opens at once', bool(there) and took < 3, (took, titles()))
        check(f'{how}: the page that opened it goes on', count() > before, (before, count()))
        for t in V('window.__uiState.tabs.map(t => t.id)'): bridge({'type': 'close', 'view': t})
        time.sleep(1)
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True); shutil.rmtree(ext, ignore_errors=True)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
