"""Ours against another Chromium browser, by turns, on the same local pages: start, loading, memory,
processor at rest, scrolling, and what the processor's own power counter says (Linux, Intel; the
counter takes in the whole computer, so an empty stretch is measured first and taken off).
In the private session of the live checks, so nothing opens on the desktop. Use a release build on a
quiet computer.
  CONSTELLATIONS_EXE=<program> CONSTELLATIONS_CEF_DIR=<its folder> ROUNDS=3 \\
  WHAT=ours,ours+glass=Off,ours+glass=Full,brave python3 tools/bench/compare.py
A setting stands behind a plus. Each round begins with a new profile, used once for WARM seconds, so that
lists and caches are there; then the browser is started again and measured."""
import os, shutil, signal, statistics, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), 'live_check'))
import host
host.enter_private_session()
from scenario import *

ROUNDS, WARM, REST = (int(os.environ.get(k, d)) for k, d in (('ROUNDS', '3'), ('WARM', '40'), ('REST', '20')))
ONLY = os.environ.get('ONLY', '')   # e.g. scroll
RAPL = '/sys/class/powercap/intel-rapl:0/energy_uj'
TICK = os.sysconf('SC_CLK_TCK')
LINE = 'The stars stand still while the earth turns below them. ' * 6
open(os.path.join(site, 'quiet.html'), 'w').write('<!doctype html><title>quiet</title><h1>Quiet</h1><p>' + LINE)
open(os.path.join(site, 'long.html'), 'w').write(
    '<!doctype html><title>long</title><style>body{max-width:60em;margin:auto;font:16px sans-serif}header{position:sticky;top:0;background:#fffc;backdrop-filter:blur(8px);padding:1em}'
    'section{border-radius:12px;box-shadow:0 2px 12px #0003;padding:1em;margin:1em}svg{float:right}</style><header>Long</header>'
    + ''.join(f'<section><svg width=120 height=120><circle cx=60 cy=60 r=50 fill="hsl({i * 7 % 360} 60% 60%)"/></svg><h2>Part {i}</h2><p>{LINE}</section>' for i in range(600)))
open(os.path.join(site, 'heavy.html'), 'w').write(
    '<!doctype html><title>heavy</title>' + ''.join(f'<script src="s{i}.js"></script>' for i in range(20))
    + ''.join(f'<div class=c{i}><img src="p.svg?{i}" width=40 height=40>{LINE[:80]}</div>' for i in range(1500)))
for i in range(20):
    open(os.path.join(site, f's{i}.js'), 'w').write(''.join(f'function f{i}_{k}(a){{return a*{k}+Math.sqrt(a+{k})}}\n' for k in range(1500)) + f'let t{i}=0;for(let q=0;q<2e5;q++)t{i}+=f{i}_{i}(q);')
open(os.path.join(site, 'p.svg'), 'w').write('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 9 9"><circle cx="4" cy="4" r="4"/></svg>')
if shutil.which('ffmpeg'):
    subprocess.run(['ffmpeg', '-v', 'error', '-y', '-f', 'lavfi', '-i', 'testsrc2=s=1280x720:r=30:d=20', '-c:v', 'libvpx-vp9', '-deadline', 'realtime', '-cpu-used', '8', '-b:v', '2M', os.path.join(site, 'film.webm')], check=True)
    open(os.path.join(site, 'film.html'), 'w').write('<!doctype html><title>film</title><video id=v src=film.webm muted autoplay loop width=1280></video>')
at = lambda n: f'http://127.0.0.1:{SRV}/{n}.html'


def family(pid):
    up, kin = {}, {str(pid)}
    for d in os.listdir('/proc'):
        if d.isdigit():
            try:
                up[d] = open(f'/proc/{d}/stat').read().rsplit(')', 1)[1].split()[1]
            except OSError:
                pass
    grew = True
    while grew:
        new = {d for d, u in up.items() if u in kin} - kin
        kin |= new; grew = bool(new)
    return kin


