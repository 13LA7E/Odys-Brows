"""Q-17: the update offered right now is really downloaded from GitHub and passes every check, with
the built-in address and key. The other update checks use a local server; this one meets what only
GitHub does, such as forwarding the download to an address of more than 900 characters.
Stops at "Restart and install": nothing is installed. Needs the internet (about 200 MB)."""
import os, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
from scenario import *

work = tempfile.mkdtemp(prefix='cons-upd-')
os.environ['CONSTELLATIONS_FAKE_VERSION'] = '0.0.1'
os.environ.pop('CONSTELLATIONS_UPDATE_PUBKEY', None)
if not host.WINDOWS:
    # Only an AppImage or a copy in ~/.local/opt updates itself: pass for an AppImage.
    os.environ['APPDIR'] = os.path.dirname(os.path.realpath(host.EXE))
    os.environ['APPIMAGE'] = os.path.join(work, 'Constellations.AppImage')
    open(os.environ['APPIMAGE'], 'w').close()

state = lambda names, t: wait(lambda: (lambda s: s if s and s['state'] in names else None)(
    json.loads(ui('JSON.stringify(window.__uiState.update || null)'))), t, 0.2)
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(1)
    bridge({'type': 'save-settings', 'settings': {'autoUpdateCheck': False}}); time.sleep(0.6)
    bridge({'type': 'check-updates'})
    s = state(['available', 'error', 'manual', 'uptodate'], 40)
    check('the newest release is offered', bool(s) and s['state'] == 'available', s)
    bridge({'type': 'install-update'})
    s = state(['ready', 'error'], 300)
    check('it is downloaded from GitHub and passes every check', bool(s) and s['state'] == 'ready', s)
finally:
    kill(p)
    shutil.rmtree(work, ignore_errors=True)
    shutil.rmtree(prof, ignore_errors=True)
good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if results and good == len(results) else 1)
