"""Windows, G-04: a place arrives from Windows' own location service, after the question. On GitHub's computers the
service is switched on for it first; on anybody's own computer nothing is changed, and it has to be on already."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if not WINDOWS: sys.exit('Windows only')
if os.environ.get('GITHUB_ACTIONS'):
    key = r'Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\location'
    for k in (rf'HKLM\{key}', rf'HKCU\{key}', rf'HKCU\{key}\NonPackaged'): subprocess.run(['reg', 'add', k, '/v', 'Value', '/d', 'Allow', '/f'], capture_output=True)
    print('lfsvc:', subprocess.run(['powershell', '-NoProfile', '-Command', "Set-Service lfsvc -StartupType Manual; Start-Service lfsvc; (Get-Service lfsvc).Status"], capture_output=True, text=True).stdout.strip())
open(os.path.join(site, 'where.html'), 'w').write('<!doctype html><title>where</title>where')
p = launch([f'http://localhost:{SRV}/where.html'], tempfile.mkdtemp(prefix='cons-prof-'))
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30, 0.2); w = wait(lambda: page_ws('/where.html'), 20); time.sleep(1)
    # Only how exact it is: the place itself has no business in a log.
    ev(w, "window.r = ''; navigator.geolocation.getCurrentPosition((p) => r = 'place within ' + Math.round(p.coords.accuracy) + ' m', (e) => r = 'error ' + e.code + ' ' + e.message, {timeout: 40000}); 1", gesture=True)
    card = wait(lambda: ui("[...document.querySelectorAll('.permission-card button')].some((b) => b.textContent === 'Allow')"), 10, 0.2)
    check('the site is asked about first', bool(card) and ev(w, 'r') == '')
    ui("[...document.querySelectorAll('.permission-card button')].find((b) => b.textContent === 'Allow').click(); 1")
    got = wait(lambda: ev(w, 'r'), 45, 0.5); check('a place arrives from Windows', str(got).startswith('place'), got)
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
