"""Linux: the installed copy (tools/installer/install_local.sh, default ~/.local/opt/constellations)
starts and finds libcef.so beside itself, with no LD_LIBRARY_PATH (L-20), and loads a page.
Runs in the private session with an empty profile, so the installed copy's own data is not touched.
    python3 tools/live_check/linux_installed.py [FOLDER]"""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
folder = os.path.abspath(sys.argv[1]) if len(sys.argv) > 1 else os.path.expanduser('~/.local/opt/constellations')
host.EXE = os.path.join(folder, 'constellations')   # before `scenario`: it re-runs itself in the private session
from scenario import *

if WINDOWS:
    sys.exit('This check is for Linux.')
if not os.path.exists(host.EXE):
    sys.exit(f'Nothing installed at {folder}: run tools/installer/install_local.sh first.')

make_env = host.app_env


def without_library_path(profile):
    env = make_env(profile)
    env.pop('LD_LIBRARY_PATH', None)
    return env


host.app_env = without_library_path
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    check('the installed copy starts with no LD_LIBRARY_PATH', bool(ui_ws()))
    bridge({'type': 'navigate', 'url': f'http://127.0.0.1:{SRV}/b.html'})
    check('and loads a page', bool(wait(lambda: page_ws('b.html') and ev(page_ws('b.html'), 'document.title') == 'Page B', 20)))
    exe = os.readlink(f'/proc/{p.pid}/exe')
    check('it is the installed program', exe == host.EXE, exe)
    libs = [l.split()[-1] for l in open(f'/proc/{p.pid}/maps') if 'libcef.so' in l]
    check('and libcef.so comes from its own folder', bool(libs) and all(l.startswith(folder) for l in libs), libs[:1])
    gone = [f for f in os.listdir(folder) if f in ('include', 'cmake', 'libcef_dll', 'chrome-sandbox', 'archive.json')]
    check('no build-time CEF files are installed', not gone, gone)
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
