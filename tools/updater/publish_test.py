"""publish.py signs what the program will accept (run in CI; needs `cryptography`)."""
import base64, os, sys, tempfile
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import publish, sign
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey

assert len(base64.b64decode(publish.built_in_key())) == 32, 'the built-in public key was not found'
key = Ed25519PrivateKey.from_private_bytes(bytes([7]) * 32)
with tempfile.TemporaryDirectory() as dist:
    for name in ('Constellations-Setup-9.9.9.exe', 'Constellations-9.9.9-x86_64.AppImage'):
        with open(os.path.join(dist, name), 'w') as f:
            f.write('not really ' + name)
    m = publish.manifest(key, 'v9.9.9', dist, '# Title\n\nFirst paragraph\nof the notes.\n\nMore.', 'o/r')
    assert m['version'] == '9.9.9' and m['notes'] == 'First paragraph of the notes.', m
    assert sorted(m['platforms']) == ['linux-x86_64', 'windows-x86_64'], m
    for platform, e in m['platforms'].items():
        assert e['url'].startswith('https://github.com/o/r/releases/download/v9.9.9/'), e
        message = sign.signed_message('9.9.9', platform, e['sha256'], e['size'])
        key.public_key().verify(base64.b64decode(e['signature']), message.encode())
    os.remove(os.path.join(dist, 'Constellations-Setup-9.9.9.exe'))
    try:
        publish.manifest(key, 'v9.9.9', dist, '', 'o/r')
    except SystemExit:
        pass
    else:
        raise AssertionError('a release without the Windows setup program was accepted')
print('publish_test: PASS')
