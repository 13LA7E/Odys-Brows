"""A stand-in for the desktop's keyring (the freedesktop Secret Service), for the live checks only.

It keeps passwords in memory, serves the encrypted session the app's keyring library asks for, and
can act locked. It only ever runs on the private session bus of a live check, never on your own, so
no check can read or change your wallet. Needs python-gobject and openssl; installs nothing.

    python3 fake_secrets.py STATE_DIR

STATE_DIR/mode (read at each request) is one of:
    ok                  everything is unlocked
    locked-unlock N     locked; its password "dialog" is answered after N seconds
    locked-dismiss N    locked; the dialog is closed without unlocking after N seconds
STATE_DIR/computer names whose keyring this is just now (each has its own), for checks with several computers.
STATE_DIR/calls gets one line per request, so a check can tell whether the keyring was touched.
"""
import hashlib, hmac, os, secrets, subprocess, sys

from gi.repository import Gio, GLib

STATE = sys.argv[1]
ROOT = '/org/freedesktop/secrets'
COLLECTION = ROOT + '/collection/test'
ALGORITHM = 'dh-ietf1024-sha256-aes128-cbc-pkcs7'
# RFC 2409, 1024-bit MODP group 2 (the group the algorithm's name means).
PRIME = int(
    'FFFFFFFFFFFFFFFFC90FDAA22168C234C4C6628B80DC1CD129024E088A67CC74'
    '020BBEA63B139B22514A08798E3404DDEF9519B3CD3A431B302B0A6DF25F1437'
    '4FE1356D6D51C245E485B576625E7EC6F44C42E9A637ED6B0BFF5CB6F406B7ED'
    'EE386BFB5A899FA5AE9F24117C4B1FE649286651ECE65381FFFFFFFFFFFFFFFF', 16)

XML = '''<node>
 <interface name="org.freedesktop.Secret.Service">
  <method name="OpenSession"><arg type="s" direction="in"/><arg type="v" direction="in"/>
   <arg type="v" direction="out"/><arg type="o" direction="out"/></method>
  <method name="SearchItems"><arg type="a{ss}" direction="in"/><arg type="ao" direction="out"/>
   <arg type="ao" direction="out"/></method>
  <method name="Unlock"><arg type="ao" direction="in"/><arg type="ao" direction="out"/>
   <arg type="o" direction="out"/></method>
  <method name="ReadAlias"><arg type="s" direction="in"/><arg type="o" direction="out"/></method>
  <property name="Collections" type="ao" access="read"/>
 </interface>
 <interface name="org.freedesktop.Secret.Collection">
  <method name="SearchItems"><arg type="a{ss}" direction="in"/><arg type="ao" direction="out"/></method>
  <method name="CreateItem"><arg type="a{sv}" direction="in"/><arg type="(oayays)" direction="in"/>
   <arg type="b" direction="in"/><arg type="o" direction="out"/><arg type="o" direction="out"/></method>
  <property name="Items" type="ao" access="read"/>
  <property name="Label" type="s" access="read"/>
  <property name="Locked" type="b" access="read"/>
 </interface>
 <interface name="org.freedesktop.Secret.Item">
  <method name="Delete"><arg type="o" direction="out"/></method>
  <method name="GetSecret"><arg type="o" direction="in"/><arg type="(oayays)" direction="out"/></method>
  <method name="SetSecret"><arg type="(oayays)" direction="in"/></method>
  <property name="Locked" type="b" access="read"/>
  <property name="Attributes" type="a{ss}" access="read"/>
  <property name="Label" type="s" access="read"/>
 </interface>
 <interface name="org.freedesktop.Secret.Session"><method name="Close"/></interface>
 <interface name="org.freedesktop.Secret.Prompt">
  <method name="Prompt"><arg type="s" direction="in"/></method>
  <method name="Dismiss"/>
  <signal name="Completed"><arg type="b"/><arg type="v"/></signal>
 </interface>
</node>'''

IFACES = {i.name.rsplit('.', 1)[1]: i for i in Gio.DBusNodeInfo.new_for_xml(XML).interfaces}
items = {}          # path -> {'attrs', 'label', 'secret', 'type', 'reg'}
keys = {}           # session path -> AES key (a client keeps several sessions open)
unlocked = None     # which `mode` its "dialog" has been answered for
counter = 0


def mode():
    try:
        with open(os.path.join(STATE, 'mode')) as f:
            words = f.read().split()
    except FileNotFoundError:
        words = []
    return (words[0] if words else 'ok'), float(words[1]) if len(words) > 1 else 0.0


def locked():
    name, _ = mode()
    return name.startswith('locked') and unlocked != stamp()


def stamp():
    """Changes when the check writes a new mode, which locks the keyring again."""
    try:
        return os.stat(os.path.join(STATE, 'mode')).st_mtime_ns
    except FileNotFoundError:
        return 0


def aes(session, data, iv, decrypt=False):
    return subprocess.run(['openssl', 'enc', '-aes-128-cbc', '-K', keys[session].hex(), '-iv', iv.hex(),
                           *(['-d'] if decrypt else [])], input=data, capture_output=True,
                          check=True).stdout


def computer():
    try:
        with open(os.path.join(STATE, 'computer')) as f:
            return f.read()
    except FileNotFoundError:
        return ''


