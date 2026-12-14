"""Linux: the XDG folders (L-11). An older install's settings and caches move to the config and
cache folders, the web cache stays out of the data folder, downloads go where user-dirs.dirs says,
a typed /absolute/path opens the file, and "clear site data on exit" reaches the moved cache."""
import glob, os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if WINDOWS:
    sys.exit('This check is for Linux.')

prof = tempfile.mkdtemp(prefix='cons-prof-')
config, data, cache = (os.path.join(prof, n, 'Constellations') for n in ('config', 'data', 'cache'))
home = os.path.join(prof, 'home')
downloads = os.path.join(home, 'Téléchargements')

original_env = host.app_env


def split_env(profile):
    env = original_env(profile)
    env['HOME'] = home
    for name in ('config', 'data', 'cache'):
        env[f'XDG_{name.upper()}_HOME'] = os.path.join(profile, name)
    del env['XDG_DOWNLOAD_DIR']
    return env


host.app_env = split_env


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, 'w') as f:
        f.write(text)


def read(path):
    try:
        with open(path) as f:
            return f.read()
    except OSError:
        return ''


def files(folder):
    return [f for f in glob.glob(os.path.join(folder, '**'), recursive=True) if os.path.isfile(f)]


# What a build from before this change left behind.
write(os.path.join(data, 'settings.json'), json.dumps({'searchEngine': 'Brave'}))
write(os.path.join(data, 'ai.json'), '{"provider":"Local"}')
write(os.path.join(data, 'Default', 'Cache', 'old-marker'), 'old cache')
write(os.path.join(data, 'Default', 'Code Cache', 'old-marker'), 'old code cache')
os.makedirs(downloads)
write(os.path.join(prof, 'config', 'user-dirs.dirs'), 'XDG_DOWNLOAD_DIR="$HOME/Téléchargements"\n')

write(os.path.join(site, 'big-page.html'), '<!doctype html><title>cached</title>' + '<p>padding</p>' * 20000)
write(os.path.join(site, 'file.dat'), 'x' * 4096)
odd = os.path.join(prof, 'My notes #1? é.html')
write(odd, '<!doctype html><meta charset=utf-8><title>typed path</title><p>from a typed path</p>')


def start():
    p = launch([], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    return p


def view():
    return json.loads(ui('JSON.stringify(window.__uiState.activeTab)'))


p = start()
try:
    check('settings.json moved to the config folder',
          '"Brave"' in read(os.path.join(config, 'settings.json')) and not os.path.exists(os.path.join(data, 'settings.json')))
    check('ai.json moved to the config folder',
          os.path.exists(os.path.join(config, 'ai.json')) and not os.path.exists(os.path.join(data, 'ai.json')))
    check('the old web and code caches moved to the cache folder',
          read(os.path.join(cache, 'Default', 'Cache', 'old-marker')) == 'old cache'
          and read(os.path.join(cache, 'Default', 'Code Cache', 'old-marker')) == 'old code cache'
          and not os.path.exists(os.path.join(data, 'Default', 'Cache', 'old-marker'))
          and not os.path.exists(os.path.join(data, 'Default', 'Code Cache', 'old-marker')))

    bridge({'type': 'navigate', 'view': view(), 'url': f'http://127.0.0.1:{SRV}/big-page.html'})
    wait(lambda: page_ws('big-page.html'), 10)
    time.sleep(4)
    check('the web cache is written in the cache folder',
          len(files(os.path.join(cache, 'Default', 'Cache'))) > 1, len(files(os.path.join(cache, 'Default', 'Cache'))))
    check('...and not in the data folder', not os.path.exists(os.path.join(data, 'Default', 'Cache')),
          files(os.path.join(data, 'Default', 'Cache'))[:3])
    check('the code cache is not in the data folder', not os.path.exists(os.path.join(data, 'Default', 'Code Cache')))
    check('history is in the data folder', os.path.exists(os.path.join(data, 'history.db')))
    check('the filter lists are in the cache folder',
          bool(wait(lambda: glob.glob(os.path.join(cache, 'shields', '*.txt')), 40))
          and not glob.glob(os.path.join(data, 'shields', '*.txt')),
          'needs the network')

    bridge({'type': 'navigate', 'view': view(), 'url': f'http://127.0.0.1:{SRV}/file.dat'})
    check('a download lands in the folder user-dirs.dirs names',
          bool(wait(lambda: os.path.exists(os.path.join(downloads, 'file.dat')), 20)),
          sorted(glob.glob(os.path.join(home, '*', '*'))))

    ui("document.querySelector('.helm-address').click(); 1")
    time.sleep(0.5)
    ui("(() => { const i = document.querySelector('.helm-input'); i.value = %s;"
       " i.dispatchEvent(new KeyboardEvent('keydown', {key: 'Enter', bubbles: true})); return 1 })()" % json.dumps(odd))
    ws = wait(lambda: page_ws('My%20notes'), 10)
    got = ws and ev(ws, "document.title + ' | ' + location.protocol")
    check('a typed /absolute/path opens that file', got == 'typed path | file:', got)

    bridge({'type': 'save-settings', 'settings': {'searchEngine': 'Brave', 'clearSiteDataOnExit': True}})
    time.sleep(1.5)
    check('settings are saved to the config folder',
          '"clearSiteDataOnExit": true' in read(os.path.join(config, 'settings.json'))
          and not os.path.exists(os.path.join(data, 'settings.json')))
    bridge({'type': 'close-window'})
    try:
        p.wait(timeout=40)
    except Exception:
        pass
    check('clear site data on exit empties the cache folder too',
          not os.path.exists(os.path.join(cache, 'Default', 'Cache')), files(os.path.join(cache, 'Default', 'Cache'))[:3])
    check('...and keeps the settings', '"Brave"' in read(os.path.join(config, 'settings.json')))
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
