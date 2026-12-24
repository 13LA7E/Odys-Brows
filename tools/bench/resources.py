"""What the browser uses while you do nothing, or one thing: processor time, memory and wake-ups for each
kind of process, with local pages that act like busy websites. Linux; in the private session of the live
checks, so nothing opens on the desktop.
  MODE=behind CONSTELLATIONS_EXE=<program> CONSTELLATIONS_CEF_DIR=<its folder> python3 tools/bench/resources.py
MODE: newtab, page, mouse (moving over a page), mouse-newtab, load (40 pages), openclose (25 tabs, TABS=<n>),
many (30 tabs), behind (8 busy tabs behind a quiet one), front (a busy page), minimised (the same, minimised).
SETTINGS='{"stars":"Still"}' for other settings. Use a release build. The questions this script asks over
DevTools wake the main process too, so compare two programs, never read one number alone."""
import collections, os, shutil, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'live_check'))
import host
host.enter_private_session()
from scenario import *

MODE = os.environ.get('MODE', 'page')
SECS = float(os.environ.get('SECS', '12'))
open(os.path.join(site, 'busy.html'), 'w').write('''<!doctype html><title>Busy</title>
<style>@keyframes s{to{transform:rotate(360deg)}}div{width:200px;height:200px;background:#48a;animation:s 2s linear infinite}</style>
<div></div><script>window.n={timer:0,frame:0};window.mem=Array.from({length:20},()=>new Array(65536).fill(Math.random()));
setInterval(()=>{n.timer++;const t=performance.now();while(performance.now()-t<3);},50);
(function f(){n.frame++;requestAnimationFrame(f)})()</script>''')


UI_PID = {}


def threads():
    """How often each thread of the main process woke up so far."""
    out = {}
    for d, v in snap().items():
        if v[0] == 'browser':
            for t in os.listdir(f'/proc/{d}/task'):
                try:
                    lines = open(f'/proc/{d}/task/{t}/status').read().splitlines()
                    out[t] = (open(f'/proc/{d}/task/{t}/comm').read().strip(), int(next(l.split()[1] for l in lines if l.startswith('voluntary'))))
                except OSError:
                    pass
    return out


def snap():
    out, tick = {}, os.sysconf('SC_CLK_TCK')
    parent = {}
    for d in os.listdir('/proc'):
        try:
            parent[d] = open(f'/proc/{d}/stat').read().rsplit(')', 1)[1].split()[1] if d.isdigit() else ''
        except OSError:
            pass
    for d in parent:
        up = d   # only the copy started here, not one you are using
        while up in parent and up != str(p.pid):
            up = parent[up]
        if not d.isdigit() or up != str(p.pid):
            continue
        try:
            a = open(f'/proc/{d}/cmdline', 'rb').read().decode(errors='replace').replace('\0', ' ').split(' ')
            if 'constellations' not in os.path.basename(a[0]):
                continue
            kind = next((x[7:] for x in a if x.startswith('--type=')), 'browser')
            if kind == 'utility':
                kind = next((x.split('.')[-1] for x in a if x.startswith('--utility-sub-type=')), kind)
            if kind == 'zygote':  # forked from it: they keep its command line, their threads tell them apart
                names = {open(f'/proc/{d}/task/{t}/comm').read().strip() for t in os.listdir(f'/proc/{d}/task')}
                kind = ('graphics' if any(n.startswith('VizCompositor') for n in names) else
                        'pages and interface' if 'Compositor' in names else 'helpers')
                if d == UI_PID.get('pid'):
                    kind = 'our interface'
            f = open(f'/proc/{d}/stat').read().rsplit(')', 1)[1].split()
            cpu, pss = (int(f[11]) + int(f[12])) / tick, None
            try:
                pss = next(int(l.split()[1]) / 1024 for l in open(f'/proc/{d}/smaps_rollup') if l.startswith('Pss:'))
            except OSError:
                pass
            wake = 0
            for t in os.listdir(f'/proc/{d}/task'):
                wake += int(next(l.split()[1] for l in open(f'/proc/{d}/task/{t}/status') if l.startswith('voluntary')))
            out[d] = (kind, cpu, pss, wake)
        except (OSError, StopIteration):
            pass
    return out


