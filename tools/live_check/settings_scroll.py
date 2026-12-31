"""Settings: a switch keeps your place on the page, and the page shows no scroll bar."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
S = lambda e: ui('JSON.stringify(%s)' % e)
V = lambda e: json.loads(S(e))
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(3)
    host.resize(100, 60, 1100, 620)
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(1)
    ui("[...document.querySelectorAll('.page-internal *')].filter(e=>e.children.length===0&&e.textContent==='Appearance')[0].click(); 1"); time.sleep(0.6)
    ui("document.querySelector('.settings-content').scrollTop = 300; 1"); time.sleep(0.3)
    before = V("document.querySelector('.settings-content').scrollTop")
    ui("document.querySelector('.settings-content [role=switch], .settings-content .switch, .settings-content button[aria-checked]').click(); 1"); time.sleep(0.8)
    after = V("document.querySelector('.settings-content').scrollTop")
    check('toggling a switch keeps the scroll position', before > 100 and abs(after - before) < 5, (before, after))
    check('the settings page has no scroll bar', V("getComputedStyle(document.querySelector('.settings-content')).scrollbarWidth") == 'none' and V("getComputedStyle(document.querySelector('.page-internal')).overflowY") == 'hidden')
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if results and all(r[1] for r in results) else 1)
