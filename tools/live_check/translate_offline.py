"""Q-09b: the built-in translator with the real engine and Mozilla's real German model: found out
by the text and not by what the page says, downloaded once and checked, sentences with links (also
when the links change places), code in a sentence, web components, text that comes later or changes,
dates and footnotes, back to the original, a translator that breaks down, a page that is still
arriving or stands still, no way to download, and how fast it is.
The models are fetched once into out/live/translation-models (37 MB; Linux also French, 36 MB)."""
import hashlib, os, re, shutil, sys, urllib.request
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
MODELS = {(m['from'], m['to']): m['files'] for m in json.load(open(os.path.join(ROOT, 'app', 'shell', 'src', 'translate_models.json')))}
store = os.path.join(ROOT, 'out', 'live', 'translation-models')
os.makedirs(store, exist_ok=True)
need = MODELS['de', 'en'] + ([] if WINDOWS else MODELS['en', 'fr'])
for _kind, digest, _size, name in need:
    at = os.path.join(store, name)
    if not os.path.exists(at):
        data = urllib.request.urlopen('https://firefox-settings-attachments.cdn.mozilla.net/main-workspace/translations-models/' + name, timeout=120).read()
        assert hashlib.sha256(data).hexdigest() == digest
        open(at, 'wb').write(data)

served, MODE = [], {'v': 'broken once'}


class M(http.server.BaseHTTPRequestHandler):
    def log_message(self, *a): pass

    def do_GET(self):
        name = self.path.split('/')[-1]
        if name.startswith('slow.html'):  # a little text, and the rest later
            self.send_response(200); self.send_header('Content-Type', 'text/html; charset=utf-8'); self.end_headers()
            for part, pause in ((page_of('Langsam', f'<p>{SENTENCES[0] % 2}</p>', 'de'), 2), (long_text.replace('Stunden', 'Tage') * 2, 0)):
                self.wfile.write(part.encode()); self.wfile.flush(); time.sleep(pause)
            return
        if name == 'favicon.ico': self.send_error(404); return
        served.append(name)
        if MODE['v'] == 'offline':
            self.send_response(503); self.end_headers(); return
        data = open(os.path.join(store, name), 'rb').read()
        if MODE['v'] == 'broken once':
            MODE['v'] = 'good'; data = data[:1000] + b'x' + data[1001:]
        self.send_response(200); self.send_header('Content-Length', str(len(data))); self.end_headers()
        for i in range(0, len(data), 1 << 20):
            self.wfile.write(data[i:i + (1 << 20)]); time.sleep(0.03)


msrv = TS(('127.0.0.1', 8774), M)
threading.Thread(target=msrv.serve_forever, daemon=True).start()
os.environ['CONSTELLATIONS_TRANSLATION_MODELS'] = 'http://127.0.0.1:8774/'

SENTENCES = ['Der Zug nach München hat heute %d Stunden Verspätung und fällt vielleicht aus.',
             'Die Bundesregierung will den Ausbau der Windkraft in %d Gemeinden beschleunigen, doch der Widerstand wächst.',
             'Wer seine Heizung austauscht, bekommt künftig bis zu %d Prozent der Kosten erstattet.']
