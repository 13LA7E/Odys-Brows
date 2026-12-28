"""Both OSes (N-08): a downloaded program gets a caution; SHA-256 shows the file's checksum; with
ClamAV installed the file is scanned, and one it names is not offered for opening. ClamAV is stood
in for by a small script (Linux only), so nothing has to be installed."""
import hashlib, os, stat, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
open(os.path.join(site, 'tool.exe'), 'wb').write(b'MZ harmless test bytes')
open(os.path.join(site, 'bad.bin'), 'wb').write(b'VIRUS marker for the stand-in scanner')
open(os.path.join(site, 'fine.bin'), 'wb').write(b'nothing to see')
for n in ('slow.bin', 'slow2.bin', 'slow3.bin'): open(os.path.join(site, n), 'wb').write(b'nothing to see here')
open(os.path.join(site, 'signin.html'), 'w').write('<!doctype html><title>Another page</title>')
open(os.path.join(site, 'huge.bin'), 'wb').write(b'HUGE marker for the stand-in scanner')

if not WINDOWS:
    # Exit codes and report as clamscan's: 1 and "<file>: <name> FOUND" when something is there.
    tools = tempfile.mkdtemp(prefix='cons-clam-')
    fake = os.path.join(tools, 'clamscan')
    open(fake, 'w').write('#!/bin/sh\nfor f; do :; done\ncd "${0%/*}"; mkdir busy || touch overlap; trap "rmdir busy" EXIT\ncase "$f" in *slow*) sleep 4;; esac\nif grep -q VIRUS "$f"; then echo "$f: Test.Marker FOUND"; exit 1; fi\n'
                          'if grep -q HUGE "$f"; then case "$*" in *--alert-exceeds-max=yes*) echo "$f: Heuristics.Limits.Exceeded.MaxFileSize FOUND"; exit 2;; esac; fi\nexit 0\n')
    os.chmod(fake, os.stat(fake).st_mode | stat.S_IEXEC)
    os.environ['PATH'] = tools + os.pathsep + os.environ['PATH']

prof = tempfile.mkdtemp(prefix='cons-prof-')
dl_dir = downloads_dir(prof)
before = set(os.listdir(dl_dir)) if os.path.isdir(dl_dir) else set()
open(os.path.join(prof, 'urls.txt'), 'w').write('http://127.0.0.1:%d/a.html\n' % SRV)


def rows():
    return V('(window.__uiState.downloads||[]).map(d=>[d.name,d.detail])')


def download(name, page):
    # A fresh page each time: Chromium holds back a second automatic download from one page.
    bridge({'type': 'navigate', 'view': V('window.__uiState.activeTab'), 'url': 'http://127.0.0.1:%d/%s' % (SRV, page)})
    time.sleep(2)
    ev(wait(lambda: page_ws(page), 10), "location.href='http://127.0.0.1:%d/%s'" % (SRV, name), gesture=True)
    # Windows' first scan of a program can take a while; before it is over the row shows the size.
    wait(lambda: any(n.startswith(name.split('.')[0]) and ' of ' not in (d or ' of ') for n, d in rows()), 45)
    time.sleep(2.5)
    return next((d for n, d in rows() if n.startswith(name.split('.')[0])), None)


def button(file, text):
    """Clicks `text` on the row of `file` in the card; False when the row has no such button."""
    if not ui("!!document.querySelector('.downloads-popover')"):
        ui("document.querySelector('.helm-dl-btn').click(); 1")
        time.sleep(0.5)
    return ui("(()=>{const r=[...document.querySelectorAll('.downloads-popover > div')].find(d=>d.textContent.includes(%s));"
              "const b=r&&[...r.querySelectorAll('button')].find(b=>b.textContent===%s);if(!b)return false;b.click();return true})()"
              % (json.dumps(file), json.dumps(text)))


p = launch(['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    note = download('tool.exe', 'b.html')
    check('a program gets a caution', note and 'can run programs' in note, note)
    check('SHA-256 is offered', button('tool', 'SHA-256') is True)
    want = hashlib.sha256(b'MZ harmless test bytes').hexdigest()
    got = wait(lambda: next((d for n, d in rows() if n.startswith('tool') and want in d), None), 10)
    check('...and shows the file\'s checksum', got is not None, rows())

    note = download('fine.bin', 'c.html')
    if not WINDOWS:
        check('an ordinary file is scanned', note and 'found nothing harmful' in note, note)
        check('...and can be opened', button('fine', 'Open') is True)
        # The scan of slow.bin ends seconds after the card was closed: that must not open it again.
        card = "!!document.querySelector('.downloads-popover')"
        bridge({'type': 'navigate', 'view': V('window.__uiState.activeTab'), 'url': f'http://127.0.0.1:{SRV}/spam.html'})
        time.sleep(2)
        ev(wait(lambda: page_ws('spam.html'), 10), f"location.href='http://127.0.0.1:{SRV}/slow.bin'", gesture=True)
        was = wait(lambda: any(n.startswith('slow') for n, _ in rows()) and ui(card) is True, 10, 0.1)
        ui("document.querySelector('.downloads-popover [aria-label=Close]').click(); 1")
        scanned = wait(lambda: any('nothing harmful' in d for n, d in rows() if n.startswith('slow')), 15)
        time.sleep(0.5)
        check('a clean scan does not open the closed card again', was and scanned and ui(card) is False, (was, scanned, ui(card)))
        # Each scan takes about 1 GB: downloads that end together must not be scanned together.
        for n in ('slow2.bin', 'slow3.bin'):
            bridge({'type': 'navigate', 'view': V('window.__uiState.activeTab'), 'url': f'http://127.0.0.1:{SRV}/{n}'}); time.sleep(1)
        both = wait(lambda: sum('nothing harmful' in d for n, d in rows() if n[:5] in ('slow2', 'slow3')) == 2, 20)
        check('two that end together are scanned one after the other', both and not os.path.exists(os.path.join(tools, 'overlap')), rows())
        note = download('huge.bin', 'signin.html')
        check('one that is over the scanner\'s limits is not called clean', note and 'Too large' in note and 'nothing harmful' not in note, note)
        note = download('bad.bin', 'a.html')
        check('what ClamAV finds is named', note and 'Test.Marker' in note and "Don't open" in note, note)
        check('...and there is no Open button for it', button('bad', 'Open') is False)
        path = V("(window.__uiState.downloads.find(d=>d.name.startsWith('bad'))||{}).path")
        bridge({'type': 'open-download', 'path': path})
        time.sleep(1)
        check('...and asking to open it anyway is refused', any('Not opened' in d for n, d in rows() if n.startswith('bad')), rows())
    else:
        check('an ordinary file is left alone', note == 'Done' or 'found nothing harmful' in (note or ''), note)
finally:
    kill(p)
    for f in set(os.listdir(dl_dir)) - before:
        try: os.remove(os.path.join(dl_dir, f))
        except OSError: pass

print(f'{sum(bool(ok) for _, ok, _ in results)}/{len(results)} passed')
sys.exit(0 if all(ok for _, ok, _ in results) else 1)
