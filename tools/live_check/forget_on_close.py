"""Q-13: "Forget on close" for one site: after closing and opening again its cookies, storage and
databases are gone, also the cookies of its whole domain; other sites keep theirs; it can be undone.
Q-18: that already happens when its last tab closes, it is never in the history, the closed tabs or
the saved session, and after closing no file of the profile names it (but the rule itself)."""
import os, re, shutil, sqlite3, sys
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

    # Q-18: from here on every file is searched for the site's name.
    db = lambda: sqlite3.connect('file:%s?mode=ro' % os.path.join(prof, 'Constellations', 'history.db').replace(os.sep, '/'), uri=True).execute('SELECT url FROM visits').fetchall()
    tab = lambda name: next((t['id'] for t in V('window.__uiState.tabs') if name in (t.get('url') or '')), None)
    wait(lambda: any('shop' in u for u, in db()), 5)
    check('before: the visit is in the history', any('shop' in u for u, in db()), db())
    ev(page_ws('a.html'), SET + ";fetch('/a.html?cached').then(r=>r.text());1"); time.sleep(0.5)
    check('chosen again', menu('Forget on close') is True)
    time.sleep(1.2)
    check('its visits are gone at once, the others stay', not any('shop' in u for u, in db()) and any('b.html' in u for u, in db()), db())
    bridge({'type': 'open', 'url': SHOP.replace('www.', 'my.').replace('a.html', 'c.html')})
    wait(lambda: page_ws('c.html'), 10); time.sleep(1)
    ev(page_ws('c.html'), "localStorage.k='1';1")
    check('new visits are not written down', not any('shop' in u for u, in db()), db())
    bridge({'type': 'close', 'view': tab('a.html')}); time.sleep(1.5)
    check('one tab of the site is still open: the site stays signed in', 'whole=1' in ev(page_ws('c.html'), 'document.cookie'), ev(page_ws('c.html'), 'document.cookie'))
    bridge({'type': 'close', 'view': tab('c.html')}); time.sleep(1.5)
    check('closed tabs do not offer it', 'shop' not in ui('JSON.stringify(window.__uiState.closedTabs||[])') and 'b.html' in ui('JSON.stringify(window.__uiState.tabs)'), ui('JSON.stringify(window.__uiState.closedTabs||[])'))
    bridge({'type': 'open', 'url': SHOP}); wait(lambda: page_ws('a.html'), 10); time.sleep(1)
    check('its last tab closed: signed out, without closing the browser', kept('a.html') == '|', kept('a.html'))
    check('the other site is still signed in', kept('b.html') == 'mine=1|1', kept('b.html'))
    ev(page_ws('a.html'), SET); time.sleep(1.5)
    session = open(os.path.join(prof, 'Constellations', 'session.json'), encoding='utf-8').read()
    check('an open tab of it is not in the saved session', 'shop' not in session and 'b.html' in session, session[:300])
    check('it closes', close())
    os.remove(os.path.join(prof, 'urls.txt'))
    named = []
    for folder, _, files in os.walk(prof):
        for f in files:
            at = os.path.join(folder, f)
            # (Local storage is one file for all sites: Chromium writes deletions at its end, and tidies up later.)
            if f not in ('Preferences', 'stderr.txt') and 'leveldb' not in folder and re.search(rb'shop\.localhost|s\0h\0o\0p\0\.\0l', open(at, 'rb').read()):
                named.append(os.path.relpath(at, prof))
    check('no file of the profile names the site', named == [], named)
finally:
    if p and p.poll() is None:
        kill(p)
    shutil.rmtree(prof, ignore_errors=True)

good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
