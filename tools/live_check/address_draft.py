"""Text typed in the address bar stays while the page redraws, but not into another tab: showing one ends
the typing, so the keys go to that page and the bar hides again (the cursor stayed in the field before)."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/a.html\nhttp://127.0.0.1:{SRV}/b.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
FIELD = "(document.activeElement?.classList.contains('helm-input') ? document.activeElement.value : null)"
TYPE = "(()=>{const i=document.querySelector('.helm input');i.style.display='block';i.focus();i.value='abc';i.dispatchEvent(new InputEvent('input',{bubbles:true}));return document.activeElement===i})()"
typing = lambda: ui("import('./shell.js').then((m) => m.HIDERS.helm.typing === true)")
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    wait(lambda: V("(window.__uiState.tabs||[]).length") >= 2, 20); time.sleep(1.5)
    first = V('window.__uiState.activeTab')
    bridge({'type': 'open', 'url': ''})
    wait(lambda: V('window.__uiState.activeTab') not in (first, None), 8, 0.1); time.sleep(0.6)
    new = V('window.__uiState.activeTab')
    check('typing in the bar of a new tab', ui(TYPE) is True and typing() is True)
    ui("(()=>{const s=window.__uiState;s.shields=(s.shields||0)+1;window.dispatchEvent(new Event('resize'));return 1})()"); time.sleep(0.4)
    check('a redraw leaves the text and the cursor there', V(FIELD) == 'abc', V(FIELD))
    for round in range(3):
        bridge({'type': 'show', 'view': first})
        wait(lambda: V('window.__uiState.activeTab') == first, 5, 0.05)
        seen = [V(FIELD)]
        for _ in range(6): time.sleep(0.05); seen.append(V(FIELD))
        check('another tab: the typing is over', all(x is None for x in seen) and typing() is not True, (seen, typing()))
        bridge({'type': 'show', 'view': new}); time.sleep(0.6)
        ui(TYPE)
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
