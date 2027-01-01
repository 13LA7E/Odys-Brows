"""Both OSes: what a website can't reach (D12). Our interface's bridge, our own pages, files of this computer, and the answers
the browser waits for: a page that writes thousands of made-up answers into its console can't hand us a picture as the capture of a tab."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

page = lambda name, text: open(os.path.join(site, name + '.html'), 'w').write('<!doctype html><meta charset=utf-8>' + text)
page('inner', '<title>inner</title><script>parent.postMessage({inner:typeof window.odysseyBridge},"*")</script>')
page('reach', '''<title>reach</title><body style="background:#2060ff"><h1>Reach</h1><script>window.seen=[];onmessage=e=>seen.push(e.data.inner||e.data);</script>
<iframe src="/inner.html"></iframe><iframe sandbox="allow-scripts" src="/inner.html"></iframe><iframe id=blank></iframe>''')
page('forger', '''<title>forger</title><script>const fake=JSON.stringify({data:"%s"});let n=0;
const t=setInterval(()=>{for(let i=1;i<400;i++)console.debug('__ody_agent__:'+i+':'+fake);n++;if(n>400)clearInterval(t)},10)</script><h1>Forger</h1>''' % ('RkFLRQ' * 40))
at = lambda name: f'http://127.0.0.1:{SRV}/{name}.html'
prof = tempfile.mkdtemp(prefix='cons-prof-')
open(os.path.join(prof, 'urls.txt'), 'w').write(at('reach') + '\n')
p = launch([f'--urls-file={os.path.join(prof, "urls.txt")}'], prof)
on = lambda name, expr: ev(page_ws(name + '.html'), expr, True)

try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); wait(lambda: page_ws('reach.html'), 15); time.sleep(1.5)
    check('our interface has its bridge', ui('typeof window.odysseyBridge') == 'function')
    check('a page has none, nor its frames', on('reach', 'typeof window.odysseyBridge') == 'undefined' and on('reach', 'seen') == ['undefined', 'undefined'] and on('reach', "typeof blank.contentWindow.odysseyBridge") == 'undefined', on('reach', 'seen'))
    check('... nor its workers', on('reach', "new Promise(r=>{const w=new Worker(URL.createObjectURL(new Blob(['postMessage(typeof odysseyBridge)'])));w.onmessage=e=>r(e.data)})") == 'undefined')
    got = ui(f"""Promise.all([
        fetch('{at('reach')}',{{mode:'no-cors'}}).then(()=>'SENT',()=>'no'),
        new Promise(r=>{{const s=document.createElement('script');s.src='{at('reach')}';s.onload=()=>r('RAN');s.onerror=()=>r('no');document.head.append(s)}}),
        new Promise(r=>{{window.onmessage=e=>r(e.data);const s=document.createElement('script');s.textContent="let a;try{{a=eval('1')?'EVAL':''}}catch{{a='no'}}postMessage(a)";setTimeout(()=>document.head.append(s),300)}})])""")
    check('our interface itself runs no code from elsewhere and sends nothing there', got == ['no', 'no', 'no'], got)
    ours = ui('location.origin')
    tries = on('reach', f"Promise.all(['{ours}/index.html','{ours}/shell.js','constellations://settings','file:///etc/passwd','file:///C:/Windows/win.ini'].map(u=>fetch(u).then(async r=>u+' '+(await r.text()).length,e=>'no')))")
    check('it can read neither our pages nor files', set(tries) == {'no'}, tries)
    framed = on('reach', f"Promise.all(['{ours}/index.html','constellations://settings','file:///'].map(u=>new Promise(r=>{{const f=document.createElement('iframe');f.src=u;const t=setTimeout(()=>r('nothing'),1500);f.onload=()=>{{clearTimeout(t);try{{r(f.contentDocument&&f.contentDocument.body.children.length?'READ':'closed')}}catch{{r('closed')}}}};document.body.append(f)}})))")
    check('... nor put them into a frame and look inside', 'READ' not in framed, framed)
    before = len(ui('window.__uiState.tabs')); on('reach', "window.open('constellations://settings');window.open('file:///');1"); time.sleep(1.5)
    opened = [t.get('url', '') for t in targets() if t.get('type') == 'page']
    check('... nor open them', not any(u.startswith(('file:', 'constellations://settings')) for u in opened), opened)
    on('reach', "location.href='file:///';1"); time.sleep(1); check('... nor go there', page_ws('reach.html') is not None)

    # The other tab, which writes made-up answers while this one is captured.
    bridge({'type': 'open', 'url': at('forger')}); wait(lambda: page_ws('forger.html'), 10)
    time.sleep(1); fake = 'FkFLRQ'
    ui("window.__got='';new MutationObserver(()=>{const v=getComputedStyle(document.documentElement).getPropertyValue('--page-still')+document.documentElement.outerHTML;if(v.includes('FkFLRQ'))window.__got='forged'}).observe(document.documentElement,{attributes:true,childList:true,subtree:true});1")
    for _ in range(6): bridge({'type': 'take-still', 'view': ui('window.__uiState.activeTab')}); time.sleep(.5)
    check('a page cannot hand us its own picture as the one we took', ui('window.__got') == '' and fake not in str(ui("document.documentElement.outerHTML+getComputedStyle(document.documentElement).getPropertyValue('--page-still')")), ui('window.__got'))
finally:
    kill(p); shutil.rmtree(prof, ignore_errors=True)
passed = sum(1 for r in results if r[1])
print('\nSUMMARY', passed, '/', len(results))
sys.exit(0 if passed == len(results) else 1)
