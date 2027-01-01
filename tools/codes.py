"""Writes rust/src/datos/signos.bin: the old text encodings that Windows knows by itself and the other systems do not.

Each table is: code page (u16), packed size (u32), deflate data with one u16 per character. Made from the codecs that come with Python.
"""
import os, struct, zlib
def one(c, b):
    try: s = b.decode(c)
    except UnicodeDecodeError: return 0
    return ord(s) if len(s) == 1 and ord(s) < 0x10000 else 0
out = b''
for page, codec, wide in [(1250, 'cp1250', 0), (1251, 'cp1251', 0), (28592, 'iso8859-2', 0), (28605, 'iso8859-15', 0), (20866, 'koi8-r', 0), (932, 'cp932', 1), (54936, 'gb18030', 1), (950, 'cp950', 1), (949, 'cp949', 1)]:
    l = [one(codec, bytes([a, b])) for a in range(0x81, 0xFF) for b in range(0x40, 0xFF)] if wide else [one(codec, bytes([a])) for a in range(128, 256)]
    z = zlib.compressobj(9, zlib.DEFLATED, -15); d = z.compress(struct.pack('<%dH' % len(l), *l)) + z.flush(); out += struct.pack('<HL', page, len(d)) + d
f = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'rust', 'src', 'datos', 'signos.bin'); open(f, 'wb').write(out); print(len(out), 'bytes')
