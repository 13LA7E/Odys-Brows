"""Both OSes. Q-70: our interface does not load (its files are gone, a script never comes, its process
ended). A page from inside the program says so and has a button to try again. Until then nothing
that is typed goes anywhere: no address bar of Chromium's, no search, nothing on the disk. Real keys
and clicks, with a copy of the program whose interface folder is taken away on purpose."""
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
# A development build also looks in the source folder. An installed one has none, so this copy gets a
# name there that does not exist. The project's own folder is the part to change: Windows works out
# `app\\shell\\..\\..\\ui` by the text alone, so a wrong name after it would still lead to the real one.
source, nowhere = (os.path.join(root, 'app', 'shell').encode() for root in (ROOT, ROOT[:-1] + '_'))
changed = 0
for f in glob.glob(os.path.join(copy, 'constellations*')):
    data = open(f, 'rb').read()
    if source in data: open(f, 'wb').write(data.replace(source, nowhere)); changed += 1
folder, away = os.path.join(copy, 'ui'), os.path.join(copy, 'ui.away')
shutil.copytree(os.path.join(ROOT, 'ui'), away)
host.EXE = os.path.join(copy, os.path.basename(host.EXE))
if not changed: sys.exit('the name of the source folder is not in the program: this check would prove nothing')
SECRET = 'needle secret'
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/b.html\n')

UP = "typeof window.__uiState === 'object' && document.getElementById('app').childElementCount > 3"
up = lambda: wait(lambda: ui(UP) is True, 30)
broken = lambda s=30: wait(lambda: ui("!!document.getElementById('reload') && document.activeElement === document.querySelector('[role=alert]')") is True, s) is True
SHOTS = os.environ.get('SHOTS')


def nothing_leaves(state):
    """Types a search as a person would, in every way the address bar can be asked for."""
    alone = wait(lambda: len(host.windows()) == 1, 5) is True
    check(f'{state}: the page that says so is not covered by another', alone, [w[1:] for w in host.windows()])
    host.focus()
    for combo in ('ctrl+l', 'alt+d', 'ctrl+k', 'ctrl+e', 'F6', 'ctrl+t', 'ctrl+n'):
        host.key_now(combo); time.sleep(0.3); host.type_now(':' + SECRET); time.sleep(0.2)
    time.sleep(1)
    seen = [t['url'] for t in targets() if 'needle' in t['url'] or 'omnibox' in t['url'] or 'google.' in t['url']]
    check(f'{state}: no address bar of Chromium and no search hears the text', not seen, seen)
    check(f'{state}: nothing on the page takes it either', SECRET not in ui('document.body.innerText') and ui("document.querySelectorAll('input,textarea,[contenteditable]').length") == 0)
    check(f'{state}: still the same page, one window', broken(2) and len(host.windows()) == 1, [w[1:] for w in host.windows()])


def click(button):
    x, y = json.loads(ui(f"(()=>{{const r=document.getElementById('{button}').getBoundingClientRect(); return JSON.stringify([(r.left+r.right)/2*devicePixelRatio,(r.top+r.bottom)/2*devicePixelRatio])}})()"))
    main = host.main_window()
    host.click_at(main[1] + x, main[2] + y)


try:
    # 1. no interface at all, from the start
    p = launch([], prof)
    check('no files from the start: the page says so', broken(), [t['url'] for t in targets()])
    if SHOTS: host.capture(os.path.join(SHOTS, 'broken'))
    nothing_leaves('no files')
    click('reload'); time.sleep(1.5)
    check('Reload while they are still away: the page again', broken())
    os.rename(away, folder)
    click('reload')
    check('Reload when they are back: the interface comes up', up(), ui(UP))
    kill(p)

    # 2. it breaks while a website is open
    p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
    check('a website is open', up() and wait(lambda: page_ws('/b.html'), 20) and wait(lambda: len(host.windows()) == 2, 10))
    tabs = ui('window.__uiState.tabs.length')
    os.rename(folder, away)
    ui('setTimeout(() => location.reload(), 50), 1')
    check('gone while a website is open: the page says so', broken())
    nothing_leaves('a website is open')
    os.rename(away, folder)
    host.focus(); host.key_now('ctrl+r')
    check('Ctrl+R: the interface comes back', up(), ui(UP))
    check('...with its tabs', wait(lambda: ui('(window.__uiState.tabs||[]).length') >= tabs, 10), ui('(window.__uiState.tabs||[]).length'))
    check('...and the website is shown again', wait(lambda: page_ws('/b.html') and len(host.windows()) == 2, 10), [w[1:] for w in host.windows()])

    # 3. a script that never comes
    os.rename(os.path.join(folder, 'app.js'), os.path.join(folder, 'app.js.away'))
    ui('setTimeout(() => location.reload(), 50), 1')
    check('a script never comes: after some tries the page says so', broken(45))
    nothing_leaves('a script is missing')
    os.rename(os.path.join(folder, 'app.js.away'), os.path.join(folder, 'app.js'))
    host.focus(); host.key_now('F5')
    check('F5: the interface comes back', up(), ui(UP))

    # 4. its process crashes
    if WINDOWS:
        s = cdp.ws_connect(ui_ws()); cdp.send(s, {'id': 1, 'method': 'Page.crash'}); time.sleep(0.5); s.close()
    else:   # killed, as the system does when memory is short; a crash would first be written to the disk
        used = lambda q: sum(map(int, open(f'/proc/{q}/stat').read().rsplit(')', 1)[1].split()[11:13]))
        before = {q: used(q) for q in host.app_pids()}
        ui('(()=>{const e=performance.now()+1500;while(performance.now()<e);})()')   # the busy one is ours
        os.kill(max(before, key=lambda q: used(q) - before[q]), 9)
    check('its process ended: the page says so', broken())
    nothing_leaves('its process ended')
    click('reload')
    check('Reload: the interface comes back', up(), ui(UP))

    # 5. the way out
    os.rename(folder, away)
    ui('setTimeout(() => location.reload(), 50), 1'); broken()
    click('close')
    check('Close the browser: it ends', wait(lambda: p.poll() is not None, 15) is True)
finally:
    kill(p)
kept = []
for dp, _dn, fn in os.walk(prof):
    for f in fn:
        try: data = open(os.path.join(dp, f), 'rb').read()
        except OSError: continue
        if SECRET.encode() in data or SECRET.encode('utf-16-le') in data: kept.append(f)
check('what was typed is in no file of the profile', not kept, kept)
check('(the copy had no other interface to fall back on)', changed > 0, changed)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
