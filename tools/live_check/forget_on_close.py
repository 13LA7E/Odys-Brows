"""Q-13: "Forget on close" for one site: after closing and opening again its cookies, storage and
databases are gone, also the cookies of its whole domain; other sites keep theirs; it can be undone."""
import os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
prof = tempfile.mkdtemp(prefix='cons-prof-')
# *.localhost always means this computer. www.shop.localhost shares cookies with shop.localhost.
SHOP, OTHER = f'http://www.shop.localhost:{SRV}/a.html', f'http://127.0.0.1:{SRV}/b.html'
open(os.path.join(prof, 'urls.txt'), 'w').write(SHOP + '\n' + OTHER + '\n')
SET = ("document.cookie='mine=1;max-age=99999;path=/'; if(location.hostname.endsWith('shop.localhost'))document.cookie='whole=1;max-age=99999;path=/;domain=shop.localhost';"
       "localStorage.k='1'; indexedDB.open('d'); 1")
kept = lambda name: ev(page_ws(name), "document.cookie+'|'+(localStorage.k||'')")


def start():
    global p
    p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
    wait(lambda: ui_ws() and page_ws('a.html') and page_ws('b.html') and ui('!!window.__uiState.settings') is True, 40); time.sleep(1.5)


def close():
    bridge({'type': 'close-window'})
    ok = wait(lambda: p.poll() is not None, 20, 0.2)
    if not ok:
        kill(p)
    time.sleep(0.5)
    return ok


def menu(label):
    ui("(()=>{const b=[...document.querySelectorAll('.rail-tab-btn,.rail-tab-row')][0];b.dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}));return 1})()"); time.sleep(0.3)
    found = ui("(()=>{const b=[...document.querySelectorAll('.tab-menu button')].find(b=>b.textContent==='%s');b?.click();return !!b})()" % label); time.sleep(0.8)
    return found


p = None
try:
    start()
    for name in ('a.html', 'b.html'):
        ev(page_ws(name), SET)
    time.sleep(0.5)
    check('both sites keep something', 'mine=1' in kept('a.html') and 'whole=1' in kept('a.html') and 'mine=1' in kept('b.html'), (kept('a.html'), kept('b.html')))
    check('the tab menu offers it', menu('Forget on close') is True)
    check('the list has the site once', [s['kind'] for s in V('window.__uiState.sitePermissions||[]')] == ['close'], V('window.__uiState.sitePermissions||[]'))
    check('nothing is lost while it is open', 'mine=1' in kept('a.html'))
    check('it closes', close())
    start()
    check('after closing, the site is signed out: cookies and storage gone', kept('a.html') == '|', kept('a.html'))
    check('the other site keeps its own', kept('b.html') == 'mine=1|1', kept('b.html'))
    ev(page_ws('a.html'), SET); time.sleep(0.5)
    check('the choice is remembered, and can be undone', menu('Keep after closing') is True and V('window.__uiState.sitePermissions||[]') == [], V('window.__uiState.sitePermissions||[]'))
    close(); start()
    check('undone: the site keeps its things again', 'mine=1' in kept('a.html') and kept('a.html').endswith('|1'), kept('a.html'))
finally:
    if p and p.poll() is None:
        kill(p)
    shutil.rmtree(prof, ignore_errors=True)

good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
