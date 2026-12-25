"""Both OSes (Q-48): each space (Home, Work, Personal) can have its own name, colour and theme. Set in the
real Settings page; the look follows the space you are in and survives a restart."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

out = os.path.join(ROOT, 'out', 'live', 'space-looks')
os.makedirs(out, exist_ok=True)
prof = tempfile.mkdtemp(prefix='cons-prof-')
V = lambda e: json.loads(ui(f'JSON.stringify({e})'))


def start():
    p = launch([], prof)
    wait(lambda: ui_ws() and ui('!!window.__uiState?.settings') is True, 30)
    time.sleep(2)
    return p


def go(space):
    bridge({'type': 'switch-space', 'space': space}); time.sleep(1.2)


def look():
    """The accent and the background as the browser draws them."""
    return V("(()=>{const d=document.createElement('i');document.body.append(d);d.style.color='var(--accent)';"
             "d.style.background='var(--bg)';const c=getComputedStyle(d);const r=[c.color,c.backgroundColor];d.remove();return r})()")


def pick(label, choice):
    ui(f"(()=>{{const b=document.querySelector('.settings-content button[aria-label=\"{label}\"]');b.click();"
       f"[...b.parentElement.querySelectorAll('button')].find(x=>x!==b&&x.textContent==='{choice}').click();return 1}})()")
    time.sleep(0.7)


def rename(name):
    ui("(()=>{const i=document.querySelector('.settings-content input[aria-label=\"Name of the space\"]');"
       f"i.value={json.dumps(name)};i.dispatchEvent(new Event('change',{{bubbles:true}}));return 1}})()")
    time.sleep(0.7)


def shot(name):
    if not WINDOWS:
        host.capture(os.path.join(out, name), 1)


SEA, MINT, ROSE = 'rgb(90, 208, 240)', 'rgb(110, 231, 183)', 'rgb(255, 143, 163)'
BLACK, EMBER = 'rgb(0, 0, 0)', 'rgb(5, 2, 0)'
p = start()
try:
    check('at first every space looks alike', look() == [SEA, BLACK], look())
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(0.8)
    ui("[...document.querySelectorAll('.page-internal *')].filter(e=>e.children.length===0&&e.textContent==='Appearance')[0].click(); 1"); time.sleep(0.6)
    pick('Space', 'Work')
    rename('  Study  ')
    pick('Colour of the space', 'Rose')
    pick('Theme of the space', 'Ember')
    check('changing Work leaves Home as it is', look() == [SEA, BLACK], look())
    ui("[...document.querySelectorAll('.settings-content div')].find(d=>d.textContent==='Spaces')?.scrollIntoView(); 1"); time.sleep(0.5)
    shot('settings')
    go(1); time.sleep(0.5)
    check('Work: its theme, with its own colour', look() == [ROSE, EMBER], look())
    shot('work')
    go(0)
    check('back in Home: the usual look', look() == [SEA, BLACK], look())
    names = V("[...document.querySelectorAll('.rail-spaces [role=button]')].map(b=>b.title||b.querySelector('title')?.textContent)")
    check('pointing at a dot shows the name', names == ['Home', 'Study', 'Personal'], names)
    # the browser's own theme changes only the spaces without one
    s = V('window.__uiState.settings')
    s['theme'], s['accent'] = 'Lagoon', 'Mint'
    bridge({'type': 'save-settings', 'settings': s}); bridge({'type': 'load-settings'}); time.sleep(1)
    lagoon = look()
    go(1)
    check('another theme for the browser leaves Work alone', lagoon == ['rgb(46, 230, 200)', BLACK] and look() == [ROSE, EMBER], (lagoon, look()))
    s['spaces'][1]['theme'] = ''
    bridge({'type': 'save-settings', 'settings': s}); bridge({'type': 'load-settings'}); time.sleep(1)
    check('a space can have only its own colour', look() == [ROSE, BLACK], look())
    go(0)
    check('and the theme\'s own accent is back in Home', look() == lagoon, look())
    s['trail'] = 'Wide'; s['spaces'][1]['theme'] = 'Gone'
    bridge({'type': 'save-settings', 'settings': s}); time.sleep(1.5)
finally:
    kill(p)

p = start()
try:
    go(1)
    check('after a restart: still its colour; a theme that no longer exists is ignored', look() == [ROSE, BLACK], look())
    ui("window.__uiState.rail='expanded'; 1"); bridge({'type': 'load-settings'}); time.sleep(1)
    check('the wide trail shows its name', V("document.querySelector('.rail-bottom')?.textContent") == 'Study', V("document.querySelector('.rail-bottom')?.textContent"))
    shot('wide')
finally:
    kill(p)

print(f'{sum(ok for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
