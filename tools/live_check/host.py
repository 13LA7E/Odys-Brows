"""The OS-specific half of the live checks: paths, processes, windows, real input, screen capture.

Linux notes (L-04). Each script re-runs itself inside a private, headless KWin (the same window
manager as the desktop, on a virtual 1920x1080 screen with its own XWayland). Real input and
screen capture only work there, so the checks never touch your pointer, keyboard focus or screen.
The app runs under XWayland, so windows and input go through `xdotool`; pictures are taken with
`spectacle` and cropped to the app's window. Sound goes to a sound server of the session's own,
with a virtual speaker and a virtual, silent microphone and no hardware.
"""
import atexit, os, shlex, shutil, signal, subprocess, sys, tempfile, time

WINDOWS = os.name == 'nt'
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, '..', '..'))
# On Windows, CONSTELLATIONS_EXE names the sandboxed program (tools/windows_sandbox.ps1).
EXE = os.environ.get('CONSTELLATIONS_EXE') or os.path.join(ROOT, 'target', 'debug', 'constellations.exe' if WINDOWS else 'constellations')
_launched = []
PRIVATE = os.environ.get('CONSTELLATIONS_PRIVATE_SESSION') == '1'


def _integrated_gpu_env():
    """On a laptop with two graphics chips, the variables that make a program (here: the test
    KWin and its XWayland) use the integrated one, as the real desktop does when the screen is
    wired to it. Without them the headless KWin takes the NVIDIA chip and the integrated one
    cannot share buffers with it. {} on one-chip machines."""
    cards = {}
    try:
        for n in sorted(os.listdir('/sys/class/drm')):
            d = f'/sys/class/drm/{n}/device'
            if n.startswith('card') and '-' not in n and os.path.exists(d + '/vendor'):
                cards[n] = (open(d + '/vendor').read().strip(), os.path.basename(os.path.realpath(d)))
    except OSError:
        return {}
    other = [c for c in cards.values() if c[0] != '0x10de']
    mesa = '/usr/share/glvnd/egl_vendor.d/50_mesa.json'
    if not other or not any(c[0] == '0x10de' for c in cards.values()) or not os.path.exists(mesa):
        return {}
    return {'__EGL_VENDOR_LIBRARY_FILENAMES': mesa, '__GLX_VENDOR_LIBRARY_NAME': 'mesa',
            'DRI_PRIME': 'pci-' + other[0][1].replace(':', '_').replace('.', '_')}


# What the private sound server has: nothing that can be heard or that listens.
_SOUND = """context.objects = [
  { factory = adapter args = { factory.name = support.null-audio-sink node.name = check-speaker
      media.class = Audio/Sink object.linger = true audio.position = [ FL FR ] } }
  { factory = adapter args = { factory.name = support.null-audio-sink node.name = check-microphone
      media.class = Audio/Source/Virtual object.linger = true audio.position = [ MONO ] } }
]
"""


def _private_sound(tmp):
    """Linux: starts a second PipeWire that knows no hardware, with its sockets in `tmp`. Returns
    the variables that send programs there, and the processes. Without PipeWire the variables lead
    nowhere: no sound at all, and never the real speakers or microphone."""
    here = os.path.join(tmp, 'sound')
    os.makedirs(os.path.join(here, 'pipewire', 'pipewire.conf.d'))
    os.chmod(here, 0o700)
    with open(os.path.join(here, 'pipewire', 'pipewire.conf.d', 'check.conf'), 'w') as f:
        f.write(_SOUND)
    socket = os.path.join(here, 'pulse', 'native')
    to = {'PULSE_SERVER': 'unix:' + socket, 'PIPEWIRE_RUNTIME_DIR': here, 'PIPEWIRE_REMOTE': 'pipewire-0',
          'SPEECHD_ADDRESS': 'unix_socket:' + os.path.join(here, 'speech')}
    if not all(shutil.which(t) for t in ('pipewire', 'pipewire-pulse', 'wireplumber')):
        print('No PipeWire here: the checks run without any sound.', flush=True)
        return to, []
    env = dict(os.environ, XDG_RUNTIME_DIR=here, XDG_CONFIG_HOME=here, XDG_STATE_HOME=here,
               DBUS_SESSION_BUS_ADDRESS='unix:path=/nonexistent', **to)
    started = []
    with open(os.path.join(tmp, 'sound.log'), 'w') as log:
        # `policy`: only joins programs and devices, and looks for no hardware.
        for command, there in ((['pipewire'], os.path.join(here, 'pipewire-0')), (['wireplumber', '-p', 'policy'], None),
                               (['pipewire-pulse'], socket)):
            started.append(subprocess.Popen(command, env=env, stdout=log, stderr=log, start_new_session=True))
            for _ in range(100):
                if not there or os.path.exists(there):
                    break
                time.sleep(0.05)
    return to, started


