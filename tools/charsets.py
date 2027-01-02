"""Makes rust/src/datos/letras.bin from the tables of the Encoding Standard (https://encoding.spec.whatwg.org/).

python tools/charsets.py rust/src/datos/letras.bin

What is inside: u16 with how many pieces; the length of each one, u32; the pieces, each compressed (deflate).
The first says the encodings, one per line: name, and how else it is called. Then, for each table in the order of TABLES, its letters by position:
first the low bytes and then the high ones of the difference, modulo 65536, with the one before (0: no letter). Those of Big5 beyond 65535 are
all in the plane 2, and a last piece says at which positions. The ranges of gb18030 come before it: position and letter, u32 both.
"""
import json, struct, sys, urllib.request, zlib

def get(p): return urllib.request.urlopen('https://encoding.spec.whatwg.org/' + p, timeout=60).read().decode('utf8')
def index(n): return [(int(a), int(b, 16)) for a, b in (l.split()[:2] for l in get(f'index-{n}.txt').split('\n') if l.strip() and not l.startswith('#'))]
def pack(b): c = zlib.compressobj(9, zlib.DEFLATED, -15); return c.compress(b) + c.flush()

groups = json.loads(get('encodings.json')); names = [e for g in groups for e in g['encodings']]; single = [e['name'] for g in groups if 'single-byte' in g['heading'] for e in g['encodings']]
TABLES = ['jis0208', 'jis0212', 'euc-kr', 'gb18030', 'big5', 'iso-2022-jp-katakana'] + [n.lower() for n in single if n != 'ISO-8859-8-I']
pieces = ['\n'.join(' '.join([e['name']] + [l for l in e['labels']]) for e in names).encode()]; far = []
for n in TABLES:
    l = index(n); t = [0] * (max(a for a, _ in l) + 1)
    for a, b in l:
        if b > 65535: assert n == 'big5' and b >> 16 == 2; far.append(a)
        t[a] = b & 65535
    d = [(b - a) & 65535 for a, b in zip([0] + t, t)]; pieces.append(bytes(x & 255 for x in d) + bytes(x >> 8 for x in d)); print(n, len(t), len(pack(pieces[-1])))
pieces.append(b''.join(struct.pack('<II', a, b) for a, b in index('gb18030-ranges'))); pieces.append(b''.join(struct.pack('<H', a) for a in far))
packed = [pack(p) for p in pieces]; out = struct.pack('<H', len(packed)) + b''.join(struct.pack('<I', len(p)) for p in packed) + b''.join(packed)
open(sys.argv[1], 'wb').write(out); print(len(out), 'bytes;', ' '.join(TABLES))
