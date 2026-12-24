"""Both OSes (Q-41): with an extension that has a side panel in use, a website that has a service worker of
its own opens at once, also after a restart and when its worker had stopped. We hold workers at their start
to help the extension's; the website's stayed held, and the page hung on it (YouTube blank for half a
minute and more, owner report, 24 Dec 2026). Local pages, no internet."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

os.makedirs(os.path.join(site, 'app'))
open(os.path.join(site, 'app', 'index.html'), 'w').write('''<!doctype html><title>App</title>
<script>navigator.serviceWorker.register('sw.js').then(()=>navigator.serviceWorker.ready).then(()=>{window.registered=1})</script>app''')
# As YouTube's: it answers for the page itself. Some size, so that it takes a moment to start.
open(os.path.join(site, 'app', 'sw.js'), 'w').write(
    "addEventListener('install',()=>skipWaiting());addEventListener('activate',e=>e.waitUntil(clients.claim()));"
    "addEventListener('fetch',e=>e.respondWith(fetch(e.request)));\n" + ''.join(f'function f{i}(){{return "{i:060}"}}\n' for i in range(6000)))
ext = tempfile.mkdtemp(prefix='cons-ext-')
json.dump({'manifest_version': 3, 'name': 'Panel', 'version': '1.0', 'permissions': ['sidePanel'], 'side_panel': {'default_path': 'panel.html'},
           'background': {'service_worker': 'bg.js'}}, open(os.path.join(ext, 'manifest.json'), 'w'))
open(os.path.join(ext, 'bg.js'), 'w').write('self.x = 1')
open(os.path.join(ext, 'panel.html'), 'w').write('<!doctype html><title>Panel</title>panel')
URL = f'http://127.0.0.1:{SRV}/app/index.html'
prof = tempfile.mkdtemp(prefix='cons-prof-')


def start():
    p = launch([], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    return p


def opens():
    """Seconds until the tab has the page's title, by what the UI knows (a held page answers nothing)."""
    t0 = time.time()
    bridge({'type': 'open', 'url': URL})
    ok = wait(lambda: ui("(window.__uiState.tabs.find(t=>t.id===window.__uiState.activeTab)||{}).title") == 'App', 12, 0.05)
    took = round(time.time() - t0, 1)
    return took if ok else None


def close():
    bridge({'type': 'close-window'}); p.wait(20)


p = start()
try:
    bridge({'type': 'load-unpacked-extension', 'path': ext}); time.sleep(3); bridge({'type': 'get-extensions'}); time.sleep(1)
    check('the extension is in use', ui("JSON.stringify(window.__uiState.extensions)").count('"Panel"') > 0)
    check('the site opens', opens() is not None)
    check('... and has its own worker', wait(lambda: ev(page_ws('/app/'), 'window.registered') == 1, 10))
    time.sleep(2)
    close()
finally:
    kill(p)
times = []
for _ in range(4):
    p = start()
    try:
        times.append(opens())
        time.sleep(0.5)
        close()
    finally:
        kill(p)
check('after each of 4 starts it opens at once', all(t is not None and t < 4 for t in times), times)
shutil.rmtree(prof, ignore_errors=True)
shutil.rmtree(ext, ignore_errors=True)
passed = sum(1 for r in results if r[1])
print('\nSUMMARY', passed, '/', len(results))
sys.exit(0 if passed == len(results) else 1)
