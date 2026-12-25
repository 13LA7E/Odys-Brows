"""Both OSes (Q-46): closing a pinned tab keeps the pin. The page is let go, the tab stays at its place
and loads again when chosen. A pinned tab also stays when the browser is closed the normal way (not
killed, as tab_icons.py does)."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

prof = tempfile.mkdtemp(prefix='cons-prof-')
S = lambda e: json.loads(ui(f'JSON.stringify({e})'))
here = f'http://127.0.0.1:{SRV}/'


def start():
    p = launch([], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(2)
    return p


def close_normally(p):
    bridge({'type': 'close-window'})
    end = time.time() + 15
    while time.time() < end and p.poll() is None:
        time.sleep(0.3)
    ended = p.poll() is not None
    kill(p)
    return ended


def tabs():
    return S("window.__uiState.tabs.map(t=>({id:t.id,name:(t.url||'').split('/').pop(),pinned:!!t.pinned,"
             "sleeping:!!t.sleeping,title:t.title,space:t.space}))")


def tab(name):
    return next((t for t in tabs() if t['name'] == name), None)


def names():
    return [(t['name'], t['pinned']) for t in tabs()]


def front():
    a = S('window.__uiState.activeTab')
    return next((t['name'] for t in tabs() if t['id'] == a), None)


def loaded(name):
    return any(name in t.get('url', '') for t in targets() if t.get('type') == 'page')


def open_page(name):
    bridge({'type': 'open', 'url': here + name})
    wait(lambda: tab(name) and loaded(name) and tab(name)['title'].startswith('Page'), 10, 0.2)


def menu(name):
    """Opens the tab's real right-click menu; its lines."""
    at = [t['id'] for t in tabs()].index(tab(name)['id'])
    ui(f"document.querySelectorAll('.rail-tab-btn')[{at}].dispatchEvent("
       "new MouseEvent('contextmenu',{bubbles:true,cancelable:true})); 1")
    return wait(lambda: S("[...document.querySelectorAll('.tab-menu button')].map(b=>b.textContent)"), 5, 0.2) or []


def choose(name, line):
    menu(name)
    ui(f"[...document.querySelectorAll('.tab-menu button')].find(b=>b.textContent=={json.dumps(line)})?.click(); 1")
    time.sleep(1)


p = start()
try:
    for n in ('b.html', 'c.html', 'spam.html'):
        open_page(n)
    choose('b.html', 'Pin tab')
    choose('c.html', 'Pin tab')
    check('two pinned tabs at the start', names()[:2] == [('b.html', True), ('c.html', True)], names())

    bridge({'type': 'show', 'view': tab('b.html')['id']}); time.sleep(0.8)
    bridge({'type': 'run-command', 'id': 'closeTab'}); time.sleep(1.5)
    check('Ctrl+W on a pinned tab: it stays, pinned and at its place',
          names()[:2] == [('b.html', True), ('c.html', True)], names())
    check('its page is let go', not loaded('b.html') and bool(tab('b.html') and tab('b.html')['sleeping']), tab('b.html'))
    check('it keeps its name', bool(tab('b.html')) and tab('b.html')['title'] == 'Page B', tab('b.html'))
    check('another tab is in front', front() == 'spam.html', front())
    check('it is not listed as recently closed',
          not S("(window.__uiState.closed||[]).filter(c=>c.url.includes('b.html')).length"))

    if tab('b.html'):
        bridge({'type': 'show', 'view': tab('b.html')['id']})
        check('chosen again, it loads', bool(wait(lambda: loaded('b.html') and front() == 'b.html'
              and not tab('b.html')['sleeping'], 10, 0.3)), tab('b.html'))
        choose('b.html', 'Close tab')
        check('"Close tab" in its menu keeps it too', names()[:1] == [('b.html', True)] and not loaded('b.html'), names())

    bridge({'type': 'close', 'view': tab('spam.html')['id']}); time.sleep(1.5)
    check('an ordinary tab closes as before', tab('spam.html') is None, names())
    c = tab('c.html')
    if c:
        bridge({'type': 'close', 'view': c['id']}); time.sleep(1.5)
    check('with only closed pinned tabs left, an empty tab is in front', front() == '' and not loaded('c.html')
          and [n for n, pin in names() if pin] == ['b.html', 'c.html'], (front(), names()))
    bridge({'type': 'run-command', 'id': 'closeTab'}); time.sleep(1.5)
    check('closing that one wakes no pinned tab', front() == '' and not loaded('b.html') and not loaded('c.html')
          and len(tabs()) == 3, (front(), names()))
    check('closing the browser the normal way ends it', close_normally(p))
finally:
    kill(p)

p = start()
try:
    check('after that: both still pinned, in order', names()[:2] == [('b.html', True), ('c.html', True)], names())
    if tab('b.html'):
        bridge({'type': 'show', 'view': tab('b.html')['id']})
        check('and they load when chosen', bool(wait(lambda: loaded('b.html'), 10, 0.3)))
        lines = menu('b.html')
        ui("document.dispatchEvent(new KeyboardEvent('keydown',{key:'Escape'})); 1"); time.sleep(0.3)
        check('the menu of a pinned tab can remove it for good', 'Unpin and close' in lines, lines)
        choose('b.html', 'Unpin and close')
        check('"Unpin and close" removes it', bool(wait(lambda: tab('b.html') is None, 5, 0.3)), names())
    if tab('c.html'):
        choose('c.html', 'Unpin tab')
        bridge({'type': 'close', 'view': tab('c.html')['id']}); time.sleep(1.5)
        check('unpinned, it closes like any tab', tab('c.html') is None, names())
    # The rail's own buttons (Mail, Files, ...) are not pins of yours: what they open closes for good.
    bridge({'type': 'open-pinned-site', 'name': 'Files'}); time.sleep(1.5)
    opened = S('window.__uiState.activeTab')
    bridge({'type': 'close', 'view': opened}); time.sleep(1.5)
    check('a page opened by a button of the rail closes for good', tab('files') is None and len(tabs()) <= 1, names())
finally:
    kill(p)

print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
