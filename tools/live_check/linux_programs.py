"""Linux: downloads and programs (L-12). Opening a file passes it to its program as one argument,
whatever its name; scripts and programs are not opened; Show in folder selects the file; an update
replaces the AppImage the app runs from, and any other install only says a new version exists."""
import base64, hashlib, os, subprocess, sys, time, urllib.parse
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS:
    sys.exit('This check is for Linux.')

host.fake_keyring()   # also lets the app reach the private session's bus
work = tempfile.mkdtemp(prefix='cons-prog-')


def openssl(*args):
    return subprocess.run(['openssl', *args], capture_output=True, check=True).stdout


# A throwaway signing key (debug builds can be told to trust it). `openssl`, so that nothing needs
# installing; the program's own tests cover `tools/updater/sign.py`'s message format.
key = os.path.join(work, 'key.pem')
openssl('genpkey', '-algorithm', 'ed25519', '-out', key)
os.environ['CONSTELLATIONS_UPDATE_PUBKEY'] = base64.b64encode(
    openssl('pkey', '-in', key, '-pubout', '-outform', 'DER')[-32:]).decode()


def signed_entry(version, path, url):
    with open(path, 'rb') as f:
        data = f.read()
    sha, size = hashlib.sha256(data).hexdigest(), len(data)
    message = os.path.join(work, 'message')
    with open(message, 'w') as f:
        f.write(f'constellations-update/v1\n{version}\nlinux-x86_64\n{sha}\n{size}')
    signature = openssl('pkeyutl', '-sign', '-rawin', '-inkey', key, '-in', message)
    return {'url': url, 'sha256': sha, 'size': size, 'signature': base64.b64encode(signature).decode()}


def write(path, text, mode=None):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as f:
        f.write(text)
    if mode:
        os.chmod(path, mode)


def lines(path):
    try:
        with open(path) as f:
            return f.read().splitlines()
    except OSError:
        return []


# A program of our own as the handler for text files and folders: it writes down what it was given.
opened = os.path.join(work, 'opened')
write(os.path.join(work, 'record.sh'), f'#!/bin/sh\nprintf "%s|%s\\n" "$#" "$1" >> {opened}\n', 0o755)


def handler(prof):
    write(os.path.join(prof, 'applications', 'record.desktop'),
          f'[Desktop Entry]\nType=Application\nName=Record\nExec={work}/record.sh %f\n'
          'MimeType=text/plain;inode/directory;application/x-shellscript;\n')
    write(os.path.join(prof, 'mimeapps.list'),
          '[Default Applications]\ntext/plain=record.desktop\ninode/directory=record.desktop\n'
          'application/x-shellscript=record.desktop\n')


manager = subprocess.Popen([sys.executable, os.path.join(os.path.dirname(__file__), 'fake_filemanager.py'), work],
                           stdout=subprocess.PIPE, text=True)
assert manager.stdout.readline().strip() == 'ready'


