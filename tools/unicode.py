"""Makes rust/src/datos/unicode.bin from the public files of the Unicode standard.

python tools/unicode.py 17.0.0 rust/src/datos/unicode.bin

What is inside: number of sets; for each one its names and where it starts; then the sets (gaps between the points where
each one turns on and off), the strings of the emoji properties, each without what it shares with the one before, and the simple case folding.
"""
import collections, re, struct, sys, urllib.request

ver, out = sys.argv[1:3]
TOP = 0x110000
def get(path): return urllib.request.urlopen(f'https://www.unicode.org/Public/{ver}/{path}', timeout=60).read().decode('utf8')
def rows(path):
    for l in get(path).splitlines():
        l = l.split('#')[0].strip()
        if l: yield [x.strip() for x in l.split(';')]
def span(s): a, _, b = s.partition('..'); return int(a, 16), int(b or a, 16) + 1
def toggles(spans):
    r = []
    for a, b in sorted(spans):
        if r and r[-1] >= a: r[-1] = max(r[-1], b)
        else: r += [a, b]
    return r
def xor(a, b):
    c = collections.Counter(a); c.update(b); return sorted(x for x, n in c.items() if n % 2)
def num(n):
    b = bytearray()
    while n > 127: b.append(n & 127 | 128); n >>= 7
    return bytes(b + bytes([n]))
def gaps(l): return num(len(l)) + b''.join(num(b - a) for a, b in zip([0] + l, l))

BINARY = '''ASCII_Hex_Digit|AHex Alphabetic|Alpha Bidi_Control|Bidi_C Bidi_Mirrored|Bidi_M Case_Ignorable|CI Cased Changes_When_Casefolded|CWCF Changes_When_Casemapped|CWCM
Changes_When_Lowercased|CWL Changes_When_NFKC_Casefolded|CWKCF Changes_When_Titlecased|CWT Changes_When_Uppercased|CWU Dash Default_Ignorable_Code_Point|DI Deprecated|Dep Diacritic|Dia
Emoji Emoji_Component|EComp Emoji_Modifier|EMod Emoji_Modifier_Base|EBase Emoji_Presentation|EPres Extended_Pictographic|ExtPict Extender|Ext Grapheme_Base|Gr_Base Grapheme_Extend|Gr_Ext
Hex_Digit|Hex IDS_Binary_Operator|IDSB IDS_Trinary_Operator|IDST ID_Continue|IDC ID_Start|IDS Ideographic|Ideo Join_Control|Join_C Logical_Order_Exception|LOE Lowercase|Lower Math
Noncharacter_Code_Point|NChar Pattern_Syntax|Pat_Syn Pattern_White_Space|Pat_WS Quotation_Mark|QMark Radical Regional_Indicator|RI Sentence_Terminal|STerm Soft_Dotted|SD
Terminal_Punctuation|Term Unified_Ideograph|UIdeo Uppercase|Upper Variation_Selector|VS White_Space|space XID_Continue|XIDC XID_Start|XIDS'''.split()

sets = []   # (names, bytes)
found = collections.defaultdict(list)
for f in ['DerivedCoreProperties', 'PropList', 'emoji/emoji-data', 'extracted/DerivedBinaryProperties', 'DerivedNormalizationProps']:
    for r in rows(f'ucd/{f}.txt'):
        if len(r) == 2: found[r[1]].append(span(r[0]))
for n in BINARY: assert found[n.split('|')[0]], n; sets.append((n, gaps(toggles(found[n.split('|')[0]]))))

alias = {'gc': {}, 'sc': {}}
for r in rows('ucd/PropertyValueAliases.txt'):
    if r[0] in alias: alias[r[0]][r[1]] = r[1:]
gc = collections.defaultdict(list)
for r in rows('ucd/extracted/DerivedGeneralCategory.txt'): gc[r[1]].append(span(r[0]))
assert sum(b - a for l in gc.values() for a, b in l) == TOP
for short, l in alias['gc'].items():
    # the groups (L, M, P...) are left without letters of their own: the program adds up theirs
    sets.append(('gc=' + '|'.join(l), gaps(toggles(gc.get(short, [])))))
long = {l[1]: s for s, l in alias['sc'].items()}
sc = collections.defaultdict(list)
for r in rows('ucd/Scripts.txt'): sc[long[r[1]]].append(span(r[0]))
known = toggles(x for l in sc.values() for x in l); sc['Zzzz'] = list(zip([0] + known[1::2], known[::2] + [TOP])) if known[0] else list(zip(known[1::2], known[2::2] + [TOP]))
more = collections.defaultdict(list); told = []
for r in rows('ucd/ScriptExtensions.txt'):
    told.append(span(r[0]))
    for s in r[1].split(): more[s].append(span(r[0]))
told = toggles(told)
def minus(a, b):   # a and not b
    r = []; on = [False, False]; was = False
    for x, w in sorted([(x, 0) for x in a] + [(x, 1) for x in b]):
        on[w] = not on[w]; now = on[0] and not on[1]
        if now != was:
            if r and r[-1] == x: r.pop()
            else: r.append(x)
            was = now
    return r
for short, l in alias['sc'].items():
    own = toggles(sc.get(short, [])); ext = xor(minus(own, told), toggles(more.get(short, [])))
    sets.append(('sc=' + '|'.join(l), gaps(own))); sets.append(('scx=' + '|'.join(l), gaps(xor(own, ext))))   # scx: only what changes

strings = collections.defaultdict(list)
for f in ['emoji-sequences', 'emoji-zwj-sequences']:
    for r in rows(f'emoji/{f}.txt'):
        if '..' in r[0]: a, b = span(r[0]); l = [chr(x) for x in range(a, b)]
        else: l = [''.join(chr(int(x, 16)) for x in r[0].split())]
        strings[r[1]] += l
for n, l in strings.items():
    b = num(len(l)); last = b''
    for s in sorted(x.encode() for x in l):
        k = 0
        while k < min(len(s), len(last)) and s[k] == last[k]: k += 1
        b += bytes([k, len(s) - k]) + s[k:]; last = s
    sets.append(('str=' + n, b))

fold = []   # first, how many, step, difference
for r in rows('ucd/CaseFolding.txt'):
    if r[1] in 'CS':
        a = int(r[0], 16); d = int(r[2], 16) - a; f = fold[-1] if fold else None
        if f and f[3] == d and (f[1] == 1 and a - f[0] in (1, 2) or f[1] > 1 and a == f[0] + f[1] * f[2]): f[2] = (a - f[0]) // f[1]; f[1] += 1
        else: fold.append([a, 1, 1, d])
b = num(len(fold)); last = 0
for a, n, step, d in fold: b += num(a - last) + num(n * 2 + step - 1) + num(d * 2 if d >= 0 else -d * 2 - 1); last = a
sets.append(('fold', b))

head = b''; body = b''
for n, b in sets: n = n.encode(); head += bytes([len(n)]) + n + struct.pack('<I', len(body)); body += b
with open(out, 'wb') as f: f.write(struct.pack('<HI', len(sets), len(head)) + head + body)
print(ver, len(sets), 'sets', len(head) + len(body), 'bytes', {k: len(v) for k, v in strings.items()}, len(fold), 'folds')
