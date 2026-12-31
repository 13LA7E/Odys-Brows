"""Both OSes. Q-69: the browser asks Chromium for something on a page of its own (Widevine, extensions
that stay on). Without `hidden` that was an invisible window which took the keyboard: typed text was
lost, and Chromium's own address bar in it sent it to its search engine. Real keys, no network
needed: the page is opened with or without. `CHECK_WIDEVINE` is what makes the browser ask."""
import os, sys
os.environ['CHECK_WIDEVINE'] = '1'
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session()
from scenario import *

V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
begun = time.time()
asked = lambda: any(t['url'].startswith('chrome://components') for t in targets())
bar = lambda: V("[document.hasFocus(), document.querySelector('.helm-input')?.style.display, document.querySelector('.helm-input')?.value]")
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(1)
    before = len(host.windows())
    host.press('ctrl+l'); time.sleep(0.5); host.type_text('first half')
    check('the text is in our address bar', bar() == [True, 'block', 'first half'], bar())
    check('the browser asks Chromium about Widevine', wait(asked, 45, 0.05) is True)
    print(f'     after {time.time() - begun:.1f} s')
    lost = []
    for _ in range(40):   # it was seen at once, and for some seconds
        if bar() != [True, 'block', 'first half'] or len(host.windows()) != before: lost.append((bar(), len(host.windows())))
        time.sleep(0.05)
    check('no window of its own, and the keyboard stays where it was', not lost, lost[:2])
    host.type_now(' second'); time.sleep(0.5)
    check('typing goes on where it was', bar()[2] == 'first half second', bar())
    # A person who types a search again and presses Enter, whatever has the keyboard now.
    host.key_now('ctrl+l'); time.sleep(0.4); host.type_now(':needle secret'); host.key_now('Return'); time.sleep(2)
    # On Windows there is no file search: from our own bar it goes to the search engine you chose.
    seen = [t['url'] for t in targets() if ('needle' in t['url'] and not WINDOWS) or 'omnibox' in t['url'] or 'google.' in t['url']]
    check("Chromium's own address bar has heard nothing", not seen, seen)
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
