//! Descompresor Brotli (RFC 7932), que es como van comprimidas las letras de las webs.
//! `datos/brotli.bin` es la parte fija del formato: su lista de palabras (122 784 bytes), 121 maneras de cambiarlas (prefijo, qué hacer, sufijo) y los prefijos y sufijos.
use crate::webp::{Bits, Code};

static FIXED: &[u8; 123364] = include_bytes!("datos/brotli.bin");
const WORDS: usize = 122784;
/// Cuántas palabras hay de cada largo, desde 4 (como potencia de dos).
const MANY: [u32; 21] = [10, 10, 11, 11, 10, 10, 10, 10, 10, 9, 9, 8, 7, 7, 8, 7, 7, 6, 6, 5, 5];
const INS: [(usize, u32); 24] = [(0, 0), (1, 0), (2, 0), (3, 0), (4, 0), (5, 0), (6, 1), (8, 1), (10, 2), (14, 2), (18, 3), (26, 3), (34, 4), (50, 4), (66, 5), (98, 5), (130, 6), (194, 7), (322, 8), (578, 9), (1090, 10), (2114, 12), (6210, 14), (22594, 24)];
const COPY: [(usize, u32); 24] = [(2, 0), (3, 0), (4, 0), (5, 0), (6, 0), (7, 0), (8, 0), (9, 0), (10, 1), (12, 1), (14, 2), (18, 2), (22, 3), (30, 3), (38, 4), (54, 4), (70, 5), (102, 5), (134, 6), (198, 7), (326, 8), (582, 9), (1094, 10), (2118, 24)];
const BLOCK: [(usize, u32); 26] = [(1, 2), (5, 2), (9, 2), (13, 2), (17, 3), (25, 3), (33, 3), (41, 3), (49, 4), (65, 4), (81, 4), (97, 4), (113, 5), (145, 5), (177, 5), (209, 5), (241, 6), (305, 6), (369, 7), (497, 8), (753, 9), (1265, 10), (2289, 11), (4337, 12), (8433, 13), (16625, 24)];
/// Para cada 64 órdenes, de qué largos se parte al insertar y al copiar.
const CELL: [(usize, usize); 11] = [(0, 0), (0, 8), (0, 0), (0, 8), (8, 0), (8, 8), (0, 16), (16, 0), (8, 16), (16, 8), (16, 16)];

