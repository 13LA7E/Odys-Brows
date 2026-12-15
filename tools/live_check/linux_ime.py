"""L-14: typing with an input method (IME) on Linux. Starts fcitx5 with Pinyin inside the private
session, types pinyin with real key presses into the Helm's address box, and checks that
the text is composed, that Enter while composing does not go anywhere, and that the committed
Chinese text arrives. Needs `fcitx5` and `fcitx5-chinese-addons` installed. Linux only."""
import os, shutil, subprocess, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import host
host.enter_private_session()
from scenario import *

if WINDOWS:
    raise SystemExit('This check is for Linux.')
for tool in ('fcitx5', 'fcitx5-remote'):
    if not shutil.which(tool):
        raise SystemExit(f'This check needs `{tool}` (pacman -S fcitx5-im fcitx5-chinese-addons).')

# fcitx5 reads its profile from the private session's config folder.
cfg = os.path.join(os.environ['XDG_CONFIG_HOME'], 'fcitx5')
os.makedirs(cfg, exist_ok=True)
with open(os.path.join(cfg, 'profile'), 'w') as f:
    f.write('[Groups/0]\nName=Default\nDefault Layout=us\nDefaultIM=pinyin\n\n'
            '[Groups/0/Items/0]\nName=keyboard-us\nLayout=\n\n'
            '[Groups/0/Items/1]\nName=pinyin\nLayout=\n\n[GroupOrder]\n0=Default\n')
for k, v in (('XMODIFIERS', '@im=fcitx'), ('GTK_IM_MODULE', 'fcitx'), ('QT_IM_MODULE', 'fcitx')):
    os.environ[k] = v
fcitx = subprocess.Popen(['fcitx5'], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
if not wait(lambda: subprocess.run(['fcitx5-remote'], capture_output=True).returncode == 0, 20, 0.5):
    fcitx.kill()
    raise SystemExit('fcitx5 did not start in the private session.')
host.fake_keyring()   # lets the program reach the session's D-Bus, where fcitx5 is
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    wait(lambda: len(host.windows()) >= 1, 30)
    time.sleep(2)
    host.focus()
    subprocess.run(['fcitx5-remote', '-o'])
    subprocess.run(['fcitx5-remote', '-s', 'pinyin'])

    def box():
        return ui("document.querySelector('.helm-input').value")

    def open_box():
        host.press('ctrl+l')
        wait(lambda: ui("document.activeElement && document.activeElement.className === 'helm-input'"), 4, 0.2)
        ui("(()=>{const i=document.querySelector('.helm-input'); i.value=''; 1})()")
        subprocess.run(['fcitx5-remote', '-o'])   # switch the input method on for this field
        subprocess.run(['fcitx5-remote', '-s', 'pinyin'])
        time.sleep(1.5)

    open_box()                 # the first focus only sets up the input context
    host.press('Escape')
    time.sleep(0.8)
    tabs_before = ui('window.__uiState.tabs.length')
    ui("window.__imeLog=[]; document.addEventListener('compositionstart',()=>window.__imeLog.push('start'),true);"
       "document.addEventListener('compositionend',e=>window.__imeLog.push('end:'+e.data),true); 1")
    open_box()
    host.type_text('nihao')
    time.sleep(0.8)
    log = ui('JSON.stringify(window.__imeLog)')
    check('typing pinyin starts a composition in the address box', '"start"' in log, log)
    host.press('Return')       # Enter while composing: fcitx commits the letters, nothing is opened
    time.sleep(0.8)
    check('Enter while composing does not open anything',
          ui('window.__uiState.tabs.length') == tabs_before and ui('window.__uiState.tabs.map(t=>t.url).join()').find('nihao') < 0,
          (tabs_before, box()))
    open_box()
    host.type_text('nihao')
    time.sleep(0.5)
    host.press('space')        # the first candidate
    time.sleep(0.8)
    check('the first candidate is committed as Chinese text', box() == '你好', box())
    check('the composition ended with that text', '你好' in ui('JSON.stringify(window.__imeLog)'),
          ui('JSON.stringify(window.__imeLog)'))
    host.press('ctrl+a'); host.press('BackSpace')
    host.type_text('zhongwen')
    time.sleep(0.5)
    host.press('space')
    time.sleep(0.6)
    check('a second word works too', box() == '中文', box())
    check('the program is still running', p.poll() is None, p.poll())
finally:
    kill(p)
    fcitx.kill()
    shutil.rmtree(prof, ignore_errors=True)
    srv.shutdown()

bad = [r for r in results if not r[1]]
print(f'{len(results) - len(bad)}/{len(results)} passed')
sys.exit(1 if bad else 0)
