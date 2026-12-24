"""Q-17: a copy put in ~/.local/opt/constellations by install_local.sh updates itself: a signed
AppImage is downloaded, checked, unpacked, takes the folder's place and is started; the old folder
goes once nothing runs from it. Uses a throwaway home folder and a real AppImage: the newest in
out/installer (tools/installer/build_linux.sh --appimage)."""
import base64, glob, hashlib, os, shutil, subprocess, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host

if host.WINDOWS:
    sys.exit('This check is for Linux.')
images = sorted(glob.glob(os.path.join(host.ROOT, 'out', 'installer', '*.AppImage')), key=os.path.getmtime)
if not images:
    sys.exit('No AppImage in out/installer.')
image = images[-1]
os.makedirs(os.path.join(host.ROOT, 'out', 'live'), exist_ok=True)
# On the project's disk: the program is linked there, not copied (1.4 GB).
home = os.environ.get('FOLDER_UPDATE_HOME') or tempfile.mkdtemp(prefix='home-', dir=os.path.join(host.ROOT, 'out', 'live'))
os.environ['FOLDER_UPDATE_HOME'] = home
opt = os.path.join(home, '.local', 'opt')
folder = os.path.join(opt, 'constellations')
host.EXE = os.path.join(folder, 'constellations')
from scenario import *

V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
sha = lambda path: hashlib.sha256(open(path, 'rb').read()).hexdigest()
pem = os.path.join(home, 'key.pem')
subprocess.run(['openssl', 'genpkey', '-algorithm', 'ed25519', '-out', pem], check=True)
public = subprocess.run(['openssl', 'pkey', '-in', pem, '-pubout', '-outform', 'DER'], check=True, capture_output=True).stdout[-32:]
os.environ['CONSTELLATIONS_UPDATE_PUBKEY'] = base64.b64encode(public).decode()

shutil.copytree(host.cef_dir(), folder, copy_function=os.link)
os.link(os.path.join(host.ROOT, 'target', 'debug', 'constellations'), host.EXE)
shutil.copytree(os.path.join(host.ROOT, 'ui'), os.path.join(folder, 'ui'))
shutil.copy(os.path.join(host.ROOT, 'tools', 'installer', 'uninstall_local.sh'), os.path.join(folder, 'uninstall.sh'))
junk = os.path.join(home, 'junk')
open(junk, 'wb').write(b'#!/bin/sh\nexit 0\n' * 40000)


def manifest(path, url):
    size, digest = os.path.getsize(path), sha(path)
    text, sig = os.path.join(home, 'text'), os.path.join(home, 'sig')
    open(text, 'w').write(f'constellations-update/v1\n9.9.9\nlinux-x86_64\n{digest}\n{size}')
    subprocess.run(['openssl', 'pkeyutl', '-sign', '-rawin', '-inkey', pem, '-in', text, '-out', sig], check=True)
    return json.dumps({'version': '9.9.9', 'notes': '', 'platforms': {'linux-x86_64': {
        'url': url, 'sha256': digest, 'size': size, 'signature': base64.b64encode(open(sig, 'rb').read()).decode()}}}).encode()


BASE = 'http://127.0.0.1:8777'
# GitHub forwards a download to an address of more than 900 characters.
LONG = '/github?' + 'a' * 1500
FILES = {'/good.json': manifest(image, BASE + '/forward'), '/junk.json': manifest(junk, BASE + '/junk'),
         LONG: open(image, 'rb').read(), '/junk': open(junk, 'rb').read()}


class H(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass

    def do_GET(self):
        if self.path == '/forward':
            self.send_response(302)
            self.send_header('Location', LONG)
            self.send_header('Content-Length', '0')
            self.end_headers()
            return
        body = FILES.get(self.path)
        self.send_response(200 if body else 404)
        self.send_header('Content-Length', str(len(body or b'')))
        self.end_headers()
        self.wfile.write(body or b'')


server = TS(('127.0.0.1', 8777), H)
threading.Thread(target=server.serve_forever, daemon=True).start()


def update(which):
    bridge({'type': 'save-settings', 'settings': {'updateUrl': f'{BASE}/{which}.json', 'autoUpdateCheck': False}}); time.sleep(0.6)
    bridge({'type': 'check-updates'})
    state = lambda *names: wait(lambda: (lambda s: s if s and s['state'] in names else None)(V('window.__uiState.update || null')), 60, 0.2)
    found = state('available', 'error', 'manual', 'uptodate')
    if found['state'] != 'available':
        return found
    bridge({'type': 'install-update'})
    return state('ready', 'error')


def running():
    """{program file: how many processes} of what this check started."""
    seen = {}
    for q in host.app_pids():
        try:
            exe = os.readlink(f'/proc/{q}/exe')
            seen[exe] = seen.get(exe, 0) + 1
        except OSError:
            pass
    return seen


prof = tempfile.mkdtemp(prefix='cons-prof-')
os.environ['HOME'] = home
before = sha(host.EXE)
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(1)
    s = update('junk')
    check('a signed file that is no program is refused', s['state'] == 'error' and 'unpacked' in s['message'], s)
    check('and nothing changed', sha(host.EXE) == before and sorted(os.listdir(opt)) == ['constellations'], os.listdir(opt))
    s = update('good')
    check('the real one is downloaded and unpacked', s['state'] == 'ready', s)
    check('the program in use is still the old one', sha(host.EXE) == before)
    check('the downloaded file is gone', not [f for _, _, n in os.walk(prof) for f in n if f.endswith('.AppImage')])
    bridge({'type': 'apply-update'})
    check('Restart and install closes the browser', wait(lambda: p.poll() is not None, 20) is not None)
    check('the folder holds the new version, with its uninstaller', sha(host.EXE) != before and os.path.exists(os.path.join(folder, 'uninstall.sh')))
    check('which starts by itself', bool(wait(lambda: running().get(host.EXE, 0) >= 3, 20)), running())
    check('and opens its window', bool(wait(lambda: host._x('search', '--onlyvisible', '--class', 'constellations').split(), 20)))
    check('nothing runs from the old folder', not any('constellations-old' in e for e in running()), running())
    host.kill_all(); time.sleep(1)
    # The next start clears the old folder. Ours stands in, as the AppImage may be older than this.
    os.remove(host.EXE); os.link(os.path.join(host.ROOT, 'target', 'debug', 'constellations'), host.EXE)
    os.remove(os.path.join(folder, 'libcef.so')); os.link(os.path.join(host.cef_dir(), 'libcef.so'), os.path.join(folder, 'libcef.so'))
    shutil.rmtree(prof); os.mkdir(prof)
    p = launch([], prof)
    check('the old folder is removed later', wait(lambda: os.listdir(opt) == ['constellations'], 45) is not None, os.listdir(opt))
finally:
    kill(p)
    host.kill_all()
    shutil.rmtree(home, ignore_errors=True)
    shutil.rmtree(prof, ignore_errors=True)

good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
