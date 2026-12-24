"""How long a real website takes to open, here and in another browser, by turns (needs internet; opens
YouTube). For each run: seconds until the page's own content is there, and what its requests went over
(h2 = TCP, h3 = QUIC). Fresh profiles, private session.
  ROUNDS=3 WHAT=ours,brave,ours+--some-switch python3 tools/bench/open_site.py
A setting instead of a switch: ours+secureDns=Off
RELOAD_AFTER=6 presses Reload (once, ours only) when the page is not there after 6 s.
RESTARTS=1 starts the browser again with the same profile (what is left in its cache counts)."""
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'live_check'))
from scenario import *

URL = os.environ.get('URL', 'https://www.youtube.com/')
SITE = URL.split('/')[2].removeprefix('www.')
READY = os.environ.get('READY', 'ytd-rich-grid-renderer, ytd-feed-nudge-renderer')
LIMIT = float(os.environ.get('LIMIT', '40'))
VISITS = int(os.environ.get('VISITS', '1'))
LOOK = """(()=>{const n=performance.getEntriesByType('navigation')[0],r=performance.getEntriesByType('resource');
const by={};for(const e of [n,...r]){const p=e.nextHopProtocol||'?';by[p]=(by[p]||0)+1}
const slow=[n,...r].filter(e=>e.duration>2000).map(e=>[Math.round(e.duration),e.nextHopProtocol,e.name.slice(0,70),
 'conn',Math.round(e.connectEnd-e.connectStart),'wait',Math.round(e.responseStart-e.requestStart),'body',Math.round(e.responseEnd-e.responseStart)]).sort((a,b)=>b[0]-a[0]).slice(0,3);
const all=[n,...r],_=0;
return {kB:Math.round(all.reduce((a,e)=>a+e.transferSize,0)/1000),cached:all.filter(e=>e.decodedBodySize>0&&e.transferSize===0).length,of:all.length,
 cachedKB:Math.round(all.filter(e=>e.transferSize===0).reduce((a,e)=>a+e.decodedBodySize,0)/1000),began:performance.timeOrigin,ready:!!document.querySelector(%s),doc:n.nextHopProtocol,docMs:Math.round(n.responseEnd),fetchStart:Math.round(n.fetchStart),
 paint:Math.round(performance.getEntriesByName('first-contentful-paint')[0]?.startTime||0),by,slow}})()""" % json.dumps(READY)


def run(what, prof, start):
    name, *extra = what.split('+')
    args = [e for e in extra if e.startswith('--')]
    settings = {k: {'true': True, 'false': False}.get(v, v) for k, v in (e.split('=', 1) for e in extra if not e.startswith('--'))}
    os.makedirs(os.path.join(prof, 'Constellations'), exist_ok=True)
    if not start:
        json.dump({'fingerprintProtection': True, **settings}, open(os.path.join(prof, 'Constellations', 'settings.json'), 'w'))
    # MINE=1: with this person's own settings and extensions (their code only: no cookies, no history).
    if name == 'ours' and os.environ.get('MINE') and not start:
        data = os.path.expanduser('~/.local/share/Constellations')
        for part in ('extensions', 'extensions.json'):
            if os.path.exists(os.path.join(data, part)):
                (shutil.copytree if part == 'extensions' else shutil.copy)(os.path.join(data, part), os.path.join(prof, 'Constellations', part))
        own = json.load(open(os.path.expanduser('~/.config/Constellations/settings.json')))
        json.dump({**own, **settings, 'startup': 'New tab'}, open(os.path.join(prof, 'Constellations', 'settings.json'), 'w'))
    if name == 'ours':
        lists = os.path.expanduser('~/.cache/Constellations/shields')
        if os.path.isdir(lists) and not start:
            shutil.copytree(lists, os.path.join(prof, 'cache', 'Constellations', 'shields'))
        p = launch(args, prof)
        wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    else:
        p = subprocess.Popen([name, f'--user-data-dir={prof}/other', f'--remote-debugging-port={PORT}', '--no-first-run',
                              '--password-store=basic', 'about:blank', *args], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        wait(targets, 30)
    time.sleep(6)
    try:
        for visit in range(VISITS):
            t0 = time.time()
            if name == 'ours':
                bridge({'type': 'open', 'url': URL})
            else:
                urllib.request.urlopen(urllib.request.Request(f'http://127.0.0.1:{PORT}/json/new?{URL}', method='PUT'))
            got, reloaded = None, None
            while time.time() - t0 < LIMIT:
                try:
                    got = ev([t for t in targets() if t.get('type') == 'page' and SITE in t.get('url', '')][0]['webSocketDebuggerUrl'], LOOK)
                    if got['ready']:
                        break
                except Exception:
                    pass
                time.sleep(0.25)
                late = float(os.environ.get('RELOAD_AFTER', '0'))
                if late and name == 'ours' and not reloaded and time.time() - t0 > late:
                    reloaded = round(time.time() - t0, 1)
                    bridge({'type': 'reload'})
            got and got.update(began=round(got['began'] / 1000 - t0, 1))
            print(f'{what:24} start {start + 1} visit {visit + 1}: {time.time() - t0:5.1f}s ready={bool(got and got.get("ready"))} reloaded={reloaded}'
                  + (' (new connections)' if name == 'ours' and 'over new connections' in open(os.path.join(prof, 'stderr.txt'), errors='replace').read() else ''), json.dumps(got), flush=True)
            for t in targets():
                if t.get('type') == 'page' and SITE in t.get('url', ''):
                    urllib.request.urlopen(f'http://127.0.0.1:{PORT}/json/close/{t["id"]}')
            time.sleep(1.5)
    finally:
        # Closed as a person closes it, so the cache is written.
        if name == 'ours':
            t0 = time.time()
            bridge({'type': 'close-window'})
            try:
                p.wait(15); print(f'   closed by itself after {time.time() - t0:.1f}s', flush=True)
            except subprocess.TimeoutExpired:
                print('   DID NOT CLOSE: killed, its cache is not written', flush=True)
            kill(p)
        else:
            import signal
            os.kill(p.pid, signal.SIGTERM); time.sleep(3)
            try:
                os.killpg(p.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass


for _ in range(int(os.environ.get('ROUNDS', '3'))):
    for what in os.environ.get('WHAT', 'ours,brave').split(','):
        prof = tempfile.mkdtemp(prefix='cons-prof-')
        for start in range(1 + int(os.environ.get('RESTARTS', '0'))):
            try:
                run(what, prof, start)
            except Exception as e:
                print(what, 'failed:', repr(e)[:200], flush=True)
        shutil.rmtree(prof, ignore_errors=True)
