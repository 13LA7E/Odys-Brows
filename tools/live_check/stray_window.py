"""Both OSes. Q-70: a window that Chromium opens by itself (here an extension's) is invisible, but has
Chromium's own address bar. What is typed while it is there must not reach a search engine. Real keys;
no network needed. The browser is started with an extension that opens an empty window, which has no
address that could be taken over as a tab."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

ext = tempfile.mkdtemp(prefix='cons-ext-')
open(os.path.join(ext, 'manifest.json'), 'w').write(json.dumps({
    'manifest_version': 3, 'name': 'Window Tool', 'version': '1.0', 'description': 'x', 'background': {'service_worker': 'w.js'}}))
open(os.path.join(ext, 'w.js'), 'w').write("self.open = (o) => chrome.windows.create(o).then((w) => w.id, (e) => String(e));")
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
worker = lambda: next((t['webSocketDebuggerUrl'] for t in targets() if t.get('type') == 'service_worker' and t['url'].endswith('/w.js')), None)
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
# On Windows there is no file search: from our own bar such text goes to the search engine you chose,
# which is another one than Chromium's.
bad = lambda: [t['url'] for t in targets() if ('needle' in t['url'] and not WINDOWS) or 'google.' in t['url']]


def where():
    """Who has the keyboard: for a failure on a computer nobody can look at."""
    out = {'ui': V("[document.hasFocus(), document.activeElement?.className || document.activeElement?.tagName, document.querySelector('.helm-input')?.value]"),
           'tabs': V('window.__uiState.tabs.map(t=>[t.url, t.active])'), 'ours in front': host.has_focus()}
    if WINDOWS:
        import ctypes
        u = ctypes.windll.user32; h = u.GetForegroundWindow(); name, title = (ctypes.create_unicode_buffer(200) for _ in 'ab')
        u.GetClassNameW(h, name, 200); u.GetWindowTextW(h, title, 200)
        out['front'] = [h, name.value, title.value, bool(u.IsWindowEnabled(h)), bool(u.IsWindowVisible(h))]
    for t in targets():
        if t.get('type') == 'page' and t['url'].startswith('http'):
            out[t['url'][:40]] = ev(t['webSocketDebuggerUrl'], "JSON.stringify([document.readyState, document.hasFocus(), document.activeElement?.tagName, document.activeElement?.value])")
    return out


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    bridge({'type': 'load-unpacked-extension', 'path': ext})
    check('the extension runs', wait(worker, 20))
    tabs = V('window.__uiState.tabs.length')
    for what in ({'url': 'about:blank'}, {}, {'url': 'about:blank', 'focused': True, 'type': 'popup'}, {}):
        host.focus()
        made = ev(worker(), 'self.open(%s)' % json.dumps(what), True); time.sleep(1.5)
        print('     ', what, made, [w[1:] for w in host.windows()], [t['url'] for t in targets()])
        before = where()
        host.key_now('ctrl+l'); time.sleep(0.4); after = where(); host.type_now(':needle secret'); time.sleep(0.3)
        text = V("document.querySelector('.helm-input')?.value")
        if text != ':needle secret': print('      before Ctrl+L', before, '\n      after it', after, '\n      typed', where())
        host.key_now('Return'); time.sleep(2)
        check(f'{what}: no search hears what is typed', not bad(), bad())
        check('...and it is in our own address bar', text == ':needle secret', text)
        host.key_now('Escape'); time.sleep(0.3)
    # what an extension really wants to show still comes as a tab
    host.focus()
    ev(worker(), "self.open({url: 'http://127.0.0.1:%d/c.html'})" % SRV, True)
    check('a window with an address becomes a tab of ours', wait(lambda: any('/c.html' in (u or '') for u in V('window.__uiState.tabs.map(t=>t.url)')), 15))
    # ...and the keyboard goes along with it, from one page to the next
    seen = lambda name: next((t for t in targets() if t.get('type') == 'page' and t['url'].endswith(name)), None)
    has_keys = lambda name: wait(lambda: seen(name) and ev(seen(name)['webSocketDebuggerUrl'], 'document.hasFocus()') is True, 8) is True
    bridge({'type': 'focus-window'}); host.focus()
    x, y = (host.main_window()[1] + host.main_window()[3] // 2, host.main_window()[2] + host.main_window()[4] // 2)
    host.click_at(x, y)
    check('a click gives that page the keyboard', has_keys('/c.html'), '' if has_keys('/c.html') else where())
    ev(worker(), "self.open({url: 'http://127.0.0.1:%d/a.html'})" % SRV, True)
    check('the next one an extension opens has the keyboard at once', has_keys('/a.html'), '' if has_keys('/a.html') else where())
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