def enter_private_session(extra_config=None, desktop_keys=False):
    """Linux: runs the current script again inside its own headless KWin, then exits with its
    result. `extra_config` adds KDE config files to that session, e.g. {'kdeglobals': '...'};
    a script that needs it calls this before importing `scenario`. `desktop_keys` turns on KWin's
    own shortcuts (Alt+F4 and the like) in that session."""
    if WINDOWS or PRIVATE:
        return
    for tool in ('kwin_wayland', 'dbus-run-session', 'xdotool', 'spectacle'):
        if not shutil.which(tool):
            raise SystemExit(f'The Linux live checks need `{tool}`.')
    with tempfile.TemporaryDirectory(prefix='cons-session-') as tmp:
        for name in ('config', 'data', 'cache'):
            os.mkdir(os.path.join(tmp, name))
        # Only this throwaway KWin reads it: let its own XWayland programs simulate input.
        with open(os.path.join(tmp, 'config', 'kwinrc'), 'w') as f:
            f.write('[Xwayland]\nXwaylandEisNoPrompt=true\n')
        for name, text in (extra_config or {}).items():
            with open(os.path.join(tmp, 'config', name), 'a') as f:
                f.write(text)
        out, status, runner = (os.path.join(tmp, n) for n in ('out', 'status', 'run.sh'))
        gpu = _integrated_gpu_env()
        with open(runner, 'w') as f:
            f.write('#!/bin/sh\n{}cd {} && {} >{} 2>&1\necho $? >{}\n'.format(
                ('unset ' + ' '.join(gpu) + '\n') if gpu else '',   # only KWin gets them
                shlex.quote(os.getcwd()), shlex.join([sys.executable, '-u'] + sys.argv),
                shlex.quote(out), shlex.quote(status)))
        os.chmod(runner, 0o700)
        env = dict(os.environ, XDG_CONFIG_HOME=os.path.join(tmp, 'config'),
                   XDG_DATA_HOME=os.path.join(tmp, 'data'), XDG_CACHE_HOME=os.path.join(tmp, 'cache'),
                   KWIN_EFFECTS_FORCE_ANIMATIONS='1', CONSTELLATIONS_PRIVATE_SESSION='1')
        for name in ('DISPLAY', 'WAYLAND_DISPLAY', 'XAUTHORITY'):   # never the real desktop's
            env.pop(name, None)
        to, sound = _private_sound(tmp)
        env.update(to)
        env.update(gpu)
        with open(os.path.join(tmp, 'kwin.log'), 'w') as log:
            kwin = subprocess.Popen(
                ['dbus-run-session', '--', 'kwin_wayland', '--virtual', '--xwayland',
                 '--width', '1920', '--height', '1080', '--no-lockscreen',
                 *([] if desktop_keys else ['--no-global-shortcuts']), '-s', f'constellations-check-{os.getpid()}', '--exit-with-session', runner],
                env=env, stdout=log, stderr=log, start_new_session=True)
        seen = 0
        try:
            while True:
                done = kwin.poll() is not None
                if os.path.exists(out):
                    with open(out, 'rb') as f:
                        f.seek(seen)
                        new = f.read()
                    seen += len(new)
                    sys.stdout.write(new.decode(errors='replace'))
                    sys.stdout.flush()
                if done:
                    break
                time.sleep(0.3)
        finally:
            if kwin.poll() is None:
                os.killpg(kwin.pid, signal.SIGKILL)
            for server in reversed(sound):
                server.kill()
                server.wait()
        if not os.path.exists(status):
            raise SystemExit('The private KWin session did not run the check.')
        with open(status) as f:
            sys.exit(int(f.read().strip()))


