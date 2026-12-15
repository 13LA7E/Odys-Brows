"""L-16: which graphics chip the pages use on a laptop with two (Intel/AMD + NVIDIA), Linux only.
By default the integrated one; `--gpu=dedicated` leaves the system's choice (NVIDIA). On a machine
with one graphics chip it only checks that the program starts and draws with acceleration."""
import os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session()
from scenario import *

if WINDOWS:
    raise SystemExit('This check is for Linux.')

vendors = []
for n in sorted(os.listdir('/sys/class/drm')):
    f = f'/sys/class/drm/{n}/device/vendor'
    if n.startswith('card') and '-' not in n and os.path.exists(f):
        vendors.append(open(f).read().strip())
hybrid = '0x10de' in vendors and ('0x8086' in vendors or '0x1002' in vendors)
print('graphics chips (PCI vendor):', vendors, '-> two chips' if hybrid else '-> one chip')


def renderer(args):
    prof = tempfile.mkdtemp(prefix='cons-prof-')
    p = launch(args, prof)
    try:
        wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
        ver = json.load(urllib.request.urlopen(f'http://127.0.0.1:{PORT}/json/version'))
        s = cdp.ws_connect(ver['webSocketDebuggerUrl'])
        cdp.send(s, {'id': 1, 'method': 'SystemInfo.getInfo'})
        while True:
            m = cdp.recv(s)
            if m.get('id') == 1:
                s.close()
                break
        time.sleep(25)   # long enough for a graphics-process crash to show
        log = open(os.path.join(prof, 'stderr.txt'), errors='replace').read()
        broken = ('GPU process exited' in log) or ('MESA: error' in log)
        gpu = m['result']['gpu']
        dev = gpu['devices'][0] if gpu['devices'] else {}
        return (gpu['auxAttributes'].get('glRenderer', '') or dev.get('deviceString', ''),
                gpu['featureStatus'].get('gpu_compositing'), gpu['featureStatus'].get('webgl'), broken)
    finally:
        kill(p)
        shutil.rmtree(prof, ignore_errors=True)


for label, args, want in (('by default', [], 'intel'), ('with --gpu=dedicated', ['--gpu=dedicated'], 'nvidia')):
    r = renderer(args)
    print(label, '->', r)
    text = str(r[0]).lower()
    if hybrid:
        check(f'{label}: the page is drawn by the {want} chip',
              (('intel' in text or 'amd' in text) if want == 'intel' else ('nvidia' in text and 'zink' not in text)), r)
    check(f'{label}: compositing and WebGL are on the graphics chip, no graphics errors in the log',
          r[1] == 'enabled' and r[2] == 'enabled' and not r[3], r)
srv.shutdown()
bad = [r for r in results if not r[1]]
print(f'{len(results) - len(bad)}/{len(results)} passed')
sys.exit(1 if bad else 0)
