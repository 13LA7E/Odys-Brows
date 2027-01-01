"""Both OSes: what goes on in the tabs, in the Helm and its card (B6): music with its buttons, a film, the camera and the microphone with
Stop, how far an article is read, a page in another language; by mouse and keyboard, in another tab, in full screen; and a page that
makes things up."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

HERE = os.path.dirname(os.path.abspath(__file__))
shutil.copy(os.path.join(ROOT, 'android', 'test', 'tone.mp3'), os.path.join(site, 'tone.mp3'))
shutil.copy(os.path.join(HERE, 'film.webm'), os.path.join(site, 'film.webm'))
page = lambda name, text: open(os.path.join(site, name + '.html'), 'w').write('<!doctype html><meta charset=utf-8>' + text)
page('tunes', '''<title>Tunes</title><script>window.did=[];const m=navigator.mediaSession,song=n=>{m.metadata=new MediaMetadata({title:'Song '+n,artist:'Nobody',artwork:[{src:'/cover.png'}]})};let n=1;
const a=new Audio();a.loop=true;fetch('/tone.mp3').then(r=>r.blob()).then(b=>a.src=URL.createObjectURL(b));song(1);m.setActionHandler('nexttrack',()=>{song(++n);did.push('song='+n)});m.setActionHandler('previoustrack',()=>{song(--n);did.push('song='+n)})</script><h1>Tunes</h1>''')
page('film', '<title>A film</title><video id=v src=/film.webm style="width:100%" controls loop></video><div class="ad-banner"><video id=b src=/film.webm muted loop autoplay style="width:200px"></video></div>')
page('call', '''<title>A call</title><textarea id=t>kept</textarea><video id=v autoplay muted style="width:50%"></video><script>window.did=[];window.loads=1;
const call=(extra)=>navigator.mediaDevices.getUserMedia({audio:true,video:true}).then(s=>{window.s=s;v.srcObject=s;if(extra)extra(s);s.getTracks().forEach(t=>t.onended=()=>did.push('ended='+t.kind));return s.getTracks().length},e=>'no '+e.name)</script>''')
WORDS = 'The stars stand clear over the sea, and sailors read their way from the sky. Each of them knew the stars of home. '
page('essay', '<title>An essay</title><body style="max-width:600px;font-size:18px"><article><h1>An essay</h1>' + ('<p>' + WORDS * 4 + '</p>') * 30 + '</article>')
page('french', '<html lang=fr><title>Le ciel</title><article>' + '<p>Les étoiles brillent dans la nuit et le voyageur regarde le ciel en silence pendant que la ville dort encore sous la lune.</p>' * 90 + '</article>')
page('liar', '''<title>Liar</title><p>Nothing</p><script>for(const x of ['{"f":"zz","media":{"going":true,"title":"<img src=x onerror=alert(1)>","length":60,"at":1,"rate":1}}','{"f":"zz","read":0.5,"left":1}','nonsense','[1]','{"f":"zz","media":'+'['.repeat(900)+'}'])console.debug('__ody_live__:'+x)</script>''')
from base64 import b64decode
open(os.path.join(site, 'cover.png'), 'wb').write(b64decode('iVBORw0KGgoAAAANSUhEUgAAAAgAAAAICAIAAABLbSncAAAAEklEQVR4nGP4z8CAFWEXHbQSACj/P8Fu7N9hAAAAAElFTkSuQmCC'))

at = lambda name: f'http://127.0.0.1:{SRV}/{name}.html'
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(at('tunes') + '\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}', '--autoplay-policy=no-user-gesture-required', '--use-fake-device-for-media-stream'], prof)
on = lambda name, expr, gesture=True: ev(page_ws(name + '.html'), expr, gesture)
chip = lambda: ui("(()=>{const b=document.querySelector('.helm-live');return b?[...b.querySelectorAll('button')].map(x=>x.getAttribute('aria-label')):null})()")
deck = lambda: ui("(()=>{const b=document.querySelector('.deck');return b?[...b.querySelectorAll('.deck-title,.deck-note,.deck-warn,button')].map(x=>x.getAttribute('aria-label')||x.textContent):null})()")
press = lambda name, where='.deck': ui(f"(()=>{{const b=[...document.querySelectorAll('{where} button')].find(x=>(x.getAttribute('aria-label')||x.textContent)==={json.dumps(name)});b?.click();return !!b}})()")
sign = lambda: ui("(()=>{const b=document.querySelector('.live-sign');if(!b)return null;const r=b.getBoundingClientRect();return [b.getAttribute('aria-label'),b.querySelectorAll('svg').length,Math.round(r.left+r.width/2),Math.round(r.top),Math.round(innerWidth/2)]})()")
def go(name): bridge({'type': 'open', 'url': at(name)}); wait(lambda: page_ws(name + '.html'), 10); time.sleep(1.2)
def shot(name):
    if os.environ.get('SHOTS'): host.capture(os.path.join(ROOT, 'out', f'deck-{name}'))
def show_helm(): ui("(async()=>{(await import('./shell.js')).revealHelm();return 1})()"); time.sleep(.5)

try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); wait(lambda: page_ws('tunes.html'), 15); time.sleep(1.5)
    check('nothing is shown before anything plays', chip() is None, chip())
    on('tunes', 'a.play().then(()=>1)'); c = wait(chip, 5); check('music is in the Helm, with Next', c and c[0] == 'Pause' and c[1].startswith('Song 1') and 'Next' in c, c)
    check('the page finds the engine\'s own functions', on('tunes', "HTMLMediaElement.prototype.play.toString()+navigator.mediaSession.setActionHandler.toString()+console.debug.toString()").count('[native code]') == 3 and on('tunes', "['constellationsFilm','constellationsReading'].some(x=>x in window)") is False)
    check('said once how the card is opened', wait(lambda: ui("document.querySelector('.deck-hint')?.textContent"), 4, .1))
    press('Next', '.helm-live'); check('Next from the Helm', wait(lambda: 'song=2' in on('tunes', 'did'), 4), on('tunes', 'did'))
    ui("document.querySelector('.helm-live-name').click();1"); d = wait(deck, 3); time.sleep(.6); d = deck()
    check('its name opens the card with every button', all(x in d for x in ('Previous', 'Back 10 seconds', 'Pause', 'On 10 seconds', 'Next')) and 'Song 2' in d, d); shot('music')
    check('... with the picture of the song', wait(lambda: str(ui("document.querySelector('.deck-cover')?.src")).startswith('data:image/png'), 4))
    press('Previous'); check('the one before; the card stays and follows', wait(lambda: 'Song 1' in (deck() or []), 4), deck())
    on('tunes', 'a.currentTime=0'); time.sleep(.6); press('On 10 seconds'); t = wait(lambda: (lambda x: x if x > 8 else 0)(on('tunes', 'a.currentTime')), 3) or on('tunes', '[a.currentTime,a.duration]')
    check('10 seconds on', t and not isinstance(t, list), t); press('Back 10 seconds'); time.sleep(.5); b = on('tunes', 'a.currentTime'); check('... and back', b < 8, b)
    share = ui("document.querySelector('.deck .deck-share').getAttribute('stroke-dasharray')"); time.sleep(1.6)
    check('how far it is goes on by itself', ui("document.querySelector('.deck .deck-share').getAttribute('stroke-dasharray')") != share, share)
    ui("[...document.querySelectorAll('.deck button')].find(x=>x.ariaLabel==='Pause').focus();1"); press('Pause'); check('it stops', wait(lambda: on('tunes', 'a.paused') and 'Play' in deck(), 4), deck())
    check('... and the keyboard stays on the same button', ui('document.activeElement?.ariaLabel') == 'Play', ui('document.activeElement?.outerHTML?.slice(0,90)'))
    press('Play'); check('... and goes on', wait(lambda: not on('tunes', 'a.paused') and 'Pause' in deck(), 4))
    ui("document.querySelector('.deck').dispatchEvent(new KeyboardEvent('keydown',{key:'Escape',bubbles:true}));1"); time.sleep(.5)
    check('Escape closes the card, and the keyboard is back where it was', deck() is None and ui("document.activeElement?.className") == 'helm-live-name', ui('document.activeElement?.className'))

    go('essay'); c = chip(); check('in another tab, what plays goes on being shown', c and c[1].startswith('Song 1'), c)
    ui("document.querySelector('.helm-live-name').click();1"); time.sleep(.5); d = deck(); check('... with the way to its tab', 'Show its tab' in d, d)
    check('the article is there as well', any(x.startswith('Reading, ') for x in d), d); r0 = [x for x in d if x.startswith('Reading')]
    on('essay', "scrollTo(0,document.body.scrollHeight);1"); time.sleep(.8); d = deck(); check('... and follows to its end', 'Read to the end' in d, d)
    light = ui("(()=>{const r=document.querySelector('.helm-read');return [r.classList.contains('on'),r.firstChild.getAttribute('stroke-dasharray')]})()"); check('... as a light around the Helm too', light[0] and float(light[1].split()[0]) > 90, light); shot('read')
    press('Show its tab'); check('one goes there', wait(lambda: ui('window.__uiState.tabs.find(t=>t.id===window.__uiState.activeTab).url').endswith('tunes.html'), 4)); on('tunes', 'a.pause()')
    ui("document.querySelector('.deck')&&document.querySelector('.helm-live-name').click();1"); go('film'); time.sleep(1)
    check('a silent banner is not what plays', 'A film' not in str(chip()), chip()); on('film', 'v.play().then(()=>1)'); c = wait(lambda: (lambda x: x if x and 'A film' in x[1] else None)(chip()), 5); check('the film is', c, chip())
    on('film', 'v.pause()'); go('b'); time.sleep(.5); ui("document.querySelector('.helm-live-name')?.click();1"); time.sleep(.4); d = deck(); check('a page that is no article says nothing of it', not any(x.startswith('Reading') for x in d or []), d); ui("document.querySelector('.deck')&&document.querySelector('.helm-live-name').click();1")

    go('call'); r = None; ui('1')
    ask = threading.Thread(target=lambda: results_call.append(on('call', 'call()'))); results_call = []; ask.start()
    wait(lambda: ui("[...document.querySelectorAll('.permission-card button')].some(b=>/^Allow/.test(b.textContent))"), 6); ui("[...document.querySelectorAll('.permission-card button')].find(b=>/^Allow/.test(b.textContent)).click();1"); ask.join(8)
    check('a call has both', results_call == [2], results_call); s = wait(sign, 5); check('the sign is there, in the middle at the top', s and s[0].startswith('Camera and microphone in use') and s[1] == 2 and abs(s[2] - s[4]) < 30 and s[3] < 20, s)
    c = chip(); check('... and in the Helm, before anything else, with Stop', c and c[0] == 'Stop the camera and microphone', c); shot('call')
    time.sleep(7); check('it stays when the Helm has gone', ui("document.getElementById('app').dataset.helm") == 'hidden' and sign(), ui("document.getElementById('app').dataset.helm"))
    if not WINDOWS:
        def seen():
            """No page window lies over it."""
            dpi = ui('devicePixelRatio'); return [host.covered(int(x * dpi), int(30 * dpi)) for x in (ui('innerWidth') / 2, 200)] == [False, True]
        check('... with the page cut out there, and only there', seen())
        on('call', 'document.documentElement.requestFullscreen().then(()=>1)'); time.sleep(2); check('... and in full screen', wait(seen, 4)); on('call', 'document.exitFullscreen().then(()=>1)'); time.sleep(1.5)
    go('b'); check('... and from another tab', sign(), sign())
    press('Stop', '.live-sign'); check('Stop ends both, and the page hears of it', wait(lambda: sorted(on('call', 'did')) == ['ended=audio', 'ended=video'], 4), on('call', 'did'))
    check('... the sign goes, and nothing was loaded again', wait(lambda: sign() is None, 5) and on('call', 'window.loads') == 1 and on('call', 't.value') == 'kept', sign())
    on('call', "call(s=>{const p=new RTCPeerConnection();window.r=new MediaRecorder(s);r.start();window.copies=s.clone()})"); wait(sign, 5); press('Stop', '.live-sign'); check('copies of it end as well', wait(lambda: sign() is None, 6), sign())
    on('call', "(()=>{const f=document.createElement('iframe');document.body.append(f);return 1})()")
    on('call', "Object.defineProperty(MediaStreamTrack.prototype,'stop',{value(){},configurable:true});call()"); wait(sign, 5); press('Stop', '.live-sign')
    w = wait(lambda: 'Load it again' in str(ui("document.querySelector('.live-sign')?.textContent")), 5); check('a page that holds on: it says what ends it', w, ui("document.querySelector('.live-sign')?.textContent")); shot('holds')
    if w: press('Load it again', '.live-sign'); check('... and that does', wait(lambda: sign() is None, 8), sign())

    go('french'); c = wait(lambda: (lambda x: x if x and 'French' in x[1] else None)(chip()), 6); check('a page in another language: translating is offered', c and c[0] == 'Translate the page', c); shot('french')
    on('french', 'scrollTo(0,document.body.scrollHeight*.7);1'); check('... until it is read as it is', wait(lambda: 'French' not in str(chip()), 4), chip())
    go('liar'); d = chip(); check('what a page makes up is plain text, nothing more', d and '<img' in d[1] and ui("document.querySelectorAll('.helm-live img').length") == 0, d)
    bridge({'type': 'close', 'view': ui('window.__uiState.activeTab')}); time.sleep(.8); check('a closed tab takes it along', '<img' not in str(chip()), chip())
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
passed = sum(1 for r in results if r[1])
print('\nSUMMARY', passed, '/', len(results))
sys.exit(0 if passed == len(results) else 1)
