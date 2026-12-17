"""An extension's sign-in tab is not brought back after a restart (it can never be finished then:
the extension answers "this sign-in is no longer in progress"); the other tabs are."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

prof = tempfile.mkdtemp(prefix='cons-prof-')
SIGN_IN = f'http://127.0.0.1:{SRV}/oauth/authorize?client_id=x&redirect_uri=chrome-extension%3A%2F%2Fabc%2Foauth_callback.html&state=s'
URLS = lambda: json.loads(ui('JSON.stringify(window.__uiState.tabs.map(t => t.url))'))


def start():
    p = launch([], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    return p


p = start()
try:
    for u in (f'http://127.0.0.1:{SRV}/b.html', SIGN_IN, f'http://127.0.0.1:{SRV}/c.html'):
        bridge({'type': 'open', 'url': u}); time.sleep(2)
    urls = URLS()
    check('before closing, the sign-in tab is open like any other', any('oauth/authorize' in (u or '') for u in urls), urls)
    time.sleep(3)
finally:
    kill(p)

p = start()
try:
    urls = URLS()
    print('restored:', urls)
    check('the ordinary tabs came back', any('b.html' in (u or '') for u in urls) and any('c.html' in (u or '') for u in urls), urls)
    check('the stale sign-in tab did not', not any('oauth/authorize' in (u or '') for u in urls), urls)
    check('the interface is up with a tab on screen', ui('typeof window.__uiState.activeTab') in ('number', 'string'), ui('typeof window.__uiState.activeTab'))
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
