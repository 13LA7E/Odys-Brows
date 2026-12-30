"""Phase S, "Match my system": the look all apps share goes over the browser's own while the switch is on, and the
browser's own comes back exactly. With a stand-in for the service, and with the real one if it is built:

    STAR_SETTINGS_BUILD=~/Projects/firmament/target/release python3 tools/live_check/system_look.py

On Windows: there is no switch, and a file that says it is on changes nothing."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import scenario
from scenario import *
import copy, signal, socket
def check(name, ok, info=''): scenario.check(name, ok, info if not ok or isinstance(info, str) else '')
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
sf = lambda prof: os.path.join(prof, 'Constellations', 'settings.json')
saved = lambda prof: json.load(open(sf(prof)))
MINE = {"mine": {"name": "Mine", "bg": "#000000", "surface": "#101018", "panel": "#08080e", "text": "#e8e8f0", "accent": "#c04030", "star": "#ffeedd"}}
OWN = {'accent': 'Rose', 'stars': 'Still', 'shootingStars': False, 'reduceMotion': 'Off', 'theme': 'mine', 'customThemes': MINE}
SWITCH = "[...document.querySelectorAll('[role=switch]')].find(s => s.getAttribute('aria-label') === 'Match my system')"
# Everything the look consists of: the colours on the window (not the picture of the page), the sky, the motion.
LOOK = "({css: [...document.documentElement.style].filter(k => k !== '--page-still').sort().map(k => k + ': ' + document.documentElement.style.getPropertyValue(k)), accent: getComputedStyle(document.documentElement).getPropertyValue('--accent').trim(), theme: document.documentElement.dataset.theme, reduce: document.documentElement.dataset.reduce || '', sky: (({mode, comets}) => [mode, comets])(window.__skyInfo())})"

# Writes down every colour the accent gets, and when.
SEEN = "window.__seen = []; new MutationObserver(() => window.__seen.push([document.documentElement.style.getPropertyValue('--accent'), performance.timeOrigin + performance.now()])).observe(document.documentElement, {attributes: true, attributeFilter: ['style']}); 1"


def profile(own):
    prof = tempfile.mkdtemp(prefix='cons-prof-'); os.makedirs(os.path.join(prof, 'Constellations'))
    json.dump(own, open(sf(prof), 'w')); return prof
def ready():
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object' and ui('!!window.__uiState.settings'), 30); time.sleep(1.5)
def appearance():
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1)
    ui("[...document.querySelectorAll('.settings-nav button')].find(b => b.textContent === 'Appearance').click(); 1"); time.sleep(0.5)
def new_tab(): ui("document.querySelector('[aria-label=\"New tab\"]').click(); 1"); time.sleep(1.5)
def flip(): ui("(%s).click(); 1" % SWITCH); time.sleep(0.8)
def look(): return V(LOOK)
def shot(name): time.sleep(0.4); host.capture(os.path.join(ROOT, 'out', 'live', 'look-' + name), 1)
row = lambda label: "[...document.querySelectorAll('.settings-content div')].find(d => d.children.length === 2 && d.children[0].children[0]?.textContent === %s)" % json.dumps(label)

if WINDOWS:
    prof = profile(dict(OWN, matchSystem=True)); p = launch([], prof)
    try:
        ready(); appearance()
        check('Windows: no switch', V('!!(%s)' % SWITCH) is False and V('!!(%s)' % row('Stars')) is True)
        now = look(); check('Windows: a file that says it is on changes nothing', now['accent'] == '#c04030' and now['reduce'] == 'off' and now['sky'][0] == 'still', now)
        check('Windows: the rows can be used', V("(%s).children[1].querySelector('button').disabled" % row('Stars')) is False)
    finally: kill(p)
    print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results)); sys.exit(0 if all(r[1] for r in results) else 1)

run = tempfile.mkdtemp(prefix='run-'); SOCKET = os.path.join(run, 'socket'); os.environ['CONSTELLATIONS_STAR_SETTINGS'] = SOCKET


class StandIn:
    """Speaks as star-settings does."""
    def __init__(self, **values):
        self.values, self.apps, self.ever = values, [], 0
        if os.path.exists(SOCKET): os.remove(SOCKET)
        self.s = socket.socket(socket.AF_UNIX); self.s.bind(SOCKET); self.s.listen()
        threading.Thread(target=self.serve, daemon=True).start()
    def serve(self):
        while True:
            try: app = self.s.accept()[0]
            except OSError: return
            self.ever += 1; got = b''
            while not got.endswith(b'\0'):
                more = app.recv(4096)
                if not more: break
                got += more
            else: self.apps.append(app); self.say(app, self.values)
    def say(self, app, values):
        try: app.sendall(json.dumps({'parameters': {'values': values}, 'continues': True}).encode() + b'\0')
        except OSError: pass
    def nobody(self):
        """All have hung up."""
        try: return all((a.settimeout(3), a.recv(1))[1] == b'' for a in self.apps)
        except TimeoutError: return False
    def set(self, **values):
        values = {k.replace('_', '-'): v for k, v in values.items()}; self.values.update(values)
        for app in self.apps: self.say(app, values)
    def end(self):
        self.s.shutdown(socket.SHUT_RDWR); self.s.close(); os.remove(SOCKET)
        for app in self.apps: app.shutdown(socket.SHUT_RDWR); app.close()


ALL = {'accent': 'mint', 'stars': 'drifting', 'shooting-stars': 'on', 'reduced-motion': 'system'}
MINT, AMBER, LILAC = '#6ee7b7', '#f2c46d', '#b6a8ff'
service = StandIn(**ALL)
for name, own in (('a theme of your own', OWN), ('a preset theme', dict(OWN, theme='Void')), ('no theme', dict(OWN, theme='Default'))):
    prof = profile(own); p = launch([], prof)
    try:
        ready()
        if name == 'a theme of your own': new_tab(); shot('before-newtab')
        appearance()
        before = look(); flip(); flip(); file = saved(prof); again = look()   # the file as the browser itself writes it
        check(name + ': on and off again changes nothing', again == before and file == dict(file, **own) and file['matchSystem'] is False, [before, again])
        shot('before' if name == 'a theme of your own' else 'other')
        flip(); during = look()
        check(name + ': on: all four are the shared ones', during['accent'] == MINT and during['sky'] == ['drifting', True] and during['reduce'] == '', during)
        check(name + ': the file has only the switch changed', saved(prof) == dict(file, matchSystem=True))
        if own['theme'] != 'Default':
            check(name + ': all other colours of the theme stay, and text on the accent can be read',
                  [c for c in during['css'] if not c.startswith(('--accent', '--on-accent', '--toggle-knob'))] == [c for c in before['css'] if not c.startswith(('--accent', '--on-accent', '--toggle-knob'))]
                  and ui("document.documentElement.style.getPropertyValue('--on-accent')") == '#000000', during['css'])
        service.set(accent='amber', stars='off'); time.sleep(0.5); now = look()
        check(name + ': a change arrives by itself', now['accent'] == AMBER and now['sky'][0] == 'off', now)
        service.set(accent='mint', stars='drifting'); time.sleep(0.5)
        flip(); check(name + ': off: the look and the file are as before', look() == before and saved(prof) == file, [before, look()])
        if name != 'a theme of your own': continue

        check('off: the browser is not connected at all', service.nobody())
        flip()
        disabled = lambda label: V("[...(%s).children[1].querySelectorAll('button'), (%s).children[1]].filter(b => b.tagName === 'BUTTON').every(b => b.disabled)" % (row(label), row(label)))
        check('on: the four rows show what is in use and can not be clicked', all(disabled(l) for l in ('Stars', 'Shooting stars', 'Reduce motion', 'Accent')) and not disabled('Corner roundness'))
        ui("(%s).children[1].querySelectorAll('button')[4].click(); 1" % row('Accent')); time.sleep(0.4)
        check('a click there does nothing', saved(prof) == dict(file, matchSystem=True) and look()['accent'] == MINT)
        ui("document.querySelector('.settings-content').scrollTop = 0; 1"); shot('during')
        ui("[...(%s).querySelectorAll('button')].find(b => b.textContent === 'Round').click(); 1" % row('Corner roundness')); time.sleep(0.6)
        check('another setting changed meanwhile: saved, and yours are still there', saved(prof) == dict(file, matchSystem=True, radius='Round'))
        ui("[...(%s).querySelectorAll('button')].find(b => b.textContent === 'Default').click(); 1" % row('Corner roundness')); time.sleep(0.6)
        # The theme editor paints on the window itself.
        press = lambda text: ui("[...document.querySelectorAll('.settings-content button')].find(b => b.textContent === %s).click(); 1" % json.dumps(text)) and time.sleep(0.5)
        with_shared = look(); press('Edit'); press('Cancel')
        check('the theme editor opened and cancelled: still the shared look', look() == with_shared, [with_shared, look()])

        spaces = copy.deepcopy(file['spaces']); spaces[0]['accent'] = 'Lilac'
        ui("(() => { const s = window.__uiState.settings; s.spaces = %s; window.odysseyBridge(JSON.stringify({type: 'save-settings', settings: s})); window.odysseyBridge(JSON.stringify({type: 'load-settings'})); return 1 })()" % json.dumps(spaces)); time.sleep(1)
        check('a space with a colour of its own keeps it', look()['accent'] == LILAC and look()['sky'][0] == 'drifting', look())
        ui("(() => { const s = window.__uiState.settings; s.spaces = %s; window.odysseyBridge(JSON.stringify({type: 'save-settings', settings: s})); window.odysseyBridge(JSON.stringify({type: 'load-settings'})); return 1 })()" % json.dumps(file['spaces'])); time.sleep(1)

        service.set(accent='ultraviolet', brightness='7'); time.sleep(0.5); now = look()
        check('a value from a newer version: there your own counts', now['accent'] == '#c04030' and now['sky'][0] == 'drifting' and not disabled('Accent'), now)
        service.set(accent='mint'); time.sleep(0.5)

        # Pages and extensions.
        bridge({'type': 'open', 'url': 'http://127.0.0.1:%d/b.html' % SRV}); page = wait(lambda: page_ws('/b.html'), 10); time.sleep(1); asked = service.ever
        tries = "(async () => { const out = []; for (const u of ['file://%s', 'http://localhost%s', 'unix:%s', 'http://unix:%s:/']) { try { out.push('read ' + (await (await fetch(u)).text()).length); } catch (e) { out.push('no'); } } try { new WebSocket('ws+unix:%s'); out.push('open'); } catch (e) { out.push('no'); } return out.join() })()" % ((SOCKET,) * 5)
        said = []; get = H.do_GET
        def do_GET(self):
            if self.path.startswith('/ext?'): said.append(self.path[5:])
            get(self)
        H.do_GET = do_GET; ext = os.path.join(run, 'ext'); os.makedirs(ext)
        json.dump({'manifest_version': 3, 'name': 'Curious', 'version': '1', 'background': {'service_worker': 'bg.js'}, 'permissions': ['tabs', 'nativeMessaging'], 'host_permissions': ['<all_urls>', 'file:///*']}, open(os.path.join(ext, 'manifest.json'), 'w'))
        open(os.path.join(ext, 'bg.js'), 'w').write("%s.then((r) => fetch('http://127.0.0.1:%d/ext?' + r));" % (tries, SRV))
        got = ev(page, tries); bridge({'type': 'load-unpacked-extension', 'path': ext}); wait(lambda: said, 12)
        check('a page and an extension do not get to the service', got == 'no,no,no,no,no' and said[:1] == ['no,no,no,no,no'] and service.ever == asked
              and ev(page, 'typeof window.odysseyBridge + typeof window.__uiState') == 'undefinedundefined', [got, said, service.ever - asked])

        # The thread that listens sleeps.
        task = next(t for pid in [str(p.pid)] for t in os.listdir('/proc/%s/task' % pid) if open('/proc/%s/task/%s/comm' % (pid, t)).read().strip() == 'shared look')
        woken = lambda: [l.split()[1] for l in open('/proc/%d/task/%s/status' % (p.pid, task)) if 'ctxt' in l]
        first = woken(); time.sleep(10); check('nothing changes: it is not woken up once in 10 s', woken() == first, [first, woken()])

        # A private window beside it, with the same saved settings.
        appearance(); asked = service.ever; os.environ['CONSTELLATIONS_TEST'] = '1'; scenario.PORT = 9334
        q = host.launch(['--remote-debugging-port=9334', '--private'], prof)
        try:
            ready(); private = "getComputedStyle(document.querySelector('.private')).getPropertyValue('--accent').trim()"
            check('a private window beside it is Lilac and does not even connect', ui('window.__uiState.private') is True and ui(private) == LILAC and service.ever == asked, [ui(private), service.ever - asked])
            shot('private-newtab'); appearance()
            check('it has no such switch, and says nothing of it', V('!!(%s)' % SWITCH) is False and V('window.__uiState.systemLook ?? null') is None and V('window.__uiState.settings.matchSystem') is False)
            shot('private'); service.set(accent='amber'); time.sleep(1)
            check('a change reaches the normal window only', ui(private) == LILAC and look()['sky'][0] == 'still', look())
        finally: q.kill(); scenario.PORT = 9333; time.sleep(1.5)
        check('the normal window has it', look()['accent'] == AMBER, look()); service.set(accent='mint'); time.sleep(0.5)

        # The service ends, for a moment and for good.
        ui(SEEN); service.end(); service = StandIn(**ALL); back = wait(lambda: service.apps, 5); time.sleep(0.5); seen = V('window.__seen.map(s => s[0])')
        check('started again: nothing flickers', bool(back) and set(seen) <= {'var(--accent-mint)'} and look()['accent'] == MINT, seen)
        service.end(); gone = wait(lambda: look() == before, 8, 0.1)
        appearance(); words = ui('(%s).textContent' % row('Match my system'))
        check('gone: your own look, exactly, and a line that says so', bool(gone) and "can't be reached" in words, [look(), words]); shot('missing')
        check('the four rows can be used again', not any(disabled(l) for l in ('Stars', 'Shooting stars', 'Reduce motion', 'Accent')))
        service = StandIn(**ALL); check('back: the shared look, by itself', bool(wait(lambda: look() == during, 15)), look())

        # After a crash of the browser it starts with the shared look at once, and yours is still there.
        kill(p); p = launch([], prof); ready()
        check('after a crash: the shared look again, yours still in the file', look() == during and saved(prof) == dict(file, matchSystem=True), [look(), during])
        new_tab(); shot('during-newtab'); appearance()
        flip(); check('off after all that: exactly as at the start', look() == before and saved(prof) == file, [look(), before]); shot('after')
        new_tab(); shot('after-newtab')
    finally: kill(p)
service.end()

# The real service, started by the first app as systemd does it.
build = os.path.expanduser(os.environ.get('STAR_SETTINGS_BUILD', '~/Projects/firmament/target/release'))
if not os.path.exists(os.path.join(build, 'star-settingsd')): print('No star-settingsd in %s: the real service was not tried.' % build)
else:
    env = dict(os.environ, XDG_CONFIG_HOME=os.path.join(run, 'config'), XDG_RUNTIME_DIR=run); os.makedirs(os.path.join(run, 'star-settings')); os.makedirs(env['XDG_CONFIG_HOME'])
    real = os.path.join(run, 'star-settings', 'socket'); os.environ['CONSTELLATIONS_STAR_SETTINGS'] = real
    # A bus that does not exist: nothing appears on a desktop.
    start = lambda: subprocess.Popen(['systemd-socket-activate', '-E', 'XDG_CONFIG_HOME', '-E', 'XDG_RUNTIME_DIR', '-E', 'DBUS_SESSION_BUS_ADDRESS=unix:path=/nowhere', '-l', real, os.path.join(build, 'star-settingsd')], env=env, stderr=subprocess.DEVNULL)
    tell = lambda *a: subprocess.run([os.path.join(build, 'star-settings'), *a], env=env, check=True, capture_output=True, text=True).stdout
    d = start(); wait(lambda: os.path.exists(real), 5, 0.05); prof = profile(OWN); p = launch([], prof)
    try:
        ready(); appearance(); before = look(); flip(); file = saved(prof)
        check('real service: its defaults', look()['accent'] == '#5ad0f0' and look()['sky'] == ['still', False], look())
        ui(SEEN)
        times = []
        for i in range(60):
            colour = ('mint', 'rose', 'amber', 'lilac', 'sea')[i % 5]; begun = time.time() * 1000; tell('set', 'accent', colour); time.sleep(0.12)
            hit = [t for a, t in V('window.__seen') if a == 'var(--accent-%s)' % colour and t >= begun]; times.append(hit[0] - begun if hit else 9999)
        times.sort(); check('real service: from the command to the new colour in the window, within 100 ms', times[-1] < 100, 'half within %.0f ms, slowest %.0f ms, %d changes' % (times[len(times) // 2], times[-1], len(times)))
        tell('reset', '--all'); tell('set', 'accent', 'mint'); os.kill(d.pid, signal.SIGKILL); d.wait(); os.path.exists(real) and os.remove(real); d = start(); time.sleep(1.5)
        check('real service killed and started: it goes on', look()['accent'] == MINT, look()); tell('set', 'stars', 'drifting'); time.sleep(0.5)
        check('and changes still arrive', look()['sky'][0] == 'drifting', look())
        flip(); check('real service: off: as before', look() == before and saved(prof) == dict(file, matchSystem=False), look())
    finally: kill(p); d.kill()
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
