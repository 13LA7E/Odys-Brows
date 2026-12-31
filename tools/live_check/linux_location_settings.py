"""Linux, G-03: Settings > Privacy > Location, used like a person would: the explanation before Automatic,
a fixed place from the list of cities or by numbers, the websites with an answer and their Remove
buttons, and the small sign while a page gets the location. Made-up places, a stand-in for the desktop.
SHOTS=<folder> also saves pictures."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS: sys.exit('Linux only')
here = os.path.dirname(os.path.abspath(__file__))
tmp = tempfile.mkdtemp(prefix='cons-place-')
system = 'unix:path=' + os.path.join(tmp, 'system')
bus = subprocess.Popen(['dbus-daemon', '--session', '--nofork', '--nopidfile', '--address=' + system], stderr=subprocess.DEVNULL)
wait(lambda: os.path.exists(os.path.join(tmp, 'system')), 5, 0.05)
session = os.environ['DBUS_SESSION_BUS_ADDRESS']
d = subprocess.Popen([sys.executable, os.path.join(here, 'fake_location.py'), tmp], stdout=subprocess.PIPE, text=True, env={**os.environ, 'DBUS_SYSTEM_BUS_ADDRESS': system})
if d.stdout.readline().strip() != 'ready': sys.exit('the stand-ins did not start')
real_env = host.app_env
host.app_env = lambda profile: {**real_env(profile), 'DBUS_SYSTEM_BUS_ADDRESS': system, 'DBUS_SESSION_BUS_ADDRESS': session}
SITE = f'http://localhost:{SRV}'
open(os.path.join(site, 'map.html'), 'w').write('<!doctype html><title>Harbour map</title><h1>Harbour map</h1>')
open(os.path.join(site, 'other.html'), 'w').write('<!doctype html><title>Tide tables</title><h1>Tide tables</h1>')
prof = tempfile.mkdtemp(prefix='cons-prof-')
os.makedirs(os.path.join(prof, 'Constellations', 'Default'))
json.dump({'profile': {'content_settings': {'exceptions': {'geolocation': {f'{SITE},*': {'setting': 1}, 'https://weather.example:443,*': {'setting': 1}, 'https://ads.example:443,*': {'setting': 2}},
                                                           'notifications': {'https://mail.example:443,*': {'setting': 1}}}}}}, open(os.path.join(prof, 'Constellations', 'Default', 'Preferences'), 'w'))
json.dump({'rail': 'expanded'}, open(os.path.join(prof, 'Constellations', 'settings.json'), 'w'))
open(os.path.join(prof, 'urls.txt'), 'w').write(f'{SITE}/map.html\n{SITE}/other.html\n')
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
saved = lambda key: json.load(open(os.path.join(prof, 'Constellations', 'settings.json'))).get(key)
BLOCK = "document.querySelector('.location-settings')"
# "Automatic" and "Off" are also in the list of another setting: the last ones are ours.
button = lambda word: f"[...document.querySelectorAll('button')].findLast((b) => b.textContent === '{word}')"
click = lambda word: ui(button(word) + '.click();1')
there = lambda word: V(f"!!{button(word)}")
text = lambda: wait(lambda: V("(document.querySelector('.settings-content') || {}).innerText || ''"), 5, 0.1) or 'NO SETTINGS: ' + V('document.body.innerText')
rows = lambda: V("[...document.querySelectorAll('.site-permission')].map((r) => r.innerText.replace(/\\n+/g, ' | '))")
sign = lambda: V("[...document.querySelectorAll('.rail-tab-row, .rail-tab-btn')].filter((b) => b.querySelector('.place-sign')).map((b) => b.title)")
helm = lambda: V("!!document.querySelector('.helm .place-sign')")
ONE = "new Promise((d) => navigator.geolocation.getCurrentPosition((p) => d([p.coords.latitude, p.coords.longitude, p.coords.accuracy].join()), (e) => d('error ' + e.code), {maximumAge: 0}))"
view = lambda title: V(f"window.__uiState.tabs.find((t) => t.title === '{title}').id")


def show(view_id):
    ui(f"document.querySelectorAll('.rail-tab-row, .rail-tab-btn')[window.__uiState.tabs.findIndex((t) => t.id === {view_id})].click();1"); time.sleep(0.6)


def one():
    """What the page gets. A page in the background waits, so it is shown for that."""
    before = V('window.__uiState.activeTab'); mine = view('Harbour map')
    if before != mine: show(mine)
    got = ev(wait(lambda: page_ws('/map.html'), 5), ONE, True)
    if before != mine: show(before); wait(lambda: V("!!document.querySelector('.settings-content')"), 5, 0.1)
    return got


def shot(name, scroll=True):
    if not os.environ.get('SHOTS'): return
    if scroll: ui(f"{BLOCK}.scrollIntoView({{block: 'start'}}); document.querySelector('.settings-content').scrollBy(0, -40); 1")
    time.sleep(0.6); host.capture(os.path.join(os.environ['SHOTS'], name), 1)


def type_place(value):
    ui(f"(() => {{ const i = document.querySelector('.location-place'); i.focus(); i.value = {json.dumps(value)}; i.dispatchEvent(new Event('input')); }})();1")
    time.sleep(0.6)
    return V("[...document.querySelectorAll('.location-choice')].map((b) => b.textContent)")


p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30, 0.2)
    page = wait(lambda: page_ws('/map.html'), 20); wait(lambda: V("window.__uiState.tabs.filter((t) => ['Harbour map', 'Tide tables'].includes(t.title)).length") == 2, 20, 0.1)
    check('off at first: a page is told no', one() == 'error 1')
    check('...and there is no sign', sign() == [] and not helm(), sign())

    bridge({'type': 'open', 'url': 'constellations://settings'}); wait(lambda: V("!!document.querySelector('.settings-content')"), 10, 0.1)
    click('Privacy'); wait(lambda: len(rows()) == 4, 10, 0.1)
    check('the part is there and says that it is off', V(f'!!{BLOCK}') and 'Websites that ask are told no' in text(), text()[-900:])
    check('the websites with an answer are under Location, the others below', [r.split(' | ')[0] for r in rows()][-1] == 'mail.example' and sum('Location: ' in r for r in rows()) == 3, rows())
    shot('G-03-off')

    click('Automatic'); time.sleep(0.4)
    said = text()
    check('Automatic explains first who gets what', all(w in said for w in ('GeoClue', 'BeaconDB', 'Wi-Fi', 'internet address', 'Turn on Automatic')), said[-1500:])
    check('...and is not on yet', one() == 'error 1' and saved('locationSource') in (None, 'Off'), saved('locationSource'))
    shot('G-03-automatic-asks')
    click('Cancel'); time.sleep(0.4)
    check('Cancel leaves it off', not there('Turn on Automatic') and saved('locationSource') in (None, 'Off') and one() == 'error 1')
    click('Automatic'); time.sleep(0.3); click('Turn on Automatic'); time.sleep(0.8)
    check('turned on: saved, and the page gets the place', saved('locationSource') == 'Automatic' and one() == '10.5,20.25,37', (saved('locationSource'), one()))
    shot('G-03-automatic')

    click('Fixed place'); time.sleep(0.4)
    check('a fixed place without a place: told no, and it says so', 'Choose a place below' in text() and one() == 'error 1', text()[-900:])
    got = type_place('qqqq')
    check('a name that is no city', got == [] and 'No city by that name' in text(), got)
    got = type_place('münch')
    check('a city by its name in another language', bool(got) and got[0].startswith('Munich'), got)
    check('...also without the dots, and with its country', type_place('Munchen')[:1] == got[:1] and type_place('munich, ger')[:1] == got[:1], got)
    many = type_place('san')
    check('at most six, the largest first', len(many) == 6, many)
    shot('G-03-city-search')
    check('numbers out of range give nothing', type_place('95, 10') == [] and type_place('10, 200') == [])
    check('numbers are a place too', type_place('10.5, -20.25') == ['10.5, -20.25'])
    ui("document.querySelector('.location-place').dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter'}));1"); time.sleep(0.8)
    check('Enter takes it, the page gets it', one() == '10.5,-20.25,100', (one(), saved('locationPlace')))
    type_place('berlin'); ui("document.querySelector('.location-choice').click();1"); time.sleep(0.8)
    check('a city: the page gets it, with how far off it may be', one() == '52.52,13.4,10000' and 'Berlin, Germany' in text() and '10 km' in text(), (one(), saved('locationPlace')))
    shot('G-03-fixed')

    # The sign.
    time.sleep(5.5)
    check('no sign while no page wants the location', sign() == [], sign())
    show(view('Tide tables')); tide = page_ws('/other.html')
    page = page_ws('/map.html'); show(view('Harbour map')); page = wait(lambda: page_ws('/map.html'), 5)
    ev(page, 'window.w = navigator.geolocation.watchPosition(() => {}); 1')
    check('a page that follows it has the sign, in the trail and in the address bar', wait(lambda: len(sign()) == 1 and helm(), 5, 0.1) and 'Harbour map' in sign()[0], (sign(), helm()))
    shot('G-03-sign', False)
    time.sleep(6); check('...for as long as it does', len(sign()) == 1 and helm(), sign())
    show(view('Tide tables'))
    check('another tab: the first gets nothing while it is not shown, and has no sign', wait(lambda: sign() == [] and not helm(), 6, 0.1) is not None, (sign(), helm()))
    show(view('Harbour map'))
    check('...and has it again when you come back', wait(lambda: len(sign()) == 1 and helm(), 5, 0.1) is not None, (sign(), helm()))
    ev(page, 'navigator.geolocation.clearWatch(window.w); 1')
    check('it goes when the page stops', wait(lambda: sign() == [] and not helm(), 8, 0.1) is not None, sign())
    ev(page, ONE + '; 1'); since = time.time()
    check('a page that asks only once: long enough to be seen', wait(lambda: len(sign()) == 1, 3, 0.05) is not None and (time.sleep(3) or len(sign()) == 1) and wait(lambda: sign() == [], 6, 0.1) is not None, (sign(), time.time() - since))

    # Taking it back while it is in use.
    ev(page, "window.seen = []; navigator.geolocation.watchPosition((p) => seen.push('place'), (e) => seen.push('error ' + e.code)); 1"); time.sleep(1)
    bridge({'type': 'open', 'url': 'constellations://settings'}); wait(lambda: V("!!document.querySelector('.settings-content')"), 10, 0.1); click('Privacy') if there('Privacy') else None; time.sleep(0.8)
    before = len(rows())
    ui("document.querySelector('[aria-label=\"Remove: Location, weather.example\"]').click();1")
    check('Remove takes a website off the list', wait(lambda: len(rows()) == before - 1 and 'weather.example' not in str(rows()), 5, 0.1) is not None, rows())
    ui(f"document.querySelector('[aria-label=\"Remove: Location, {SITE}\"]').click();1")
    check('...and one that was using it', wait(lambda: SITE not in str(rows()), 5, 0.1) is not None, rows())
    show(view('Harbour map'))
    check('...which is told so and has no sign', wait(lambda: str(ev(page, 'seen.join()')) in ('place,error 1', 'place,error 2') and sign() == [], 8, 0.1) is not None, (ev(page, 'seen.join()'), sign()))
    bridge({'type': 'save-settings', 'settings': {**V('window.__uiState.settings'), 'locationPlace': {'name': '', 'latitude': 3, 'longitude': 4, 'accuracy': 50}}}); time.sleep(1.5)
    check('...and hears of no later place', str(ev(page, 'seen.join()')).count('place') == 1 and sign() == [], (ev(page, 'seen.join()'), sign()))

    # The desktop finds nothing: the page is told, and Settings say what is missing.
    open(os.path.join(tmp, 'mood'), 'w').write('refuse')
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(0.8)
    click('Automatic'); time.sleep(0.3); click('Turn on Automatic'); time.sleep(0.8)
    show(view('Harbour map')); page = page_ws('/map.html')
    ev(page, f"window.last = ''; {ONE}.then((r) => window.last = r); 1")
    wait(lambda: 'location' in V("(document.querySelector('.permission-card') || {}).textContent || ''"), 8, 0.1); shot('G-03-question', False)
    ui("[...document.querySelectorAll('.permission-card button')].find((b) => b.textContent.startsWith('Allow')).click();1")
    check('a website that was removed asks again; no place to be had is said clearly', wait(lambda: ev(page, 'window.last') == 'error 2', 15, 0.1) is not None, ev(page, 'window.last'))
    os.remove(os.path.join(tmp, 'mood'))
    check('...and when the desktop has one again, the page that still waits gets it', wait(lambda: str(ev(page, 'seen.join()')).endswith('place'), 15, 0.1) is not None, ev(page, 'seen.join()'))
    ui("document.querySelector('.rail button').click();1"); ui("import('./shell.js').then((m) => m.revealHelm());1"); time.sleep(0.5)
    check('the sign in the wide trail too', len(sign()) == 1 and V("document.querySelectorAll('.rail-tab-row .place-sign').length") == 1, sign()); shot('G-03-sign-wide', False)
    open(os.path.join(tmp, 'mood'), 'w').write('refuse'); bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(6); show(view('Harbour map')); time.sleep(1.5)
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(0.8)
    check('Settings say what Automatic needs', 'It needs GeoClue' in text(), text()[-1200:]); shot('G-03-nothing-found')
    click('Off'); time.sleep(0.4)
    check('Off again', saved('locationSource') == 'Off')
    kill(p)

    p = launch(['--private'], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30, 0.2)
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1.5)
    if there('Privacy'): click('Privacy'); time.sleep(0.5)
    check('a private window has no location settings', not V(f'!!{BLOCK}'))
finally:
    if p: kill(p)
    d.kill(); bus.kill()
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
