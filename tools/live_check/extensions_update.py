"""Extensions update themselves (N-11): a newer version is fetched, checked against the store's
hash and started at the next launch. The store is a stand-in on this computer."""
import base64, hashlib, io, os, struct, sys, threading, zipfile
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
import crx as crx3
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

SIGNER = crx3.Key()
KEY, ID = SIGNER.spki, SIGNER.id

def manifest(version, key=True):
    m = {'manifest_version': 3, 'name': 'Update Test', 'version': version,
         'content_scripts': [{'matches': ['http://127.0.0.1/*'], 'js': ['mark.js'], 'run_at': 'document_end'}]}
    if key:
        m['key'] = base64.b64encode(KEY).decode()
    return json.dumps(m)

def mark(version): return "document.documentElement.setAttribute('data-ext', '%s')" % version

def crx(version):
    z = io.BytesIO()
    with zipfile.ZipFile(z, 'w') as f:
        f.writestr('manifest.json', manifest(version, key=False))
        f.writestr('mark.js', mark(version))
    return crx3.package(z.getvalue(), SIGNER)

STORE = {'package': crx('2.0'), 'version': '2.0', 'hash': None, 'asked': [], 'fetched': 0}

class Store(BaseHTTPRequestHandler):
    def log_message(self, *a): pass
    def do_GET(self):
        self.send_response(200); self.end_headers()
        if self.path.startswith('/pkg'):
            STORE['fetched'] += 1
            self.wfile.write(STORE['package']); return
        STORE['asked'].append(self.path)
        digest = STORE['hash'] or hashlib.sha256(STORE['package']).hexdigest()
        self.wfile.write(('<gupdate><app appid="%s" status="ok"><updatecheck codebase="http://127.0.0.1:8792/pkg" '
                          'hash_sha256="%s" status="ok" version="%s"/></app></gupdate>' % (ID, digest, STORE['version'])).encode())

srv = ThreadingHTTPServer(('127.0.0.1', 8792), Store)
threading.Thread(target=srv.serve_forever, daemon=True).start()
os.environ['CONSTELLATIONS_WEBSTORE'] = 'http://127.0.0.1:8792'
os.environ['CONSTELLATIONS_EXT_CHECK_SECS'] = '8'

prof = tempfile.mkdtemp(prefix='cons-prof-')
folder = os.path.join(prof, 'Constellations', 'extensions', ID + 'crx')
os.makedirs(folder)
open(os.path.join(folder, 'manifest.json'), 'w').write(manifest('1.0'))
open(os.path.join(folder, 'mark.js'), 'w').write(mark('1.0'))
open(os.path.join(prof, 'urls.txt'), 'w').write('http://127.0.0.1:%d/a.html\n' % SRV)

def start():
    p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    return p

def ext():
    bridge({'type': 'get-extensions'}); time.sleep(0.6)
    return (V('window.__uiState.extensions||[]') or [{}])[0]

def on_page():
    bridge({'type': 'navigate', 'view': V('window.__uiState.activeTab'), 'url': 'http://127.0.0.1:%d/b.html' % SRV}); time.sleep(2.5)
    return ev(wait(lambda: page_ws('/b.html'), 10), "document.documentElement.getAttribute('data-ext')")

p = start()
try:
    bridge({'type': 'load-unpacked-extension', 'path': folder}); time.sleep(3)
    e = ext()
    check('version 1.0 is installed under the store\'s id', e.get('version') == '1.0' and e.get('chrome_id') == ID, e)
    check('...and runs', on_page() == '1.0')
    got = wait(lambda: ext().get('pending') == '2.0', 30, 2)
    check('the newer version is downloaded by itself', bool(got), ext())
    check('...the store was asked with the id and the version', any('id%3D' + ID in a and 'v%3D1.0' in a for a in STORE['asked']), STORE['asked'][:2])
    check('...and waits beside the old one', os.path.exists(os.path.join(folder + '.new', 'manifest.json')))
    check('the running one is left alone', on_page() == '1.0')
finally:
    kill(p)

time.sleep(1)
p = start()
try:
    e = ext()
    check('after a restart it is version 2.0, same id, still on', e.get('version') == '2.0' and e.get('chrome_id') == ID and e.get('enabled') and not e.get('pending'), e)
    check('...and it is what runs', on_page() == '2.0')
    check('the old files are gone', not os.path.exists(folder + '.new') and not os.path.exists(folder + '.old'))
finally:
    kill(p)

# A package that does not match the store's hash is refused.
time.sleep(1)
STORE.update(package=crx('3.0'), version='3.0', hash='0' * 64, fetched=0)
p = start()
try:
    wait(lambda: STORE['fetched'], 30, 1); time.sleep(3)
    e = ext()
    check('a package with the wrong hash is fetched but not taken', STORE['fetched'] > 0 and not os.path.exists(folder + '.new') and e.get('version') == '2.0' and not e.get('pending'), (STORE['fetched'], e.get('version'), e.get('pending')))
finally:
    kill(p)

# A package changed after it was signed is refused, even with the hash the store names for it.
time.sleep(1)
changed = bytearray(crx('4.0')); changed[-1] ^= 1
STORE.update(package=bytes(changed), version='4.0', hash=None, fetched=0)
p = start()
try:
    wait(lambda: STORE['fetched'], 30, 1); time.sleep(3)
    e = ext()
    check('a package whose signature is wrong is fetched but not taken', STORE['fetched'] > 0 and not os.path.exists(folder + '.new') and e.get('version') == '2.0' and not e.get('pending'), (STORE['fetched'], e.get('version'), e.get('pending')))
finally:
    kill(p)
    srv.shutdown()
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