def parts(pid):
    """Processor time so far, by kind of process."""
    out = {}
    for d in family(pid):
        try:
            f = open(f'/proc/{d}/stat').read().rsplit(')', 1)[1].split()
            a = open(f'/proc/{d}/cmdline', 'rb').read().decode(errors='replace').replace('\0', ' ').split(' ')
            kind = next((x[7:] for x in a if x.startswith('--type=')), 'main')
            if kind == 'utility':
                kind = next((x.split('.')[-1] for x in a if x.startswith('--utility-sub-type=')), kind)
            if kind == 'zygote':   # what it made keeps its command line; the threads tell them apart
                names = {open(f'/proc/{d}/task/{t}/comm').read().strip() for t in os.listdir(f'/proc/{d}/task')}
                kind = 'gpu-process' if any(n.startswith('VizCompositor') for n in names) else 'renderer' if 'Compositor' in names else 'zygote'
            out[kind] = out.get(kind, 0) + (int(f[11]) + int(f[12])) / TICK
        except OSError:
            pass
    return out


cpu = lambda pid: sum(parts(pid).values())


def memory(pid):
    total = 0
    for d in family(pid):
        try:
            total += next(int(l.split()[1]) for l in open(f'/proc/{d}/smaps_rollup') if l.startswith('Pss:')) / 1024
        except (OSError, StopIteration):
            pass
    return total


def joules():
    return int(open(RAPL).read()) / 1e6


def over(pid, act, name=''):
    """What `act` costs: percent of one core, watts of the whole computer."""
    a, j, t = parts(pid), joules(), time.time()
    out = act()
    took, b = time.time() - t, parts(pid)
    watts = (joules() - j) / took
    print(f'   {name}:', ', '.join(f'{k} {(v - a.get(k, 0)) / took * 100:.1f} %' for k, v in sorted(b.items(), key=lambda x: a.get(x[0], 0) - x[1]) if v - a.get(k, 0) > 0.005 * took), flush=True)
    return (sum(b.values()) - sum(a.values())) / took * 100, watts, out


