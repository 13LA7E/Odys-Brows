"""Linux: asks KWin which windows it has, as its own scripts see them (needs python-gobject and a
private session, see host.py)."""
import json, os, subprocess, tempfile, threading, time

import host

FIELDS = ('caption', 'resourceClass', 'internalId', 'normalWindow', 'dialog', 'utility', 'fullScreen', 'minimized',
          'maximizeMode', 'skipTaskbar', 'skipPager', 'skipSwitcher', 'transient', 'wantsInput', 'managed', 'active', 'layer', 'pid', 'opacity')
_heard = None


def _listen():
    global _heard
    if _heard is not None: return
    from gi.repository import Gio, GLib
    _heard = []
    ready = threading.Event()
    spec = Gio.DBusNodeInfo.new_for_xml('<node><interface name="org.test.Windows"><method name="put"><arg type="s" direction="in"/></method></interface></node>')

    def run():
        context = GLib.MainContext.new(); context.push_thread_default()
        bus = Gio.bus_get_sync(Gio.BusType.SESSION)
        def called(_bus, _who, _path, _iface, _method, args, answer): _heard.append(args.unpack()[0]); answer.return_value(None)
        bus.register_object('/', spec.interfaces[0], called, None, None)
        Gio.bus_own_name_on_connection(bus, 'org.test.Windows', 0, lambda *a: ready.set(), None)
        GLib.MainLoop.new(context, False).run()
    threading.Thread(target=run, daemon=True).start(); ready.wait(5)


def script(js, answer=True):
    """Runs `js` in KWin; what it gives to `say(...)` comes back."""
    host._private_only(); _listen(); _heard.clear()
    with tempfile.NamedTemporaryFile('w', suffix='.js', delete=False) as f:
        f.write("const say = (x) => callDBus('org.test.Windows', '/', 'org.test.Windows', 'put', JSON.stringify(x));\n" + js)
    name = 'check' + os.path.basename(f.name)
    call = lambda path, iface, *a: subprocess.run(['busctl', '--user', 'call', 'org.kde.KWin', path, iface, *a], capture_output=True, text=True, check=True).stdout
    n = call('/Scripting', 'org.kde.kwin.Scripting', 'loadScript', 'ss', f.name, name).split()[1]
    call(f'/Scripting/Script{n}', 'org.kde.kwin.Script', 'run')
    end = time.time() + 5
    while answer and not _heard and time.time() < end: time.sleep(0.02)
    call('/Scripting', 'org.kde.kwin.Scripting', 'unloadScript', 's', name); os.unlink(f.name)
    return json.loads(_heard[0]) if _heard else None


def windows(cls='constellations'):
    """KWin's windows of the browser, the lowest first."""
    every = script("""say(workspace.stackingOrder.map((w) => { const o = {}; for (const k of %s) o[k] = typeof w[k] === 'object' ? String(w[k]) : w[k];
      const g = w.frameGeometry; o.at = [g.x, g.y, g.width, g.height]; o.owner = w.transientFor ? String(w.transientFor.internalId) : null; o.screen = w.output ? w.output.name : null;
      o.desktops = w.desktops.map((d) => d.name); return o; }))""" % json.dumps(FIELDS)) or []
    return [w for w in every if cls in str(w['resourceClass']).lower()]


# As KWin 6.8.4 decides it: qml of the Overview (WindowFilterModel), `Window::wantsTabFocus`.
in_overview = lambda w: bool(w['normalWindow'] or w['dialog']) and not w['minimized']
in_switcher = lambda w: bool(w['normalWindow'] or w['dialog']) and w['wantsInput'] and not w['skipSwitcher']
in_taskbar = lambda w: not w['skipTaskbar']


def overview(picture=None):
    """Opens KDE's Overview (load the effect first: `load_overview`), takes a picture of the screen, closes it."""
    key = lambda: subprocess.run(['busctl', '--user', 'call', 'org.kde.kglobalaccel', '/component/kwin', 'org.kde.kglobalaccel.Component',
                                  'invokeShortcut', 's', 'Overview'], capture_output=True, check=True)
    key(); time.sleep(1.2)
    got = screen(picture) if picture else None
    key(); time.sleep(0.8)
    return got


def load_overview():
    host.load_desktop_effects()
    subprocess.run(['busctl', '--user', 'call', 'org.kde.KWin', '/Effects', 'org.kde.kwin.Effects', 'loadEffect', 's', 'overview'],
                   capture_output=True, check=True)


def screen(path):
    """The whole screen (all of them), as a picture."""
    from PIL import Image
    if os.path.exists(path): os.unlink(path)
    subprocess.run(['spectacle', '-b', '-n', '-f', '-o', path], timeout=40, capture_output=True)
    for _ in range(80):
        try:
            with Image.open(path) as im: return im.convert('RGB')
        except (OSError, SyntaxError): time.sleep(0.1)


def taskbar():
    """What a taskbar lists: the titles from Plasma's own list of tasks. Needs `ALLOW` in the session's environment."""
    with tempfile.NamedTemporaryFile('w', suffix='.qml', delete=False) as f:
        f.write("""import QtQuick
import QtQml.Models
import org.kde.taskmanager as T
QtObject { // no window: it would take the keyboard
  property var m: T.TasksModel { groupMode: T.TasksModel.GroupDisabled }
  property var r: Instantiator { model: m; delegate: QtObject { property string title: model.display; property bool win: model.IsWindow === true } }
  property var t: Timer { interval: 900; running: true; onTriggered: { let a = []; for (let i = 0; i < r.count; i++) if (r.objectAt(i).win) a.push(r.objectAt(i).title); console.log('TASKS' + JSON.stringify(a)); Qt.quit() } } }""")
    got = subprocess.run(['qml6', f.name], env=dict(os.environ, QT_QPA_PLATFORM='wayland', QT_FORCE_STDERR_LOGGING='1'), capture_output=True, text=True, timeout=30)
    os.unlink(f.name)
    line = [l for l in got.stderr.splitlines() if 'TASKS' in l]
    if not line: raise RuntimeError('no list of tasks: ' + got.stderr[-600:])
    return json.loads(line[0].split('TASKS', 1)[1])


ALLOW = {'KWIN_WAYLAND_NO_PERMISSION_CHECKS': '1'}   # KWin gives its list of windows to Plasma only
