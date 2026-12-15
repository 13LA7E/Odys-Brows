"""Linux: Widevine and H.264 (L-14 follow-up L-17, D-015). Uses the P0-06 spike pages: codec and key
system support, then real playback of two Widevine test streams (Shaka's public demo assets and
licence proxy, as on Windows).

It uses the real network: the Widevine module comes from Google's component servers, the player
from jsDelivr and the streams from Google Storage. By hand, not part of any routine run. What it
finds is printed, not judged: the answer to "does it work" is the owner's to read (docs/DECISIONS.md D-015)."""
import json, os, shutil, sys, time, urllib.request
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

for page_name in ('eme-probe.html', 'play.html'):
    shutil.copy(os.path.join(ROOT, 'spike', 'p0-06-drm', page_name), os.path.join(site, page_name))
WIDEVINE = 'oimompecagnajdejgnnjijobebaeigek'   # the component's id in Chromium's component updater
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)


def cdm_files():
    found = []
    for dp, _dn, fn in os.walk(prof):
        found += [os.path.join(dp, f) for f in fn if 'widevinecdm' in f.lower() and f.endswith('.so')]
    return found


def open_page(name):
    bridge({'type': 'navigate', 'url': f'http://127.0.0.1:{SRV}/{name}'})
    wait(lambda: page_ws(name), 15)


def probe():
    open_page('eme-probe.html')
    wait(lambda: ev(page_ws('eme-probe.html'), 'document.title') == 'EME probe done', 30)
    text = ev(page_ws('eme-probe.html'), 'document.getElementById("out").innerText')
    return text or ''


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    print('--- before the module is installed')
    first = probe()
    print(first)
    print('Widevine files in the profile:', cdm_files())

    # Ask Chromium's component updater for the module (what "Check for update" on chrome://components does).
    browser = json.load(urllib.request.urlopen(f'http://127.0.0.1:{PORT}/json/version'))['webSocketDebuggerUrl']
    s = cdp.ws_connect(browser)
    cdp.send(s, {'id': 1, 'method': 'Target.createTarget', 'params': {'url': 'chrome://components'}})
    while cdp.recv(s).get('id') != 1:
        pass
    time.sleep(4)
    comp = [t for t in targets() if t.get('url', '').startswith('chrome://components')]
    print('components page:', bool(comp))
    if comp:
        print(ev(comp[0]['webSocketDebuggerUrl'], f"chrome.send('checkUpdate', ['{WIDEVINE}']); 'asked'"))
    got = wait(lambda: cdm_files(), 240, 5)
    print('Widevine module after asking:', got)
    time.sleep(10)
    print('--- the same run, after the module arrived')
    print(probe())
    # Chromium registers a downloaded module when it starts: start again on the same profile.
    kill(p)
    p = launch([], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    print('--- after a restart')
    print(probe())
    open_page('play.html')
    wait(lambda: ev(page_ws('play.html'), 'document.title') == 'done', 90)
    print('--- playback')
    print(ev(page_ws('play.html'), 'document.getElementById("out").innerText'))
finally:
    kill(p)
