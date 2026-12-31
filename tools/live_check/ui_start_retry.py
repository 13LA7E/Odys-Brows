"""The interface's start-up: when the engine drops one of our own files (seen while the browser was
starting and busy; it left the window black until the next start), the page loads itself again until
everything is there, and says so when it never comes. Runs a copy of the program with an interface
folder of its own, whose files are taken away on purpose."""
import glob, os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

copy = tempfile.mkdtemp(prefix='cons-prog-')
beside = os.path.dirname(host.EXE)
if WINDOWS and os.path.exists(os.path.join(beside, 'libcef.dll')):   # the program as it is installed
    shutil.copytree(beside, copy, dirs_exist_ok=True, ignore=shutil.ignore_patterns('ui'))
else:
    for f in glob.glob(os.path.splitext(host.EXE)[0] + '*'):
        if os.path.splitext(f)[1] in ('', '.exe', '.dll'): shutil.copy2(f, copy)
folder = os.path.join(copy, 'ui')
shutil.copytree(os.path.join(host.ROOT, 'ui'), folder)
host.EXE = os.path.join(copy, os.path.basename(host.EXE))

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/a.html\nhttp://127.0.0.1:{SRV}/b.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)


def without(name, seconds):
    """Loads the interface while `name` is missing, and puts the file back after a while."""
    path = os.path.join(folder, name)
    os.rename(path, path + '.away')
    try:
        ui("setTimeout(() => location.reload(), 50), 1")
        time.sleep(seconds)
        return ui(UP), ui("sessionStorage.getItem('start-tries')"), ui("document.querySelector('[role=alert]')?.textContent")
    finally:
        os.rename(path + '.away', path)


UP = "typeof window.__uiState === 'object' && document.getElementById('app').childElementCount > 3"
try:
    check('the interface comes up', wait(lambda: ui_ws() and ui(UP), 30) is True)
    tabs = wait(lambda: (lambda n: n if n and n >= 2 else None)(ui('(window.__uiState.tabs||[]).length')), 10)
    for name in ('app.js', 'bridge.js', 'live.js', 'app.css'):
        up, tries, _ = without(name, 1.2)
        # The style is asked for while the rest is already up.
        check(f'{name} missing at first: it goes on trying', up is False or int(tries or 0) >= 1, (up, tries))
        ok = wait(lambda: ui(UP) is True and ui("sessionStorage.getItem('start-tries')") is None, 15)
        check('...and comes up as soon as the file is there', ok, ui(UP))
        check('...with its style', ui("[...document.querySelectorAll('link')].every((l) => l.sheet && l.sheet.cssRules.length)") is True)
        got = wait(lambda: ui('(window.__uiState.tabs||[]).length') == tabs, 10)
        check('...and the open tabs', got, (tabs, ui('(window.__uiState.tabs||[]).length')))
    up, tries, text = without('app.js', 20)
    check('never there: it stops trying and says what to do', tries is None and 'Reload' in (text or ''), (tries, text))
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
