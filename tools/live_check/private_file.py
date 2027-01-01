"""Both OSes (D12): a file kept straight in the private folder leaves its name, its address and its words nowhere else in the profile: not in
the list of downloads that Chromium keeps for itself, neither while the browser is open nor afterwards."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
host.fake_keyring(); os.environ['CONSTELLATIONS_TEST_AUTH'] = 'allow'
open(os.path.join(site, 'none.html'), 'w').write('<title>None</title><p>Nothing')
open(os.path.join(site, 'plainfile.zip'), 'w').write('words')

prof = tempfile.mkdtemp(prefix='cons-prof-'); dl = downloads_dir(prof); at = lambda n: f'http://127.0.0.1:{SRV}/{n}.html'
open(os.path.join(site, 'zq81name.txt'), 'w').write('zq81words')
open(os.path.join(prof, 'urls.txt'), 'w').write(at('none') + '\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
hidden = lambda: [os.path.join(d, n) for d, _, names in os.walk(prof) for n in names if 'private-folder' in d]
def where():
    out=[]
    for d,_,names in os.walk(prof):
        for n in names:
            x=os.path.join(d,n)
            try: b=open(x,'rb').read()
            except OSError: continue
            for m in (b'zq81name',b'zq81words', 'zq81name'.encode('utf-16le')):
                if m in b: out.append((os.path.relpath(x,prof),m))
    return out
try:
    wait(lambda: page_ws('none.html'), 20); time.sleep(2)
    bridge({'type': 'download-address', 'url': f'http://127.0.0.1:{SRV}/zq81name.txt', 'private': True}); d = wait(lambda: len([x for x in hidden() if x.endswith('.private')]) == 1, 15); check('the file is in the private folder', d)
    time.sleep(8); check('nothing else names it', where() == [], where())
    bridge({'type': 'download-address', 'url': f'http://127.0.0.1:{SRV}/plainfile.zip'}); check('an ordinary one arrives too', wait(lambda: os.path.exists(os.path.join(dl, 'plainfile.zip')), 15)); time.sleep(2)
    bridge({'type': 'close-window'}); p.wait(timeout=30); time.sleep(1); check('... nor afterwards', where() == [], where())
    import sqlite3
    db = sqlite3.connect(os.path.join(next(d for d, _, n in os.walk(prof) if 'History' in n and d.endswith('Default')), 'History'))
    check("Chromium's own list of downloads is empty", db.execute('select count(*) from downloads').fetchone()[0] == 0)
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