long_text = ''.join(f'<p>{SENTENCES[i % 3] % (i + 2)} {SENTENCES[(i + 1) % 3] % (i + 5)}</p>' for i in range(150))
page_of = lambda title, body, lang='en': f'<!doctype html><html lang={lang}><meta charset=utf-8><title>{title}</title><body>{body}'
FILES = {
    # Says it is English, as many do.
    'de.html': page_of('Nachrichten', '''<h1 id=h>Nachrichten aus der Stadt</h1>
<p id=p>Der Zug nach <a id=a href="b.html"><b>München</b></a>, der gestern <em>ausgefallen</em> ist, fährt heute wieder.</p>
<p id=m>Den <a id=m1 href="b.html">Kindern</a> hat gestern <a id=m2 href="c.html">der Lehrer</a> ein Buch gegeben.</p>
<p id=c>Mit dem Befehl <code id=cc>git push</code> werden die Änderungen hochgeladen.</p>
<p id=x>Wenn a &lt; b &amp; c, dann ist das Haus <b>klein</b>.</p>
<p id=r>Erste Zeile des Hauses<br>Zweite Zeile des Gartens</p>
<p id=d>Am 30. Januar 1944 wurde die Stadt zerstört.<sup id=f><a href="#n3">[3]</a></sup> Dr. K. Müller baute das Haus z. B. in zwei Jahren wieder auf.</p>
<pre id=pre>Guten Tag</pre><p id=n translate=no>Guten Tag</p><div id=later></div><p id=live>Das Wetter ist schön.</p>
<my-box></my-box><script>customElements.define('my-box', class extends HTMLElement { constructor() { super(); this.attachShadow({mode:'open'}).innerHTML = '<p>Der Garten ist groß.</p>'; } });</script>'''),
    'long.html': page_of('Lang', long_text, 'de'),
    'en.html': page_of('News', '<p id=p>The train to Leeds is two hours late and it is not clear when it will leave.</p>', 'de'),
}
for name, body in FILES.items():
    open(os.path.join(site, name), 'w', encoding='utf-8').write(body)
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(f'http://127.0.0.1:{SRV}/de.html\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
now = {'page': 'de.html'}
page = lambda e: ev(page_ws(now['page']), e)
text = lambda i: page(f"document.getElementById('{i}').textContent")
html = lambda i: page(f"document.getElementById('{i}').innerHTML")
translate = lambda: bridge({'type': 'translate-page', 'view': V('window.__uiState.activeTab')})
# The bar is closed to the page, so what it says is read where it is written.
SPY = "(()=>{const d=Object.getOwnPropertyDescriptor(Node.prototype,'textContent');window.said=[];Object.defineProperty(Node.prototype,'textContent',{...d,set(v){if(this.localName==='span')if(said.at(-1)!==v)said.push(v);d.set.call(this,v)}});return 1})()"
said = lambda: json.loads(apart(page_ws(now['page']), 'JSON.stringify(window.said||[])'))   # the bar is drawn by our own scripts

LOADED = "document.readyState === 'complete' && location.href.includes('%s')"

def go(name):
    now['page'] = name
    bridge({'type': 'navigate', 'view': V('window.__uiState.activeTab'), 'url': f'http://127.0.0.1:{SRV}/{name}?{time.time()}'})
    wait(lambda: page_ws(name) and page(LOADED % name) is True, 15, 0.1)
    apart(page_ws(now['page']), SPY)


def shot(name):
    if os.environ.get('SHOTS') and not WINDOWS:
        host.capture(os.path.join(os.environ['SHOTS'], name), 1)


try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30)
    # A tab starts with an empty page, which is "complete" too.
    wait(lambda: page_ws('de.html') and page(LOADED % 'de.html') is True, 20)
    apart(page_ws(now['page']), SPY)
    before = page('document.body.innerHTML')
    ui("(()=>{const W=window.Worker;let n=0;window.used=new Set();window.Worker=function(u,o){const w=new W(u,o);const send=w.postMessage.bind(w);const no=++n;w.postMessage=(m)=>{used.add(no);if(window.broke===0){window.broke=1;w.terminate();setTimeout(()=>w.onerror({message:'broken'}),50)}else send(m)};return w};return 1})()")
    start = time.time()
    translate()
    check('a German page that says it is English is translated', wait(lambda: 'train' in text('p'), 60, 0.1), (text('p'), said()[-2:]))
    if not results[-1][1]:
        # What to look at when this fails on a machine nobody can sit at.
        print('  page:', page('location.href+" "+document.readyState+" "+Math.round(performance.now())'), '| models served:', served, '| workers used:', ui('used.size'), '| address:', V('(window.__uiState.tabs||[]).map(t=>t.url)'))
        print(open(os.path.join(prof, 'stderr.txt'), errors='replace').read()[-3000:])
    print(f'  first time, with the download: {time.time() - start:.1f} s')
    got = said()
    check('the bar says that the language is downloaded, and how far it is', any(re.search(r'Getting German from Mozilla, only this once: \d+% of 38 MB', s) for s in got), got[:4])
    check('a damaged file is not used but fetched again', len(served) == 4 and len(set(served)) == 3, served)
    wait(lambda: said()[-1].startswith('Translated'), 20, 0.1)
    check('a link and bold words are where they belong', page("[document.querySelector('#p a#a[href=\"b.html\"] b').textContent, document.querySelector('#p em').textContent].join()") .startswith('Munich,') and 'yesterday' in text('p') and page("document.querySelector('#p em').textContent.split(' ').length") < 3, html('p'))
    check('links change places when the sentence does', page("document.getElementById('m').innerHTML.indexOf('m2') < document.getElementById('m').innerHTML.indexOf('m1')") and 'teacher' in text('m2') and 'children' in text('m1').lower(), html('m'))
    check('code in a sentence stays, the sentence is right around it', text('cc') == 'git push' and re.search(r'command', text('c')) and text('c').endswith(('uploaded.', 'changes.')), text('c'))
    check('signs like < and & survive', 'a < b & c' in text('x') and page("document.querySelectorAll('#x *').length") == 1, html('x'))
    check('lines stay lines', page("document.querySelectorAll('#r br').length") == 1 and all(w in html('r').split('<br>')[k].lower() for k, w in ((0, 'house'), (1, 'garden'))), html('r'))
    check('a date is not cut in two, a footnote stays between its sentences', re.search(r'January 30|30 January|30th', text('d')) and text('f') == '[3]' and re.search(r'destroyed\W*\[3\] .*Müller.*two years', text('d')), text('d'))
    check('code blocks and "do not translate" are left alone', (text('pre'), text('n')) == ('Guten Tag', 'Guten Tag'))
    check('inside a web component too', 'garden' in page("document.querySelector('my-box').shadowRoot.textContent").lower(), page("document.querySelector('my-box').shadowRoot.textContent"))
    shot('offline')

    page("document.getElementById('later').innerHTML='<p id=l1>Der Hund schläft im Haus.</p>';1")
    check('text that comes later is translated by itself', wait(lambda: 'dog' in text('l1').lower(), 10, 0.1), text('l1'))
    page("document.getElementById('live').firstChild.data='Morgen kommt der Regen.';1")
    check('and text the page changes', wait(lambda: 'rain' in text('live').lower(), 10, 0.1), text('live'))
    page("document.getElementById('later').innerHTML='';document.getElementById('live').firstChild.data='Das Wetter ist schön.';1"); time.sleep(1.5)
    translate(); time.sleep(0.5)
    check('back: the page is exactly what it was', page('document.body.innerHTML') == before, text('live'))
    translate(); time.sleep(0.5)
    check('and the translation again', 'train' in text('p') and 'children' in text('m1').lower())

    go('en.html')
    translate()
    check('a page in your language is left as it is, and the bar says why', wait(lambda: said() and said()[-1] == 'This page is already in English.', 10, 0.1) and 'Leeds' in text('p'), said())

    # The engine breaks down at its first job.
    # (Any translator, also one that is still there from the page before.)
    ui('window.broke=0;1')
    go('long.html')
    words = page("document.body.innerText.split(/\\s+/).length")
    time.sleep(0.5)
    n = len(served)
    translate()
    start = time.time()
    first = wait(lambda: 'Train' in page("document.querySelector('p').textContent") or 'train' in page("document.querySelector('p').textContent"), 40, 0.02)
    seen = time.time() - start
    # Workers from before are still there: this page may not have needed a new one for all of it.
    check('a long page: the part on screen is there soon', first, page("document.querySelector('p').textContent"))
    done = wait(lambda: said()[-1].startswith('Translated'), 60, 0.05)
    took = time.time() - start
    left = page("[...document.querySelectorAll('p')].filter(p=>/Verspätung|Windkraft|Heizung/.test(p.textContent)).length")
    print(f'  {words} words: first after {seen:.1f} s, all after {took:.1f} s, {words / took:.0f} words a second; workers broken on the way: {ui("window.broke||0")}')
    check('all of it, though a worker broke down', done and left == 0 and ui('window.broke') == 1, (left, ui('window.broke')))
    check('nothing is downloaded twice', len(served) == n, served[n:])

    now['page'] = 'slow.html'
    ui('used.clear()')
    bridge({'type': 'navigate', 'view': V('window.__uiState.activeTab'), 'url': f'http://127.0.0.1:8774/slow.html?{time.time()}'})
    wait(lambda: page_ws('slow.html') and page("document.querySelectorAll('p').length") == 1, 15, 0.05)
    apart(page_ws(now['page']), SPY)
    translate()
    paragraphs = lambda: page("document.querySelectorAll('p').length")
    german = lambda: page("[...document.querySelectorAll('p')].filter(p=>/Verspätung|Windkraft|Heizung/.test(p.textContent)).length")
    # As in translate.rs: a third of the processor's cores, four at most.
    most = min(4, max(1, len(os.sched_getaffinity(0) if hasattr(os, 'sched_getaffinity') else range(os.cpu_count())) // 3))
    check('chosen while the page is still arriving: all of it, and the other workers join', wait(lambda: paragraphs() == 301 and german() == 0, 60, 0.2) and ui('used.size') == most, (paragraphs(), german(), ui('used.size'), most))
    if not WINDOWS:
        # For longer than the shell waits for an answer (10 s).
        go('long.html')
        translate()
        wait(lambda: german() < 140, 20, 0.02)
        page('setTimeout(()=>{const t=Date.now();while(Date.now()-t<11500);window.woke=1},0);1')
        time.sleep(12)
        check('a page that stood still for a while is still translated to the end', wait(lambda: page('window.woke') == 1 and german() == 0 and said()[-1].startswith('Translated'), 30, 0.2), (german(), said()[-1:]))
        bridge({'type': 'save-settings', 'settings': {**V('window.__uiState.settings'), 'translateTo': 'French'}}); time.sleep(0.6)
        MODE['v'] = 'offline'
        go('de.html')
        translate()
        check('no way to download: it says so, the page stays', wait(lambda: said() and 'does not have this language' in said()[-1], 20, 0.1) and 'Der Zug' in text('p'), said()[-2:])
        MODE['v'] = 'good'
        translate()
        check('German to French, by way of English', wait(lambda: 'train' in text('p').lower() and ('Munich' in text('p')) and 'Le' in text('p'), 60, 0.1), text('p'))
        check('and trying again works', wait(lambda: said()[-1] == 'Translated to French on this computer', 20, 0.1), said()[-1])
    left = [f for f in os.listdir(next(d for d, _, _ in os.walk(prof) if d.endswith('translation-models'))) if len(f) != 64]
    check('no half files are left', left == [], left)
finally:
    kill(p)
    shutil.rmtree(prof, ignore_errors=True)

good = sum(1 for r in results if r[1])
print('\nSUMMARY', good, '/', len(results))
sys.exit(0 if good == len(results) else 1)