def matching(attrs):
    return [p for p, it in items.items() if it['computer'] == computer() and all(it['attrs'].get(k) == v for k, v in attrs.items())]


def register(connection, path, iface):
    return connection.register_object(path, IFACES[iface], on_call, on_get, None)


def prompt(connection, unlock):
    global counter
    counter += 1
    path = f'{ROOT}/prompt/{counter}'
    prompts[path] = unlock
    register(connection, path, 'Prompt')
    return path


prompts = {}


def complete(connection, path):
    global unlocked
    name, _ = mode()
    dismissed = name == 'locked-dismiss'
    if not dismissed:
        unlocked = stamp()
    result = GLib.Variant('ao', [] if dismissed else prompts[path])
    connection.emit_signal(None, path, 'org.freedesktop.Secret.Prompt', 'Completed',
                           GLib.Variant('(bv)', (dismissed, result)))
    return False


def secret_of(path, session):
    iv = secrets.token_bytes(16)
    return (session, list(iv), list(aes(session, items[path]['secret'], iv)), items[path]['type'])


def on_call(connection, sender, path, interface, method, parameters, invocation):
    global counter
    iface = interface.rsplit('.', 1)[1]
    args = parameters.unpack()
    with open(os.path.join(STATE, 'calls'), 'a') as f:
        f.write(f'{iface}.{method}\n')

    def reply(signature, *values):
        invocation.return_value(GLib.Variant(f'({signature})', values))

    if method == 'OpenSession':
        if args[0] != ALGORITHM:
            return invocation.return_dbus_error('org.freedesktop.DBus.Error.NotSupported', args[0])
        private = secrets.randbits(1023)
        shared = pow(int.from_bytes(bytes(args[1]), 'big'), private, PRIME).to_bytes(128, 'big')
        # HKDF-SHA256, no salt, no info, 16 bytes.
        prk = hmac.new(bytes(32), shared, hashlib.sha256).digest()
        counter += 1
        session = f'{ROOT}/session/{counter}'
        keys[session] = hmac.new(prk, b'\x01', hashlib.sha256).digest()[:16]
        register(connection, session, 'Session')
        public = pow(2, private, PRIME).to_bytes(128, 'big')
        reply('vo', GLib.Variant('ay', public), session)
    elif iface == 'Service' and method == 'SearchItems':
        found = matching(args[0])
        reply('aoao', [] if locked() else found, found if locked() else [])
    elif method == 'Unlock':
        if locked():
            reply('aoo', [], prompt(connection, list(args[0])))
        else:
            reply('aoo', list(args[0]), '/')
    elif method == 'ReadAlias':
        reply('o', COLLECTION)
    elif iface == 'Collection' and method == 'SearchItems':
        reply('ao', matching(args[0]))
    elif method == 'CreateItem':
        properties, (session, iv, value, content_type), replace = args
        if locked():
            return invocation.return_dbus_error('org.freedesktop.Secret.Error.IsLocked', 'locked')
        attrs = properties['org.freedesktop.Secret.Item.Attributes']
        same = [p for p, it in items.items() if it['attrs'] == attrs and it['computer'] == computer()]
        if replace and same:
            item = same[0]
        else:
            counter += 1
            item = f'{COLLECTION}/{counter}'
            items[item] = {'attrs': attrs, 'computer': computer(), 'reg': register(connection, item, 'Item')}
        items[item].update(label=properties['org.freedesktop.Secret.Item.Label'],
                           secret=aes(session, bytes(value), bytes(iv), decrypt=True), type=content_type)
        reply('oo', item, '/')
    elif method in ('GetSecret', 'SetSecret', 'Delete'):
        if locked():
            return invocation.return_dbus_error('org.freedesktop.Secret.Error.IsLocked', 'locked')
        if method == 'GetSecret':
            reply('(oayays)', secret_of(path, args[0]))
        elif method == 'SetSecret':
            session, iv, value, content_type = args[0]
            items[path].update(secret=aes(session, bytes(value), bytes(iv), decrypt=True),
                               type=content_type)
            invocation.return_value(None)
        else:
            connection.unregister_object(items.pop(path)['reg'])
            reply('o', '/')
    elif method == 'Prompt':
        invocation.return_value(None)
        GLib.timeout_add(int(mode()[1] * 1000) + 50, complete, connection, path)
    else:
        invocation.return_value(None)


def on_get(connection, sender, path, interface, name):
    if name == 'Collections':
        return GLib.Variant('ao', [COLLECTION])
    if name == 'Items':
        return GLib.Variant('ao', list(items))
    if name == 'Locked':
        return GLib.Variant('b', locked())
    if name == 'Attributes':
        return GLib.Variant('a{ss}', items[path]['attrs'])
    if name == 'Label':
        return GLib.Variant('s', items[path]['label'] if path in items else 'test')


def on_bus(connection, name):
    register(connection, ROOT, 'Service')
    register(connection, COLLECTION, 'Collection')


def on_name(connection, name):
    print('ready', flush=True)


Gio.bus_own_name(Gio.BusType.SESSION, 'org.freedesktop.secrets', Gio.BusNameOwnerFlags.NONE,
                 on_bus, on_name, lambda *_: sys.exit('could not own org.freedesktop.secrets'))
GLib.MainLoop().run()
