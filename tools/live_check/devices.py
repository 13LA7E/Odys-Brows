"""M-03a: Settings > Devices. A phone, played by this script, scans the code, is let in or not, comes back after a
restart and is shut out once it is removed. A stranger gets nothing."""
import json, os, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from devices_phone import *

phone, stranger = person('phone'), person('stranger')
prof = tempfile.mkdtemp(prefix='cons-prof-')
p = launch([], prof)
try:
    page()
    check('nothing listens before there is a device', refused(phone, {'hello': 1}))
    shot('devices-empty')
    _, mark, secret, port, at = scan()
    check('a code with an address is on the screen', int(port) == PORT and at and len(devices()['code']) >= 21, at.count('.') // 3)
    shot('devices-code')
    check('a wrong secret is refused', call(stranger, {'hello': 1, 'name': 'x', 'secret': 'AAAA'}, mark)[1] == {'no': 'code'})
    s, a = call(phone, {'hello': 1, 'name': 'Pocket <b>phone</b>', 'kind': 'phone', 'secret': secret}, mark)
    check('the computer asks first', a == {'wait': True} and wait(lambda: devices()['asked'], 5, 0.2) and 'Add “Pocket <b>phone</b>”?' in text() and not devices()['items'], text()[:200])
    check('the code is gone', not devices()['code'])
    shot('devices-asked')
    button('Add'); a = read(s)
    check('let in', a.get('ok') and wait(lambda: len(devices()['items']) == 1, 5, 0.2) and a['find'], a.get('name'))
    shot('devices-paired')
    write(s, {'do': 'ping'}); check('it talks', read(s) == {'ok': True})
    check('a stranger is refused', refused(stranger, {'hello': 1}))
    kept = [os.path.join(d, 'devices.json') for d, _, fs in os.walk(prof) if 'devices.json' in fs]
    check('one list on disk, for you alone, without the secret', len(kept) == 1 and secret not in open(kept[0]).read() and (WINDOWS or os.stat(kept[0]).st_mode & 0o77 == 0), kept)
    _, mark2, secret2, _, _ = scan()
    s2, _ = call(stranger, {'hello': 1, 'name': 'Other', 'secret': secret2}, mark)
    wait(lambda: devices()['asked'], 5, 0.2); button('No')
    check('a no keeps it out', read(s2) == {'no': 'refused'} and len(devices()['items']) == 1 and mark2 == mark)
finally:
    kill(p)

p = launch([], prof)
try:
    page()
    check('after a restart it still knows the phone, and is the same computer', wait(lambda: len(devices()['items']) == 1, 10, 0.3) and call(phone, {'hello': 1}, mark)[1].get('ok'))
    button('Remove'); button('Remove')
    check('removed, it is shut out', wait(lambda: not devices()['items'], 5, 0.2) and refused(phone, {'hello': 1}))
finally:
    kill(p)
finish()