def load_desktop_effects():
    """A virtual screen leaves KWin's window animations unloaded; a real desktop has them. Loading
    one scripted effect brings in the whole default set."""
    _private_only()
    subprocess.run(['busctl', '--user', 'call', 'org.kde.KWin', '/Effects', 'org.kde.kwin.Effects',
                    'loadEffect', 's', 'scale'], capture_output=True, check=True, timeout=30)
    time.sleep(1)


def _private_only():
    if not WINDOWS and not PRIVATE:
        raise RuntimeError('real input and screen capture are only used in the private session')


def cef_dir(build='debug'):
    # Another engine than the one cargo unpacked (tools/engine/README.md). In the environment, so it
    # survives the restart inside the private session.
    if os.environ.get('CONSTELLATIONS_CEF_DIR'):
        return os.environ['CONSTELLATIONS_CEF_DIR']
    want, mark = ('libcef.dll', 'cef_windows') if WINDOWS else ('libcef.so', 'cef_linux')
    for dp, _dn, fn in os.walk(os.path.join(ROOT, 'target', build, 'build')):
        if want in fn and mark in dp:
            return dp
    raise SystemExit('CEF runtime not found. Run: cargo build')


def app_env(profile):
    """Environment for a run that only ever sees the throwaway folder `profile`."""
    env = dict(os.environ)
    if WINDOWS:
        env['LOCALAPPDATA'] = profile
        # The program finds the Downloads folder with it: some checks delete what they find there.
        env['USERPROFILE'] = profile
        downloads_dir(profile)
        if not os.path.exists(os.path.join(os.path.dirname(EXE), 'libcef.dll')):
            env['PATH'] = cef_dir() + os.pathsep + env['PATH']
        return env
    # Settings and data in one place, so a check finds both under its profile. `linux_folders.py`
    # keeps them apart.
    env['XDG_CONFIG_HOME'] = profile
    env['XDG_DATA_HOME'] = profile
    env['XDG_CACHE_HOME'] = os.path.join(profile, 'cache')
    env['XDG_DOWNLOAD_DIR'] = downloads_dir(profile)
    os.makedirs(env['XDG_DOWNLOAD_DIR'], exist_ok=True)
    # A throwaway profile does not isolate the system keyring, and some checks save and delete AI
    # keys. With no session bus the app cannot reach the real wallet; it reports "no keyring".
    # `fake_keyring` gives it the private session's bus, where only the test keyring answers.
    if not _keyring:
        env['DBUS_SESSION_BUS_ADDRESS'] = 'unix:path=/nonexistent'
    env['LD_LIBRARY_PATH'] = cef_dir() + os.pathsep + env.get('LD_LIBRARY_PATH', '')
    return env


_keyring = None


def fake_keyring():
    """Linux: starts the test keyring (fake_secrets.py) on the private session's bus and lets
    every later `launch` reach it. Returns its state folder (see that file), or None on Windows,
    where the checks use the Windows store."""
    global _keyring
    if WINDOWS:
        return None
    _private_only()
    if _keyring:
        return _keyring
    state = tempfile.mkdtemp(prefix='cons-keyring-')
    fake = subprocess.Popen([sys.executable, os.path.join(os.path.dirname(__file__), 'fake_secrets.py'),
                             state], stdout=subprocess.PIPE, text=True, start_new_session=True)
    atexit.register(fake.kill)   # not with the app: it outlives restarts
    if fake.stdout.readline().strip() != 'ready':
        raise SystemExit('The test keyring did not start.')
    _keyring = state
    return state


