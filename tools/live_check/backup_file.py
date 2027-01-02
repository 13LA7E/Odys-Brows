"""Q-11: save a locked backup and restore it on another (new) profile: settings, bookmarks and
passwords; wrong password, two different passwords, a file that is no backup; nothing readable in it."""
import base64, glob, json, os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if not WINDOWS:
    host.fake_keyring()
os.environ['CONSTELLATIONS_TEST_AUTH'] = 'allow'  # debug builds: the system's dialog can't be clicked here
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
PASSWORD = 'a long enough one'
status = lambda: V("(window.__uiState.backup||{}).text||''")


def button(label, scope='.settings-content'):
    ui("[...document.querySelectorAll('%s button')].filter(b=>b.textContent==='%s').pop().click();1" % (scope, label)); time.sleep(0.3)


def typed(*values):
    ui("(()=>{const v=%s;[...document.querySelectorAll('.backup-box input')].forEach((i,k)=>{i.value=v[k]??'';i.dispatchEvent(new Event('input',{bubbles:true}))});return 1})()" % json.dumps(values))


def general():
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(1.5)
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(0.8)
    ui("[...document.querySelectorAll('.settings-nav button')].find(b=>b.textContent==='General').click();1"); time.sleep(0.5)


one, two = (tempfile.mkdtemp(prefix='cons-prof-') for _ in range(2))
file = None
p = launch([], one)
try:
    general()
    ui("(()=>{const s={...window.__uiState.settings,accent:'Rose',translateTo:'French'};window.__uiState.settings=s;window.odysseyBridge(JSON.stringify({type:'save-settings',settings:s}));return 1})()")
    bridge({'type': 'save-note', 'id': '00000000000000a1', 'text': 'Milk and bread', 'folder': 'Home', 'pinned': True}); time.sleep(.3)
    bridge({'type': 'vault-add', 'origin': 'https://shop.example', 'username': 'sam', 'password': 'pa55-In-The-Vault'})
    bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/a.html'}); wait(lambda: page_ws('a.html'), 10); time.sleep(0.8)
    bridge({'type': 'toggle-bookmark', 'view': V('window.__uiState.activeTab')}); time.sleep(0.8)
    general()
    button('Save')
    typed(PASSWORD, PASSWORD + 'x'); button('Save backup')
    check('two different passwords are refused', 'not the same' in status(), status())
    typed('short', 'short'); button('Save backup')
    check('a short password is refused', 'at least 10' in status(), status())
    if os.environ.get('SHOTS') and not WINDOWS:
        ui("document.querySelector('.backup-box').scrollIntoView({block:'end'});1"); time.sleep(0.4); host.capture(os.path.join(os.environ['SHOTS'], 'backup'), 1)
    typed(PASSWORD, PASSWORD); button('Save backup')
    check('the backup is saved', wait(lambda: status().startswith('Saved'), 15, 0.2), status())
    file = V("window.__uiState.backup.path")
    data = open(file, 'rb').read()
    check('nothing in it can be read', not any(w in data for w in (b'pa55', b'shop.example', b'Rose', b'a.html', b'accent', b'Milk')), len(data))
    check('the password fields are gone from the page', V("document.querySelector('.backup-box')") is None)
    if not WINDOWS:
        check('only you can read the file', oct(os.stat(file).st_mode & 0o777) == '0o600', oct(os.stat(file).st_mode & 0o777))
finally:
    kill(p)

p = launch([], two)
try:
    general()
    before = (V('window.__uiState.settings.accent'), V('(window.__uiState.bookmarks||[]).length'), V('(window.__uiState.vaultEntries||[]).length'))
    check('the other profile is new', before[0] != 'Rose' and before[1:] == (0, 0), before)

    def choose(content, name='x.backup'):
        ui("(()=>{const i=document.querySelector('.backup-file');const d=new DataTransfer();d.items.add(new File([Uint8Array.from(atob('%s'),c=>c.charCodeAt(0))],'%s'));i.files=d.files;i.dispatchEvent(new Event('change'));return 1})()" % (base64.b64encode(content).decode(), name)); time.sleep(0.6)

    choose(b'something else entirely'); typed(PASSWORD); button('Restore')
    check('another file is refused', wait(lambda: 'not a Constellations backup' in status(), 6, 0.2), status())
    choose(data); typed('the wrong password'); button('Restore')
    check('a wrong password opens nothing', wait(lambda: 'Wrong password' in status(), 10, 0.2) and V('window.__uiState.settings.accent') != 'Rose', status())
    typed(PASSWORD); button('Restore')
    check('the right one, without choosing the file again, restores all', wait(lambda: status().startswith('Restored'), 15, 0.2), status())
    time.sleep(0.8)
    check('settings', (V('window.__uiState.settings.accent'), V('window.__uiState.settings.translateTo')) == ('Rose', 'French'))
    check('bookmarks', V('(window.__uiState.bookmarks||[]).map(b=>b.url)') == [f'http://127.0.0.1:{SRV}/a.html'])
    n = [json.load(open(f)) for f in glob.glob(os.path.join(two, '**', 'notes', '*.json'), recursive=True)]
    check('notes', [(x['text'], x['folder'], x['pinned']) for x in n] == [('Milk and bread', 'Home', True)], n)
    e = V('window.__uiState.vaultEntries||[]')
    check('passwords', [(x['origin'], x['username']) for x in e] == [('shop.example', 'sam')], e)
    choose(data); typed(PASSWORD); button('Restore'); time.sleep(3)
    check('restored again: nothing twice', V('(window.__uiState.bookmarks||[]).length') == 1 and V('(window.__uiState.vaultEntries||[]).length') == 1, status())
finally:
    kill(p)
    for d in (one, two):
        shutil.rmtree(d, ignore_errors=True)
    if file and os.path.basename(file).startswith('constellations') and file.endswith('.backup') and os.path.exists(file):
        os.remove(file)

good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
