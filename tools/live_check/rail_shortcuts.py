"""Both OSes (N-04): the shortcuts at the top of the trail follow Settings > Appearance: another
mail service, a custom AI address, Odysseus at your own server, and Off hides one."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

out = os.path.join(ROOT, 'out', 'live', 'rail-shortcuts')
os.makedirs(out, exist_ok=True)
prof = tempfile.mkdtemp(prefix='cons-prof-')
S = lambda e: ui(f'JSON.stringify({e})')


def start():
    p = launch([], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    return p


def pins():
    return json.loads(S("[...document.querySelectorAll('.rail-pin')].map(b=>[b.getAttribute('aria-label').split(',')[0],b.title])"))


def appearance():
    bridge({'type': 'open', 'url': 'constellations://settings'})
    time.sleep(0.8)
    ui("[...document.querySelectorAll('.page-internal *')].filter(e=>e.children.length===0&&e.textContent==='Appearance')[0].click(); 1")
    time.sleep(0.6)


def pick(label, choice):
    ui(f"(()=>{{const b=document.querySelector('.settings-content button[aria-label=\"{label}\"]');b.click();"
       f"[...b.parentElement.querySelectorAll('button')].find(x=>x!==b && x.textContent==='{choice}').click();return 1}})()")
    time.sleep(0.8)


def address(label, url):
    ui(f"(()=>{{const i=document.querySelector('.settings-content input[aria-label=\"{label} address\"]');"
       f"i.value={json.dumps(url)};i.dispatchEvent(new Event('input',{{bubbles:true}}));return 1}})()")
    time.sleep(0.8)


def press(name):
    ui(f"document.querySelector('.rail-pin[aria-label^=\"{name}\"]').click(); 1")
    time.sleep(1.5)
    return ui('(window.__uiState.tabs.find(t=>t.id===window.__uiState.activeTab)||{}).url')


p = start()
try:
    names = [n for n, _ in pins()]
    check('at first: mail, calendar, notes, AI and Odysseus', names == ['Mail', 'Calendar', 'Notes', 'AI', 'Odysseus'], names)
    appearance()
    pick('Mail', 'Yahoo')
    pick('AI assistant', 'Custom…')
    address('AI assistant', f'http://127.0.0.1:{SRV}/b.html')
    address('Odysseus', f'http://127.0.0.1:{SRV}/c.html')
    pick('Calendar', 'Off')
    got = pins()
    check('the trail follows at once', [n for n, _ in got] == ['Mail', 'Notes', 'AI', 'Odysseus']
          and got[0][1].startswith('Mail (Yahoo)'), got)
    check('the AI shortcut opens the custom address', press('AI') == f'http://127.0.0.1:{SRV}/b.html')
    check('the Odysseus shortcut opens your server', press('Odysseus') == f'http://127.0.0.1:{SRV}/c.html')
    url = press('Mail') or ''
    check('the mail shortcut opens Yahoo', 'mail.yahoo.com' in url or 'login.yahoo.com' in url, url)
    time.sleep(1.5)
finally:
    kill(p)

p = start()
try:
    got = pins()
    check('the choices are there after a restart', [n for n, _ in got] == ['Mail', 'Notes', 'AI', 'Odysseus']
          and got[0][1].startswith('Mail (Yahoo)'), got)
    if not WINDOWS:
        host.capture(os.path.join(out, 'rail'), 1)
finally:
    kill(p)

print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
