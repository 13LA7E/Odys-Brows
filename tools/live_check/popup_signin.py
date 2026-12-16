"""Sign-in style pop-ups: the window a page opens stays joined to it (`window.opener`), sends its
answer back and closes itself. Also: what a page may not open."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

open(os.path.join(site, 'signin.html'), 'w').write('''<!doctype html><title>Sign in here</title>
<button id=b>Sign in</button><a id=plain href=/b.html target=_blank rel=noopener>plain link</a>
<script>window.got = []; addEventListener('message', e => got.push(e.data));
const popup = (url) => window.open(url, 'signin', 'width=400,height=500');
document.getElementById('b').onclick = () => popup('/answer.html');</script>''')
# The answer is sent a moment after loading, so the check can look at the pop-up first.
open(os.path.join(site, 'answer.html'), 'w').write('''<!doctype html><title>Answering</title><p>signing in
<script>window.send = () => { window.opener.postMessage('token-123', '*'); window.close(); };</script>''')

base = 'http://127.0.0.1:%d/' % SRV
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(base + 'signin.html\n')
tabs = lambda: V('window.__uiState.tabs.map(t => (t.url || "").split("/").pop())')
active = lambda: V('(window.__uiState.tabs.find(t => t.id === window.__uiState.activeTab) || {}).url || ""').split('/')[-1]

p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    pw = wait(lambda: page_ws('signin.html'), 15); time.sleep(3)

    ev(pw, "document.getElementById('b').click()", gesture=True)
    child = wait(lambda: page_ws('answer.html'), 15); time.sleep(1.5)
    check('the pop-up opens as a tab, on screen', tabs() == ['signin.html', 'answer.html'] and active() == 'answer.html', (tabs(), active()))
    check('it knows who opened it', bool(child) and ev(child, '!!window.opener') is True)
    check('it is a page window with room to show', bool(child) and ev(child, 'innerWidth') > 800, child and ev(child, 'innerWidth'))
    check('it has no bridge to the browser', ev(child, 'typeof window.odysseyBridge') == 'undefined')
    if child: ev(child, 'setTimeout(send, 200); 1')
    check('its answer reaches the page that asked', wait(lambda: ev(pw, 'got.join()') == 'token-123', 10) is not None, ev(pw, 'got.join()'))
    check('it closes itself and the page that asked is shown again', wait(lambda: tabs() == ['signin.html'] and active() == 'signin.html', 10) is not None, (tabs(), active()))

    # Many sign-in buttons open a blank window first and send it on afterwards.
    ev(pw, "const w = popup(''); w.document.write('<title>Blank</title><p>one moment'); setTimeout(() => w.location = '/answer.html', 1500)", gesture=True)
    time.sleep(0.8)
    check('a pop-up that starts blank is shown', len(tabs()) == 2 and active() != 'signin.html', (tabs(), active()))
    child = wait(lambda: page_ws('answer.html'), 15); time.sleep(1.5)
    if child: ev(child, 'setTimeout(send, 200); 1')
    check('...and can still answer when it has moved on', wait(lambda: ev(pw, 'got.length') == 2, 10) is not None and wait(lambda: len(tabs()) == 1, 10) is not None, (ev(pw, 'got.join()'), tabs()))

    ev(pw, "document.getElementById('plain').click()", gesture=True)
    other = wait(lambda: page_ws('/b.html'), 15); time.sleep(1.5)
    check('a rel=noopener link opens a tab that is not joined', bool(other) and ev(other, 'window.opener === null') is True and len(tabs()) == 2, tabs())

    bridge({'type': 'show', 'view': V('window.__uiState.tabs[0].id')}); time.sleep(1)
    n = len(tabs())
    ev(pw, "window.open('odyssey-ui://app/index.html')", gesture=True); time.sleep(2)
    check('a page cannot open the browser\'s own pages', len(tabs()) == n, tabs())
    ev(pw, "location.href = 'odyssey-ui://app/index.html'", gesture=True); time.sleep(3)
    bridged = [t['url'] for t in targets() if t.get('type') == 'page' and 'odyssey-ui' in t.get('url', '')]
    check('...nor turn into one', len(bridged) == 1, bridged)
    time.sleep(6)   # the last click's permission to open windows has run out
    ev(pw, "popup('/answer.html')"); time.sleep(2)
    check('a pop-up nobody asked for is still blocked', len(tabs()) == n, tabs())
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
