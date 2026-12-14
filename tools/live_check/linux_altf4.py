"""L-09: KWin's own Alt+F4, with a page and with our window in front. The private session has the
desktop's global shortcuts on, so the key press takes the same path as on a real desktop.
Linux only."""
import os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session(desktop_keys=True)
from scenario import *

if WINDOWS:
    raise SystemExit('This check is for Linux.')

open(os.path.join(site, 'one.html'), 'w').write('<!doctype html><title>one</title><body>one')
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/one.html\n')
for where, at in (('a page', (600, 400)), ('our window', (28, 400))):
    p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
    try:
        wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
        wait(lambda: len(host.windows()) == 2, 30)
        time.sleep(2)
        _w, x, y, _width, _height = host.main_window()
        host.click_at(x + at[0], y + at[1])
        time.sleep(0.8)
        host.press('alt+F4')
        check(f'Alt+F4 with {where} in front quits the app cleanly',
              wait(lambda: p.poll() is not None, 20) and p.poll() == 0, p.poll())
    finally:
        kill(p)
shutil.rmtree(prof, ignore_errors=True)
srv.shutdown()

bad = [r for r in results if not r[1]]
print(f'{len(results) - len(bad)}/{len(results)} passed')
sys.exit(1 if bad else 0)
