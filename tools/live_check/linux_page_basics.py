"""Linux: the things any browser does with a page (L-14): right-click menu, choosing a file,
printing, full screen, permission questions and the microphone. It makes its own fake microphone,
so nothing is recorded."""
import json, os, subprocess, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
from PIL import Image

if WINDOWS:
    sys.exit('This check is for Linux.')

BUTTONS = [('print', 'window.print()'),
           ('full', "document.documentElement.requestFullscreen()"),
           ('geo', "navigator.geolocation.getCurrentPosition(()=>log('geo ok'),e=>log('geo '+e.code))"),
           ('mic', "navigator.mediaDevices.getUserMedia({audio:true}).then(()=>log('mic ok'),e=>log('mic '+e.name))")]
html = ''.join(f'<button id={n} style="top:{40 + i * 60}px" onclick="{js}">{n}</button>'
               for i, (n, js) in enumerate(BUTTONS))
open(os.path.join(site, 'basics.html'), 'w').write(
    '<!doctype html><meta name=color-scheme content=light><title>Basics</title>'
    '<style>input,button,p{position:fixed;left:40px;width:260px;height:40px;margin:0}'
    'html{background:#c00000}</style>' + html +
    '<input id=file type=file style="top:300px" onchange="log([...this.files].map(f=>f.name+\':\'+f.size).join())">'
    '<p id=text style="top:380px;background:#fff">right click here</p>'
    '<script>window.L=[];function log(s){L.push(s)}</script>')
RED = (192, 0, 0)
out = os.path.join(ROOT, 'out', 'live', 'page-basics')
os.makedirs(out, exist_ok=True)
files = tempfile.mkdtemp(prefix='cons-files-')
chosen = os.path.join(files, 'chosen.txt')
open(chosen, 'w').write('twelve bytes')
pdf, printed = os.path.join(files, 'saved.pdf'), os.path.join(files, 'printed.pdf')

host.fake_keyring()   # gives the app the private session's bus, as on a real desktop
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch(['--use-fake-device-for-media-stream'], prof)


def everything():
    """Every window on the screen that is showing, as {id: (name, x, y, width, height)}."""
    found = {}
    for wid in host._x('search', '--onlyvisible', '--name', '.*').split():
        geo = dict(l.split('=') for l in host._x('getwindowgeometry', '--shell', wid).splitlines() if '=' in l)
        if geo:
            found[wid] = (host._x('getwindowname', wid), int(geo['X']), int(geo['Y']),
                          int(geo['WIDTH']), int(geo['HEIGHT']))
    return found


def screen(name):
    path = os.path.join(out, name + '.png')
    subprocess.run(['spectacle', '-b', '-n', '-f', '-o', path], timeout=40, capture_output=True)
    for _ in range(80):
        try:
            with Image.open(path) as im:
                return im.convert('RGB')
        except (OSError, SyntaxError):
            time.sleep(0.25)


def page(expr):
    return ev(page_ws('basics.html'), expr)


def page_window():
    main = host.main_window()
    return [w for w in host.windows() if w[0] != main[0]][0]


def click(element, button='1'):
    r = json.loads(page(f"JSON.stringify(document.getElementById('{element}').getBoundingClientRect())"))
    _wid, x, y, _w, _h = page_window()
    host.focus()
    host.pointer_to(x + r['x'] + 40, y + r['y'] + 15)
    time.sleep(0.2)
    host._x('click', button)


def key(combo):
    host._x('key', '--clearmodifiers', combo)
    time.sleep(1)


def new_windows(before):
    return {k: v for k, v in everything().items() if k not in before}


def card():
    return ui("document.querySelector('.permission-card')?.textContent || ''")


def answer(word):
    ui(f"[...document.querySelectorAll('.permission-card button')].find(b => b.textContent === '{word}').click()")
    time.sleep(2)


def type_path(path):
    """Types a path into the open GTK file dialog and clicks its Open or Save button. (Enter closes
    that dialog with nothing chosen. It is the fallback without a desktop portal: docs/STATUS.md.)"""
    _wid, (_name, x, y, w, h) = [(k, v) for k, v in everything().items() if v[0].endswith(' File')][0]
    host._x('type', '--delay', '30', path)
    time.sleep(1.5)
    host.pointer_to(x + w - 50, y + h - 23)
    time.sleep(0.3)
    host._x('click', '1')
    time.sleep(3)


def logged():
    return page('L.splice(0)') or []


