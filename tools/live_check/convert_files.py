"""Q-21: Downloads > To Word, To PDF and Convert a file, with the LibreOffice of this computer.
Without one (the build machines) only the message and its link are checked."""
import os, re, shutil, sys, zipfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
OFFICE = os.path.exists(r'C:\Program Files\LibreOffice\program\soffice.com') if WINDOWS else bool(shutil.which('soffice') or shutil.which('libreoffice'))

RTF = r'''{\rtf1\ansi\deff0{\fonttbl{\f0 Times New Roman;}}\fs24
{\fs40\b The heading\par}
This is a paragraph with enough words in it to run over more than one line of a page, because only then can we see whether the lines are put together again. It ends here.\par
{\b Second} paragraph, short.\par}'''
open(os.path.join(site, 'letter & co.rtf'), 'w').write(RTF)
open(os.path.join(site, 'broken.pdf'), 'wb').write(b'%PDF-1.4\nnot really')
open(os.path.join(site, 'plain.bin'), 'wb').write(b'x' * 1000)
plain_headers = H.end_headers
def end_headers(self):
    if self.path.split('?')[0].endswith(('.rtf', '.pdf', '.bin')):
        self.send_header('Content-Disposition', 'attachment')
    plain_headers(self)
H.end_headers = end_headers

prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://localhost:{SRV}/a.html\n')
ARGS = ['--urls-file=' + os.path.join(prof, 'urls.txt')]
made = []


def start():
    p = launch(ARGS, prof)
    wait(lambda: ui_ws() and ui('!!(window.__uiState && window.__uiState.settings)'), 30); time.sleep(1.5)
    return p


def rows():
    return V("[...document.querySelectorAll('.downloads-row')].map(r=>({name:r.querySelector('.downloads-name').textContent,buttons:[...r.querySelectorAll('button')].map(b=>b.textContent),line:(r.querySelector('.downloads-convert')||{}).innerText||''}))")


def row(name):
    return next((r for r in rows() if r['name'] == name), None)


def press(name, label):
    ui("(()=>{const r=[...document.querySelectorAll('.downloads-row')].find(r=>r.querySelector('.downloads-name').textContent===%s);[...r.querySelectorAll('button')].find(b=>b.textContent===%s).click();return 1})()" % (json.dumps(name), json.dumps(label)))


def fetch(name):
    bridge({'type': 'open', 'url': f'http://localhost:{SRV}/' + name.replace(' ', '%20').replace('&', '%26')})


def page():
    bridge({'type': 'open', 'url': 'constellations://downloads'}); time.sleep(0.8)
    bridge({'type': 'query-downloads'}); time.sleep(0.4)


def words(path):
    return zipfile.ZipFile(path).read('word/document.xml').decode()


p = start()
try:
    folder = downloads_dir(prof)
    for n in ('letter & co.rtf', 'broken.pdf', 'plain.bin'):
        fetch(n); time.sleep(1)
    page()
    wait(lambda: len(rows()) == 3 and all('Open' in r['buttons'] for r in rows()), 10)
    offered = {r['name']: [b for b in r['buttons'] if b.startswith('To ')] for r in rows()}
    made += [os.path.join(folder, r['name']) for r in rows()]
    check('each file offers what it can become', [offered.get(n) for n in ('letter & co.rtf', 'broken.pdf', 'plain.bin')] == [['To PDF'], ['To Word'], []], offered)

    if not OFFICE:
        press('letter & co.rtf', 'To PDF')
        check('without LibreOffice it says what is missing', wait(lambda: 'needs LibreOffice' in row('letter & co.rtf')['line'], 8, 0.2), rows())
        tabs = V('window.__uiState.tabs.length')
        press('letter & co.rtf', 'Get LibreOffice')
        check('and opens where to get it', wait(lambda: any('libreoffice.org' in (t.get('url') or '') for t in V('window.__uiState.tabs.map(t=>({url:t.url}))')), 8, 0.2) and V('window.__uiState.tabs.length') == tabs + 1)
    else:
        press('letter & co.rtf', 'To PDF')
        check('it says that it is at work', wait(lambda: row('letter & co.rtf')['line'] == 'Making a PDF…', 2, 0.02), row('letter & co.rtf'))
        done = wait(lambda: row('letter & co.pdf'), 40, 0.2)
        pdf = os.path.join(folder, 'letter & co.pdf'); made.append(pdf)
        check('Word to PDF: a new file, first in the list', done and rows()[0]['name'] == 'letter & co.pdf' and open(pdf, 'rb').read(5) == b'%PDF-', rows()[:2])
        check('the old file stays', os.path.exists(os.path.join(folder, 'letter & co.rtf')))
        press('letter & co.pdf', 'To Word')
        done = wait(lambda: row('letter & co.docx'), 60, 0.2)
        doc = os.path.join(folder, 'letter & co.docx'); made.append(doc)
        xml = words(doc) if done else ''
        text = re.sub(r'<[^>]+>', '', xml.replace('</w:p>', '\n'))
        paragraphs = [t.strip() for t in text.split('\n') if t.strip()]
        check('PDF to Word: paragraphs are whole again', len(paragraphs) == 3 and paragraphs[1].startswith('This is a paragraph') and paragraphs[1].endswith('It ends here.'), paragraphs)
        check('the heading is a heading, bold is bold, no boxes', 'Heading1' in xml and '<w:b/>' in xml and 'txbxContent' not in xml)
        check('it says to look it over', 'Look it over' in row('letter & co.pdf')['line'], row('letter & co.pdf'))
        press('letter & co.pdf', 'To Word')
        again = wait(lambda: len(rows()) == 6, 60, 0.2)
        made += [os.path.join(folder, r['name']) for r in rows()]
        check('once more: another file, nothing is written over', again and len({r['name'] for r in rows()}) == 6, [r['name'] for r in rows()])
        press('broken.pdf', 'To Word')
        check('a damaged file: it says so', wait(lambda: 'could not read' in row('broken.pdf')['line'], 30, 0.2), row('broken.pdf'))
        if os.environ.get('SHOTS') and not WINDOWS:
            host.capture(os.path.join(os.environ['SHOTS'], 'convert'), 1)
    left = [d for r, ds, _ in os.walk(prof) for d in ds if d.startswith('office-')]
    check('nothing of the work is left behind', not left, left)
finally:
    kill(p)
    for f in made:
        if os.path.isfile(f): os.remove(f)
    shutil.rmtree(prof, ignore_errors=True)

good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
