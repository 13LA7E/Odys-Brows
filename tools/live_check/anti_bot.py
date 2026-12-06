"""Anti-bot checks (Cloudflare, captchas) read navigator.webdriver: it must be false, because
nothing automates the pages. (The private DevTools pipe made it true.)"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write('http://127.0.0.1:%d/a.html\n' % SRV)
p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(3)
    pw = wait(lambda: page_ws('/a.html'), 10)
    check('navigator.webdriver is false', ev(pw, "String(navigator.webdriver)") == 'false')
    check('the page window looks like a normal Chrome (chrome object, brands, languages)', ev(pw, "typeof window.chrome === 'object' && navigator.userAgentData.brands.some(b=>b.brand==='Chromium') && navigator.languages.length>0") is True)
    bridge({'type': 'open', 'url': 'http://127.0.0.1:%d/b.html' % SRV}); time.sleep(2)
    pw2 = wait(lambda: page_ws('/b.html'), 10)
    check('a second tab too', ev(pw2, "String(navigator.webdriver)") == 'false')
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