fn plus(r: &mut Bits, (base, extra): (usize, u32)) -> usize { base + r.get(extra) }
/// Un número de 1 a 256.
fn few(r: &mut Bits) -> usize { if r.get(1) == 0 { return 1; } let n = r.get(3) as u32; (1 << n) + 1 + r.get(n) }
/// Un código de prefijo para `n` palabras.
fn code(r: &mut Bits, n: usize) -> Option<Code> {
    let mut l = vec![0u8; n]; let skip = r.get(2);
    if skip == 1 {
        let k = r.get(2) + 1; let bits = usize::BITS - (n - 1).leading_zeros(); let mut s = [0; 4]; for i in 0..k { s[i] = r.get(bits); if s[i] >= n || s[..i].contains(&s[i]) { return None; } }
        let lens: &[u8] = match k { 1 => &[1], 2 => &[1, 1], 3 => &[1, 2, 2], _ => if r.get(1) == 0 { &[2; 4] } else { &[1, 2, 3, 3] } }; for (&s, &k) in s.iter().zip(lens) { l[s] = k; } return Code::new(&l);
    }
    let (mut c, mut space) = ([0u8; 18], 32i32); for i in [1, 2, 3, 4, 0, 5, 17, 6, 16, 7, 8, 9, 10, 11, 12, 13, 14, 15].into_iter().skip(skip) { if space <= 0 { break; } let v = match r.get(2) { 0 => 0, 1 => 4, 2 => 3, _ => if r.get(1) == 0 { 2 } else if r.get(1) == 0 { 1 } else { 5 } }; c[i] = v; if v > 0 { space -= 32 >> v; } }
    let c = Code::new(&c)?; let (mut i, mut space, mut prev, mut rep, mut rlen) = (0, 32768i32, 8u8, 0usize, 0u8);
    while i < n && space > 0 {
        let s = r.sym(&c); if r.over() { return None; } if s < 16 { l[i] = s as u8; i += 1; rep = 0; if s > 0 { prev = s as u8; space -= 32768 >> s; } continue; }
        let (bits, v) = if s == 16 { (2, prev) } else { (3, 0) }; if v != rlen { rep = 0; rlen = v; } let old = rep; if rep > 0 { rep = (rep - 2) << bits; } rep += r.get(bits) + 3; let k = rep - old; if i + k > n { return None; } l[i..i + k].fill(v); i += k; if v > 0 { space -= (k as i32) << (15 - v); }
    }
    (space == 0).then(|| Code::new(&l))?
}
/// Qué código toca en cada caso.
fn chart(r: &mut Bits, size: usize) -> Option<(usize, Vec<u8>)> {
    let n = few(r); let mut m = vec![0u8; size]; if n < 2 { return Some((n, m)); } let max = if r.get(1) == 0 { 0 } else { r.get(4) + 1 }; let c = code(r, n + max)?; let mut i = 0;
    while i < size { let s = r.sym(&c); if r.over() { return None; } if s == 0 { i += 1; } else if s <= max { i += (1 << s) + r.get(s as u32); if i > size { return None; } } else { m[i] = (s - max) as u8; i += 1; } }
    if r.get(1) == 1 { let mut l: [u8; 256] = std::array::from_fn(|i| i as u8); for x in &mut m { let k = *x as usize; let v = l[k]; l.copy_within(..k, 1); l[0] = v; *x = v; } } Some((n, m))
}
/// Los bloques de una de las tres cosas que hay: letras, órdenes y distancias.
struct Turn { n: usize, codes: Option<(Code, Code)>, now: usize, was: usize, left: usize }
impl Turn {
    fn new(r: &mut Bits) -> Option<Turn> { let n = few(r); let mut t = Turn { n, codes: None, now: 0, was: 1, left: usize::MAX }; if n > 1 { let (a, b) = (code(r, n + 2)?, code(r, 26)?); let k = r.sym(&b); t.left = plus(r, BLOCK[k]); t.codes = Some((a, b)); } Some(t) }
    /// Uno más; dice de qué tipo.
    #[inline(always)] fn next(&mut self, r: &mut Bits) -> usize {
        if self.left == 0 { if let Some((a, b)) = &self.codes { let t = match r.sym(a) { 0 => self.was, 1 => (self.now + 1) % self.n, s => s - 2 }; self.was = self.now; self.now = t; let k = r.sym(b); self.left = plus(r, BLOCK[k]); } } self.left -= 1; self.now
    }
}
/// Lo que dicen de una letra las dos anteriores.
fn context(mode: u8, a: u8, b: u8) -> usize {
    const LAST: &[u8; 96] = b"\x08\x0c\x10\x0c\x0c\x14\x0c\x10\x18\x1c\x0c\x0c\x20\x0c\x24\x0c\x2c\x2c\x2c\x2c\x2c\x2c\x2c\x2c\x2c\x2c\x20\x20\x18\x28\x1c\x0c\x0c\x30444044404444404444404444\x34\x18\x0c\x1c\x0c\x0c\x0c8<<<8<<<8<<<<<8<<<<<8<<<<<\x18\x0c\x1c\x0c\0";
    let big = |c: u8| match c { 0 => 0, 1..16 => 1, 16..64 => 2, 64..128 => 3, 128..192 => 4, 192..240 => 5, 240..=254 => 6, _ => 7 };
    match mode { 0 => a as usize & 63, 1 => a as usize >> 2, 2 => { let x = match a { 9 | 10 | 13 => 4, 0..32 => 0, 32..128 => LAST[a as usize - 32], 128..192 => a & 1, _ => 2 | a & 1 }; let y = match b { b'0'..=b'9' | b'A'..=b'Z' | 224.. => 2, b'a'..=b'z' => 3, 33..127 => 1, _ => 0 }; (x | y) as usize } _ => big(a) << 3 | big(b) }
}
/// Una palabra de la lista, cambiada como toque.
fn word(o: &mut Vec<u8>, len: usize, id: usize) -> Option<()> {
    let bits = *MANY.get(len.checked_sub(4)?)?; let (i, t) = (id & ((1 << bits) - 1), id >> bits); let at: usize = (0..len - 4).map(|k| (k + 4) << MANY[k]).sum::<usize>() + i * len; let mut w = &FIXED[at..at + len]; let t = FIXED[WORDS..WORDS + 363].get(t * 3..t * 3 + 3)?;
    let part = |k: u8| { let mut s = &FIXED[WORDS + 363..]; for _ in 0..k { s = &s[1 + s[0] as usize..]; } &s[1..1 + s[0] as usize] }; let op = t[1] as usize; o.extend(part(t[0])); if (1..10).contains(&op) { w = &w[..len.saturating_sub(op)]; } if op > 11 { w = &w[(op - 11).min(len)..]; } let s = o.len(); o.extend(w);
    if op == 10 || op == 11 { let w = &mut o[s..]; let mut i = 0; while i < w.len() { let n = match w[i] { c @ 0..0xC0 => { if c.is_ascii_lowercase() { w[i] ^= 32; } 1 } 0xC0..0xE0 => { if let Some(c) = w.get_mut(i + 1) { *c ^= 32; } 2 } _ => { if let Some(c) = w.get_mut(i + 2) { *c ^= 5; } 3 } }; if op == 10 { break; } i += n; } } o.extend(part(t[2])); Some(())
}
/// Lo descomprime entero, si no pasa de `max` bytes.
pub fn unpack(b: &[u8], max: usize) -> Option<Vec<u8>> {
    let r = &mut Bits::new(b); let mut o: Vec<u8> = vec![]; let win = if r.get(1) == 0 { 16 } else { match r.get(3) { 0 => match r.get(3) { 0 => 17, 1 => return None, m => 8 + m }, n => 17 + n } }; let win = (1usize << win) - 16; let mut ring = [4usize, 11, 15, 16];   // las cuatro últimas distancias, la última primero
    loop {
        let last = r.get(1) == 1; if last && r.get(1) == 1 { return (!r.over()).then_some(o); } let k = r.get(2); if k == 3 { if r.get(1) == 1 { return None; } let n = r.get(2) as u32; let n = if n > 0 { r.get(n * 8) + 1 } else { 0 }; r.align(); for _ in 0..n { r.get(8); if r.over() { return None; } } if last { return Some(o); } continue; }
        let len = r.get(16 + 4 * k as u32) + 1; if r.over() || o.len() + len > max { return None; } let end = o.len() + len; if !last && r.get(1) == 1 { r.align(); while o.len() < end { o.push(r.get(8) as u8); if r.over() { return None; } } continue; }
        let (mut tl, mut ti, mut td) = (Turn::new(r)?, Turn::new(r)?, Turn::new(r)?); let post = r.get(2) as u32; let direct = r.get(4) << post; let modes: Vec<u8> = (0..tl.n).map(|_| r.get(2) as u8).collect();
        let (nl, ml) = chart(r, 64 * tl.n)?; let (nd, md) = chart(r, 4 * td.n)?; let mut codes = |k: usize, n: usize| (0..k).map(|_| code(r, n)).collect::<Option<Vec<Code>>>(); let (cl, ci, cd) = (codes(nl, 256)?, codes(ti.n, 704)?, codes(nd, 16 + direct + (48 << post))?);
        while o.len() < end {
            let t = ti.next(r); let cmd = r.sym(&ci[t]); let cell = CELL[cmd >> 6]; let ins = plus(r, INS[cell.0 + (cmd >> 3 & 7)]); let copy = plus(r, COPY[cell.1 + (cmd & 7)]); if r.over() || o.len() + ins > end { return None; }
            for _ in 0..ins { let t = tl.next(r); let n = o.len(); let (a, b) = (if n > 0 { o[n - 1] } else { 0 }, if n > 1 { o[n - 2] } else { 0 }); let c = r.sym(&cl[ml[t * 64 + context(modes[t], a, b)] as usize]); o.push(c as u8); } if r.over() { return None; } if o.len() == end { break; }
            let d = if cmd < 128 { 0 } else { let t = td.next(r); r.sym(&cd[md[t * 4 + (copy - 2).min(3)] as usize]) };
            let dist = match d { 0..4 => ring[d], 4..16 => { let (x, k) = if d < 10 { (ring[0], d - 4) } else { (ring[1], d - 10) }; let s = k / 2 + 1; if k % 2 == 0 { x.checked_sub(s)? } else { x + s } } _ if d < 16 + direct => d - 15, _ => { let d = d - direct - 16; let h = d >> post; let bits = 1 + (h >> 1) as u32; (((2 + (h & 1)) << bits) - 4 + r.get(bits) << post) + (d & ((1 << post) - 1)) + direct + 1 } };
            let far = win.min(o.len()); if dist == 0 || r.over() { return None; } if dist > far { word(&mut o, copy, dist - far - 1)?; if o.len() > end { return None; } continue; }
            if d != 0 { ring.copy_within(..3, 1); ring[0] = dist; } if o.len() + copy > end { return None; } let s = o.len() - dist; if dist >= copy { o.extend_from_within(s..s + copy); } else { for i in s..s + copy { o.push(o[i]); } }
        }
        if last { return Some(o); }
    }
}
