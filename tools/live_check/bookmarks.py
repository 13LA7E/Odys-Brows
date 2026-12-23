"""Q-04: bookmarks: keep, find, edit, remove and put back; from another browser and from a file; the
address bar offers them and shows the whole address; a private window changes nothing."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
base = 'http://127.0.0.1:%d/' % SRV
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(base + 'b.html?v=1&k=two#x\n')

# A made-up Brave profile, next to our own throwaway one.
brave = os.path.join(prof, *(['BraveSoftware', 'Brave-Browser'] + (['User Data'] if WINDOWS else []) + ['Default']))
os.makedirs(brave)
json.dump({'roots': {'bookmark_bar': {'children': [
    {'type': 'url', 'name': 'Harbour news', 'url': 'https://news.example/'},
    {'type': 'folder', 'name': 'Work', 'children': [{'type': 'url', 'name': 'Tide tables', 'url': 'https://tides.example/a?b=1'}]}]},
    'other': {'children': []}, 'synced': {'children': []}}}, open(os.path.join(brave, 'Bookmarks'), 'w'))
FILE = '''<!DOCTYPE NETSCAPE-Bookmark-file-1><TITLE>Bookmarks</TITLE><H1>Bookmarks</H1><DL><p>
<DT><H3 PERSONAL_TOOLBAR_FOLDER="true">Bookmarks bar</H3><DL><p><DT><A HREF="https://bar.example/" ICON="data:image/png;base64,AAAA">On the bar</A>
<DT><H3>Recipes &amp; more</H3><DL><p><DT><A HREF="https://soup.example/">Soup</A></DL><p></DL><p>
<DT><A HREF="https://loose.example/">Loose</A><DT><A HREF="javascript:window.bad=1">Script</A><DT><A HREF="https://news.example/">Twice</A>
</DL><p><img src=x onerror="window.bad=1"><script>window.bad=1</script>'''

marks = lambda: V('(window.__uiState.bookmarks || []).map(b => [b.title, b.url, b.folder])')
text = lambda: ui("(document.querySelector('.bookmarks-page') || {}).innerText || ''")
star = lambda: V("!!document.querySelector('.helm-bookmarked')")


def click(label, within='.bookmarks-page'):
    ev(ui_ws(), "[...document.querySelectorAll('%s button')].find(b => b.textContent === %s).click(); 1" % (within, json.dumps(label)), gesture=True); time.sleep(0.8)


def command(name):
    bridge({'type': 'run-command', 'id': name}); time.sleep(1)


def start(extra=()):
    p = launch(list(extra) + ['--urls-file=' + os.path.join(prof, 'urls.txt')], prof)
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object' and ui('!!window.__uiState.settings'), 30)
    wait(lambda: page_ws('/b.html'), 15); time.sleep(2)
    return p


p = start()
try:
    page = base + 'b.html?v=1&k=two#x'
    ui('window._focusHelm(); 1')
    check('the address bar has the whole address to copy', ui("document.querySelector('.helm-input').value") == page, ui("document.querySelector('.helm-input').value"))
    ui("document.querySelector('.helm-input').blur(); 1")
    check('no star before', star() is False)
    command('bookmark')
    check('Ctrl+D keeps the page and shows the star', star() is True and marks() == [['Page B', page, '']], marks())
    if not WINDOWS: host.capture(os.path.join(ROOT, 'out', 'live', 'bookmark-star'), 1)
    command('bookmark')
    check('...and again removes it', star() is False and marks() == [], marks())
    command('bookmark')

    command('bookmarks'); wait(lambda: 'Page B' in text(), 8)
    check('the page lists it and offers the other browser', 'Page B' in text() and 'From Brave' in text(), text()[:300])
    click('From Brave'); time.sleep(1)
    check('bookmarks come over from the other browser, with folders', ['Tide tables', 'https://tides.example/a?b=1', 'Work'] in marks() and len(marks()) == 3 and '2 bookmarks added' in text(), marks())
    click('From Brave'); time.sleep(1)
    check('a second time adds nothing', len(marks()) == 3 and 'You have them all already' in text(), text()[:120])
    ui("(() => { const d = new DataTransfer(); d.items.add(new File([%s], 'b.html', {type: 'text/html'})); const f = document.querySelector('.bookmarks-import input'); f.files = d.files; f.dispatchEvent(new Event('change')); return 1 })()" % json.dumps(FILE)); time.sleep(1.5)
    check('a file: folders, no scripts, nothing twice', marks()[:3] == [['On the bar', 'https://bar.example/', ''], ['Soup', 'https://soup.example/', 'Recipes & more'], ['Loose', 'https://loose.example/', '']] and len(marks()) == 6, marks())
    check('...and nothing in the file ran', ui('typeof window.bad') == 'undefined')
    if not WINDOWS: host.capture(os.path.join(ROOT, 'out', 'live', 'bookmarks-page'), 1)

    ui("(() => { const s = document.querySelector('.bookmarks-search'); s.value = 'work tide'; s.dispatchEvent(new Event('input')); return 1 })()")
    check('search looks at name, address and folder', V("[...document.querySelectorAll('.bookmarks-name')].map(n => n.textContent)") == ['Tide tables'])
    click('Edit')
    ui("(() => { const [n, f] = document.querySelectorAll('.bookmarks-row input'); n.value = 'Tides'; f.value = 'Sea'; return 1 })()"); click('Save')
    check('name and folder can be changed', ['Tides', 'https://tides.example/a?b=1', 'Sea'] in marks(), marks())
    ui("(() => { const s = document.querySelector('.bookmarks-search'); s.value = 'tides'; s.dispatchEvent(new Event('input')); return 1 })()")
    before = marks(); click('Remove')
    check('removed', len(marks()) == 5 and 'Bookmark removed' in text(), text()[:120])
    click('Undo')
    check('and put back where it was', marks() == before, marks())
    click('Save as a file'); time.sleep(0.5)
    out = V('window.__uiState.bookmarkNote.path')
    saved = open(out, encoding='utf-8').read() if out and os.path.isfile(out) else ''
    check('they can be saved for another browser', 'https://soup.example/' in saved and '<H3>Recipes &amp; more</H3>' in saved, out)
    if out and out.endswith('.html') and 'constellations-bookmarks' in out: os.remove(out)

    ui("(() => { window._focusHelm(); const i = document.querySelector('.helm-input'); i.value = 'soup'; i.setSelectionRange(4, 4); i.dispatchEvent(new InputEvent('input', {bubbles: true, inputType: 'insertText'})); return 1 })()"); time.sleep(1)
    check('the address bar offers them', any('Bookmark' in r and 'soup.example' in r for r in V("[...document.querySelectorAll('.helm-suggest-row')].map(r => r.textContent)")))
    ui("(() => { const i = document.querySelector('.helm-input'); i.value = 'hist'; i.setSelectionRange(4, 4); i.dispatchEvent(new InputEvent('input', {bubbles: true, inputType: 'insertText'})); return 1 })()"); time.sleep(1)
    check('...and our own pages by name', any(r.startswith('History') for r in V("[...document.querySelectorAll('.helm-suggest-row')].map(r => r.textContent)")))
    kept = marks()
finally:
    kill(p)

p = start()
try:
    check('kept across a restart', marks() == kept, marks())
finally:
    kill(p)
p = start(['--private'])
try:
    command('bookmark'); command('bookmarks'); time.sleep(1)
    check('a private window opens them and changes none', marks() == kept and 'does not change them' in text() and 'From Brave' not in text() and 'Remove' not in text(), text()[-200:])
finally:
    kill(p)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
