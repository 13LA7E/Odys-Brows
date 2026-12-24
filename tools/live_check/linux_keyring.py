"""Linux: saved passwords and AI keys against the system keyring (L-10). With no keyring, a locked
one and a slow one: clear errors, nothing stored in a readable form, a window that never freezes,
and no password shown or exported without a check that it's you.

The keyring is fake_secrets.py on the private session's bus: your own wallet is never touched."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS:
    sys.exit('This check is for Linux.')

open(os.path.join(site, 'login.html'), 'w').write(
    '<!doctype html><title>Login</title><form method=post action=/done.html><input id=u type=text name=u><br>'
    '<input id=p type=password name=p><br><button id=go type=submit>Go</button></form>')
open(os.path.join(site, 'done.html'), 'w').write('<!doctype html><title>Done</title><p>ok</p>')

# ---- a stand-in AI provider that notes the key it is sent ---------------------------
seen_keys = []


class Provider(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass

    def do_GET(self):
        seen_keys.append(self.headers.get('Authorization'))
        self.send_response(200)
        self.send_header('Content-Type', 'application/json')
        self.end_headers()
        self.wfile.write(b'{"data":[]}')


provider = TS(('127.0.0.1', 8766), Provider)
threading.Thread(target=provider.serve_forever, daemon=True).start()
CLOUD = {'provider': 'cloud', 'endpoint': 'http://127.0.0.1:8766/v1', 'model': 'm'}

S = lambda e: json.loads(ui(f'JSON.stringify({e})') or 'null')
prof = tempfile.mkdtemp(prefix='cons-prof-')
data = os.path.join(prof, 'Constellations')
os.makedirs(data)
OUT = os.path.join(ROOT, 'out', 'live')


def start():
    p = launch([], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    return p


def open_login():
    bridge({'type': 'navigate', 'view': S('window.__uiState.activeTab'), 'url': f'http://127.0.0.1:{SRV}/login.html'})
    time.sleep(2.5)
    return wait(lambda: page_ws('/login.html'), 8)


def submit(pw, user, password):
    ev(pw, "(()=>{const u=document.getElementById('u'),p=document.getElementById('p');u.value=%s;p.value=%s;"
           "u.dispatchEvent(new Event('input',{bubbles:true}));p.dispatchEvent(new Event('input',{bubbles:true}));"
           "document.getElementById('go').click()})()" % (json.dumps(user), json.dumps(password)), gesture=True)


def click_login_field(pw):
    r = json.loads(ev(pw, "JSON.stringify((()=>{const r=document.getElementById('u').getBoundingClientRect();"
                          "return {x:r.left+r.width/2,y:r.top+r.height/2}})())"))
    s = cdp.ws_connect(pw)
    for i, kind in enumerate(('mousePressed', 'mouseReleased')):
        cdp.send(s, {'id': i + 1, 'method': 'Input.dispatchMouseEvent',
                     'params': {'type': kind, 'x': r['x'], 'y': r['y'], 'button': 'left', 'clickCount': 1}})
        while cdp.recv(s).get('id') != i + 1:
            pass
    s.close()


def form(pw):
    return json.loads(ev(pw, "JSON.stringify({u:document.getElementById('u').value,p:document.getElementById('p').value})"))


def prompt(kind, t=8):
    return wait(lambda: S('(window.__uiState.prompts||[]).find(p=>p.kind=="%s")||null' % kind), t, 0.2)


def card(label):
    ui("[...document.querySelectorAll('.permission-card button')].find(b=>b.textContent===%s).click(); 1" % json.dumps(label))
    time.sleep(0.4)


def entries():
    bridge({'type': 'vault-list'})
    time.sleep(0.7)
    return S('window.__uiState.vaultEntries||[]')


def save_login(user, password):
    pw = open_login()
    submit(pw, user, password)
    assert prompt('save-login'), 'no save prompt'
    time.sleep(0.6)
    card('Save')


def on_disk(text):
    """Files of the shell's own folder that hold `text`."""
    found = []
    for folder, _dirs, files in os.walk(data):
        for name in files:
            if not os.path.isfile(os.path.join(folder, name)):
                continue   # Chromium's lock links and sockets
            with open(os.path.join(folder, name), 'rb') as f:
                if text.encode() in f.read():
                    found.append(name)
    return found