prof = tempfile.mkdtemp(prefix='cons-prof-')
os.makedirs(os.path.join(prof, 'Constellations'))
json.dump({'stars': 'Drifting', **json.loads(os.environ.get('SETTINGS', '{}'))}, open(os.path.join(prof, 'Constellations', 'settings.json'), 'w'))
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(2)
    go = lambda n: (bridge({'type': 'open', 'url': f'http://127.0.0.1:{SRV}/{n}.html'}), time.sleep(0.8))
    if MODE == 'behind':
        for _ in range(8):
            go('busy')
    if MODE == 'many':
        for _ in range(30):
            go('b')
    if MODE in ('page', 'behind', 'mouse', 'load', 'openclose'):
        go('b')
    if MODE in ('front', 'minimised'):
        go('busy')
    host.focus()
    if MODE == 'minimised':
        host._x('windowminimize', host.main_window()[0])
    time.sleep(34)  # Chromium has a burst of work once, about 30 s after the start
    before = snap()
    ui('(()=>{const t=performance.now();while(performance.now()-t<400);return 1})()')
    after = snap()
    UI_PID['pid'] = max((d for d in after if d in before and after[d][0] == 'pages and interface'), key=lambda d: after[d][1] - before[d][1])
    time.sleep(1)
    count = lambda: [ev(t['webSocketDebuggerUrl'], "JSON.stringify([document.visibilityState,n.timer,n.frame])") for t in targets() if 'busy' in t.get('url', '')][:2]
    ui('window.__f=0;const _c=CanvasRenderingContext2D.prototype,_o=_c.clearRect;_c.clearRect=function(...a){window.__f++;return _o.apply(this,a)};1')
    t_a = threads()
    c0, a, t0 = count(), snap(), time.time()
    if MODE.startswith('mouse'):
        _w, x, y, W, H = host.main_window(); i = 0
        while time.time() - t0 < SECS:   # all over the page, away from the edges
            host._x('mousemove', str(x + 300 + (i * 37) % (W - 500)), str(y + 200 + (i * 23) % (H - 400))); i += 1; time.sleep(0.012)
    elif MODE == 'load':
        for i in range(40):
            ev(page_ws('/b.html'), "location.href='/b.html?%d'" % i); time.sleep(0.25)
        SECS = 40
    elif MODE == 'openclose':
        for i in range(int(os.environ.get('TABS', '25'))):
            go(os.environ.get('PAGE', 'busy')); bridge({'type': 'close', 'view': ui('window.__uiState.activeTab')}); time.sleep(0.4)
        time.sleep(8)
    else:
        time.sleep(SECS)
    b, took, t_b = snap(), time.time() - t0, threads()
    print('RESULT', MODE, 'page counters', c0, count(), 'sky frames drawn a second: %.1f' % (ui('window.__f') / took))
    for d, v in b.items():
        if v[0] == 'graphics':
            maps = open(f'/proc/{d}/maps').read()
            print('RESULT drawn with', sorted({l.rsplit('/', 1)[-1] for l in maps.splitlines() if any(w in l.lower() for w in ('swiftshader', 'dri', 'gallium', 'iris', 'nvidia', 'vulkan'))})[:8])
    woke = sorted(((n - t_a.get(t, (0, 0))[1]) / took, name) for t, (name, n) in t_b.items())[::-1]
    print('RESULT main process, wake-ups/s:', ', '.join(f'{name} {n:.0f}' for n, name in woke[:9] if n > 0.5))
    R = collections.defaultdict(lambda: [0, 0.0, 0.0, 0.0])
    for d, (kind, cpu, pss, wake) in b.items():
        r = R[kind]
        r[0] += 1; r[2] += pss or 0
        if d in a:
            r[1] += (cpu - a[d][1]) / took * 100; r[3] += (wake - a[d][3]) / took
    R['ALL'] = [sum(r[i] for r in R.values()) for i in range(4)]
    for kind, r in sorted(R.items(), key=lambda x: -x[1][1]):
        print(f'RESULT {MODE:10}{kind:26}{r[0]:3} processes {r[1]:6.1f} % of a core {r[2]:6.0f} MB {r[3]:6.0f} wake-ups/s')
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)
