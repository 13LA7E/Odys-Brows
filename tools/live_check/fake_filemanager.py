"""A stand-in for the desktop's file manager on the private session bus of a live check: records
which files it was asked to show. While STATE/refuse exists it answers with an error.

    python3 fake_filemanager.py STATE_DIR
"""
import json, os, sys

from gi.repository import Gio, GLib

STATE = sys.argv[1]
XML = '''<node><interface name="org.freedesktop.FileManager1">
 <method name="ShowItems"><arg type="as" direction="in"/><arg type="s" direction="in"/></method>
</interface></node>'''


def call(_bus, _sender, _path, _iface, _method, args, invocation):
    uris = args.unpack()[0]
    with open(os.path.join(STATE, 'shown'), 'a') as f:
        f.write(json.dumps(uris) + '\n')
    if os.path.exists(os.path.join(STATE, 'refuse')):
        invocation.return_dbus_error('org.freedesktop.DBus.Error.Failed', 'refused by the check')
    else:
        invocation.return_value(None)


def acquired(bus, _name):
    node = Gio.DBusNodeInfo.new_for_xml(XML)
    bus.register_object('/org/freedesktop/FileManager1', node.interfaces[0], call, None, None)
    print('ready', flush=True)


Gio.bus_own_name(Gio.BusType.SESSION, 'org.freedesktop.FileManager1', Gio.BusNameOwnerFlags.NONE,
                 acquired, None, lambda *_: sys.exit('the name is taken'))
GLib.MainLoop().run()
