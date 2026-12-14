"""Linux: starting the app while it is running (clicking its menu entry again) brings the window
forward and opens nothing else. CEF's own default is a plain Chrome window."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS:
    sys.exit('This check is for Linux.')

prof = tempfile.mkdtemp(prefix='cons-prof-')


def pages():
    return sorted(t['url'] for t in targets() if t.get('type') == 'page')


def again():
    second = host.launch([], prof)
    try:
        second.wait(timeout=20)
        return True
    except subprocess.TimeoutExpired:
        return False
    finally:
        time.sleep(2)


p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    before_pages, before_windows = pages(), len(host.windows())
    exited = again()
    check('the second start hands over and ends', exited)
    check('no new window or page', pages() == before_pages and len(host.windows()) == before_windows,
          (pages(), len(host.windows()), before_windows))
    bridge({'type': 'minimize-window'})
    time.sleep(1.5)
    check('minimised: the window is gone from the screen', host.windows() == [], host.windows())
    again()
    shown = wait(lambda: host.windows(), 8)
    check('starting again brings it back, with the focus', bool(shown) and host.has_focus(), shown)
    check('and still opens nothing else', pages() == before_pages and len(host.windows()) == before_windows,
          (pages(), len(host.windows())))
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