def downloads_dir(profile):
    if WINDOWS:
        folder = os.path.join(profile, 'Downloads')
        os.makedirs(folder, exist_ok=True)
        return folder
    return os.path.join(profile, 'downloads')


def launch(args, profile):
    # Checks never fetch Widevine from the network on their own (`linux_drm.py` asks for it itself).
    if '--no-widevine-download' not in args and not os.environ.get('CHECK_WIDEVINE'):
        args = ['--no-widevine-download'] + args
    # Nor the extension that comes with the browser (`CHECK_PLASMA=1` leaves this out).
    if not os.environ.get('CHECK_PLASMA'):
        args = ['--no-default-extensions'] + args
    # Never the real microphone or camera: Chromium's own fake ones, on both systems.
    if '--use-fake-device-for-media-stream' not in args:
        args = ['--use-fake-device-for-media-stream'] + args
    # Many checks measure places in a window of a known size. `WINDOW=maximised` runs one the way the
    # program opens by itself; `WINDOW=` leaves it to the setting.
    size = os.environ.get('WINDOW', 'normal')
    if size and not any(a.startswith('--window=') for a in args):
        args = [f'--window={size}'] + args
    p = subprocess.Popen([EXE] + args, env=app_env(profile), stdout=subprocess.DEVNULL,
                         stderr=open(os.path.join(profile, 'stderr.txt'), 'w'),
                         start_new_session=not WINDOWS)
    _launched.append(p)
    return p


def _group(leader):
    """Pids in the process group of `leader` (Linux)."""
    out = []
    for name in os.listdir('/proc'):
        if not name.isdigit():
            continue
        try:
            with open(f'/proc/{name}/stat') as f:
                fields = f.read().rsplit(')', 1)[1].split()
        except OSError:
            continue
        if int(fields[2]) == leader and fields[0] != 'Z':
            out.append(int(name))
    return out


def app_pids():
    """Every process of the app."""
    if WINDOWS:
        out = subprocess.run(['tasklist', '/FI', 'IMAGENAME eq constellations.exe', '/FO', 'CSV', '/NH'],
                             capture_output=True, text=True).stdout
        return set(int(l.split(',')[1].strip('"')) for l in out.splitlines() if l.startswith('"'))
    return set(pid for p in _launched for pid in _group(p.pid))


def kill_all():
    """Ends what this run started. (On Windows: every constellations.exe, as before.)"""
    if WINDOWS:
        subprocess.run(['taskkill', '/F', '/IM', 'constellations.exe'], capture_output=True)
        return
    for p in _launched:
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
        try:
            p.wait(timeout=10)
        except subprocess.TimeoutExpired:
            pass


if not WINDOWS:
    atexit.register(kill_all)   # a check that fails half way must not leave the app running


# ---- windows and real input (older Windows scripts still call user32 themselves) -----------------

def _user32():
    import ctypes
    u = ctypes.windll.user32
    u.SetProcessDPIAware()
    u.GetWindow.restype = u.GetForegroundWindow.restype = ctypes.c_void_p
    for f in (u.GetWindow, u.GetWindowRect, u.IsWindowVisible, u.ShowWindow, u.SetForegroundWindow,
              u.MoveWindow, u.GetWindowThreadProcessId, u.GetWindowRgn):
        f.argtypes = None
    return u


def _hwnd(window):
    import ctypes
    return ctypes.c_void_p(window)


