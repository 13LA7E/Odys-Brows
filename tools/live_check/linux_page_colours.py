"""Linux: what is on screen behind a page. A page with no background of its own is white, as in any
browser; one that asks for a dark colour scheme gets a dark one (L-14)."""
import os, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
from PIL import Image

if WINDOWS:
    sys.exit('This check is for Linux.')

WHITE, DARK = (255, 255, 255), (18, 18, 18)
PAGES = [   # name, what goes in <head>, the colour expected (the private session prefers dark)
    ('plain', '', WHITE),
    ('light', '<style>:root{color-scheme:light}</style>', WHITE),
    ('dark-only', '<style>:root{color-scheme:dark}</style>', DARK),
    ('plain-again', '', WHITE),
    ('light-or-dark', '<style>:root{color-scheme:light dark}</style>', DARK),
    ('dark-in-a-meta-tag', '<meta name="color-scheme" content="dark light">', DARK),
    ('its-own-colour', '<style>body{background:#c00000}</style>', (192, 0, 0)),
]
for name, head, _ in PAGES:
    open(os.path.join(site, name + '.html'), 'w').write(f'<!doctype html><title>{name}</title>{head}<p>some text</p>')
open(os.path.join(site, 'notes.txt'), 'w').write('plain text\n')
out = os.path.join(ROOT, 'out', 'live', 'page-colours')

prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    view = json.loads(ui('JSON.stringify(window.__uiState.activeTab)'))

    def show(file):
        bridge({'type': 'navigate', 'view': view, 'url': f'http://127.0.0.1:{SRV}/{file}'})
        wait(lambda: page_ws(file), 10)
        time.sleep(2)
        host.capture(f'{out}-{file.split(".")[0]}', 1, 10)
        return Image.open(f'{out}-{file.split(".")[0]}-00.png').convert('RGB')

    prefers_dark = None
    for name, _head, want in PAGES:
        got = show(name + '.html').getpixel((600, 400))
        if prefers_dark is None:
            prefers_dark = ev(page_ws(name + '.html'), "matchMedia('(prefers-color-scheme: dark)').matches")
        if want == DARK and name != 'dark-only' and not prefers_dark:
            want = WHITE
        check(f'{name}: behind the page is {want}', got == want, got)
    image = show('notes.txt')
    back, text = image.getpixel((600, 400)), image.crop((60, 2, 200, 24)).convert('L').getextrema()
    check('a text file is readable (text and background differ clearly)', text[1] - text[0] > 150, (back, text))
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
