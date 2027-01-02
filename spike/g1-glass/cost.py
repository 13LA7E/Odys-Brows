"""What the glass costs: cost.py <out file>. Each case runs 10 s: CPU and GPU of the program's own processes, memory, and frames."""
import glob, http.server, os, subprocess, sys, tempfile, threading, time, urllib.parse
G = os.path.dirname(os.path.abspath(__file__)); sys.path.insert(0, os.path.join(G, '../../tools/live_check'))
import host
host.enter_private_session()
got = []
class H(http.server.BaseHTTPRequestHandler):
    def do_GET(self): got.append(dict(urllib.parse.parse_qsl(urllib.parse.urlparse(self.path).query))); self.send_response(204); self.end_headers()
    def log_message(self, *a): pass
threading.Thread(target=http.server.HTTPServer(('127.0.0.1', 8899), H).serve_forever, daemon=True).start()
def group(pgid):
    for d in glob.glob('/proc/[0-9]*'):
        try:
            if int(open(d + '/stat').read().rsplit(')', 1)[1].split()[2]) == pgid: yield d
        except OSError: pass
def sample(pgid):
    cpu = pss = 0; gpu = {}
    for d in group(pgid):
        try:
            f = open(d + '/stat').read().rsplit(')', 1)[1].split(); cpu += int(f[11]) + int(f[12])
            pss += next(int(l.split()[1]) for l in open(d + '/smaps_rollup') if l.startswith('Pss:'))
            for fd in glob.glob(d + '/fdinfo/*'):
                t = open(fd).read()
                if 'drm-client-id' in t:
                    v = dict(l.split(':', 1) for l in t.splitlines() if ':' in l)
                    gpu[v['drm-pdev'] + v['drm-client-id']] = {k: int(x.split()[0]) for k, x in v.items() if k.startswith(('drm-engine-', 'drm-cycles-', 'drm-total-cycles-')) and 'capacity' not in k}
        except (OSError, StopIteration): pass
    return cpu, pss, gpu
def run(name, page, ui):
    with tempfile.TemporaryDirectory(prefix='g1-') as profile:
        B = os.path.join(G, 'target/debug'); env = host.app_env(profile) | {'LD_LIBRARY_PATH': B}
        a = [B + '/g1-glass', f'--profile={profile}/p', f'--url=file://{G}/ui/page.html?report&{page}', '--ozone-platform=x11', '--no-first-run'] + ([f'--ui=file://{G}/ui/{ui}'] if ui else [])
        got.clear(); p = subprocess.Popen(a, env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
        time.sleep(4.5); c0, _, g0 = sample(p.pid); t0 = time.time(); time.sleep(5); c1, pss, g1 = sample(p.pid); dt = time.time() - t0
        time.sleep(2.2); os.killpg(p.pid, 9); p.wait()
        use = {}
        for c, v in g1.items():
            for k, x in v.items(): use[k] = use.get(k, 0) + x - g0.get(c, {}).get(k, 0)
        line = f"{name:28} cpu {100*(c1-c0)/os.sysconf('SC_CLK_TCK')/dt:5.1f}%  mem {pss/1024:5.0f} MB  gpu { {k: round(x/1e6/dt) if 'engine' in k else x for k, x in use.items() if x} }  {got[-1:] }"
        print(line, flush=True); open(sys.argv[1], 'a').write(line + '\n')
for what, page in (('still', 'novideo'), ('scroll', 'novideo&scroll'), ('video', '')):
    if len(sys.argv) > 2 and what not in sys.argv[2:]: continue
    for how, ui in (('without', None), ('glass', 'glass.html')): run(what + ' ' + how, page, ui)
