"""PDF files for the checks, written by hand so that every machine can make them (Q-30)."""
import hashlib


def _rc4(key, data):
    s, j, out = list(range(256)), 0, bytearray()
    for i in range(256):
        j = (j + s[i] + key[i % len(key)]) % 256
        s[i], s[j] = s[j], s[i]
    i = j = 0
    for b in data:
        i = (i + 1) % 256
        j = (j + s[i]) % 256
        s[i], s[j] = s[j], s[i]
        out.append(b ^ s[(s[i] + s[j]) % 256])
    return bytes(out)


def pdf(objects, password=None):
    """`objects`: {number: bytes | (dict bytes, stream bytes)}; 1 is the catalogue."""
    extra, key = b'', None
    if password is not None:                       # the oldest kind of lock: 40 bits
        pad = bytes.fromhex('28BF4E5E4E758A4164004E56FFFA01082E2E00B6D0683E802F0CA9FE6453697A')
        pw = (password.encode() + pad)[:32]
        owner = _rc4(hashlib.md5(pw).digest()[:5], pw)
        name = b'0123456789abcdef'
        key = hashlib.md5(pw + owner + (0xfffffffc).to_bytes(4, 'little') + name).digest()[:5]
        user = _rc4(key, pad)
        objects = dict(objects)
        last = max(objects) + 1
        objects[last] = b'<</Filter/Standard/V 1/R 2/O<%s>/U<%s>/P -4>>' % (owner.hex().encode(), user.hex().encode())
        extra = b'/Encrypt %d 0 R/ID[<%s><%s>]' % (last, name.hex().encode(), name.hex().encode())
    out, at = bytearray(b'%PDF-1.4\n%\xe2\xe3\xcf\xd3\n'), {}
    for n, o in sorted(objects.items()):
        at[n] = len(out)
        out += b'%d 0 obj\n' % n
        if isinstance(o, tuple):
            data = o[1]
            if key: data = _rc4(hashlib.md5(key + n.to_bytes(3, 'little') + b'\0\0').digest()[:10], data)
            out += b'<<%s/Length %d>>\nstream\n' % (o[0], len(data)) + data + b'\nendstream'
        else:
            out += o
        out += b'\nendobj\n'
    table = len(out)
    top = max(objects) + 1
    out += b'xref\n0 %d\n0000000000 65535 f \n' % top
    for n in range(1, top): out += b'%010d 00000 n \n' % at[n]
    out += b'trailer\n<</Size %d/Root 1 0 R%s>>\nstartxref\n%d\n%%%%EOF\n' % (top, extra, table)
    return bytes(out)


def pages(name, count, password=None, size=(595, 842), rotate=0, more=None, tail=b''):
    """`count` pages, each saying which one it is, with a black corner at the top left."""
    objects = {1: b'<</Type/Catalog/Pages 2 0 R%s>>' % tail, 3: b'<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>'}
    kids = []
    for i in range(count):
        n = 10 + 2 * i
        kids.append(b'%d 0 R' % n)
        turned = b'/Rotate %d' % rotate if rotate else b''
        objects[n] = b'<</Type/Page/Parent 2 0 R/MediaBox[0 0 %d %d]%s/Resources<</Font<</F1 3 0 R>>>>/Contents %d 0 R%s>>' % (*size, turned, n + 1, more or b'')
        text = b'0 0 0 rg 0 %d 60 60 re f BT /F1 24 Tf 72 %d Td (%s page %d) Tj 0 -40 Td /F1 12 Tf (The second line of words stands here, and it is longer.) Tj ET' % (
            size[1] - 60, size[1] - 120, name.encode(), i + 1)
        objects[n + 1] = (b'', text)
    objects[2] = b'<</Type/Pages/Count %d/Kids[%s]>>' % (count, b' '.join(kids))
    for n in range(1, max(objects)): objects.setdefault(n, b'null')
    return pdf(objects, password)


def form():
    """One page with a text field that stands in two places, a tick, two choices and a list."""
    field = lambda more, x, y, w=200, h=22: b'<</Type/Annot/Subtype/Widget/F 4/P 10 0 R/Rect[%d %d %d %d]%s>>' % (x, y, x + w, y + h, more)
    look = lambda draw: (b'/Type/XObject/Subtype/Form/BBox[0 0 20 20]', draw)
    objects = {
        1: b'<</Type/Catalog/Pages 2 0 R/AcroForm<</Fields[20 0 R 23 0 R 24 0 R 27 0 R]/DR<</Font<</Helv 3 0 R>>>>/DA(/Helv 12 Tf 0 g)>>>>',
        2: b'<</Type/Pages/Count 1/Kids[10 0 R]>>',
        3: b'<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>',
        10: b'<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</Font<</F1 3 0 R>>>>/Contents 11 0 R/Annots[21 0 R 22 0 R 23 0 R 25 0 R 26 0 R 27 0 R]>>',
        11: (b'', b'BT /F1 14 Tf 72 780 Td (A form) Tj ET'),
        20: b'<</FT/Tx/T(name)/Kids[21 0 R 22 0 R]>>',
        21: field(b'/Parent 20 0 R/DA(/Helv 12 Tf 0 g)', 72, 700), 22: field(b'/Parent 20 0 R/DA(/Helv 12 Tf 0 g)', 72, 660),
        23: field(b'/FT/Btn/T(agree)/V/Off/AS/Off/AP<</N<</Yes 30 0 R/Off 31 0 R>>>>', 72, 620, 20, 20),
        24: b'<</FT/Btn/Ff 49152/T(size)/V/Off/Kids[25 0 R 26 0 R]>>',
        25: field(b'/Parent 24 0 R/AS/Off/AP<</N<</Small 30 0 R/Off 31 0 R>>>>', 72, 580, 20, 20),
        26: field(b'/Parent 24 0 R/AS/Off/AP<</N<</Large 30 0 R/Off 31 0 R>>>>', 120, 580, 20, 20),
        27: field(b'/FT/Ch/Ff 131072/T(colour)/Opt[(Red)(Green)(Blue)]/V(Red)/DA(/Helv 12 Tf 0 g)', 72, 540),
        30: look(b'0 0 0 rg 4 4 12 12 re f'), 31: look(b'0 0 0 RG 1 1 18 18 re S'),
    }
    for n in range(1, 31): objects.setdefault(n, b'null')
    return pdf(objects)
