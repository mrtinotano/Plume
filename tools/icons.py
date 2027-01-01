"""Draws the toolbar icons used on every system except Windows and writes rust/src/datos/iconos.ttf.

No font library: the few TrueType tables an icon font needs are written here by hand.
"""
import math, os, struct
EM, T = 1000, 74   # square, stroke width

def area(p): return sum(a[0] * b[1] - b[0] * a[1] for a, b in zip(p, p[1:] + p[:1]))
def solid(p): return [p if area(p) < 0 else p[::-1]]          # clockwise: filled
def hole(p): return [p if area(p) > 0 else p[::-1]]           # counter-clockwise: cut out
def arc(x, y, r, a=0, b=360, n=None, ry=None):
    n = n or max(6, int(abs(b - a) / 15)); full = abs(b - a) == 360
    return [(x + r * math.cos(math.radians(a + (b - a) * i / n)), y + (ry or r) * math.sin(math.radians(a + (b - a) * i / n))) for i in range(n + (not full))]
def line(p, closed=False, w=T):
    out = []
    for (x0, y0), (x1, y1) in zip(p, p[1:] + (p[:1] if closed else [])):
        d = math.hypot(x1 - x0, y1 - y0)
        if d: nx, ny = -(y1 - y0) / d * w / 2, (x1 - x0) / d * w / 2; out += solid([(x0 + nx, y0 + ny), (x1 + nx, y1 + ny), (x1 - nx, y1 - ny), (x0 - nx, y0 - ny)])
    for x, y in p: out += solid(arc(x, y, w / 2, n=10))
    return out
