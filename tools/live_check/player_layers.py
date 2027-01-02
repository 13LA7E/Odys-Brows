"""The player on the Downloads page and what opens beside it (F5): whatever comes to the front gets
pointer and keys at once, and the player is there again afterwards, where it was."""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
here = os.path.dirname(os.path.abspath(__file__)); prof = tempfile.mkdtemp(prefix='cons-prof-'); away = tempfile.mkdtemp(prefix='cons-away-')
os.environ['CONSTELLATIONS_TEST_FILES'] = chosen = os.path.join(prof, 'chosen.txt')
f = os.path.join(away, 'film.webm'); open(f, 'wb').write(open(os.path.join(here, 'film.webm'), 'rb').read()); open(chosen, 'w').write(f)
film = lambda js: V("(()=>{const v=document.querySelector('.media-player video'); return v ? (%s) : null})()" % js)
front = lambda: V("!!document.querySelector('.media-player')?.open")
answers = lambda css: V("(()=>{const e=document.querySelector(%s); if(!e) return 'not there'; const r=e.getBoundingClientRect(), h=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2); return e.contains(h)||h?.className||h?.localName})()" % json.dumps(css))
def keys(combo): host.focus(); host.press(combo); time.sleep(.7)
def button(words, root='.downloads-page'): return ev(ui_ws(), "(()=>{const b=[...document.querySelectorAll(%s)].find(b=>b.textContent.trim()===%s||b.title===%s||b.getAttribute('aria-label')===%s); if(!b) return false; b.click(); return true})()" % (json.dumps(root + ' button'), *[json.dumps(words)] * 3), gesture=True)
def page(name): bridge({'type': 'open', 'url': 'constellations://' + name}); wait(lambda: V('window.__uiState.pageName') == name, 8, .1); time.sleep(.6)
def play(): button('Play', '.downloads-row'); wait(lambda: film('v.currentTime>0.3'), 10, .1); film('v.currentTime=10,1'); wait(lambda: film('!v.seeking && v.currentTime>=10'), 8, .1)

p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    page('downloads'); button('Add files'); wait(lambda: ui("!!document.querySelector('.downloads-row')"), 10); time.sleep(.5)
    play(); check('the player is in front', front() and answers('.rail') != True, answers('.rail'))
    # What arrived, for a failure on a computer that can't be looked at.
    ui("(()=>{window.__seen=[];for(const t of ['keydown','focus','blur'])window.addEventListener(t,e=>{if(e.target===window||t==='keydown')__seen.push([Math.round(performance.now()),t,e.key||'',e.ctrlKey||false,e.target.localName||'window'])},true);const to=window.odysseyBridge;window.odysseyBridge=m=>{if(/run-command|focus/.test(m))__seen.push([Math.round(performance.now()),'sent',m]);return to(m)};return 1})()")
    host.focus(); time.sleep(.5); print('before the keys:', V('[document.hasFocus(), document.activeElement?.localName, performance.now()]'), flush=True)
    for combo, what, css in (('ctrl+l', 'the address', '.helm-input'), ('ctrl+f', 'the search in the page', '.find-bar input'), ('ctrl+j', 'a question to the assistant', '.helm')):
        at = film('v.currentTime'); keys(combo); wait(lambda: not front(), 6, .1); time.sleep(.3); has = V("document.activeElement?.className + ' ' + document.activeElement?.localName")
        check('%s over the player answers and has the keyboard' % what, not front() and answers(css) is True and ('input' in has or 'textarea' in has), (front(), answers(css), has))
        if front():
            print('seen:', V('__seen'), V('document.hasFocus()'), flush=True); host.press(combo); time.sleep(2); print('a second time:', front(), V('__seen.slice(-6)'), flush=True)
        host.press('space'); wait(lambda: film('v.currentTime') > at + .5, 4, .1); now = film('[v.paused, v.currentTime]')
        check('... and the film goes on, its keys are not heard', now and now[0] is False and now[1] > at, (at, now))
        if combo == 'ctrl+f' or combo == 'ctrl+j': keys(combo)
        else: keys('Escape')
        wait(front, 4, .1); check('... and the player is back', front() and film('!v.paused') is True and V("document.activeElement?.localName") == 'video', (front(), film('[v.paused,v.currentTime]'), V("document.activeElement?.localName"), V("window.__uiState.helm?.kind")))
    ui("window.__uiState.prompts=[{kind:'run-file',request:0,name:'thing.sh',folder:'x'}]; 1"); bridge({'type': 'query-downloads'}); wait(lambda: ui("!!document.querySelector('.permission-card')"), 5, .1); time.sleep(.3)
    check('a question is in front of it and can be answered', not front() and answers('.permission-card') is True, answers('.permission-card'))
    ui("window.__uiState.prompts=[]; 1"); bridge({'type': 'query-downloads'}); wait(front, 5, .1); check('... and then the player is back', front())
    # Another page: it stops, and comes back with the page.
    film('v.playbackRate=1.5,v.currentTime=20,1'); time.sleep(.6); at = film('v.currentTime')
    for name in ('history', 'settings', 'bookmarks', 'chat'):
        page(name); there = [answers('.rail'), answers('.helm')]
        check('%s: nothing of the player is left over it' % name, not V("!!document.querySelector('.media-player')") and there == [True, True], there)
    page('downloads'); wait(front, 5, .1); wait(lambda: film('v.readyState>=2 && !v.seeking'), 5, .1); now = film('[v.paused, v.currentTime, v.playbackRate]')
    check('back on Downloads it is there again, at the same point and speed', front() and now[0] and abs(now[1] - at) < .5 and now[2] == 1.5, (at, now))
    host.focus(); host.press('space'); time.sleep(.8); check('... and its keys work', film('!v.paused') is True, film('[v.paused,v.currentTime]'))
    # Another tab and back again.
    tab = V('window.__uiState.activeTab'); keys('ctrl+t'); check('a new tab is free of it', not V("!!document.querySelector('.media-player')") and answers('.rail') is True, answers('.rail'))
    bridge({'type': 'show', 'view': tab}); wait(front, 5, .1); check('... and its own tab has it', front())
    keys('Escape'); time.sleep(.4); check('Escape closes it for good', not V("!!document.querySelector('.media-player')"))
    # With the player shut, every button of the page answers.
    dead = V("""(()=>{const out=[]; for(const b of document.querySelectorAll('.downloads-page button, .downloads-page input')){ b.scrollIntoView({block:'center'}); const r=b.getBoundingClientRect(); if(!r.width) continue; const h=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2); if(!b.contains(h)) out.push([b.textContent||b.placeholder||b.className,h?.className])} return out})()""")
    check('every button of Downloads is free', dead == [] and V("document.querySelectorAll('.downloads-page button').length") > 4, (dead, V("document.querySelectorAll('.downloads-page button').length")))
    page('history'); page('downloads'); check('what was closed does not come back', not V("!!document.querySelector('.media-player')"))
finally:
    kill(p); shutil.rmtree(away, ignore_errors=True)
print('\nSUMMARY', sum(1 for r in results if r[1]), '/', len(results))
sys.exit(0 if all(r[1] for r in results) else 1)