def read(name):
    try:
        with open(os.path.join(data, name)) as f:
            return f.read()
    except FileNotFoundError:
        return ''


# ---- 1. no keyring at all ----------------------------------------------------------
p = start()
try:
    save_login('alice', 'nokey-pass-1')
    err = prompt('vault-error')
    check('no keyring: saving a password says so', bool(err) and 'no keyring service' in err['text'], err)
    time.sleep(0.5)
    host.capture(os.path.join(OUT, 'keyring-error-card'))
    card('OK')
    check('OK closes the card', prompt('vault-error', 1) is None)
    check('no keyring: nothing is listed as saved', entries() == [])
    bridge({'type': 'ai-save-config', 'config': dict(CLOUD, api_key='sk-nokey-9')})
    err = prompt('vault-error')
    check('no keyring: saving an AI key says so', bool(err) and 'no keyring service' in err['text'], err)
    time.sleep(0.6)
    check('no keyring: the key is not shown as saved', S('window.__uiState.aiConfig.has_key') is False)
    check('no keyring: neither is on disk in any form we can read',
          on_disk('nokey-pass-1') == [] and on_disk('sk-nokey-9') == [] and '"key_stored": true' not in read('ai.json'),
          (on_disk('nokey-pass-1'), on_disk('sk-nokey-9')))
finally:
    kill(p)

# ---- 2. a working keyring ------------------------------------------------------------
keyring = host.fake_keyring()


def mode(text):
    with open(os.path.join(keyring, 'mode'), 'w') as f:
        f.write(text)


def calls():
    try:
        with open(os.path.join(keyring, 'calls')) as f:
            return f.read().split()
    except FileNotFoundError:
        return []


def forget_calls():
    open(os.path.join(keyring, 'calls'), 'w').close()


mode('ok')
os.remove(os.path.join(data, 'ai.json'))   # a profile that never had an AI set up
p = start()
try:
    check('a start with nothing to look up leaves the keyring alone', calls() == [], calls())
    save_login('alice', 'kept-pass-2')
    time.sleep(1.0)
    v = entries()
    check('Save stores the password in the keyring', len(v) == 1 and 'Collection.CreateItem' in calls(), v)
    check('vault.json holds a marker, not the password',
          'a2V5cmluZw==' in read('vault.json') and on_disk('kept-pass-2') == [], on_disk('kept-pass-2'))
    forget_calls()
    bridge({'type': 'vault-reveal', 'id': v[0]['id']})
    time.sleep(1.2)
    denied = S('window.__uiState.vaultAuth')
    # Nobody can answer the system's question here (linux_isolated.sh; on a real desktop it would ask you).
    check('Reveal is refused when the system cannot confirm it is you, with the reason',
          bool(denied) and "didn't confirm" in denied['message'] and S('window.__uiState.revealedPassword||null') is None, denied)
    bridge({'type': 'vault-export'})
    time.sleep(1.2)
    ex = S('window.__uiState.vaultExport')
    check('Export is refused too', ex['ok'] is False and "didn't confirm" in ex['message'], ex)
    check('neither read a password from the keyring', 'Item.GetSecret' not in calls(), calls())
    check('the password never reached the UI', 'kept-pass-2' not in ui('JSON.stringify(window.__uiState)'))

    bridge({'type': 'ai-save-config', 'config': dict(CLOUD, api_key='sk-kept-77')})
    ok = wait(lambda: S('window.__uiState.aiConfig.has_key') is True, 8)
    check('a saved AI key is shown as saved', bool(ok))
    check('ai.json notes that there is a key, not the key',
          '"key_stored": true' in read('ai.json') and on_disk('sk-kept-77') == [], on_disk('sk-kept-77'))