def begin(what, prof, url):
    name, *extra = what.split('+')
    t = time.time()
    if name == 'ours':
        d = os.path.join(prof, 'Constellations'); os.makedirs(d, exist_ok=True); f = os.path.join(d, 'settings.json')
        now = json.load(open(f)) if os.path.exists(f) else {}
        json.dump({**now, **dict(e.split('=', 1) for e in extra)}, open(f, 'w'))
        open(os.path.join(prof, 'urls.txt'), 'w').write(url + '\n')
        t = time.time()
        p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
    else:
        p = subprocess.Popen([name, f'--user-data-dir={prof}/other', f'--remote-debugging-port={PORT}', '--no-first-run', '--password-store=basic', '--window-size=1440,900', url],
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    return p, t


def end(what, p):
    if what.startswith('ours'):
        bridge({'type': 'close-window'})
    else:
        os.kill(p.pid, signal.SIGTERM)
    try:
        p.wait(15)
    except subprocess.TimeoutExpired:
        pass
    if what.startswith('ours'):
        kill(p)
    else:
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        time.sleep(2)


def page(n, secs=20):
    until = time.time() + secs
    while time.time() < until:
        try:
            for t in targets():
                if t.get('type') == 'page' and f'/{n}.html' in t.get('url', ''):
                    return t['webSocketDebuggerUrl']
        except OSError:   # not up yet
            pass
        time.sleep(0.05)
    raise TimeoutError(n)


def go(w, n):
    ev(w, f'location.href={at(n)!r};1'); time.sleep(0.3); w = page(n)
    wait(lambda: ev(w, 'document.readyState') == 'complete', 30)
    return w


def wheel(w, secs=6):
    """Turns the wheel sixty times a second; says how many pictures came, and how many came late."""
    ev(w, "window.g=[];(function f(t){g.push(t);requestAnimationFrame(f)})(performance.now());1")
    s = cdp.ws_connect(w); t0, i = time.time(), 0
    while time.time() - t0 < secs:
        i += 1
        cdp.send(s, {'id': i, 'method': 'Input.dispatchMouseEvent', 'params': {'type': 'mouseWheel', 'x': 500, 'y': 400, 'deltaX': 0, 'deltaY': 60}})
        time.sleep(max(0, t0 + i / 60 - time.time()))
    s.close()
    return ev(w, "(()=>{const d=g.slice(1).map((t,i)=>t-g[i]);return [scrollY,d.length,d.filter(x=>x>25).length,Math.max(...d)]})()")


def measure(what):
    got, prof = {}, tempfile.mkdtemp(prefix='cons-prof-')
    try:
        p, _ = begin(what, prof, at('quiet')); page('quiet', 30); time.sleep(WARM); end(what, p)
        p, t = begin(what, prof, at('quiet')); w = page('quiet', 30)
        painted = wait(lambda: ev(w, "performance.getEntriesByName('first-contentful-paint').length ? performance.timeOrigin + performance.getEntriesByName('first-contentful-paint')[0].startTime : 0"), 20)
        painted = painted if isinstance(painted, (int, float)) and painted > 1 else ev(w, "performance.timeOrigin + performance.getEntriesByName('first-contentful-paint')[0].startTime")
        got['start until the page is drawn, ms'] = painted - t * 1000
        try:
            time.sleep(36)   # Chromium has a burst of work about 30 s after the start
            got['page area, million points'] = ev(w, 'innerWidth*innerHeight*devicePixelRatio**2/1e6')
            if not ONLY:
                got['one page, MB'] = memory(p.pid)
                c, j, _ = over(p.pid, lambda: time.sleep(REST), what + ' at rest')
                got['at rest, % of a core'], got['at rest, W'] = c, j - BASE
                loads = []
                for _ in range(5):
                    w = go(w, 'quiet'); w = go(w, 'heavy')
                    loads.append(ev(w, "performance.getEntriesByType('navigation')[0].loadEventStart"))
                got['a heavy page is loaded, ms'] = statistics.median(loads)
            w = go(w, 'long'); time.sleep(2)
            c, j, f = over(p.pid, lambda: wheel(w), what + ' scrolling')
            got['scrolling, % of a core'], got['scrolling, W'], got['scrolling, pictures'], got['scrolling, late pictures'], got['scrolling, px'] = c, j - BASE, f[1], f[2], f[0]
            if not ONLY and os.path.exists(os.path.join(site, 'film.webm')):
                w = go(w, 'film'); time.sleep(3)
                c, j, _ = over(p.pid, lambda: time.sleep(10), what + ' film')
                got['a film, % of a core'], got['a film, W'] = c, j - BASE
                w = go(w, 'quiet')
                for _ in range(9):
                    bridge({'type': 'open', 'url': at('long')}) if what.startswith('ours') else urllib.request.urlopen(urllib.request.Request(f'http://127.0.0.1:{PORT}/json/new?{at("long")}', method='PUT'))
                    time.sleep(1)
                time.sleep(15); got['ten tabs, MB'] = memory(p.pid)
        finally:
            end(what, p)
    finally:
        shutil.rmtree(prof, ignore_errors=True)
    return got


j, t = joules(), time.time(); time.sleep(15); BASE = (joules() - j) / (time.time() - t)
print(f'the computer alone: {BASE:.1f} W', flush=True)
WHATS, all_of = os.environ.get('WHAT', 'ours,brave').split(','), {}
for r in range(ROUNDS):
    for what in WHATS:
        try:
            for k, v in measure(what).items():
                all_of.setdefault(k, {}).setdefault(what, []).append(v)
        except Exception as e:
            print(what, 'failed:', repr(e)[:200], flush=True)
print('| |', ' | '.join(WHATS), '|')
for k, by in all_of.items():
    say = lambda v: f'{statistics.median(v):.1f} ({min(v):.1f} to {max(v):.1f})' if v else '-'
    print(f'| {k} |', ' | '.join(say(by.get(w, [])) for w in WHATS), '|', flush=True)
