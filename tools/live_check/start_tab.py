"""Both OSes: a fresh start is on an empty tab with the address bar ready (owner, 16 Dec 2026).
Restored tabs stay in the trail, empty tabs do not pile up, and a start with an address shows
that address instead."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

prof = tempfile.mkdtemp(prefix='cons-prof-')
S = lambda e: ui(f'JSON.stringify({e})')


def start(args=()):
    p = launch(list(args), prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    return p


def state():
    s = json.loads(S('{tabs:window.__uiState.tabs.map(t=>({id:t.id,url:t.url||""})),'
                     'active:window.__uiState.activeTab}'))
    s['front'] = next((t['url'] for t in s['tabs'] if t['id'] == s['active']), None)
    return s


def address_bar_ready():
    return ui("!!document.activeElement && document.activeElement.classList.contains('helm-input')"
              " && document.hasFocus()")


def blank(url):
    return url in ('', 'about:blank')


def on_new_tab(label, tabs):
    s = state()
    check(f'{label}: {tabs} tab(s)', len(s['tabs']) == tabs, s['tabs'])
    check(f'{label}: an empty tab is in front', s['front'] is not None and blank(s['front']), s['front'])
    check(f'{label}: the address bar has the keyboard', address_bar_ready())


a = f'http://127.0.0.1:{SRV}/a.html'
b = f'http://127.0.0.1:{SRV}/b.html'

p = start()
try:
    on_new_tab('first start', 1)
    if not WINDOWS:
        host.type_text('typed')
        time.sleep(1)
        value = ui("document.querySelector('.helm-input')?.value")
        check('first start: typing goes into the address bar', value == 'typed', value)
        host.press('Escape')
        time.sleep(0.5)
    bridge({'type': 'navigate', 'url': a})
    wait(lambda: page_ws('a.html'), 10)
    time.sleep(3)
finally:
    kill(p)

p = start()
try:
    on_new_tab('next start', 2)
    loaded = [t['url'] for t in targets() if t.get('type') == 'page' and t.get('url', '').startswith('http')]
    check('next start: the restored page loads only when shown', not loaded, loaded)
    check('next start: the last page is still in the trail', any(t['url'] == a for t in state()['tabs']))
    time.sleep(2)
finally:
    kill(p)

p = start()
try:
    on_new_tab('start after that: empty tabs do not pile up', 2)
    time.sleep(2)
finally:
    kill(p)

p = start([b])
try:
    s = state()
    check('start with an address: that page is in front', s['front'] == b, s['front'])
finally:
    kill(p)

print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