def open_basics():
    """Opens the test page in the current tab and returns that tab's id."""
    bridge({'type': 'navigate', 'url': f'http://127.0.0.1:{SRV}/basics.html'})
    wait(lambda: page_ws('basics.html'), 10)
    time.sleep(2)
    return wait(lambda: ui('window.__uiState.activeTab'), 10)


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    time.sleep(3)
    view = open_basics()
    usual = page_window()

    # Right-click menu
    before = everything()
    click('text', '3')
    time.sleep(2)
    menu = new_windows(before)
    screen('menu')
    check('right click: a menu opens at the pointer',
          any(w > 150 and h > 150 for _n, _x, _y, w, h in menu.values()), menu)
    key('Escape')
    check('right click: Esc closes the menu', not new_windows(before), new_windows(before))

    # Choosing a file
    click('file')
    dialog = wait(lambda: [v for v in everything().values() if v[0] == 'Open File'], 15)
    time.sleep(2)
    check('file input: a file dialog opens', bool(dialog), dialog)
    type_path(chosen)
    got = logged()
    check('file input: the chosen file reaches the page', got == ['chosen.txt:12'], got)

    # Printing: Chromium's own preview, saved as a PDF
    page("window.P=[];onbeforeprint=()=>P.push(1);0")
    before = everything()
    click('print')
    time.sleep(6)
    screen('print-preview')
    key('Return')                      # "Save" has the focus
    saving = wait(lambda: [v for v in new_windows(before).values() if 'Save' in v[0]], 15)
    check('print: the preview saves as PDF through a file dialog', bool(saving), new_windows(before))
    time.sleep(1)
    key('ctrl+a')
    type_path(pdf)
    wait(lambda: os.path.exists(pdf) and os.path.getsize(pdf) > 0, 15)
    head = open(pdf, 'rb').read(5) if os.path.exists(pdf) else b''
    check('print: a PDF file was written', head == b'%PDF-', head)
    time.sleep(2)
    check('print: the page runs again afterwards', page('P.length') == 1)

    # Printing through the system's dialog (what a real printer uses)
    click('print')
    time.sleep(6)
    before = everything()
    key('ctrl+shift+p')
    system = wait(lambda: [v for v in new_windows(before).values() if 'Print' in v[0]], 15)
    time.sleep(2)
    screen('print-system')
    check('print: the system print dialog opens from the preview', bool(system), new_windows(before))
    key('Escape')
    key('Escape')
    time.sleep(2)
    check('print: closing it leaves the page usable', page('1 + 1') == 2)

    # Full screen
    main = host.main_window()
    screen_size = screen('before-full').size
    click('full')
    time.sleep(3)
    shot = screen('full')
    full = page_window()
    w, h = screen_size
    check('full screen: the page window covers the screen', full[1:] == (0, 0, w, h), full)
    check('full screen: nothing of ours is drawn over the page',
          all(shot.getpixel(at) == RED for at in [(5, h // 2), (w - 40, 10), (w - 5, h - 5), (5, 5)]),
          [shot.getpixel(at) for at in [(5, h // 2), (w - 40, 10), (w - 5, h - 5), (5, 5)]])
    host.pointer_to(w // 2, h - 1)   # where the Helm comes back in a window
    time.sleep(2)
    check('full screen: the pointer at the bottom edge brings nothing over the page',
          screen('full-edge').getpixel((w // 2, h - 40)) == RED)
    key('Escape')
    time.sleep(2)
    check('full screen: Esc ends it in the page', page('!!document.fullscreenElement') is False)
    check('full screen: the window and the page are back where they were',
          host.main_window()[1:] == main[1:] and page_window()[1:] == usual[1:],
          (host.main_window()[1:], page_window()[1:]))

    click('full')
    time.sleep(3)
    key('ctrl+t')
    time.sleep(2)
    check('full screen: a new tab (Ctrl+T) leaves it', host.main_window()[1:] == main[1:], host.main_window())
    check('full screen: the page was told', page('!!document.fullscreenElement') is False)
    bridge({'type': 'show', 'view': view})
    time.sleep(3)
    check('full screen: the page is back at its usual size', page_window()[1:] == usual[1:], page_window())

    click('full')
    time.sleep(3)
    key('ctrl+f')
    time.sleep(2)
    check('full screen: Ctrl+F leaves it, so the find bar can be seen',
          host.main_window()[1:] == main[1:] and ui("!!document.querySelector('.find-bar')"),
          host.main_window()[1:])
    key('Escape')

    click('full')
    time.sleep(3)
    page("Notification.requestPermission(); 0")
    time.sleep(3)
    check('full screen: a permission question leaves it, so the card can be seen',
          host.main_window()[1:] == main[1:] and 'notifications' in card(), (host.main_window()[1:], card()))
    answer('Block')

    # A maximized window comes back maximized
    ui("window.odysseyBridge(JSON.stringify({type: 'maximize-window'}))")
    time.sleep(2)
    big = host.main_window()
    click('full')
    time.sleep(3)
    key('Escape')
    time.sleep(2)
    check('full screen: a maximized window comes back as it was',
          big[4] > main[4] and host.main_window()[1:] == big[1:],
          (big[1:], host.main_window()[1:]))
    ui("window.odysseyBridge(JSON.stringify({type: 'maximize-window'}))")
    time.sleep(2)

    # Permission questions
    logged()
    # G-01: no place is given to any site on Linux yet, so nobody is asked, and the page hears it at once.
    click('geo')
    check('permission: a page asking for your location gets a clear no', wait(lambda: 'geo 1' in str(logged()), 6, 0.2) and not ui("document.querySelector('.permission-card')?.textContent||''"))
    for button, words, word, want in [('mic', 'your microphone', 'Allow', 'mic ok')]:
        click(button)
        time.sleep(3)
        shown = card()
        screen('ask-' + button)
        check(f'permission: the page asking for {words} shows our card', words in shown, shown)
        answer(word)
        got = logged()
        check(f'permission: {word} reaches the page', got == [want], got)

    # The microphone for voice input, in our own window
    got = ui("""navigator.mediaDevices.getUserMedia({audio: true}).then(s => new Promise(r => {
        const m = new MediaRecorder(s); let n = 0; m.ondataavailable = e => n += e.data.size;
        m.onstop = () => { s.getTracks().forEach(t => t.stop()); r(n); };
        m.start(); setTimeout(() => m.stop(), 1500); }), e => e.name)""")
    check('voice input: our window records from the (fake) microphone', isinstance(got, int) and got > 1000, got)
    got = ui("navigator.mediaDevices.getUserMedia({video: true}).then(() => 'allowed', e => e.name)")
    check('voice input: our window is refused the camera', got == 'NotAllowedError', got)

    # A full-screen page that closes itself
    click('full')
    time.sleep(3)
    bridge({'type': 'close', 'view': view})
    time.sleep(3)
    check('full screen: closing the tab leaves it', host.main_window()[1:] == main[1:], host.main_window())
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
