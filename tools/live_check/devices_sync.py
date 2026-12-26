"""M-03c: bookmarks and history between the browser and a phone, played by this script. Changes go both ways, a deletion
travels without the address, many deletions are asked about, and what is switched off or to be forgotten is not told."""
import base64, hashlib, json, os, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from devices_phone import *

BASE = 'http://127.0.0.1:%d' % SRV
card = lambda: ui("document.querySelector('.permission-card')?.textContent||''")
ms = lambda: int(time.time() * 1000)
idof = lambda u: base64.urlsafe_b64encode(hashlib.sha256(u.encode()).digest()[:16]).rstrip(b'=').decode()
marks = lambda: (bridge({'type': 'query-bookmarks'}), time.sleep(0.4), {b['url']: (b['title'], b['folder']) for b in V('window.__uiState.bookmarks||[]')})[2]
visits = lambda: (bridge({'type': 'query-history'}), time.sleep(0.4), [v for g in V('window.__uiState.history||[]') for v in g['visits']])[2]


class Phone:
    """What the phone keeps: how far it has read, and its own changes."""
    def __init__(self):
        self.have, self.new, self.top, self.epoch = {}, {'marks': [], 'visits': []}, {'marks': 0, 'visits': 0}, 'phone-epoch'
        self.told = {'marks': 0, 'visits': 0}

    def round(self, s, *kinds, now=None):
        m = {'do': 'sync', 'now': now or ms()}
        for k in kinds or ('marks', 'visits'):
            items = self.new[k]
            m[k] = {'epoch': self.epoch, 'have': self.have.get(k, ['', 0]), 'from': self.told[k], 'upto': self.told[k] + len(items), 'items': items}
        write(s, m); a = read(s); got = {}
        for k in kinds or ('marks', 'visits'):
            p = a.get(k)
            if not p: got[k] = None; continue
            got[k] = p['items']; self.have[k] = [p['epoch'], p['upto']]
            if p['have'] == [self.epoch, self.told[k] + len(self.new[k])]: self.told[k] = p['have'][1]; self.new[k] = []
        return a, got


def press(label):
    ui("[...document.querySelectorAll('.permission-card button')].find(b=>b.textContent==='%s').click();1" % label); time.sleep(0.8)


