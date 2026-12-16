"""Performance settings (N-10): the core limit reaches every process, the memory limit puts the
oldest tabs to sleep, and the battery saver follows the plug (a made-up one). Linux only."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))

if os.name == 'nt':
    print('Linux only (it reads /proc and fakes /sys/class/power_supply).'); sys.exit(0)

power = tempfile.mkdtemp(prefix='cons-power-')
def plug(on):
    for supply, values in (('AC', {'type': 'Mains', 'online': '1' if on else '0'}),
                           ('BAT0', {'type': 'Battery', 'status': 'Charging' if on else 'Discharging'})):
        os.makedirs(os.path.join(power, supply), exist_ok=True)
        for name, value in values.items():
            open(os.path.join(power, supply, name), 'w').write(value + '\n')
plug(True)
os.environ['CONSTELLATIONS_POWER_DIR'] = power

open(os.path.join(site, 'heavy.html'), 'w').write(
    '<title>loading</title><script>window.keep=[];for(let i=0;i<12;i++){const b=new Uint8Array(100*1048576);'
    'for(let j=0;j<b.length;j+=4096)b[j]=1+(j%251);keep.push(b)}document.title="full"</script>')

prof = tempfile.mkdtemp(prefix='cons-prof-')
data = os.path.join(prof, 'Constellations')
os.makedirs(data, exist_ok=True)
json.dump({'memoryLimit': 1024, 'cpuCores': 2, 'batterySaver': 'On battery', 'stars': 'Drifting'},
          open(os.path.join(data, 'settings.json'), 'w'))
open(os.path.join(prof, 'urls.txt'), 'w').write('http://127.0.0.1:%d/a.html\n' % SRV)

def family(root):
    parents = {}
    for name in os.listdir('/proc'):
        if name.isdigit():
            try: parents[int(name)] = int(open('/proc/%s/stat' % name).read().rsplit(')', 1)[1].split()[1])
            except (OSError, ValueError): pass
    ours = [root]
    for pid in ours:
        ours += [c for c, p in parents.items() if p == pid and c not in ours]
    return ours

def cpus_of(pid):
    try:
        line = next(l for l in open('/proc/%d/status' % pid) if l.startswith('Cpus_allowed_list'))
    except (OSError, StopIteration):
        return None
    count = 0
    for part in line.split(':')[1].strip().split(','):
        a, _, b = part.partition('-'); count += int(b or a) - int(a) + 1
    return count

def sleeping(): return V('window.__uiState.tabs.filter(t=>t.sleeping).map(t=>t.url||t.title)')
def mb():
    bridge({'type': 'query-performance'}); time.sleep(1)
    return V('(window.__uiState.performance||{}).memory_mb||0')

p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(3)
    counts = [c for c in map(cpus_of, family(p.pid)) if c is not None]
    check('every process stays on 2 cores', len(counts) > 3 and max(counts) <= 2, counts)

    bridge({'type': 'open', 'url': 'http://127.0.0.1:%d/heavy.html' % SRV})
    heavy = wait(lambda: V("window.__uiState.tabs.some(t=>t.title==='full')") is True, 90)
    check('a page holding 1.2 GB is open', bool(heavy), V('window.__uiState.tabs.map(t=>t.title)'))
    bridge({'type': 'open', 'url': 'http://127.0.0.1:%d/b.html' % SRV}); time.sleep(1)
    before = mb()
    check('the memory in use is measured', before > 1200, before)
    gone = wait(lambda: any('heavy' in (u or '') or u == 'full' for u in sleeping()), 60, 2)
    check('over the limit, the heavy background tab goes to sleep', bool(gone), (sleeping(), V('window.__uiState.tabs.map(t=>[t.url,t.title,t.sleeping])')))
    after = wait(lambda: mb() < before - 800, 30, 2)
    check('...and its memory comes back', bool(after), (before, mb()))
    check('the tab on screen stays awake', not any('b.html' in (u or '') for u in sleeping()), sleeping())

    heavy_id = V("window.__uiState.tabs.find(t=>(t.url||'').includes('heavy')).id")
    bridge({'type': 'show', 'view': heavy_id})
    woke = wait(lambda: page_ws('heavy.html') and V("window.__uiState.tabs.find(t=>(t.url||'').includes('heavy')).title") == 'full', 60)
    check('showing the slept tab loads it again', bool(woke), V('window.__uiState.tabs.map(t=>[t.url,t.title,t.sleeping])'))
    ev(page_ws('heavy.html'), 'history.back()', gesture=True); time.sleep(3)
    url = V("(window.__uiState.tabs.find(t=>t.id===%s)||{}).url||''" % json.dumps(heavy_id))
    check('...and Back does not lead to a blank page', 'heavy.html' in url, url)
    bridge({'type': 'show', 'view': V("window.__uiState.tabs.find(t=>(t.url||'').includes('b.html')).id")}); time.sleep(1)

    check('on mains power nothing is saved', V('!!window.__uiState.savingPower') is False)
    plug(False)
    on = wait(lambda: V('!!window.__uiState.savingPower') is True, 25, 1)
    check('pulling the plug turns the battery saver on by itself', bool(on))
    plug(True)
    off = wait(lambda: V('!!window.__uiState.savingPower') is False, 25, 1)
    check('...and plugging in turns it off', bool(off))

    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1.5)
    ui("[...document.querySelectorAll('.settings-nav button')].find(b=>b.textContent==='Performance').click(); 1")
    line = wait(lambda: ui("(document.querySelector('.performance-now')||{}).textContent||''") or None, 10)
    check('the settings page says how things stand', bool(line) and '2 of' in line, line)
    if os.environ.get('SHOT'): host.capture(os.environ['SHOT'], 1)
    ui("[...document.querySelectorAll('.settings-content button')].find(b=>b.textContent==='Always').click(); 1")
    check('"Always" takes effect at once', bool(wait(lambda: V('!!window.__uiState.savingPower') is True, 8, 0.5)))
    saved = json.load(open(os.path.join(data, 'settings.json')))
    check('...and is saved, with the other limits kept', saved.get('batterySaver') == 'Always' and saved.get('cpuCores') == 2 and saved.get('memoryLimit') == 1024, saved)
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
