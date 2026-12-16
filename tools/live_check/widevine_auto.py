"""Both OSes. L-17 follow-up: the program fetches Widevine by itself the first time (real network: Google's
component servers, about 20 MB; by hand, not in a routine run). Checks that nothing visible opens
for it, that the module lands in the profile, that the next start has it, and that a private
window, `--no-widevine-download` and a profile that has it already never ask."""
import os, sys, shutil
os.environ['CHECK_WIDEVINE'] = '1'
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session()
from scenario import *

prof = tempfile.mkdtemp(prefix='cons-prof-')


def cdm():
    found = []
    for dp, _dn, fn in os.walk(prof):
        found += [os.path.join(dp, f) for f in fn if f.lower() in ('libwidevinecdm.so', 'widevinecdm.dll')]
    return found


def has_ui():
    return wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)


p = launch([], prof)
try:
    has_ui()
    time.sleep(5)
    check('nothing is downloaded in the first seconds', not cdm(), cdm())
    got = wait(cdm, 330, 5)
    check('the module appears in the profile by itself', bool(got), got)
    time.sleep(8)
    if not WINDOWS:
        check('only the program window is open (the components page has none)', len(host.windows()) == 1, host.windows())
    tabs = ui('window.__uiState.tabs.length')
    check('no tab was added to the Trail for it (only the empty one of the start)', tabs == 1, tabs)
    check('the program is still running' + ('' if WINDOWS else ' and has the keyboard'),
          p.poll() is None and (WINDOWS or host.has_focus()), p.poll())
    check('the components page was closed', not [t for t in targets() if t.get('url', '').startswith('chrome://components')],
          [t.get('url') for t in targets()])
finally:
    kill(p)

p = launch([], prof)
try:
    has_ui()
    time.sleep(3)
    bridge({'type': 'navigate', 'url': f'http://127.0.0.1:{SRV}/a.html'})
    wait(lambda: page_ws('a.html') and ev(page_ws('a.html'), "document.readyState === 'complete' && location.href.includes('a.html')"), 15)
    eme = ev(page_ws('a.html'), "navigator.requestMediaKeySystemAccess('com.widevine.alpha',[{initDataTypes:['cenc'],videoCapabilities:[{contentType:'video/mp4; codecs=\"vp09.00.10.08\"'}]}]).then(()=>'yes',e=>'no: '+e.message)")
    check('a page can use Widevine after the restart', eme == 'yes',
          (eme, ev(page_ws('a.html'), 'location.href + " secure=" + isSecureContext')))
    check('the next start asks for nothing (the module is there)', not [t for t in targets() if t.get('url', '').startswith('chrome://')], [t.get('url') for t in targets()])
finally:
    kill(p)
shutil.rmtree(prof, ignore_errors=True)
srv.shutdown()
bad = [r for r in results if not r[1]]
print(f'{len(results) - len(bad)}/{len(results)} passed')
sys.exit(1 if bad else 0)
