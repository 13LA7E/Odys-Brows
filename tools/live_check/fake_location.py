"""Stand-ins for the parts of a Linux desktop that know where the computer is, for the live checks only:
NetworkManager (a list of made-up Wi-Fi networks) and the location portal (a made-up place). They only
run on private buses, so no check can read the real networks or the real place. Needs python-gobject.

    python3 fake_location.py STATE_DIR      (DBUS_SYSTEM_BUS_ADDRESS and DBUS_SESSION_BUS_ADDRESS: private ones)

STATE_DIR/place (JSON: Latitude, Longitude, Accuracy) is another place from then on. STATE_DIR/mood:
`silent` (never answers), `refuse`, `slow` (5 s), `lost` (begins, but finds no place) or `crash` (ends when asked).

STATE_DIR/calls gets one line for each time somebody asks. STATE_DIR/round (a number) names other
networks: Chromium keeps the answer for a list it has seen.
"""
import json, os, sys

from gi.repository import Gio, GLib

STATE = sys.argv[1]
# Locally administered addresses: no real device has them.
NETWORKS = {f'/org/freedesktop/NetworkManager/AccessPoint/{n}': (n, 90 - n * 7, 2412 + 25 * n) for n in range(1, 6)}
PLACE = {'Latitude': 10.5, 'Longitude': 20.25, 'Accuracy': 37.0}   # made up
NM, PORTAL = 'org.freedesktop.NetworkManager', 'org.freedesktop.portal.Desktop'
DEVICE = '/org/freedesktop/NetworkManager/Devices/1'

XML = '''<node>
 <interface name="org.freedesktop.NetworkManager"><method name="GetDevices"><arg type="ao" direction="out"/></method></interface>
 <interface name="org.freedesktop.NetworkManager.Device"><property name="DeviceType" type="u" access="read"/></interface>
 <interface name="org.freedesktop.NetworkManager.Device.Wireless"><method name="GetAccessPoints"><arg type="ao" direction="out"/></method></interface>
 <interface name="org.freedesktop.NetworkManager.AccessPoint"><property name="HwAddress" type="s" access="read"/>
  <property name="Strength" type="y" access="read"/><property name="Frequency" type="u" access="read"/></interface>
 <interface name="org.freedesktop.portal.FileChooser"><property name="version" type="u" access="read"/></interface>
 <interface name="org.freedesktop.portal.Session"><method name="Close"/><signal name="Closed"/></interface>
 <interface name="org.freedesktop.portal.Request"><method name="Close"/>
  <signal name="Response"><arg type="u"/><arg type="a{sv}"/></signal></interface>
 <interface name="org.freedesktop.portal.Location"><property name="version" type="u" access="read"/>
  <method name="CreateSession"><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
  <method name="Start"><arg type="o" direction="in"/><arg type="s" direction="in"/><arg type="a{sv}" direction="in"/><arg type="o" direction="out"/></method>
  <signal name="LocationUpdated"><arg type="o"/><arg type="a{sv}"/></signal></interface>
</node>'''
INTERFACES = {i.name: i for i in Gio.DBusNodeInfo.new_for_xml(XML).interfaces}


open_sessions = {}   # path -> the place it was last told
living = set()


def kept(name):
    try:
        return open(os.path.join(STATE, name)).read()
    except OSError:
        return ''


def note(text):
    with open(os.path.join(STATE, 'calls'), 'a') as f:
        f.write(text + '\n')


def on_get(_connection, _sender, path, interface, name):
    if name == 'DeviceType':
        return GLib.Variant('u', 2)   # Wi-Fi
    if name == 'version':
        return GLib.Variant('u', 4 if interface.endswith('FileChooser') else 1)
    note(f'networkmanager {name}')
    number, strength, frequency = NETWORKS[path]
    try:
        turn = int(open(os.path.join(STATE, 'round')).read())
    except (OSError, ValueError):
        turn = 0
    mac = f'02:00:5E:00:{turn:02X}:{number:02X}'
    return {'HwAddress': GLib.Variant('s', mac), 'Strength': GLib.Variant('y', strength), 'Frequency': GLib.Variant('u', frequency)}[name]