def box(x, y, w, h): return [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
star = [(500 + (430 if i % 2 == 0 else 178) * math.sin(math.pi * i / 5), 470 + (430 if i % 2 == 0 else 178) * math.cos(math.pi * i / 5)) for i in range(10)]
shield = [(500, 930), (850, 800), (850, 500), (800, 330), (690, 190), (500, 70), (310, 190), (200, 330), (150, 500), (150, 800)]
speaker = solid([(90, 360), (250, 360), (470, 160), (470, 840), (250, 640), (90, 640)])
puzzle = (solid([(120, 90), (760, 90), (760, 310), *arc(790, 410, 110, -120, 120, 10), (760, 510), (760, 730), (540, 730), *arc(440, 760, 110, -30, 210, 10), (340, 730), (120, 730)])
          + hole(arc(120, 410, 90, -90, 90, 10)))
ICONS = {
    0xE710: line([(500, 120), (500, 880)]) + line([(120, 500), (880, 500)]),
    0xE711: line([(170, 170), (830, 830)]) + line([(170, 830), (830, 170)]),
    0xE712: sum((solid(arc(x, 500, 75)) for x in (180, 500, 820)), []),
    0xE72A: line([(110, 500), (890, 500)]) + line([(560, 830), (890, 500), (560, 170)]),
    0xE72B: line([(110, 500), (890, 500)]) + line([(440, 830), (110, 500), (440, 170)]),
    0xE72C: line(arc(500, 480, 350, 60, 385)) + line([(850, 930), (700, 790), (880, 690)][1:] + [(840, 900)]),
    0xE72E: solid(box(190, 90, 620, 470)) + line([(300, 540), (300, 690), *arc(500, 690, 200, 180, 0), (700, 540)]),
    0xE734: line(star, True, 62), 0xE735: solid(star), 0xE73E: line([(120, 490), (390, 220), (880, 760)]),
    0xE74F: speaker + line([(620, 380), (880, 640)]) + line([(620, 640), (880, 380)]),
    0xE767: speaker + line(arc(470, 500, 210, -45, 45)) + line(arc(470, 500, 390, -45, 45)),
    0xE76B: line([(650, 880), (300, 500), (650, 120)]), 0xE76C: line([(350, 880), (700, 500), (350, 120)]),
    0xE70D: line([(120, 650), (500, 300), (880, 650)]), 0xE70E: line([(120, 350), (500, 700), (880, 350)]),
    0xE708: solid(arc(500, 500, 400, 100, 350) + arc(640, 640, 330, -30, -240)),
    0xE774: line(arc(500, 500, 400), True, 62) + line(arc(500, 500, 180, ry=400), True, 62) + line([(100, 500), (900, 500)], w=62),
    0xE787: line(box(120, 110, 760, 690), True) + line([(120, 620), (880, 620)]) + line([(320, 800), (320, 910)]) + line([(680, 800), (680, 910)]),
    0xE81C: line(arc(520, 490, 370, 170, -150)) + line([(60, 640), (150, 480), (290, 610)]) + line([(520, 710), (520, 470), (680, 380)]),
    0xE895: line(arc(500, 500, 350, 20, 160)) + line(arc(500, 500, 350, 200, 340)) + line([(640, 620), (830, 620), (840, 800)]) + line([(360, 380), (170, 380), (160, 200)]),
    0xE896: line([(500, 900), (500, 290)]) + line([(230, 540), (500, 270), (770, 540)]) + line([(140, 100), (860, 100)]),
    0xE8D7: line(arc(310, 500, 200), True) + line([(510, 500), (900, 500), (900, 340)]) + line([(730, 500), (730, 370)]),
    0xEA18: solid(shield), 0xEA86: puzzle,
    0xEA8F: solid([(150, 230), (850, 230), (760, 360), (740, 620), *arc(500, 620, 240, 0, 180), (240, 360)]) + solid(arc(500, 190, 110, 180, 360)),
    0xE121: line(arc(500, 500, 400), True, 62) + line([(500, 760), (500, 480), (690, 390)], w=62),
}

def glyph(cs):
    cs = [[(round(x), round(y)) for x, y in c] for c in cs]
    if not cs: return b''
    xs, ys = [p[0] for c in cs for p in c], [p[1] for c in cs for p in c]; out = struct.pack('>5h', len(cs), min(xs), min(ys), max(xs), max(ys)); n = -1
    for c in cs: n += len(c); out += struct.pack('>H', n)
    out += struct.pack('>H', 0) + b'\1' * (n + 1)
    for k in (0, 1):
        last = 0
        for c in cs:
            for p in c: out += struct.pack('>h', p[k] - last); last = p[k]
    return out + b'\0' * (-len(out) % 4)
codes = sorted(ICONS); glyphs = [b''] + [glyph(ICONS[c]) for c in codes]; loca = [0]
for g in glyphs: loca.append(loca[-1] + len(g))
n = len(glyphs); most = max(sum(map(len, c)) for c in ICONS.values()); seg = [(c, c, (i + 1 - c) & 0xFFFF) for i, c in enumerate(codes)] + [(0xFFFF, 0xFFFF, 1)]; k = len(seg); e = int(math.log2(k))
cmap = struct.pack('>HHHHL', 0, 1, 3, 1, 12) + struct.pack('>7H', 4, 16 + 8 * k, 0, 2 * k, 2 << e, e, 2 * k - (2 << e)) + b''.join(struct.pack('>H', s[1]) for s in seg) + b'\0\0' + b''.join(struct.pack('>H', s[0]) for s in seg) + b''.join(struct.pack('>H', s[2]) for s in seg) + b'\0\0' * k
names = [(1, 'Plume Icons'), (2, 'Regular'), (4, 'Plume Icons'), (6, 'PlumeIcons')]; text = b''; rec = b''
for i, s in names: b = s.encode('utf-16-be'); rec += struct.pack('>6H', 3, 1, 0x409, i, len(b), len(text)); text += b
tables = {
    b'OS/2': struct.pack('>HhHHH', 4, EM, 400, 5, 0) + b'\0' * 20 + b'\0\0' + b'\0' * 10 + b'\0' * 16 + b'PLUM' + struct.pack('>HHHhhhHH', 0x40, codes[0], codes[-1], EM, 0, 0, EM, 0) + b'\0' * 18,
    b'cmap': cmap, b'glyf': b''.join(glyphs), b'loca': b''.join(struct.pack('>L', v) for v in loca), b'hmtx': struct.pack('>Hh', EM, 0) * n,
    b'head': struct.pack('>LLLLHHqqhhhhHHhhh', 0x10000, 0x10000, 0, 0x5F0F3CF5, 3, EM, 0, 0, 0, 0, EM, EM, 0, 8, 2, 1, 0), b'hhea': struct.pack('>LhhhHhhhhhhhhhhhH', 0x10000, EM, 0, 0, EM, 0, 0, EM, 1, 0, 0, 0, 0, 0, 0, 0, n),
    b'maxp': struct.pack('>LH13H', 0x10000, n, most, max(map(len, ICONS.values())), 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0), b'name': struct.pack('>3H', 0, len(names), 6 + len(rec)) + rec + text, b'post': struct.pack('>LLhhLLLLL', 0x30000, 0, 0, 0, 0, 0, 0, 0, 0)}
def total(b): b += b'\0' * (-len(b) % 4); return sum(struct.unpack('>%dL' % (len(b) // 4), b)) & 0xFFFFFFFF
m = len(tables); e = int(math.log2(m)); head = struct.pack('>LHHHH', 0x10000, m, 16 << e, e, 16 * m - (16 << e)); at = 12 + 16 * m; body = b''
for t in sorted(tables): b = tables[t]; head += t + struct.pack('>LLL', total(b), at + len(body), len(b)); body += b + b'\0' * (-len(b) % 4)
f = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'rust', 'src', 'datos', 'iconos.ttf'); open(f, 'wb').write(head + body); print(len(head + body), 'bytes,', n - 1, 'icons')