def _windows_here():
    """Windows: every visible top-level window of the app, as `windows` gives them."""
    import ctypes
    from ctypes import wintypes
    u, pids, found = _user32(), app_pids(), []

    @ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)
    def each(h, _l):
        pid, r = wintypes.DWORD(), wintypes.RECT()
        u.GetWindowThreadProcessId(_hwnd(h), ctypes.byref(pid))
        if pid.value in pids and u.IsWindowVisible(_hwnd(h)):
            u.GetWindowRect(_hwnd(h), ctypes.byref(r))
            found.append((h, r.left, r.top, r.right - r.left, r.bottom - r.top))
        return True

    u.EnumWindows(each, 0)
    return sorted(found, key=lambda w: -w[3] * w[4])


def _x(*args):
    r = subprocess.run(['xdotool', *args], capture_output=True, text=True, timeout=30)
    return r.stdout.strip()


def windows():
    """Visible top-level windows of the app as (id, x, y, width, height), largest first."""
    if WINDOWS:
        return _windows_here()
    found = []
    for p in _launched:
        if p.poll() is not None:
            continue
        for wid in _x('search', '--onlyvisible', '--pid', str(p.pid)).split():
            geo = dict(l.split('=') for l in _x('getwindowgeometry', '--shell', wid).splitlines() if '=' in l)
            if geo:
                found.append((wid, int(geo['X']), int(geo['Y']), int(geo['WIDTH']), int(geo['HEIGHT'])))
    return sorted(found, key=lambda w: -w[3] * w[4])


def main_window():
    all_ = windows()
    if not all_:
        raise RuntimeError('the app has no visible window')
    return all_[0]


def has_focus():
    if WINDOWS:
        return any(w[0] == _user32().GetForegroundWindow() for w in windows())
    active = _x('getactivewindow')
    return bool(active) and any(w[0] == active for w in windows())


def focus():
    """Brings the main window to the front. Raises if the desktop would not give it the focus."""
    if WINDOWS:
        for _ in range(10):
            if has_focus():
                return
            u = _user32()
            u.keybd_event(0x12, 0, 0, 0); u.keybd_event(0x12, 0, 2, 0)   # lets us take the foreground
            u.SetForegroundWindow(_hwnd(main_window()[0]))
            time.sleep(0.5)
        raise RuntimeError('our window could not get the focus: not sending input')
    _private_only()
    if not has_focus():
        _x('windowactivate', '--sync', main_window()[0])
        time.sleep(0.4)
    if not has_focus():
        raise RuntimeError('our window could not get the focus: not sending input')


def pointer_to(x, y):
    """Moves the pointer to a screen position."""
    if WINDOWS:
        _user32().SetCursorPos(int(x), int(y))
        return
    _private_only()
    _x('mousemove', '--sync', str(int(x)), str(int(y)))


def click_at(x, y):
    focus()
    pointer_to(x, y)
    if WINDOWS:
        _user32().mouse_event(2, 0, 0, 0, 0); _user32().mouse_event(4, 0, 0, 0, 0)
        return
    _x('click', '1')


def right_click_at(x, y):
    focus()
    pointer_to(x, y)
    if WINDOWS:
        _user32().mouse_event(8, 0, 0, 0, 0); _user32().mouse_event(16, 0, 0, 0, 0)
        return
    _x('click', '3')


def press(combo):
    """A real key press, in xdotool's notation: 'ctrl+l', 'F6', 'alt+F4'."""
    if not has_focus():
        focus()
    key_now(combo)


