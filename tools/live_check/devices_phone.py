"""A phone, played for `devices.py` and `devices_tabs.py`: its certificate, its connection, and the page it is added on."""
import base64, hashlib, json, os, shutil, socket, ssl, struct, subprocess, sys, tempfile, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from scenario import *

if not WINDOWS:
    host.fake_keyring()
PORT = 47915
tmp = tempfile.mkdtemp(prefix='cons-devices-')
os.environ['CONSTELLATIONS_SYNC_PORT'] = str(PORT)
os.environ['CONSTELLATIONS_TEST_CODE'] = os.path.join(tmp, 'code')
V = lambda e: json.loads(ui('JSON.stringify(%s)' % e))
devices = lambda: V('window.__uiState.devices||{items:[],code:[]}')
text = lambda: ui("document.querySelector('.settings-content').textContent")


def person(name):
    """A certificate and its key, as every phone has its own."""
    f = os.path.join(tmp, name)
    subprocess.run(['openssl', 'req', '-x509', '-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes', '-keyout', f + '.key', '-out', f + '.crt', '-days', '30', '-subj', '/CN=device'], check=True, capture_output=True)
    return f


def call(who, hello, computer=None):
    """Connects and says hello: (connection, answer). Raises when the door stays shut."""
    c = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    c.minimum_version = ssl.TLSVersion.TLSv1_3
    c.check_hostname, c.verify_mode = False, ssl.CERT_NONE
    c.set_alpn_protocols(['cnst-sync/1'])
    c.load_cert_chain(who + '.crt', who + '.key')
    s = c.wrap_socket(socket.create_connection(('127.0.0.1', PORT), 5))
    s.settimeout(15)
    mark = base64.urlsafe_b64encode(hashlib.sha256(s.getpeercert(True)).digest()).rstrip(b'=').decode()
    assert computer in (None, mark), 'another computer'
    write(s, hello)
    return s, read(s)


def write(s, m):
    b = json.dumps(m).encode(); s.sendall(struct.pack('>I', len(b)) + b)


def read(s):
    def exactly(n):
        b = b''
        while len(b) < n:
            got = s.recv(n - len(b))
            if not got: raise ConnectionError('closed')
            b += got
        return b
    return json.loads(exactly(struct.unpack('>I', exactly(4))[0]))


def refused(who, hello):
    try:
        return not call(who, hello)[1].get('ok')
    except (OSError, ConnectionError):
        return True


def page():
    wait(lambda: ui_ws() and ui('typeof window.__uiState') == 'object', 30); time.sleep(1.5)
    bridge({'type': 'open', 'url': 'constellations://settings'}); time.sleep(0.8)
    ui("[...document.querySelectorAll('.settings-nav button')].find(b=>b.textContent==='Devices').click();1"); time.sleep(0.5)


def button(label):
    ui("[...document.querySelectorAll('.settings-content button')].filter(b=>b.textContent==='%s').pop().click();1" % label); time.sleep(0.3)


def scan():
    f = os.environ['CONSTELLATIONS_TEST_CODE']
    if os.path.exists(f): os.remove(f)
    button('Show the code')
    wait(lambda: os.path.exists(f) and devices()['code'], 15, 0.2)
    return open(f).read().split('|')


def shot(name):
    if os.environ.get('SHOTS') and not WINDOWS:
        time.sleep(0.4); host.capture(os.path.join(os.environ['SHOTS'], name), 1)


def finish():
    shutil.rmtree(tmp, ignore_errors=True)
    good = sum(1 for r in results if r[1])
    print('\nSUMMARY', good, '/', len(results))
    sys.exit(0 if good == len(results) else 1)