def on_call(connection, sender, path, interface, method, args, invocation):
    def reply(kind, *values):
        invocation.return_value(GLib.Variant(f'({kind})', values))
    if method == 'GetDevices':
        note('networkmanager GetDevices'); return reply('ao', [DEVICE])
    if method == 'GetAccessPoints':
        note('networkmanager GetAccessPoints'); return reply('ao', list(NETWORKS))
    if method == 'Close':
        note('portal Close'); living.discard(path); open_sessions.pop(path, None); return invocation.return_value(None)
    who = sender[1:].replace('.', '_')
    if method == 'CreateSession':
        options = args.unpack()[0]
        session = f'/org/freedesktop/portal/desktop/session/{who}/{options.get("session_handle_token", "t")}'
        note(f'portal CreateSession accuracy={options.get("accuracy")}')
        register(connection, session, 'org.freedesktop.portal.Session')
        living.add(session)

        def gone(_connection, _name):   # like the real one: a program that ends takes its sessions with it
            if session in living: note('portal Close'); living.discard(session); open_sessions.pop(session, None)
        Gio.bus_watch_name_on_connection(connection, sender, Gio.BusNameWatcherFlags.NONE, None, gone)
        return reply('o', session)
    if method == 'Start':
        session, _parent, options = args.unpack()
        request = f'/org/freedesktop/portal/desktop/request/{who}/{options.get("handle_token", "t")}'
        note('portal Start'); reply('o', request)

        def respond(code):
            connection.emit_signal(sender, request, 'org.freedesktop.portal.Request', 'Response', GLib.Variant('(ua{sv})', (code, {})))

        def answer():
            if session not in open_sessions: return False
            place = {**PLACE, **json.loads(kept('place') or '{}')}
            if place != open_sessions[session]:
                if open_sessions[session] is None: respond(0)
                open_sessions[session] = place
                connection.emit_signal(sender, '/org/freedesktop/portal/desktop', 'org.freedesktop.portal.Location',
                                       'LocationUpdated', GLib.Variant('(oa{sv})', (session, {k: GLib.Variant('d', float(v)) for k, v in place.items()})))
            return True
        mood = kept('mood')
        if mood == 'silent': return
        if mood == 'crash':
            GLib.timeout_add(100, lambda: os._exit(1)); return
        if mood == 'lost':
            open_sessions[session] = {}; GLib.timeout_add(50, lambda: respond(0)); return
        if mood == 'refuse':
            GLib.timeout_add(50, lambda: respond(2)); return
        open_sessions[session] = None
        # The first time after the wait, then as often as always.
        GLib.timeout_add(5000, lambda: GLib.timeout_add(50, answer) and False) if mood == 'slow' else GLib.timeout_add(50, answer)


def register(connection, path, *names):
    for name in names:
        try:
            connection.register_object(path, INTERFACES[name], on_call, on_get, None)
        except GLib.Error:
            pass   # already there


def on_system(connection, _name):
    register(connection, '/org/freedesktop/NetworkManager', NM)
    register(connection, DEVICE, NM + '.Device', NM + '.Device.Wireless')
    for path in NETWORKS:
        register(connection, path, NM + '.AccessPoint')


def on_session(connection, _name):
    register(connection, '/org/freedesktop/portal/desktop', 'org.freedesktop.portal.FileChooser', 'org.freedesktop.portal.Location')


waiting = {NM, PORTAL}


def on_name(_connection, name):
    waiting.discard(name)
    if not waiting:
        print('ready', flush=True)


for bus, name, there in ((Gio.BusType.SYSTEM, NM, on_system), (Gio.BusType.SESSION, PORTAL, on_session)):
    Gio.bus_own_name(bus, name, Gio.BusNameOwnerFlags.NONE, there, on_name, lambda _c, n: sys.exit(f'could not own {n}'))
GLib.MainLoop().run()
