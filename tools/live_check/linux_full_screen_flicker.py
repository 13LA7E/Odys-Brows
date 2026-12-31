"""Linux (Q-74): pictures straight from KWin, as fast as it gives them (one in 15 ms), while a page goes full screen and
back 12 times: how long anything else than before or after is on the screen. 0.2.1 (31 Dec 2026): going 0 to 16 ms, leaving
15 to 20 ms in the middle, 91 to 123 ms now and then. An early version of Q-74 needed 45 and 316 ms in the middle."""
import collections, os, statistics, sys, threading, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
from kwin_windows import *
os.environ.update(ALLOW, KWIN_SCREENSHOT_NO_PERMISSION_CHECKS='1')
host.enter_private_session(desktop_keys=True)
from scenario import *
from gi.repository import Gio, GLib
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
def picture():
    r, w = os.pipe(); fds = Gio.UnixFDList.new(); n = fds.append(w); os.close(w); buf = bytearray()
    def read():
        while (b := os.read(r, 1 << 20)): buf.extend(b)
    t = threading.Thread(target=read); t.start()
    try:
        out, _ = bus.call_with_unix_fd_list_sync('org.kde.KWin', '/org/kde/KWin/ScreenShot2', 'org.kde.KWin.ScreenShot2', 'CaptureWorkspace', GLib.Variant('(a{sv}h)', ({}, n)), None, 0, 5000, fds, None)
    finally: fds = None
    info = out.unpack()[0]; t.join(5); os.close(r)
    return lambda x, y: tuple(buf[y * info['stride'] + x * 4 + k] for k in (2, 1, 0))
open(os.path.join(site, 'video.html'), 'w').write('<!doctype html><title>V</title><body style="margin:0;background:#00a000"><div id=v style="background:#d00000;width:640px;height:360px">')
kind = lambda c: 'R' if max(c[0], c[2]) > 150 and c[1] < 60 else 'G' if c[1] > 120 and c[0] < 60 else 'k' if max(c) < 60 else '?'
P = ((300, 200), (900, 600), (1700, 950))
p = launch([], tempfile.mkdtemp(prefix='cons-prof-'))
try:
    wait(lambda: ui_ws() and ui('!!window.__uiState?.settings') is True, 30, .2); time.sleep(1); load_overview()
    bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/video.html'}); time.sleep(2.5); ws = page_ws('video.html')
    runs = collections.Counter(); total = collections.defaultdict(list); count = 0; worst = 0
    for n in range(12):
        for what in ('v.requestFullscreen();1', 'document.exitFullscreen();1'):
            seen = []; threading.Thread(target=lambda: (time.sleep(.05), ev(ws, what, True))).start(); t0 = last = time.time()
            while time.time() - t0 < 0.9:
                at = picture(); now = time.time(); worst = max(worst, now - last); last = now; count += 1
                k = ''.join(kind(at(*a)) for a in P)
                if not seen or seen[-1][0] != k: seen.append([k, now])
            seen.append(['', now]); mid = [(a[0], round((b[1] - a[1]) * 1000)) for a, b in zip(seen, seen[1:])][1:-1]; runs[(what[:9], 'between: ' + (' '.join(f'{a}:{b}ms' for a, b in mid) or 'nothing') + ' -> ' + seen[-2][0])] += 1; total[what[:9]].append(sum(b for _, b in mid)); time.sleep(.2)
    print(f'{count} pictures, longest gap {worst * 1000:.0f} ms, typical {24 * 900 / count:.0f} ms')
    for k, v in total.items(): print(k, 'time in between, ms:', sorted(v))
    for k, v in sorted(runs.items()): print(v, 'x', *k)
    for k, most in (('v.request', 30), ('document.', 35)):
        got = statistics.median(total[k]); check(f'{k}: at most {most} ms in the middle', got <= most, got)
finally: kill(p)
print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if len(results) == 2 and all(ok for _, ok, _ in results) else 1)
