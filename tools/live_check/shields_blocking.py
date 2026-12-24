"""Both OSes (N-07): Shields puts uBlock's scriptlets and hiding rules into pages before their own
scripts run, hides general ad classes, blocks requests, and stops doing so for an allowed site.
The page is local and the rules are the profile's own (shields/my-filters.rules), so it needs no
internet; the downloaded lists are used if they arrive."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

HOST = f'ads.test:{SRV}'
open(os.path.join(site, 'ads.html'), 'w').write('''<!doctype html><title>Ads</title>
<script>window.adsOn = true; window.seen = String(window.adsOn);</script>
<div class="zz-site-only">hide me</div><p id="text">keep me</p>
<div id="late"></div>
<script>document.write('<script src="/own-ad-script.js?' + Date.now() + '"><\\/script>')</script>
<script>setTimeout(() => { const d = document.createElement('div'); d.className = 'my-general-ad'; d.textContent = 'late'; document.getElementById('late').append(d) }, 500)</script>''')
open(os.path.join(site, 'own-ad-script.js'), 'w').write('window.adScriptRan = true;')

prof = tempfile.mkdtemp(prefix='cons-prof-')
mine = os.path.join(prof, 'Constellations', 'shields')
os.makedirs(mine)
open(os.path.join(mine, 'my-filters.rules'), 'w').write('''! rules for this check
ads.test##+js(set-constant, adsOn, false)
ads.test##.zz-site-only
ads.test##p:has-text(nothing like this)
##.my-general-ad
||ads.test^*/own-ad-script.js
''')
urls = os.path.join(prof, 'urls.txt')
open(urls, 'w').write(f'http://{HOST}/a.html\n')


def look():
    ws = page_ws('ads.html')
    if not ws:
        return None
    return ev(ws, "({seen: window.seen, script: !!window.adScriptRan,"
                  " box: getComputedStyle(document.querySelector('.zz-site-only')).display,"
                  " general: (document.querySelector('.my-general-ad') && getComputedStyle(document.querySelector('.my-general-ad')).display),"
                  " text: getComputedStyle(document.getElementById('text')).display,"
                  " sets: [...document.querySelectorAll('style[data-constellations]')].filter(s => s.textContent.includes('.zz-site-only')).length,"
                  " leaked: typeof window.scriptletGlobals + typeof window.safeSelf,"
                  # Rules we wrote that Chromium threw away (one it can't read takes its whole group).
                  " dead: [...document.querySelectorAll('style[data-constellations]')].reduce((n, s) =>"
                  " n + (s.textContent.split('{display:none!important}').length - 1 - (s.sheet ? s.sheet.cssRules.length : 0)), 0)})")


def tab():
    return json.loads(ui('JSON.stringify(window.__uiState.activeTab)'))


def load():
    bridge({'type': 'navigate', 'view': tab(), 'url': f'http://{HOST}/a.html'})
    time.sleep(0.8)
    bridge({'type': 'navigate', 'view': tab(), 'url': f'http://{HOST}/ads.html'})
    time.sleep(4)
    return look()


p = launch(['--host-resolver-rules=MAP ads.test 127.0.0.1', '--urls-file=' + urls], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(2)
    # The lists (and uBlock's scripts) are read on their own thread; on a first run they are fetched.
    # A debug build needs some seconds to read the lists in; before that only the built-in rules work.
    # The very first visit to the site in this tab, from another site (another process).
    time.sleep(20)
    bridge({'type': 'navigate', 'view': tab(), 'url': f'http://{HOST}/ads.html'})
    time.sleep(3)
    first = look()
    check('the first visit to a site already gets the rules', first and first['seen'] == 'false' and first['box'] == 'none', first)
    got = wait(lambda: (lambda r: r if r and r.get('seen') == 'false' else None)(load()), 120, 1)
    got = got or look()
    print('page:', got)
    check('a scriptlet runs before the page\'s own script (set-constant)', got and got['seen'] == 'false', got)
    check('the request a rule names is blocked', got and got['script'] is False, got)
    check('an element the site\'s rule names is hidden, though another rule of the site is not plain CSS (:has-text)', got and got['box'] == 'none', got)
    check('every hiding rule is readable by the page (none thrown away with its group)', got and got['dead'] == 0, got)
    # The page before this one was opened while the lists were still being fetched.
    check('only the newest set of rules runs', got and got['sets'] == 1, got)
    check('a general rule hides an element added after loading', got and got['general'] == 'none', got)
    check('the rest of the page is untouched', got and got['text'] != 'none', got)
    count = ui('window.__uiState.shields')
    check('the shield in the corner counts what was blocked', isinstance(count, int) and count >= 1, count)
    check('nothing of the scriptlets is left in the page\'s globals', got and got['leaked'] == 'undefinedundefined', got)

    bridge({'type': 'toggle-shields-exception', 'host': 'ads.test'})
    time.sleep(1)
    got = load()
    print('allowed site:', got)
    check('for an allowed site nothing is injected, hidden or blocked',
          got and got['seen'] == 'true' and got['script'] is True and got['box'] != 'none' and got['general'] != 'none', got)
    bridge({'type': 'toggle-shields-exception', 'host': 'ads.test'})
    time.sleep(1)
    got = load()
    check('switched back on, it works again', got and got['seen'] == 'false' and got['box'] == 'none', got)

    # The switch for every site, on Settings > Shields.
    def flip():
        bridge({'type': 'open', 'url': 'constellations://settings'})
        time.sleep(1.0)
        ui("[...document.querySelectorAll('.page-internal *')].filter(e=>e.children.length===0&&e.textContent==='Shields')[0].click(); 1")
        time.sleep(0.6)
        ui("document.querySelector('.settings-content button[aria-label=\"Ad and tracker blocking\"]').click(); 1")
        time.sleep(1.0)
        on = ui('window.__uiState.settings.shieldsEnabled !== false')
        bridge({'type': 'show', 'view': first_tab})
        time.sleep(1.0)
        return on

    first_tab = tab()
    check('Settings > Shields switches it off', flip() is False)
    got = load()
    check('off: nothing is injected, hidden or blocked anywhere', got and got['seen'] == 'true' and got['script'] is True and got['box'] != 'none', got)
    check('...and on again', flip() is True)
    got = load()
    check('on again: it blocks', got and got['seen'] == 'false' and got['script'] is False, got)
finally:
    kill(p)

print(f'{sum(bool(ok) for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
