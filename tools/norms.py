"""Makes rust/src/datos/normas.bin from the public files of the Unicode standard: how letters are taken apart and put together
(normal forms) and how the names of web sites are read (UTS #46).

python tools/norms.py 17.0.0 rust/src/datos/normas.bin

Inside, compressed (raw deflate): five lists of runs that cover every letter (how many, class): order of the marks, left out when putting
together, direction, joining, and state in a site name (0 valid, 1 ignored, 2 forbidden; 3 changed, and then into what);
and the letters that are taken apart: distance from the one before, how many and whether it only looks alike, and into what.
"""
import collections, re, struct, sys, urllib.request, zlib

ver, out = sys.argv[1:3]
TOP = 0x110000
def get(path): return urllib.request.urlopen(f'https://www.unicode.org/Public/{ver}/{path}', timeout=60).read().decode('utf8')
def rows(path):
    for l in get(path).splitlines():
        l = l.split('#')[0].strip()
        if l: yield [x.strip() for x in l.split(';')]
def span(s): a, _, b = s.partition('..'); return range(int(a, 16), int(b or a, 16) + 1)
def num(n):
    b = bytearray()
    while n > 127: b.append(n & 127 | 128); n >>= 7
    return bytes(b + bytes([n]))
def word(w, last):   # the letters of a text, each as its distance from the one before
    o = b''
    for c in w: d = c - last; o += num(d << 1 if d >= 0 else (-d << 1) - 1); last = c
    return o
def runs(l):
    o = b''; i = 0
    while i < TOP:
        k = i
        while k < TOP and l[k] == l[i]: k += 1
        o += num(k - i) + bytes([l[i]]); i = k
    return o

marks, apart = bytearray(TOP), {}
for r in rows('ucd/UnicodeData.txt'):
    c = int(r[0], 16); marks[c] = int(r[3])
    if r[5]: apart[c] = (r[5][0] == '<', [int(x, 16) for x in r[5].split() if x[0] != '<'])
never = bytearray(TOP)
for r in rows('ucd/DerivedNormalizationProps.txt'):
    if r[1] == 'Full_Composition_Exclusion':
        for c in span(r[0]): never[c] = 1
WAY = collections.defaultdict(lambda: 6, L=0, R=1, AL=1, AN=2, EN=3, NSM=4, ES=5, CS=5, ET=5, ON=5, BN=5)
way = bytearray(TOP)
for r in rows('ucd/extracted/DerivedBidiClass.txt'):
    for c in span(r[0]): way[c] = WAY[r[1]]
tie = bytearray(TOP)
for r in rows('ucd/extracted/DerivedJoiningType.txt'):
    for c in span(r[0]): tie[c] = {'D': 1, 'L': 2, 'R': 3, 'T': 4}.get(r[1], 0)
site = b''; last = [None, 0]; seen = 0
def flush():
    global site
    if last[1]: site += num(last[1]) + bytes([last[0]])
for r in rows('idna/IdnaMappingTable.txt'):
    for c in span(r[0]):
        assert c == seen, r; seen += 1
        if r[1] == 'mapped': flush(); last = [None, 0]; w = [int(x, 16) for x in r[2].split()]; site += num(1) + bytes([3, len(w)]) + word(w, c)
        else:
            k = {'valid': 0, 'deviation': 0, 'ignored': 1, 'disallowed': 2}[r[1]]
            if last[0] != k: flush(); last = [k, 0]
            last[1] += 1
flush(); assert seen == TOP
parts = b''; was = 0
for c in sorted(apart): like, w = apart[c]; parts += num(c - was) + bytes([len(w) << 1 | like]) + word(w, c); was = c
l = [runs(marks), runs(never), runs(way), runs(tie), site, parts]; print([len(x) for x in l], len(apart))
z = zlib.compressobj(9, zlib.DEFLATED, -15); b = b''.join(struct.pack('<I', len(x)) + x for x in l); b = z.compress(b) + z.flush(); open(out, 'wb').write(b); print(len(b), 'bytes')
