"""Q-03: the address bar offers open tabs, from every space, and goes to the one chosen."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
base = 'http://127.0.0.1:%d/' % SRV
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(base + 'b.html\n' + base + 'c.html\n')
active = lambda: V('(window.__uiState.tabs.find(t => t.id === window.__uiState.activeTab) || {}).url || ""').split('/')[-1]
urls = lambda: sorted(V('window.__uiState.tabs.map(t => t.url.split("/").pop())'))
rows = lambda: V("[...document.querySelectorAll('.helm-suggest-row')].map(r => [...r.children].map(c => c.textContent))")
tabs_only = lambda: [r[0] for r in rows() if r[1].startswith('Open tab')]


def type_in(text):
    ui("(() => { window._focusHelm(); const i = document.querySelector('.helm-input'); i.value = %s;"
       "i.setSelectionRange(i.value.length, i.value.length);"
       "i.dispatchEvent(new InputEvent('input', {bubbles: true, inputType: 'insertText'})); return 1 })()" % json.dumps(text))
    time.sleep(0.8)


def key(name):
    ui("document.querySelector('.helm-input').dispatchEvent(new KeyboardEvent('keydown', {key: '%s', bubbles: true, cancelable: true})); 1" % name)
    time.sleep(0.8)


p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    wait(lambda: page_ws('/b.html') and page_ws('/c.html'), 15); time.sleep(2)
    bridge({'type': 'switch-space', 'space': 1}); time.sleep(1.5)
    bridge({'type': 'open', 'url': base + 'a.html'}); wait(lambda: page_ws('/a.html'), 12); time.sleep(3)
    bridge({'type': 'switch-space', 'space': 0}); time.sleep(1.5)
    first = active(); other = 'c.html' if first == 'b.html' else 'b.html'
    before = urls()
    check('(three pages in two spaces)', {'a.html', 'b.html', 'c.html'} <= set(before) and first in ('b.html', 'c.html'), [before, first])

    type_in('page')
    check('the other open tabs are offered, not the one you are on', sorted(tabs_only()) == sorted(['Page A', 'Page ' + other[0].upper()]), rows())
    type_in('PAGE 127.0 ' + other[0] + '.html')
    check('several words, in the title and the address, any case', tabs_only() == ['Page ' + other[0].upper()], rows())
    if not WINDOWS: host.capture(os.path.join(ROOT, 'out', 'live', 'tab-find'), 1)
    key('ArrowDown'); key('Enter')
    check('Down and Enter go to it; nothing is loaded again', active() == other and urls() == before, [active(), urls()])

    type_in('page a')
    ui("[...document.querySelectorAll('.helm-suggest-row')].find(r => r.textContent.includes('Open tab')).dispatchEvent(new MouseEvent('mousedown', {bubbles: true, cancelable: true})); 1")
    time.sleep(1.5)
    check('a click goes to a tab in another space, and to that space', active() == 'a.html' and V('window.__uiState.activeSpace') == 1 and urls() == before, [active(), V('window.__uiState.activeSpace')])

    type_in('127.0.0.1:%d/%s' % (SRV, first)); key('Enter'); time.sleep(1.5)
    check('an address typed in full still opens here', urls().count(first) == 2, urls())
    type_in('zzzqqq')
    check('no match, no list', rows() == [], rows())
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
