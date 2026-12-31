"""Linux, by hand after a release: a copy in ~/.local/opt/constellations made from the published AppImage of
an older version (`OLD_APPIMAGE`) updates itself from GitHub to the newest one, with the built-in address
and key, starts again, and keeps tabs and settings. Throwaway home folder; needs the internet.
`WANT` is the version that must be there afterwards."""
import hashlib, os, shutil, subprocess, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host

if host.WINDOWS:
    sys.exit('This check is for Linux.')
home = os.environ.get('FOLDER_UPDATE_HOME') or tempfile.mkdtemp(prefix='home-', dir=os.path.join(host.ROOT, 'out'))
os.environ['FOLDER_UPDATE_HOME'] = home
opt = os.path.join(home, '.local', 'opt')
folder = os.path.join(opt, 'constellations')
host.EXE = os.path.join(folder, 'constellations')
from scenario import *

V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
sha = lambda path: hashlib.sha256(open(path, 'rb').read()).hexdigest()
state = lambda names, t: wait(lambda: (lambda s: s if s and s['state'] in names else None)(V('window.__uiState.update || null')), t, 0.3)
ready = lambda: wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 40, 0.2)
want = os.environ['WANT']
os.makedirs(opt)
subprocess.run([os.path.abspath(os.environ['OLD_APPIMAGE']), '--appimage-extract'], cwd=home, check=True, stdout=subprocess.DEVNULL)
shutil.move(os.path.join(home, 'squashfs-root', 'usr', 'lib', 'constellations'), folder)
shutil.copy(os.path.join(host.ROOT, 'tools', 'installer', 'uninstall_local.sh'), os.path.join(folder, 'uninstall.sh'))
prof = tempfile.mkdtemp(prefix='cons-prof-')
os.environ['HOME'] = home
before = sha(host.EXE)
page = f'http://127.0.0.1:{SRV}/b.html'
p = launch([page], prof)
try:
    ready(); time.sleep(2)
    print('from', V('window.__uiState.programVersion'))
    bridge({'type': 'save-settings', 'settings': {'autoUpdateCheck': False, 'accent': 'Rose'}}); time.sleep(1)
    bridge({'type': 'check-updates'})
    s = state(['available', 'error', 'manual', 'uptodate'], 40)
    check('the old version is offered the new one', bool(s) and s['state'] == 'available' and s.get('version') == want, s)
    bridge({'type': 'install-update'})
    s = state(['ready', 'error'], 300)
    check('it is downloaded from GitHub, checked and unpacked', bool(s) and s['state'] == 'ready', s)
    check('the program in use is still the old one', sha(host.EXE) == before)
    bridge({'type': 'apply-update'})
    check('"Restart and install" closes the browser', wait(lambda: p.poll() is not None, 20) is not None)
    here = lambda: sum(1 for q in host.app_pids() if os.path.exists(f'/proc/{q}/exe') and os.readlink(f'/proc/{q}/exe') == host.EXE)
    check('the new version starts by itself', bool(wait(lambda: here() >= 3, 30)), here())
    check('and opens its window', bool(wait(lambda: host._x('search', '--onlyvisible', '--class', 'constellations').split(), 20)))
    check('the folder holds another program, with its uninstaller', sha(host.EXE) != before and os.path.exists(os.path.join(folder, 'uninstall.sh')))
    time.sleep(3); host.kill_all(); time.sleep(1)
    p = launch([], prof); ready(); time.sleep(2)
    check('it says the new version', V('window.__uiState.programVersion') == want, V('window.__uiState.programVersion'))
    check('settings are kept', V('window.__uiState.settings.accent') == 'Rose', V('window.__uiState.settings.accent'))
    check('the tab is kept (open or in the list of closed ones)', page in json.dumps(V('window.__uiState')), V('window.__uiState.tabs.map(t => t.url)'))
    bridge({'type': 'check-updates'})
    s = state(['uptodate', 'available', 'error', 'manual'], 40)
    check('and that it is the newest', bool(s) and s['state'] == 'uptodate', s)
    check('the old folder is removed', wait(lambda: os.listdir(opt) == ['constellations'], 45) is not None, os.listdir(opt))
finally:
    kill(p)
    host.kill_all()
    shutil.rmtree(home, ignore_errors=True)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if results and all(r[1] for r in results) else 1)
