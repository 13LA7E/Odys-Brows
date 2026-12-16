"""Signed Chrome extension packages (CRX3) for the live checks. The keys are made fresh each run
and protect nothing, so plain Python does, with no package to install."""
import hashlib, secrets, struct

_SMALL = [p for p in range(3, 2000, 2) if all(p % q for q in range(3, int(p ** 0.5) + 1, 2))]


def _prime(bits):
    while True:
        n = secrets.randbits(bits) | (3 << (bits - 2)) | 1
        if any(n % p == 0 for p in _SMALL) or (n - 1) % 65537 == 0:
            continue
        d, r = n - 1, 0
        while d % 2 == 0:
            d //= 2; r += 1
        for _ in range(30):          # Miller-Rabin
            x = pow(secrets.randbelow(n - 3) + 2, d, n)
            if x in (1, n - 1):
                continue
            for _ in range(r - 1):
                x = x * x % n
                if x == n - 1:
                    break
            else:
                break
        else:
            return n


def _der(tag, body):
    n = len(body)
    length = bytes([n]) if n < 128 else bytes([0x80 | (n.bit_length() + 7) // 8]) + n.to_bytes((n.bit_length() + 7) // 8, 'big')
    return bytes([tag]) + length + body


def _int(value):
    return _der(0x02, value.to_bytes(value.bit_length() // 8 + 1, 'big'))


def _field(number, value):
    out = bytearray()
    for n in ((number << 3) | 2, len(value)):
        while n >= 128:
            out.append(n & 127 | 128); n >>= 7
        out.append(n)
    return bytes(out) + value


class Key:
    """A developer's RSA key: `spki` goes in a manifest's "key", `id` is the extension's id."""

    def __init__(self):
        p, q = _prime(1024), _prime(1024)
        self.n, self.d = p * q, pow(65537, -1, (p - 1) * (q - 1))
        public = _der(0x30, _int(self.n) + _int(65537))
        rsa = _der(0x30, _der(0x06, bytes.fromhex('2a864886f70d010101')) + _der(0x05, b''))
        self.spki = _der(0x30, rsa + _der(0x03, b'\0' + public))
        self.id = ''.join(chr(97 + n) for b in hashlib.sha256(self.spki).digest()[:16] for n in (b >> 4, b & 15))

    def sign(self, message):
        info = bytes.fromhex('3031300d060960864801650304020105000420') + hashlib.sha256(message).digest()
        block = b'\x00\x01' + b'\xff' * (256 - len(info) - 3) + b'\x00' + info
        return pow(int.from_bytes(block, 'big'), self.d, self.n).to_bytes(256, 'big')


def package(archive, key=None):
    """`archive` (a zip) as a signed .crx."""
    key = key or Key()
    signed = _field(1, hashlib.sha256(key.spki).digest()[:16])
    signature = key.sign(b'CRX3 SignedData\0' + struct.pack('<I', len(signed)) + signed + archive)
    header = _field(2, _field(1, key.spki) + _field(2, signature)) + _field(10000, signed)
    return b'Cr24' + struct.pack('<II', 3, len(header)) + header + archive
