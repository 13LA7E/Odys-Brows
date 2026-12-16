"""Linux with KDE, by hand: needs the network and the Chrome Web Store. Plasma Browser Integration
is fetched by itself on a fresh profile, talks to its desktop half, and stays removed (N-13).

    python3 tools/live_check/linux_plasma.py
"""
import os, sys, time
os.environ['CHECK_PLASMA'] = '1'
os.environ['CONSTELLATIONS_EXT_CHECK_SECS'] = '8'
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

ID = 'cimiefiiaegbelhefglklhhakcgmhkai'
HOST = '/etc/chromium/native-messaging-hosts/org.kde.plasma.browser_integration.json'
if WINDOWS or not os.path.exists(HOST):
    print('Needs Linux with plasma-browser-integration installed.'); sys.exit(0)
os.environ.setdefault('XDG_CURRENT_DESKTOP', 'KDE')
prof = tempfile.mkdtemp(prefix='cons-prof-')
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

def descendants(root):
    parents = {}
    for n in os.listdir('/proc'):
        if n.isdigit():
            try: parents[int(n)] = int(open('/proc/%s/stat' % n).read().rsplit(')', 1)[1].split()[1])
            except (OSError, ValueError): pass
    out = [root]
    for pid in out:
        out += [c for c, q in parents.items() if q == pid and c not in out]
    return out

def helper(root):
    for pid in descendants(root):
        try:
            if b'plasma-browser-integration-host' in open('/proc/%d/cmdline' % pid, 'rb').read():
                return pid
        except OSError: pass

def extensions():
    bridge({'type': 'get-extensions'}); time.sleep(0.6)
    return V('(window.__uiState.extensions||[]).map(e=>[e.id,e.name,e.chrome_id,e.live])')

def start():
    p = launch([], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    return p

p = start()
try:
    got = wait(lambda: [e for e in extensions() if e[2] == ID and e[3]], 60, 2)
    check('it is installed by itself, under the store\'s id, and running', bool(got), extensions())
    talking = wait(lambda: helper(p.pid), 30, 1)
    check('it started its desktop helper', bool(talking), talking)
    if got:
        bridge({'type': 'remove-extension', 'id': got[0][0]}); time.sleep(2)
finally:
    kill(p)
time.sleep(1)
p = start()
try:
    time.sleep(25)
    check('removed, it stays removed', extensions() == [], extensions())
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