def key_now(combo):
    """`press` without making sure of the focus first: the keys go to whatever has the keyboard."""
    _private_only()
    if not WINDOWS:
        _x('key', '--clearmodifiers', combo)
        return
    names = {'ctrl': 0x11, 'shift': 0x10, 'alt': 0x12, 'return': 0x0D, 'escape': 0x1B, 'space': 0x20,
             'down': 0x28, 'up': 0x26, 'colon': None}
    u, keys = _user32(), []
    for part in combo.split('+'):
        low = part.lower()
        if low in names:
            keys.append(names[low])
        elif low[0] == 'f' and low[1:].isdigit():
            keys.append(0x6F + int(low[1:]))
        else:
            keys.append(ord(part.upper()))
    # With the place on the keyboard, as real keys have it: our interface's shortcuts go by that.
    # The arrows are "extended" keys; without that mark they are those of the number pad.
    for k, up in [(k, 0) for k in keys] + [(k, 2) for k in reversed(keys)]:
        u.keybd_event(k, u.MapVirtualKeyW(k, 0), up | (1 if k in (0x26, 0x28) else 0), 0); time.sleep(0.03)


def type_now(text):
    """`type_text` without making sure of the focus first."""
    _private_only()
    if not WINDOWS:
        _x('type', '--delay', '30', text)
        return
    import ctypes
    from ctypes import wintypes

    class Key(ctypes.Structure):
        _fields_ = [('vk', wintypes.WORD), ('scan', wintypes.WORD), ('flags', wintypes.DWORD),
                    ('time', wintypes.DWORD), ('extra', ctypes.c_void_p)]

    class Input(ctypes.Structure):   # an INPUT is as large as its largest kind, the mouse's
        _fields_ = [('kind', wintypes.DWORD), ('key', Key), ('pad', ctypes.c_ubyte * 8)]

    for c in text:
        for up in (0, 2):
            one = Input(1, Key(0, ord(c), 4 | up, 0, None))   # KEYEVENTF_UNICODE
            if ctypes.windll.user32.SendInput(1, ctypes.byref(one), ctypes.sizeof(Input)) != 1:
                raise RuntimeError('Windows did not take the key press')
            time.sleep(0.015)


def resize(x, y, width, height):
    """Gives the main window a place and a size on the screen; no longer maximised."""
    _private_only()
    window = main_window()[0]
    if WINDOWS:
        u = _user32()
        # GitHub's screen is 1024x768: all edges have to stay on it, above the taskbar.
        wide, high = u.GetSystemMetrics(0), u.GetSystemMetrics(1) - 48
        if x + width > wide or y + height > high:
            x, y, width, height = 10, 10, min(width, wide - 20), min(height, high - 20)
        u.ShowWindow(_hwnd(window), 9)
        u.MoveWindow(_hwnd(window), x, y, width, height, True)
    else:
        _x('windowsize', '--sync', window, str(width), str(height))
        _x('windowmove', '--sync', window, str(x), str(y))
    time.sleep(1.5)


def type_text(text):
    if not has_focus():
        focus()
    type_now(text)


def shape(window, kind=0):
    """The rectangles (x, y, width, height) the X server holds for a window. Kind 0 is what is
    drawn, kind 2 is where it takes the pointer."""
    import ctypes
    x11, ext = ctypes.CDLL('libX11.so.6'), ctypes.CDLL('libXext.so.6')

    class Rect(ctypes.Structure):
        _fields_ = [('x', ctypes.c_short), ('y', ctypes.c_short),
                    ('width', ctypes.c_ushort), ('height', ctypes.c_ushort)]

    x11.XOpenDisplay.restype = ctypes.c_void_p
    x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
    x11.XFree.argtypes = [ctypes.c_void_p]
    ext.XShapeGetRectangles.restype = ctypes.POINTER(Rect)
    ext.XShapeGetRectangles.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int,
                                        ctypes.c_void_p, ctypes.c_void_p]
    display = x11.XOpenDisplay(None)
    count, order = ctypes.c_int(), ctypes.c_int()
    got = ext.XShapeGetRectangles(display, int(window), kind, ctypes.byref(count), ctypes.byref(order))
    out = [(r.x, r.y, r.width, r.height) for r in (got[i] for i in range(count.value))]
    if got:
        x11.XFree(got)
    x11.XCloseDisplay(display)
    return out


def shape_rects(window):
    """How many rectangles make up a window's visible shape (1: not shaped)."""
    return len(shape(window))