finally:
    kill(p)

# ---- 3. after a restart the key is read only when a request needs it ------------------
forget_calls()
p = start()
try:
    bridge({'type': 'ai-get-config'})
    time.sleep(1)
    check('after a restart the key shows as saved without opening the keyring',
          S('window.__uiState.aiConfig.has_key') is True and calls() == [], calls())
    bridge({'type': 'ai-test-connection', 'config': CLOUD})
    res = wait(lambda: S('window.__uiState.aiTestResult||null'), 10)
    check('a request reads it then and sends it', bool(res) and res['ok'] and seen_keys[-1:] == ['Bearer sk-kept-77'],
          (res, seen_keys[-1:]))

    # ---- 4. locked, and unlocked a few seconds later: nothing freezes ------------------
    pw = open_login()
    mode('locked-unlock 5')
    click_login_field(pw)
    time.sleep(1.0)
    ui('window.__uiState.chatList = null; 1')
    t0 = time.time()
    bridge({'type': 'chat-list'})
    answered = wait(lambda: S('window.__uiState.chatList') is not None, 3, 0.05)
    took = time.time() - t0
    check('while the keyring waits for its password the app still answers', bool(answered) and took < 1.0, f'{took:.2f} s')
    check('and nothing is filled yet', form(pw) == {'u': '', 'p': ''}, form(pw))
    filled = wait(lambda: form(pw) == {'u': 'alice', 'p': 'kept-pass-2'}, 10, 0.3)
    check('once unlocked, the login is filled', bool(filled), form(pw))

    # ---- 5. you moved to another site while it waited ----------------------------------
    pw = open_login()
    mode('locked-unlock 4')
    click_login_field(pw)
    time.sleep(1.0)
    bridge({'type': 'navigate', 'view': S('window.__uiState.activeTab'), 'url': f'http://localhost:{SRV}/login.html'})
    time.sleep(5.5)
    other = wait(lambda: page_ws('/login.html'), 8)
    check('a late unlock fills nothing into another site', form(other) == {'u': '', 'p': ''}, form(other))

    # ---- 6. locked and left locked -------------------------------------------------------
    mode('locked-dismiss 1')
    save_login('bob', 'locked-pass-3')
    err = prompt('vault-error', 12)
    check('a keyring left locked: saving says it is locked', bool(err) and 'locked' in err['text'], err)
    card('OK')
    time.sleep(2.5)
    # The page reports a submission more than once; the slow keyring must not ask again for it.
    check('one submission asks one question', S('window.__uiState.prompts') == [], S('window.__uiState.prompts'))
    v = entries()
    check('and adds nothing', [e['username'] for e in v] == ['alice'] and on_disk('locked-pass-3') == [], v)
    bridge({'type': 'vault-delete', 'id': v[0]['id']})
    err = prompt('vault-error', 12)
    check('deleting says so too', bool(err) and 'locked' in err['text'], err)
    card('OK')
    check('and keeps the entry rather than leaving its password behind unseen', len(entries()) == 1)

    mode('ok')
    forget_calls()
    bridge({'type': 'vault-delete', 'id': v[0]['id']})
    time.sleep(1.5)
    check('unlocked, Delete removes the entry and the password', entries() == [] and 'Item.Delete' in calls(), calls())

    # ---- 7. quitting right after Save ----------------------------------------------------
    pw = open_login()
    submit(pw, 'erin', 'quit-pass-4')
    assert prompt('save-login'), 'no save prompt'
    time.sleep(0.6)
    mode('locked-unlock 1')
    card('Save')
    host.close_request(host.main_window()[0])
    try:
        code = p.wait(timeout=10)
    except subprocess.TimeoutExpired:
        code = 'still running'
    check('closing the window right after Save quits', code == 0, code)
    check('and the password was saved first', '"erin"' in read('vault.json'), read('vault.json')[:200])
finally:
    mode('ok')
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
