"""L-09: keys and closing on Linux that `shortcuts.py` does not cover. F6 and Ctrl+L from a page and
from our window, the Super key (the desktop's, never ours), closing one tab, and the window manager
asking a page window to close. Linux only."""
import os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session()
from scenario import *

if WINDOWS:
    raise SystemExit('This check is for Linux.')

for n in ('one', 'two', 'three'):
    open(os.path.join(site, n + '.html'), 'w').write(f'<!doctype html><title>{n}</title><body>{n}')
URLS = [f'http://127.0.0.1:{SRV}/{n}.html' for n in ('one', 'two', 'three')]
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write('\n'.join(URLS) + '\n')


def start(args):
    p = launch(args, prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    wait(lambda: len(host.windows()) == 2, 30)
    time.sleep(2)
    host.focus()
    return p


def tabs():
    return [t['url'] for t in json.loads(ui('JSON.stringify(window.__uiState.tabs)'))]


def page():
    return next(w[0] for w in host.windows() if w[0] != MAIN)


def on_page():
    """A real click in the middle of the page, so it has the keyboard."""
    _w, x, y, width, height = host.main_window()
    host.click_at(x + width // 2, y + height // 2)
    time.sleep(0.6)


def on_rail():
    _w, x, y, _width, height = host.main_window()
    host.click_at(x + 28, y + height // 2)
    time.sleep(0.6)


def in_helm():
    return ui("document.hasFocus() && !!document.activeElement"
              " && document.activeElement.className === 'helm-input'")


def leave_helm():
    if in_helm():
        host.press('Escape')
        time.sleep(0.6)


p = start([f'--urls-file={os.path.join(prof, "urls.txt")}'])
try:
    MAIN = host.main_window()[0]
    for where, go in (('a page', on_page), ('our window', on_rail)):
        for key in ('F6', 'ctrl+l'):
            leave_helm()
            go()
            host.press(key)
            got = wait(in_helm, 4, 0.2)
            host.type_text('zq')
            typed = ui("document.querySelector('.helm-input').value")
            check(f'{key} from {where} puts the keyboard in the address', got and typed == 'zq', (got, typed))
    leave_helm()

    for where, go in (('a page', on_page), ('our window', on_rail)):
        go()
        before = len(tabs())
        host.press('super+t')
        time.sleep(1.2)
        host.press('super+l')
        time.sleep(0.8)
        check(f'the Super key is not Ctrl: Super+T and Super+L from {where} do nothing',
              len(tabs()) == before and not in_helm(), (before, len(tabs()), in_helm()))

    on_page()
    n = len(tabs())
    host.press('ctrl+w')
    check('Ctrl+W closes that tab only', wait(lambda: len(tabs()) == n - 1, 5) and p.poll() is None,
          (len(tabs()), p.poll()))
    time.sleep(1.5)

    n = len(tabs())
    now = ui('window.__uiState.tabs.find(t=>t.id===window.__uiState.activeTab).url')
    name = now.rsplit('/', 1)[1]
    ev(page_ws(name), 'setTimeout(()=>window.close(), 200); 1', True)
    closed = wait(lambda: len(tabs()) == n - 1, 6)
    check('a page that closes itself closes its tab only', closed and p.poll() is None,
          (name, len(tabs()), p.poll()))
    time.sleep(1.5)

    left = tabs()
    host.close_request(page())
    check('the window manager closing a page window quits the app',
          wait(lambda: p.poll() is not None, 20), p.poll())
    check('with a clean exit', p.poll() == 0, p.poll())
finally:
    kill(p)

p = start([])
try:
    # A start opens an empty tab beside them (owner, 16 Dec 2026).
    check('and the tabs are there again at the next start, beside an empty one',
          wait(lambda: tabs() == left + [''], 10), (left, tabs()))
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)
    srv.shutdown()

bad = [r for r in results if not r[1]]
print(f'{len(results) - len(bad)}/{len(results)} passed')
sys.exit(1 if bad else 0)