phone, me = person('phone'), Phone()
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(1.5)
    bridge({'type': 'open', 'url': BASE + '/b.html'}); wait(lambda: page_ws('b.html'), 10); time.sleep(1)
    bridge({'type': 'add-bookmarks', 'items': [{'url': 'https://%d.example/' % n, 'title': 'Old %d' % n, 'folder': 'Old'} for n in range(40)]}); time.sleep(.5)
    page()
    _, mark, secret, _, _ = scan()
    s, _ = call(phone, {'hello': 1, 'name': 'Phone', 'kind': 'phone', 'secret': secret}, mark)
    wait(lambda: devices()['asked'], 5, 0.2); button('Add'); check('paired', read(s).get('ok')); time.sleep(1)

    a, got = me.round(s)
    check('the phone gets the bookmarks', len(got['marks'] or []) == 40 and got['marks'][0]['folder'] == 'Old', a.get('marks') and len(got['marks']))
    check('and the visits, of web pages only', [v['url'] for v in got['visits'] or []] == [BASE + '/b.html'], got['visits'])
    check('told once', me.round(s)[1] == {'marks': [], 'visits': []})

    now = ms()
    me.new['marks'] = [{'changed': now, 'added': now, 'url': 'https://phone.example/a', 'title': 'From the <b>phone</b>', 'folder': 'Trips'},
                       {'changed': now, 'added': now, 'url': 'javascript:alert(1)', 'title': 'x', 'folder': ''},
                       {'changed': now + 60000, 'added': 1, 'url': 'https://3.example/', 'title': 'New name', 'folder': 'Old'},
                       {'changed': 5, 'added': 1, 'url': 'https://4.example/', 'title': 'Older change', 'folder': 'Old'},
                       {'changed': now, 'id': idof('https://5.example/'), 'gone': True}]
    me.new['visits'] = [{'id': 'aa%d' % n, 'changed': now, 'time': now - n * 1000, 'url': 'https://phone.example/v%d' % n, 'title': 'Visit %d' % n} for n in range(3)] + \
                       [{'id': 'bb', 'changed': now, 'time': now, 'url': 'file:///etc/passwd', 'title': 'x'}]
    a, got = me.round(s); time.sleep(1); m = marks()
    check('bookmarks from the phone are here, web addresses only', m.get('https://phone.example/a') == ('From the <b>phone</b>', 'Trips') and not any(u.startswith('java') for u in m), len(m))
    check('the later change wins, an older one does not', m['https://3.example/'][0] == 'New name' and m['https://4.example/'][0] == 'Old 4')
    check('deleted there: gone here', 'https://5.example/' not in m and len(m) == 40, len(m))
    v = visits()
    check('its visits are in the history', {'Visit 0', 'Visit 1', 'Visit 2'} <= {x['title'] for x in v} and not any(x['url'].startswith('file') for x in v), [x['url'] for x in v])
    check('nothing comes back to where it came from', me.round(s)[1] == {'marks': [], 'visits': []})

    # Here: a new bookmark, a changed one, a deleted one, a forgotten visit.
    key = lambda u: next(b['key'] for b in V('window.__uiState.bookmarks') if b['url'] == u)
    bridge({'type': 'edit-bookmark', 'key': key('https://3.example/'), 'title': 'Newer name', 'folder': ''}); bridge({'type': 'remove-bookmark', 'key': key('https://phone.example/a')})
    bridge({'type': 'forget-visit', 'id': next(x['id'] for x in v if x['title'] == 'Visit 1')}); time.sleep(.6)
    a, got = me.round(s); by = {x.get('url', x.get('id')): x for x in got['marks']}
    check('a change made here is later than the one it replaces, though that clock was ahead', by['https://3.example/']['title'] == 'Newer name' and by['https://3.example/']['changed'] == now + 60001, by.get('https://3.example/'))
    check('a deletion is told without the address', by[idof('https://phone.example/a')].get('gone') and 'phone.example' not in json.dumps(a), got['marks'])
    check('so is a forgotten visit', len(got['visits']) == 1 and got['visits'][0]['id'] == 'aa1' and got['visits'][0].get('gone'), got['visits'])
    disk = open(wait(lambda: next((os.path.join(d, 'device-bookmarks.json') for d, _, f in os.walk(prof) if 'device-bookmarks.json' in f), None), 3)).read()
    if os.name != 'nt': check('the profile is for this user only', os.stat(os.path.join(prof, 'Constellations')).st_mode & 0o077 == 0)
    check('nor is the address kept on disk', 'phone.example' not in disk)

    # Many deletions at once.
    me.new['marks'] = [{'changed': ms(), 'id': idof('https://%d.example/' % n), 'gone': True} for n in range(10, 35)]
    me.round(s); wait(card, 5, 0.2)
    check('many deletions: asked first, nothing is gone', '25 bookmarks were deleted on Phone' in card() and len(marks()) == 39, card())
    shot('sync-many'); press('Keep them everywhere'); a, got = me.round(s); a2, got2 = me.round(s)
    back = [x for x in got['marks'] + got2['marks'] if not x.get('gone')]
    check('kept: the phone gets them back', len(back) == 25 and len(marks()) == 39 and not card() and me.new['marks'] == [], len(back))
    me.new['marks'] = [{'changed': ms() + 5000, 'id': idof('https://%d.example/' % n), 'gone': True} for n in range(10, 35)]
    me.round(s); wait(card, 5, 0.2); press('Delete them'); me.round(s); time.sleep(.8)
    check('or deleted here too', len(marks()) == 14 and not card(), len(marks()))
    ui("[...document.querySelectorAll('.settings-nav button')].find(b=>b.textContent==='Devices').click();1"); time.sleep(.4); shot('sync-page')

    far = me.round(s, now=ms() - 3 * 86400000)[0]
    check('clocks days apart: nothing is synced, and the page says why', far == {'no': 'clock'} and wait(lambda: 'more than a day apart' in text(), 4, .2))
    me.round(s); check('right again: the words are gone', wait(lambda: 'more than a day apart' not in text(), 4, .2))

    # Sites to be forgotten.
    bridge({'type': 'open', 'url': BASE + '/c.html'}); wait(lambda: page_ws('c.html'), 10); time.sleep(1)
    view = ui('window.__uiState.activeTab'); ui("window.odysseyBridge(JSON.stringify({type:'forget-on-close',view:%d,on:true}));1" % view); time.sleep(1.5)
    now = ms(); me.new['visits'] = [{'id': 'cc1', 'changed': now, 'time': now, 'url': BASE + '/x', 'title': 'Forgotten site'}]
    a, got = me.round(s); check('a site to be forgotten: neither told nor taken', all(x.get('gone') for x in got['visits']) and not any('127.0.0.1' in x['url'] for x in visits()), got['visits'])
finally:
    kill(p)

p = launch([], prof)
try:
    page(); s, _ = call(phone, {'hello': 1}, mark); a, got = me.round(s)
    check('after a restart only what is new is told', got['marks'] == [], got)
    names = ["Bookmarks", "History"]
    for n in names:
        ui("[...document.querySelectorAll('.settings-content [role=switch]')][%d].click();1" % (1 + names.index(n))); time.sleep(.8)
    check('switched off: nothing is told', me.round(s)[1] == {'marks': None, 'visits': None})
    for n in names:
        ui("[...document.querySelectorAll('.settings-content [role=switch]')][%d].click();1" % (1 + names.index(n))); time.sleep(.8)
    # Cleared on closing: it is not shared, and clearing it is no deletion that others hear of.
    save = lambda on: (ui("window.odysseyBridge(JSON.stringify({type:'save-settings',settings:{...window.__uiState.settings,clearHistoryOnExit:%s}}));1" % on), time.sleep(.8))
    n = len(visits()); save('true'); check('cleared on closing: not shared', me.round(s)[1]['visits'] is None)
    for v in visits(): bridge({'type': 'forget-visit', 'id': v['id']})
    time.sleep(.5); save('false'); a, got = me.round(s); a, got = me.round(s)
    check('shared again: what was cleared here is no news', n >= 2 and got['visits'] == [], (n, got['visits']))
    button('Remove'); button('Remove'); wait(lambda: not devices()['items'], 5, .2); time.sleep(.5)
    left = [f for _, _, fs in os.walk(prof) for f in fs]
    check('no device left: what was noted for them is gone, the bookmarks stay', 'device-bookmarks.json' not in left and len(marks()) == 14)
finally:
    kill(p)
finish()
