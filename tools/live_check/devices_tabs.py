"""M-03b: open tabs between the browser and a phone, played by this script. Each sees the other's tabs, a tab goes both
ways and waits while the other is away, and private tabs and sites that are to be forgotten are never told."""
import json, os, shutil, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from devices_phone import *

BASE = 'http://127.0.0.1:%d' % SRV
urls = lambda a: [t['url'] for t in a.get('tabs', [])]
card = lambda: ui("document.querySelector('.permission-card')?.textContent||''")
trail = lambda: V('window.__uiState.tabs.map(t=>t.url)')


def ask(s, **m):
    write(s, {'do': 'tabs', **m}); return read(s)


def press(label):
    ui("[...document.querySelectorAll('.permission-card button')].find(b=>b.textContent==='%s').click();1" % label); time.sleep(0.8)


phone = person('phone')
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(1.5)
    bridge({'type': 'open', 'url': BASE + '/b.html'}); time.sleep(1.5); page()
    _, mark, secret, _, _ = scan()
    s, _ = call(phone, {'hello': 1, 'name': 'Phone', 'kind': 'phone', 'secret': secret}, mark)
    wait(lambda: devices()['asked'], 5, 0.2); button('Add'); check('paired', read(s).get('ok'))

    a = wait(lambda: (lambda a: a if BASE + '/b.html' in urls(a) else None)(ask(s)), 8, 0.5) or {}
    check('the phone sees the open page, and nothing but web pages', a and all(u.startswith('http') for u in urls(a)), urls(a))
    check('told once until it changes', 'tabs' not in ask(s, have=a.get('v')))
    r = ask(s, tabs=[{'title': 'On the <b>phone</b>', 'url': 'https://phone.example/a'}, {'title': 'x', 'url': 'javascript:alert(1)'}],
            others=[{'name': 'Other PC', 'at': int(time.time()) - 7200, 'tabs': [{'title': 'There', 'url': 'https://pc.example/'}]}])
    t = wait(lambda: '1 open tab on Phone' in text() and text(), 5, 0.2) or text()
    check("the phone's tabs are listed, and those of a computer it knows", '1 open tab on Phone, just now' in t and '1 open tab on Other PC, 2 h ago' in t, t[-200:])
    ui("[...document.querySelectorAll('.device-tabs button')][0].click();1"); time.sleep(0.3)
    check('unfolded: name and site, as text', 'On the <b>phone</b>phone.example' in text() and not ui("document.querySelectorAll('.device-tabs b').length"))
    shot('tabs-listed')

    # From the phone to here.
    one = {'id': 'abc-1', 'at': int(time.time()), 'title': 'Sent page', 'url': BASE + '/c.html'}
    check('a sent tab has arrived', ask(s, send=[one])['got'] == ['abc-1'] and wait(lambda: 'Sent page' in card(), 5, 0.2), card())
    check('nothing opened by itself', BASE + '/c.html' not in trail())
    shot('tabs-arrived')
    check('sent twice, it comes once', ask(s, send=[one])['got'] == ['abc-1'] and card().count('Sent page') == 1 and len(devices()['arrived']) == 1)
    before = ui('window.__uiState.activeTab'); press('Keep in the trail')
    check('kept: in the trail, not in front', BASE + '/c.html' in trail() and ui('window.__uiState.activeTab') == before and not card(), trail())
    ask(s, send=[{**one, 'id': 'abc-2', 'url': BASE + '/b.html?again'}, {'id': 'abc-3', 'url': 'file:///etc/passwd'}]); wait(lambda: card(), 5, 0.2); press('Open now')
    check('opened: in front; a file on this computer is no tab', wait(lambda: ui('window.__uiState.tabs.find(t=>t.id===window.__uiState.activeTab).url') == BASE + '/b.html?again', 5, 0.2) and not card())

    # From here to the phone, which is away.
    s.close()
    view = ui('window.__uiState.activeTab')
    ui("(()=>{const i=window.__uiState.tabs.findIndex(t=>t.id===%d);document.querySelectorAll('.rail-tab-btn')[i].dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,cancelable:true}));return 1})()" % view); time.sleep(0.8)
    check('the tab menu offers the phone', 'Send to Phone' in ui("document.querySelector('.tab-menu')?.textContent||''"), ui("document.querySelector('.tab-menu')?.textContent||''"))
    check('all of the menu is in the window', ui("document.querySelector('.tab-menu').getBoundingClientRect().bottom <= innerHeight"))
    shot('tabs-menu')
    bridge({'type': 'send-tab', 'view': view, 'device': devices()['items'][0]['id']}); bridge({'type': 'send-tab', 'view': view, 'device': 'nobody'})
    check('it waits for the phone', wait(lambda: devices()['items'][0]['waiting'] == 1, 5, 0.2))
    ui("window.odysseyBridge(JSON.stringify({type:'forget-on-close',view:%d,on:true}));1" % view); time.sleep(2)
finally:
    kill(p)

p = launch([], prof)
try:
    page()
    s, _ = call(phone, {'hello': 1}, mark); a = ask(s)
    check('after a restart of the browser the tab arrives', [x['url'] for x in a['send']] == [BASE + '/b.html?again'], a['send'])
    check('until the phone has it, it is told again', ask(s)['send'] == a['send'] and ask(s, got=[a['send'][0]['id']])['send'] == [])
    check('a site that is to be forgotten is not told', not any('127.0.0.1' in u for u in urls(a)), urls(a))
    ui("[...document.querySelectorAll('.settings-content [role=switch]')][0].click();1"); time.sleep(1.2)
    check('switched off: nothing is told, and what was known is gone', ask(s) == {'no': 'off'} and not devices()['items'][0]['tabs'])
finally:
    kill(p)

p = launch(['--private'], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(2)
    check('a private window does not listen at all', refused(phone, {'hello': 1}))
finally:
    kill(p)
finish()
