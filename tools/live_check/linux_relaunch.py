"""Linux: starting the app while it is running (clicking its menu entry again) brings the window
forward and opens nothing else. CEF's own default is a plain Chrome window. Addresses given to the
second start (L-19: what a default browser is asked to open) open as tabs in the running copy; only
web pages and files, nothing that runs script; the first start takes them too."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS:
    sys.exit('This check is for Linux.')

prof = tempfile.mkdtemp(prefix='cons-prof-')


def pages():
    return sorted(t['url'] for t in targets() if t.get('type') == 'page')


def again(*arguments):
    second = host.launch(list(arguments), prof)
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
    # Addresses handed to the running copy
    def tab_urls():
        return json.loads(ui('JSON.stringify((window.__uiState.tabs || []).map(t => t.url || ""))'))
    ours = f'http://127.0.0.1:{SRV}'
    page_file = os.path.join(site, 'c.html')
    again(f'{ours}/b.html')
    check('a web address opens in a new tab of the running copy', bool(wait(lambda: page_ws('b.html'), 15)), pages())
    check('and that tab is the one in front', wait(lambda: ui('window.__uiState.page') != 'internal', 5) is not None
          and any('b.html' in u for u in tab_urls()), tab_urls())
    count = len(tab_urls())
    again('javascript:document.title="x"', 'constellations://settings', 'chrome://gpu', 'data:text/html,hi',
          'no-such-file.html', 'mailto:a@b.test')
    time.sleep(3)
    check('script, our own pages, other schemes and missing files are not opened',
          len(tab_urls()) == count and not any(w in ' '.join(pages()) for w in ('javascript', 'gpu', 'data:')),
          (tab_urls(), pages()))
    again(page_file)
    check('a path to a file opens it', bool(wait(lambda: any(
        u.startswith('file://') and u.endswith('/c.html') for u in pages()), 15)), pages())
    again(f'{ours}/b.html', f'{ours}/spam.html', 'x:y')
    check('several addresses open several tabs', bool(wait(lambda: page_ws('spam.html'), 15)), pages())
    kill(p)

    # The first start takes addresses too, next to the tabs of the last session
    p = launch([f'{ours}/b.html'], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    check('started with an address: it opens', bool(wait(lambda: page_ws('b.html'), 20)), pages())
    check('beside the tabs of the last session', len(tab_urls()) >= 2, tab_urls())
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
