"""Q-05: the password check-up: weak, reused and leaked passwords, what is sent for it, and that
neither a password nor its hash reaches the UI. A server of our own plays the leak service."""
import os, sys, hashlib
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
host.fake_keyring()
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
sha = lambda t: hashlib.sha1(t.encode()).hexdigest().upper()
LEAKED, REUSED, SHORT, GOOD = 'Sommer-2019-Hafen', 'Tr0ub4dor&3-again', 'abc12', 'quiet Harbour 77 lamps'
asked, down = [], []


class Leaks(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        asked.append((self.path, self.headers.get('Add-Padding')))
        if down:
            self.send_response(503); self.end_headers(); return
        body = '00000000000000000000000000000000001:4\r\n'
        if self.path == '/range/' + sha(LEAKED)[:5]: body += sha(LEAKED)[5:] + ':1234\r\n'
        if self.path == '/range/' + sha(GOOD)[:5]: body += sha(GOOD)[5:] + ':0\r\n'   # padding counts 0
        self.send_response(200); self.end_headers(); self.wfile.write(body.encode())
    def log_message(self, *a): pass


http.server.ThreadingHTTPServer.handle_error = lambda *a: None   # lookups given up half way
srv = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Leaks)
threading.Thread(target=srv.serve_forever, daemon=True).start()
os.environ['CONSTELLATIONS_TEST_LEAKS'] = 'http://127.0.0.1:%d/range/' % srv.server_port
prof = tempfile.mkdtemp(prefix='cons-prof-')
text = lambda: ui("document.querySelector('.settings-content').innerText")


def click(label, within='.settings-content'):
    ui("[...document.querySelectorAll('%s button')].filter(b => b.textContent === '%s').pop().click(); 1" % (within, label)); time.sleep(0.6)


def found():
    return V("Object.fromEntries((window.__uiState.vaultCheck.findings || []).map(f => [window.__uiState.vaultEntries.find(e => e.id === f.id).origin, [f.weak, f.sites, f.leaked]]))")


def check_up(button):
    click('Check'); said = text(); click(button, '.password-check-ask')
    wait(lambda: not V('!!(window.__uiState.vaultCheck || {}).running'), 15); time.sleep(0.5)
    return said


p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1)
    ui("[...document.querySelectorAll('.page-internal *')].filter(e => e.children.length === 0 && e.textContent === 'Passwords')[0].click(); 1"); time.sleep(0.6)
    check('no Check button while nothing is saved', 'Check' not in text())
    rows = [('leak.example', LEAKED), ('one.example', REUSED), ('two.example', REUSED), ('short.example', SHORT), ('good.example', GOOD)]
    bridge({'type': 'vault-import', 'csv': 'url,username,password\r\n' + ''.join('https://%s/,me,%s\r\n' % r for r in rows)})
    wait(lambda: len(V('window.__uiState.vaultEntries || []')) == 5, 15); time.sleep(0.5)

    said = check_up('Without leaks')
    check('it says what is sent before anything is', 'haveibeenpwned.com' in said and asked == [], said[-300:])
    names = {k.split('//')[-1].strip('/'): v for k, v in found().items()}
    check('without leaks: weak and reused ones, nothing sent', names == {'one.example': [False, 2, None], 'two.example': [False, 2, None], 'short.example': [True, 1, None]} and asked == [], [names, asked])
    check('...and it says leaks were not checked', 'Leaks were not checked' in text())

    check_up('Check')
    names = {k.split('//')[-1].strip('/'): v for k, v in found().items()}
    check('with leaks: the leaked one too, the good one not', names.get('leak.example') == [False, 1, 1234] and 'good.example' not in names and len(names) == 4, names)
    check('only five characters of each hash were sent, padded, each once', sorted(a[0] for a in asked) == sorted({'/range/' + sha(x)[:5] for _, x in rows}) and all(a[1] == 'true' for a in asked), asked)
    check('the page says why, in words', all(w in text() for w in ('4 of 5 need a new password', 'Known from a leak', 'Used on 2 sites', 'Easy to guess')), text()[-600:])
    ui("document.querySelector('.password-check').scrollIntoView(); 1")
    if not WINDOWS: host.capture(os.path.join(ROOT, 'out', 'live', 'password-check'), 1)
    everything = ui('JSON.stringify(window.__uiState)')
    check('no password and no hash reached the UI', not any(x in everything or sha(x)[:12] in everything.upper() for _, x in rows))

    down.append(1); check_up('Check')
    check('no connection: said so, the rest still works', 'Leaks were not checked' in text() and 'could not be reached' in text() and len(found()) == 3, text()[:400])
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
