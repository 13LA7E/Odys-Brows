"""H8: notes are written, found, pinned, moved, thrown away and put back; they save themselves, one file each;
the text is Markdown, drawn as you write; undo is exact; a page or a quotation comes with its link; nothing
goes from a private window into them without a yes."""
import os, sys, glob, struct, zlib, base64
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

base = f'http://127.0.0.1:{SRV}/'
V = lambda e: json.loads(ui(f'JSON.stringify({e})'))
KEYS = {'Enter': (13, '\r'), 'Backspace': (8, None), 'Delete': (46, None), 'Tab': (9, None), 'Home': (36, None), 'End': (35, None), 'ArrowUp': (38, None), 'ArrowDown': (40, None), 'ArrowLeft': (37, None), 'Escape': (27, None)}


def call(method, params):
    s = cdp.ws_connect(ui_ws()); cdp.send(s, {'id': 1, 'method': method, 'params': params})
    while cdp.recv(s).get('id') != 1: pass
    s.close()
def key(name, mods=0, times=1):
    code, text = KEYS.get(name, (ord(name[0].upper()), None))
    for _ in range(times):
        call('Input.dispatchKeyEvent', {'type': 'keyDown' if text else 'rawKeyDown', 'key': name, 'code': name if len(name) > 1 else f'Key{name.upper()}', 'windowsVirtualKeyCode': code, 'modifiers': mods, **({'text': text} if text else {})})
        call('Input.dispatchKeyEvent', {'type': 'keyUp', 'key': name, 'windowsVirtualKeyCode': code, 'modifiers': mods})
def write(words):
    for i, line in enumerate(words.split('\n')):
        if i: key('Enter')
        for c in line: call('Input.dispatchKeyEvent', {'type': 'char', 'text': c})
def click(sel, n=0):
    x, y = V(f"(()=>{{const r=document.querySelectorAll({json.dumps(sel)})[{n}].getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]}})()")
    for k in ('mousePressed', 'mouseReleased'): call('Input.dispatchMouseEvent', {'type': k, 'x': x, 'y': y, 'button': 'left', 'clickCount': 1})
    time.sleep(.25)
def menu(button, entry):
    click(button); ui("[...document.querySelectorAll('.note-menu button')].find(b=>b.firstChild.textContent===%s).click();1" % json.dumps(entry)); time.sleep(.3)

LINES = "[...document.querySelectorAll('.note-sheet .nl')]"
text = lambda: V(f"{LINES}.map(l=>l.textContent).join('\\n')")
kinds = lambda: V(f"{LINES}.map(l=>l.className.replace('nl','').replace('here','').trim())")
items = lambda: V("[...document.querySelectorAll('.note-item b')].map(b=>b.textContent)")
def disk(prof):
    out = {}
    for f in glob.glob(os.path.join(prof, '**', 'notes', '*.json'), recursive=True):
        if 'ffffffffffffffff' in f: continue  # the one broken on purpose
        n = json.load(open(f, encoding='utf8')); out[n['id']] = n
    return out