def close_request(window):
    """Asks the window manager to close a window, as a taskbar or window menu does
    (_NET_CLOSE_WINDOW); the window manager then asks the window itself."""
    _private_only()
    import ctypes

    class Message(ctypes.Structure):
        _fields_ = [('kind', ctypes.c_int), ('serial', ctypes.c_ulong), ('send_event', ctypes.c_int),
                    ('display', ctypes.c_void_p), ('window', ctypes.c_ulong),
                    ('message_type', ctypes.c_ulong), ('format', ctypes.c_int),
                    ('data', ctypes.c_long * 5)]

    class Event(ctypes.Union):
        _fields_ = [('message', Message), ('pad', ctypes.c_long * 24)]

    x11 = ctypes.CDLL('libX11.so.6')
    x11.XOpenDisplay.restype = ctypes.c_void_p
    x11.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
    x11.XDefaultRootWindow.restype = ctypes.c_ulong
    x11.XInternAtom.argtypes = [ctypes.c_void_p, ctypes.c_char_p, ctypes.c_int]
    x11.XInternAtom.restype = ctypes.c_ulong
    x11.XSendEvent.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_long,
                               ctypes.c_void_p]
    x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
    display = x11.XOpenDisplay(None)
    event = Event()
    event.message.kind, event.message.format = 33, 32   # ClientMessage
    event.message.window = int(window)
    event.message.message_type = x11.XInternAtom(display, b'_NET_CLOSE_WINDOW', 0)
    event.message.data[1] = 2                           # asked by a taskbar
    x11.XSendEvent(display, x11.XDefaultRootWindow(display), 0, (1 << 19) | (1 << 20),
                   ctypes.byref(event))
    x11.XCloseDisplay(display)


def covered(x, y):
    """Linux: True if a page window is drawn over this point of the main window (screen pixels from
    its top left). None: no page is up."""
    _private_only()
    main = main_window()
    pages = [w for w in windows() if w[0] != main[0]]
    if not pages:
        return None
    wid, px, py = pages[0][:3]
    sx, sy = main[1] + x - px, main[2] + y - py
    return any(a <= sx < a + c and b <= sy < b + d for a, b, c, d in shape(wid))


# ---- screen capture -----------------------------------------------------------------------------

def capture(prefix, count=1, interval_ms=120):
    """Saves `count` pictures of the app's own window as `<prefix>-00.png`, ..."""
    os.makedirs(os.path.dirname(os.path.abspath(prefix)), exist_ok=True)
    if WINDOWS:
        subprocess.run(['powershell', '-ExecutionPolicy', 'Bypass', '-File', os.path.join(HERE, 'capture_seq.ps1'),
                        '-Prefix', prefix, '-Count', str(count), '-IntervalMs', str(interval_ms)],
                       capture_output=True, text=True)
        return
    from PIL import Image
    _private_only()
    focus()
    time.sleep(0.4)
    with tempfile.TemporaryDirectory(prefix='cons-shot-') as tmp:
        for i in range(count):
            _wid, x, y, w, h = main_window()
            if not has_focus():
                raise RuntimeError('another window took the focus: not saving a picture of it')
            full = os.path.join(tmp, f'full-{i}.png')
            subprocess.run(['spectacle', '-b', '-n', '-f', '-o', full], check=True, timeout=40,
                           capture_output=True)
            for _ in range(80):   # spectacle can return before the file is complete
                try:
                    with Image.open(full) as im:
                        im.crop((x, y, x + w, y + h)).save(f'{prefix}-{i:02d}.png')
                    break
                except (OSError, SyntaxError):
                    time.sleep(0.25)
            else:
                raise RuntimeError('spectacle did not write a picture')
            os.remove(full)
            time.sleep(interval_ms / 1000)


if __name__ == '__main__':
    sys.exit('host.py is used by the live checks; run linux_harness.py to check it.')
