"""The visual check against the REAL app (L-15): each board's fixture is loaded into our UI inside
the running program, the program's own window is photographed on the screen, and the picture is
scored against design/png with the same scoring as `tools/visual_check.py` (see compare_png.py).

So this checks what CEF really draws (fonts, shadows, the window frame), not what Playwright's
Chromium draws. Linux: runs in the private headless KWin (host.py), so nothing is photographed
from your own screen. Run it through `python3 tools/visual_check.py --live [BOARD ...]`."""
import os, sys, time, argparse
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..'))
from scenario import *
from compare_png import compare

BOARDS = ["Main", "Browsing", "Settings", "HelmAnswer", "ClosedTabs", "Private", "History"]
ap = argparse.ArgumentParser()
ap.add_argument('boards', nargs='*', default=BOARDS)
ap.add_argument('--threshold', type=float, default=5.0)
ap.add_argument('--report-only', action='store_true')
a = ap.parse_args()

out = os.path.join(ROOT, 'out', 'visual-live')
os.makedirs(out, exist_ok=True)
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
failures = 0
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(2)
    base = ui('location.href').split('?')[0].split('#')[0]
    for board in a.boards:
        if board not in BOARDS:
            print('unknown board', board); failures += 1; continue
        # A new load of the UI: the program's UI frame shows the board with no engine data.
        try:
            ui(f"location.href = {base!r} + '?fixture={board}'; 0")
        except Exception:
            pass
        wait(lambda: ui_ws() and ui("new URL(location.href).searchParams.get('fixture')") == board, 20)
        wait(lambda: ui("document.fonts.status") == 'loaded', 20)
        time.sleep(1.5)
        if not WINDOWS:
            host.pointer_to(1900, 1000)   # away from the window: no hover state
            time.sleep(0.4)
        shot = os.path.join(out, board + '.png')
        host.capture(os.path.join(out, board), 1, 10)
        os.replace(os.path.join(out, board + '-00.png'), shot)
        score, raw = compare(os.path.join(ROOT, 'design', 'png', board + '.png'), shot, None,
                             os.path.join(out, board + '.diff.png'))
        ok = score <= a.threshold
        failures += 0 if ok else 1
        print('%-11s %s  score %.1f (limit %.1f)  %.2f%% of pixels' % (board, 'PASS' if ok else 'FAIL', score, a.threshold, raw), flush=True)
finally:
    kill(p)
print('Screenshots and diffs:', os.path.relpath(out, ROOT))
sys.exit(0 if failures == 0 or a.report_only else 1)