shot = lambda n: host.capture(os.path.join(ROOT, 'out', 'live', 'notes-' + n), 1, 10)
def png():
    raw = b''.join(b'\0' + bytes(c for x in range(900) for c in ((x * 255 // 900), y * 255 // 500, 160)) for y in range(500))
    part = lambda t, d: struct.pack('>I', len(d)) + t + d + struct.pack('>I', zlib.crc32(t + d))
    return b'\x89PNG\r\n\x1a\n' + part(b'IHDR', struct.pack('>IIBBBBB', 900, 500, 8, 2, 0, 0, 0)) + part(b'IDAT', zlib.compress(raw)) + part(b'IEND', b'')
def notes_page():
    bridge({'type': 'open', 'url': 'constellations://notes'}); wait(lambda: V("!!document.querySelector('.notes')"), 8, .2); time.sleep(.8)

prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2); host.resize(0, 0, 1500, 940)
    notes_page()
    check('with no note there is an empty one to write on at once', V("document.activeElement?.className").startswith('note-sheet') and text() == '' and disk(prof) == {}, V("document.activeElement?.className"))

    # Writing
    write('# Trip to the coast\n\nBring the **big** bag.\n- [ ] tickets\nmap\n\n- one\ntwo\n\n1. first\nsecond\n\n> a quote')
    time.sleep(1.2)
    want = '# Trip to the coast\n\nBring the **big** bag.\n- [ ] tickets\n- [ ] map\n- one\n- two\n1. first\n2. second\n> a quote'
    check('lists go on by themselves and end with an empty entry', text() == want, text())
    check('each line is drawn as what it is', kinds() == ['h1', '', '', 'task', 'task', 'item', 'item', 'number', 'number', 'quote'], kinds())
    check('signs show only where the caret is', V("[...document.querySelectorAll('.nl .mark')].filter(m=>m.getClientRects().length).map(m=>m.closest('.nl').className)") == ['nl quote here'], V("[...document.querySelectorAll('.nl .mark')].filter(m=>m.getClientRects().length).map(m=>m.closest('.nl').className)"))
    d = disk(prof); check('it saved itself, as one file with the Markdown', len(d) == 1 and list(d.values())[0]['text'] == want, d)
    check('and says so', V("document.querySelector('.notes-state').textContent") == 'Saved')
    click('.nl .box'); time.sleep(.9); check('a tick', '- [x] tickets' in text() and V("document.querySelector('.nl .box').getAttribute('aria-checked')") == 'true' and '- [x] tickets' in list(disk(prof).values())[0]['text'], text())
    click('.nl.task', 1); key('End'); key('Enter', 2); check('Ctrl+Enter ticks the line you are on', '- [x] map' in text(), text())
    key('z', 2, 2); check('undo takes back step by step', '- [ ] tickets\n- [ ] map' in text(), text())
    key('z', 2 | 8, 2); check('and redo', '- [x] tickets\n- [x] map' in text(), text())
    key('z', 2, 40); check('undo to the very start', text() == '', text()); key('y', 2, 60); check('and all the way back', '- [x] map' in text() and '> a quote' in text(), text())
    shot('page')

    # The edges of editing
    def fresh(words): click('.notes-top .note-tool'); write(words)
    fresh('- a\nb'); key('Home'); key('Backspace'); check('Backspace at the start of an entry takes its sign, then the line', text() == '- a\nb', text())
    key('Backspace'); check('...then joins the lines', text() == '- ab', text()); key('Tab'); check('Tab moves an entry in', text() == '  - ab', text()); key('Tab', 8); check('and out', text() == '- ab', text())
    fresh('one two three'); key('ArrowLeft', 2 | 8); key('b', 2); check('Ctrl+B', text() == 'one two **three**', text()); key('b', 2); check('and off again', text() == 'one two three', text())
    key('ArrowLeft', 2); key('Backspace', 2); check('a whole word goes with Ctrl+Backspace', text() == 'one three', text())
    call('Input.insertText', {'text': 'äé漢字🙂 '}); check('letters from an input method', text() == 'one äé漢字🙂 three', text()); key('Backspace', 0, 2); check('an emoji goes as one', text() == 'one äé漢字three', text())
    call('Input.imeSetComposition', {'text': 'にほ', 'selectionStart': 2, 'selectionEnd': 2}); call('Input.insertText', {'text': '日本'}); time.sleep(.2); check('composed words arrive once', text() == 'one äé漢字日本three', text())
    fresh(''); ui("(()=>{const d=new DataTransfer();d.setData('text/plain','<img src=x onerror=alert(1)>\\r\\n[site](https://example.com/a) and https://example.org/b.');d.setData('text/html','<b>x</b><script>1</script>');document.querySelector('.note-sheet').dispatchEvent(new InputEvent('beforeinput',{inputType:'insertFromPaste',dataTransfer:d,bubbles:true,cancelable:true}));return 1})()")
    time.sleep(.2); check('what is pasted stays words', text().startswith('<img src=x onerror=alert(1)>\n[site]') and V("document.querySelectorAll('.note-sheet :is(img,script,b)').length") == 0, text())
    check('links are links', V("[...document.querySelectorAll('.note-sheet a')].map(a=>a.dataset.to)") == ['https://example.com/a', 'https://example.org/b.'] or V("[...document.querySelectorAll('.note-sheet a')].length") == 2)
    fresh('```\n# no heading\n```\nafter'); check('code stays as it is', kinds() == ['code', 'code', 'code', ''], kinds())

    # A picture
    data = base64.b64encode(png()).decode(); fresh('# With a picture')
    ui("(async()=>{const b=await (await fetch('data:image/png;base64,%s')).blob();const d=new DataTransfer();d.items.add(new File([b],'The sea.png',{type:'image/png'}));document.querySelector('.note-sheet').dispatchEvent(new ClipboardEvent('paste',{clipboardData:d,bubbles:true,cancelable:true}))})();1" % data)
    ok = wait(lambda: V("document.querySelector('.nl.pic img')?.naturalWidth || 0") == 900, 8, .2); time.sleep(1.2)
    kept = glob.glob(os.path.join(prof, '**', 'notes', '*.webp'), recursive=True)
    check('a pasted picture stands in the note and beside it on the disk', bool(ok) and len(kept) == 1 and '![The sea](note:' in text(), (text(), kept)); shot('picture')

    # The list
    check('a list of all, the newest first', items()[0] == 'With a picture' and 'Trip to the coast' in items(), items())
    ui("[...document.querySelectorAll('.note-item')].find(b=>b.textContent.includes('Trip')).click();1"); time.sleep(.3); ui("document.querySelector('.notes-tools [aria-label=\"Pin to the top\"]').click();1"); time.sleep(.3)
    check('a pinned one stands first', items()[0] == 'Trip to the coast' and V("document.querySelectorAll('.note-item.pinned').length") == 1, items())
    click('.notes-tools .note-folder'); time.sleep(.2); ui("(()=>{const i=document.querySelector('.note-menu input');i.focus();i.value='Holidays';i.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true}));return 1})()"); time.sleep(.6)
    check('into a folder', [n['folder'] for n in disk(prof).values() if 'Trip' in n['text']] == ['Holidays'])
    menu('.notes-title', 'Holidays'); check('a folder shows its own', items() == ['Trip to the coast'], items()); menu('.notes-title', 'All notes')
    def find(w): ui("(()=>{const i=document.querySelector('.notes-find input');i.focus();i.value=%s;i.dispatchEvent(new Event('input',{bubbles:true}));return 1})()" % json.dumps(w)); time.sleep(.2)
    find('TICKETS map'); check('search looks into the text', items() == ['Trip to the coast'], items()); find('zzz'); check('nothing found is said', items() == [] and 'zzz' in V("document.querySelector('.notes-none').textContent")); find('')

    # Trash
    n = len(items()); menu('.notes-tools [aria-label=More]', 'Move to trash'); check('into the trash', len(items()) == n - 1 and 'Trip to the coast' not in items(), items())
    ui("document.querySelector('.notes-note button').click();1"); time.sleep(.4); check('and back with Undo', 'Trip to the coast' in items(), items())
    menu('.notes-tools [aria-label=More]', 'Move to trash'); menu('.notes-title', 'Trash'); time.sleep(.3)
    check('in the trash it can be read, not changed', items() == ['Trip to the coast'] and V("document.querySelector('.note-sheet').contentEditable") == 'false'); shot('trash')
    click('.notes-empty'); check('emptying asks first', len([1 for x in disk(prof).values() if x['trashed']]) == 1); click('.notes-empty'); time.sleep(.5); check('then they are gone', not [1 for x in disk(prof).values() if x['trashed']] and items() == [], items())
    menu('.notes-title', 'All notes')

    # Out
    before = set(os.listdir(downloads_dir(prof))) if os.path.isdir(downloads_dir(prof)) else set(); menu('.notes-tools [aria-label=More]', 'Save all notes as Markdown'); time.sleep(.8)
    new = [f for f in os.listdir(downloads_dir(prof)) if f not in before]; inside = os.listdir(os.path.join(downloads_dir(prof), new[0])) if new else []
    check('all notes leave as Markdown with their pictures', len(new) == 1 and any(f.endswith('.webp') for f in inside) and 'With a picture.md' in inside, (new, inside)); [shutil.rmtree(os.path.join(downloads_dir(prof), f)) for f in new]

    # Other parts of the window are drawn meanwhile; another window; a restart
    fresh('half a th'); bridge({'type': 'save-settings', 'settings': V('window.__uiState.settings')}); time.sleep(.5); write('ought'); check('typing survives the window being drawn anew', text() == 'half a thought', text())
    open(os.path.join(os.path.dirname(glob.glob(os.path.join(prof, '**', 'notes', '*.json'), recursive=True)[0]), 'ffffffffffffffff.json'), 'w').write('{"id": "ff')
    host.resize(0, 0, 760, 760); time.sleep(.7); check('a narrow window shows the note, with a way back', V("getComputedStyle(document.querySelector('.notes-side')).display") == 'none' and V("document.querySelector('.notes-back').getClientRects().length") == 1); shot('narrow'); click('.notes-back'); check('...to the list', V("getComputedStyle(document.querySelector('.notes-sheet')).display") == 'none' and len(items()) > 3)
    host.resize(0, 0, 1500, 940)
finally:
    kill(p)
count = len([f for f in glob.glob(os.path.join(prof, '**', 'notes', '*.json'), recursive=True)]) - 1

p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2); notes_page()
    check('all there after a restart, a broken file takes only itself away', len(items()) == count and 'half a thought' in items(), (count, items()))
    # From a page
    open(os.path.join(site, 'words.html'), 'w').write('<title>The [old] page</title><p id=a style="font-size:40px">Chosen words here</p>')
    bridge({'type': 'open', 'url': base + 'words.html'}); wait(lambda: page_ws('words.html'), 10); time.sleep(1)
    def page_menu(select):
        ev(page_ws('words.html'), "getSelection().removeAllRanges();" + ("getSelection().selectAllChildren(document.getElementById('a'));" if select else '') + "1")
        x, y = ev(page_ws('words.html'), "[screenX,screenY]"); host.right_click_at(x + 120, y + (60 if select else 400)); time.sleep(.8); host.key_now('Up'); time.sleep(.2); host.key_now('Return'); time.sleep(.9)
    newest = lambda: max(disk(prof).values(), key=lambda n: n['made'])['text']
    page_menu(True); check('words chosen on a page come as a quotation with the link', newest() == f'> Chosen words here\n\n[The old page]({base}words.html)\n', newest())
    card = V("document.querySelector('.permission-card')?.textContent || ''"); check('a card says so', 'Chosen words here' in card and 'Open it' in card, card)
    page_menu(False); check('the page itself with its name and link', newest() == f'# The [old] page\n\n[{base.split("/")[2]}]({base}words.html)\n', newest())
    ui("[...document.querySelectorAll('.permission-card button')].find(b=>b.textContent==='Open it').click();1"); time.sleep(1.2); check('"Open it" opens that note', text().startswith('# The [old] page'), text()); count += 2
finally:
    kill(p)

p = launch(['--private'], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2); notes_page()
    n = len(items()); check('a private window shows them but writes nothing', n == count and V("document.querySelector('.note-sheet').contentEditable") == 'false' and V("document.querySelector('.notes-asks').getClientRects().length") == 1, n); shot('private')
    bridge({'type': 'save-note', 'id': 'abcdefabcdefabcd', 'text': 'secret', 'folder': '', 'pinned': False}); time.sleep(.4)
    check('the shell refuses too', not glob.glob(os.path.join(prof, '**', 'abcdefabcdefabcd.json'), recursive=True))
    click('.notes-asks button'); time.sleep(.5); click('.notes-top .note-tool'); write('on purpose'); time.sleep(1.2)
    bridge({'type': 'open', 'url': base + 'words.html'}); wait(lambda: page_ws('words.html'), 10); time.sleep(1); n = len(disk(prof)); page_menu(True)
    card = V("document.querySelector('.permission-card')?.textContent || ''"); check('from a page in a private window it asks, each time', 'private' in card and len(disk(prof)) == n, card)
    ui("[...document.querySelectorAll('.permission-card button')].find(b=>b.textContent==='Don’t keep').click();1"); time.sleep(.6); check('a no keeps nothing', len(disk(prof)) == n)
    page_menu(True); ui("[...document.querySelectorAll('.permission-card button')].find(b=>b.textContent==='Keep it').click();1"); time.sleep(.6); check('a yes keeps it', len(disk(prof)) == n + 1)
    check('after a yes it does', any('on purpose' in open(f, encoding='utf8').read() for f in glob.glob(os.path.join(prof, '**', 'notes', '*.json'), recursive=True)))
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