def start(prof):
    p = launch([], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    return p


def dead_children(parent):
    found = []
    for name in filter(str.isdigit, os.listdir('/proc')):
        try:
            with open(f'/proc/{name}/stat') as f:
                head, fields = f.read().rsplit(')', 1)
        except OSError:
            continue
        state, ppid = fields.split()[:2]
        if state == 'Z' and int(ppid) == parent:
            found.append(head.split('(', 1)[1])
    return found


# ---------- open and show in folder ----------
prof = tempfile.mkdtemp(prefix='cons-prof-')
handler(prof)
downloads = downloads_dir(prof)
odd = os.path.join(downloads, 'a&touch pwned;$(touch pwned2) #1, 100%.txt')
write(odd, 'hello\n')
script = os.path.join(downloads, 'tool.sh')
write(script, '#!/bin/sh\necho hi\n')
hidden = os.path.join(downloads, 'run-me')
write(hidden, '#!/bin/sh\necho hi\n')

p = start(prof)
try:
    bridge({'type': 'open-download', 'path': odd})
    wait(lambda: lines(opened), 20)
    check('a file with &, ;, $( ), # and % in its name is passed as one argument', lines(opened) == [f'1|{odd}'], lines(opened))
    for path in (script, hidden):
        bridge({'type': 'open-download', 'path': path})
    time.sleep(5)
    check('a script is not opened, with or without an extension', len(lines(opened)) == 1, lines(opened))
    check('nothing in a file name was run', not any(n.startswith('pwned') for d in (downloads, prof, os.getcwd()) for n in os.listdir(d)))

    shown = os.path.join(work, 'shown')
    bridge({'type': 'show-in-folder', 'path': odd})
    wait(lambda: lines(shown), 15)
    uris = json.loads(lines(shown)[0]) if lines(shown) else []
    check('show in folder asks the file manager to select the file',
          len(uris) == 1 and urllib.parse.unquote(uris[0]) == 'file://' + odd, uris)
    time.sleep(2)
    check('...and nothing else is opened', len(lines(opened)) == 1, lines(opened))
    write(os.path.join(work, 'refuse'), '')
    bridge({'type': 'show-in-folder', 'path': odd})
    wait(lambda: len(lines(opened)) > 1, 20)
    check('where no file manager answers, the folder is opened', lines(opened)[1:] == [f'1|{downloads}'], lines(opened))
    time.sleep(2)
    zombies = dead_children(p.pid)
    check('no dead helper processes are left behind', not zombies, zombies)
finally:
    kill(p)

# ---------- updates ----------
appimage = os.path.join(work, 'My Constellations.AppImage')
installed = os.path.join(work, 'installed')
new = os.path.join(work, 'new-version')
write(new, f'#!/bin/sh\necho "new version from $0" > {installed}\n# ' + 'x' * 300000 + '\n')
url = f'http://127.0.0.1:{SRV}/new-version'
entry = signed_entry('9.9.9', new, url)
write(os.path.join(site, 'latest.json'),
      json.dumps({'version': '9.9.9', 'notes': 'Faster.', 'platforms': {'linux-x86_64': entry}}))
with open(new, 'rb') as f:
    open(os.path.join(site, 'new-version'), 'wb').write(f.read())
binaries = os.path.dirname(host.EXE)


def status():
    return json.loads(ui('JSON.stringify(window.__uiState.update || null)'))


def check_updates(prof):
    p = start(prof)
    bridge({'type': 'save-settings', 'settings': {'updateUrl': f'http://127.0.0.1:{SRV}/latest.json', 'autoUpdateCheck': False}})
    time.sleep(1)
    bridge({'type': 'open', 'url': 'constellations://settings'})
    time.sleep(0.8)
    bridge({'type': 'check-updates'})
    wait(lambda: (status() or {}).get('state') in ('available', 'manual', 'error'), 20)
    return p


def about_page():
    ui("[...document.querySelectorAll('.page-internal *')].filter(e=>e.children.length===0&&e.textContent==='About')[0].click(); 1")
    time.sleep(0.8)
    return ui("document.querySelector('.settings-content').textContent")


for label, extra in (('an install without an AppImage', {}),
                     ('variables inherited from another AppImage', {'APPIMAGE': appimage, 'APPDIR': work})):
    write(appimage, 'old version\n')
    os.environ.pop('APPIMAGE', None)
    os.environ.pop('APPDIR', None)
    os.environ.update(extra)
    p = check_updates(tempfile.mkdtemp(prefix='cons-prof-'))
    try:
        text = about_page()
        check(f'{label}: says there is a new version and how to get it',
              (status() or {}).get('state') == 'manual' and 'Update it the way you installed it' in text
              and 'Download and check' not in text, status())
        host.capture(os.path.join(ROOT, 'out', 'live', 'update-manual'), 1, 10)
        bridge({'type': 'install-update'})
        wait(lambda: (status() or {}).get('state') == 'error', 10)
        bridge({'type': 'apply-update'})
        time.sleep(1)
        check(f'{label}: nothing is downloaded or replaced', lines(appimage) == ['old version'] and p.poll() is None, status())
    finally:
        kill(p)

write(appimage, 'old version\n')
os.environ.update({'APPIMAGE': appimage, 'APPDIR': binaries})   # as when running from inside it
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = check_updates(prof)
try:
    check('running from an AppImage: the download is offered', (status() or {}).get('state') == 'available', status())
    bridge({'type': 'install-update'})
    wait(lambda: status()['state'] in ('ready', 'error'), 30)
    kept = os.path.join(prof, 'cache', 'Constellations', 'updates')
    check('...downloaded into our own cache folder and checked', status()['state'] == 'ready' and os.listdir(kept), status())
    bridge({'type': 'apply-update'})
    check('...the app closes', wait(lambda: p.poll() is not None, 20) is not None)
    wait(lambda: lines(installed), 20)
    check('...the AppImage is replaced and the new one started', lines(installed) == [f'new version from {appimage}'], lines(installed))
    check('...and the download is gone', not os.listdir(kept), os.listdir(kept))
finally:
    kill(p)
    manager.kill()
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
