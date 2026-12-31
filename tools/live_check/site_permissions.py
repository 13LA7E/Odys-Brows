"""Q-10: Settings > Privacy > Site permissions: what a site was allowed or refused is listed, the
card names camera and microphone together, and after Remove the site has to ask again."""
import os, shutil, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
prof = tempfile.mkdtemp(prefix='cons-prof-')
# Not a.html: it opens a window after 1.5 s, which our own clicks can allow, and then that one is on
# screen (that was the failure seen now and then on the slow Windows machines).
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://localhost:{SRV}/b.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}', '--use-fake-device-for-media-stream'], prof)
card = lambda: ui("(document.querySelector('.permission-card div')||{}).textContent||''")
rows = lambda: V("[...document.querySelectorAll('.site-permission')].map(r=>r.innerText.split('\\n').filter(Boolean).slice(0,2).join(' | '))")
page = lambda e: ev(page_ws('b.html'), e, gesture=True)
LOCATION = "window.r='waiting';navigator.geolocation.getCurrentPosition(()=>r='ok',e=>r='error '+e.code);1"


def press(label):
    ui("[...document.querySelectorAll('.permission-card button')].find(b=>b.textContent==='%s').click();1" % label)
    time.sleep(1)


def settings():
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(0.8)
    ui("[...document.querySelectorAll('.settings-nav button')].find(b=>b.textContent==='Privacy').click();1"); time.sleep(0.8)


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    wait(lambda: page_ws('b.html'), 20)
    # The page can be there before our interface knows which tab is in front.
    web = wait(lambda: V('window.__uiState.activeTab||null'), 15, 0.2)
    settings()
    check('nothing at first, said in words', rows() == [] and 'No site may use' in ui("document.querySelector('.settings-content').innerText"), rows())
    bridge({'type': 'show', 'view': web}); time.sleep(0.6)

    page(LOCATION)
    if WINDOWS:
        check('the site asks for the location', wait(lambda: 'know your location' in card(), 6, 0.2), card())
        press('Block')
    else:   # G-01: no place is given to any site on Linux yet, so nobody is asked
        check('the site gets no location, and nobody is asked', wait(lambda: page('window.r') == 'error 1', 6, 0.2) and not card(), card())
    page("Notification.requestPermission().then(x=>window.n=x);1")
    asked_at = time.time()
    asked = wait(lambda: 'show notifications' in card(), 6, 0.2)
    check('and for notifications', asked, card())
    if not asked:   # seen on Windows: which of these brings it?
        print('  tab on screen:', V('window.__uiState.activeTab'), 'the site:', web, '| page:', V('window.__uiState.page'), V('window.__uiState.pageName||null'))
        for what, do in (('waiting longer', lambda: None),
                         ('showing the page again', lambda: bridge({'type': 'show', 'view': web})),
                         ('another tab and back', lambda: (settings(), bridge({'type': 'show', 'view': web})))):
            print('  page:', page('[document.visibilityState, document.hasFocus(), Notification.permission, String(window.n)].join()'))
            do()
            if wait(lambda: 'show notifications' in card(), 10, 0.2):
                print(f'  it came after {time.time() - asked_at:.1f} s, by', what)
                break
    press('Allow')
    check('allowed', page('window.n') == 'granted', page('window.n'))
    page("navigator.mediaDevices.getUserMedia({audio:true,video:true}).then(s=>{window.m='ok';s.getTracks().forEach(t=>t.stop())},e=>window.m=e.name);1")
    asked = wait(lambda: 'camera' in card(), 6, 0.2)
    check('camera and microphone together are both named', asked and 'camera and microphone' in card(), card())
    if asked:
        press('Allow')

    settings()
    listed = rows()
    check('the list says what is allowed and what is blocked', any('Location: blocked' in r for r in listed) == WINDOWS and any('Notifications: allowed' in r for r in listed) and all(r.startswith('http://localhost') for r in listed), listed)
    check('camera and microphone are there too', any('Camera: allowed' in r for r in listed) and any('Microphone: allowed' in r for r in listed), listed)
    if os.environ.get('SHOTS') and not WINDOWS:
        ui("document.querySelector('.site-permissions').scrollIntoView();1"); time.sleep(0.4)
        host.capture(os.path.join(os.environ['SHOTS'], 'permissions'), 1)

    for kind in ('Location', 'Notifications', 'Camera', 'Microphone'):
        ui("[...document.querySelectorAll('.site-permission button')].find(b=>b.getAttribute('aria-label').includes('%s'))?.click();1" % kind); time.sleep(0.6)
    check('removed, all of them', wait(lambda: rows() == [], 4, 0.2), rows())
    bridge({'type': 'show', 'view': web}); time.sleep(0.6)
    check('the site has lost the permission', page('Notification.permission') == 'default', page('Notification.permission'))
    page(LOCATION if WINDOWS else "Notification.requestPermission();1")
    check('and has to ask again', wait(lambda: ('know your location' if WINDOWS else 'show notifications') in card(), 6, 0.2), (card(), page('window.r')))
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)

good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
