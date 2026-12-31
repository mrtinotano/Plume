//! Páginas escaneadas en blanco y negro (JBIG2): letras que se guardan una vez y se repiten, tramas de grises y dibujos sueltos.
use super::{fax, jpx::Mq};
use crate::ttf::{b2, b4};
use crate::util::Map;
use std::rc::Rc;

/// Un dibujo de un bit por punto; 1 es negro.
struct Bit { w: usize, h: usize, row: usize, b: Vec<u8> }
impl Bit {
    /// `left`: los puntos que quedan por gastar en todo el archivo, para que uno hecho con mala idea no acabe con la memoria.
    fn new(w: usize, h: usize, left: &mut i64) -> Option<Bit> { *left -= (w as i64 + 8).checked_mul(h as i64 + 1).filter(|n| *n < 1 << 40)?; if *left < 0 { return None; } let row = w.div_ceil(8); Some(Bit { w, h, row, b: vec![0; row * h] }) }
    fn get(&self, x: i32, y: i32) -> usize { if x < 0 || y < 0 || x as usize >= self.w || y as usize >= self.h { 0 } else { (self.b[y as usize * self.row + (x as usize >> 3)] >> (7 - (x & 7)) & 1) as usize } }
    /// Pone otro encima: 0 suma, 1 deja lo común, 2 invierte, 3 lo contrario, 4 sustituye.
    fn put(&mut self, s: &Bit, x: i64, y: i64, op: u8) {
        if x >= self.w as i64 || x <= -(s.w as i64) || s.w == 0 { return; } let mix = |d: &mut u8, v: u8, m: u8| *d = match op { 0 => *d | v & m, 1 => *d & (v | !m), 2 => *d ^ v & m, 3 => *d & !m | !(*d ^ v) & m, _ => *d & !m | v & m };
        for j in (-y).max(0)..(s.h as i64).min(self.h as i64 - y) {
            let a = &s.b[j as usize * s.row..][..s.row]; let d = &mut self.b[(y + j) as usize * self.row..][..self.row];
            for i in ((-x).max(0) / 8) as usize..s.row { let p = x + i as i64 * 8; if p >= self.w as i64 { break; } let mut m = if i + 1 == s.row && s.w & 7 != 0 { 0xFFu8 << (8 - (s.w & 7)) } else { 0xFF }; let mut v = a[i]; let (k, sh) = if p < 0 { m <<= -p; v <<= -p; (0, 0) } else { ((p >> 3) as usize, (p & 7) as u32) }; mix(&mut d[k], v >> sh, m >> sh); if sh > 0 && k + 1 < d.len() { mix(&mut d[k + 1], v << (8 - sh), m << (8 - sh)); } }
        }
    }
}

// ---------- los dos dibujos básicos ----------
type At = Vec<(i32, i32)>;
fn spots(b: &[u8], i: &mut usize, n: usize) -> Option<At> { let v = b.get(*i..*i + n * 2)?.chunks_exact(2).map(|c| (c[0] as i8 as i32, c[1] as i8 as i32)).collect(); *i += n * 2; Some(v) }
/// Punto a punto, adivinando cada uno por los de alrededor. `same`: una línea puede decir que es igual que la de antes.
fn generic(m: &mut Mq, cx: &mut [u8], (w, h): (usize, usize), t: usize, same: bool, at: &[(i32, i32)], skip: Option<&Bit>, left: &mut i64) -> Option<Bit> {
    let mut o = Bit::new(w, h, left)?; let (n2, r2, n1, r1, n0, twin) = [(5, 2, 7, 3, 4, 0x9B25), (4, 2, 6, 3, 3, 0x795), (3, 1, 5, 2, 2, 0xE5), (0, 0, 6, 2, 4, 0x195)][t]; let home = [&[(3, -1, 4), (-3, -1, 10), (2, -2, 11), (-2, -2, 15)][..], &[(3, -1, 3)], &[(2, -1, 2)], &[(2, -1, 4)]][t];
    let odd: Vec<(i32, i32, u32)> = at.iter().zip(home).filter(|(a, h)| **a != (h.0, h.1)).map(|(a, h)| (a.0, a.1, h.2)).collect(); let (mut p2, mut p1, mut p0) = (vec![0u8; w + 8], vec![0u8; w + 8], vec![0u8; w + 8]); let mut ltp = false;
    for y in 0..h {
        if same { ltp ^= m.bit(&mut cx[twin]) == 1; } if ltp { if y > 0 { o.b.copy_within((y - 1) * o.row..y * o.row, y * o.row); } p2.copy_from_slice(&p1); continue; }
        let (mut a, mut b, mut c) = (0, 0, 0); for v in &p2[..r2] { a = a << 1 | *v as usize; } for v in &p1[..r1] { b = b << 1 | *v as usize; }
        for x in 0..w {
            if n2 > 0 { a = (a << 1 | p2[x + r2] as usize) & ((1 << n2) - 1); } b = (b << 1 | p1[x + r1] as usize) & ((1 << n1) - 1); let mut k = a << (n1 + n0) | b << n0 | c;
            for &(dx, dy, s) in &odd { let v = if dy == 0 { let i = x as i32 + dx; if dx < 0 && i >= 0 { p0[i as usize] as usize } else { 0 } } else { o.get(x as i32 + dx, y as i32 + dy) }; k = k & !(1 << s) | v << s; }
            let v = if skip.is_some_and(|s| s.get(x as i32, y as i32) == 1) { 0 } else { m.bit(&mut cx[k]) }; p0[x] = v; c = (c << 1 | v as usize) & ((1 << n0) - 1);
        }
        for (d, s) in o.b[y * o.row..][..o.row].iter_mut().zip(p0.chunks(8)) { *d = s.iter().fold(0, |a, v| a << 1 | v); } if w & 7 != 0 { o.b[(y + 1) * o.row - 1] &= 0xFFu8 << (8 - (w & 7)); }
        std::mem::swap(&mut p2, &mut p1); std::mem::swap(&mut p1, &mut p0); if m.dry() { break; }
    } Some(o)
}
/// Un retoque de otro dibujo parecido, corrido `dx` y `dy`.
fn refine(m: &mut Mq, cx: &mut [u8], (w, h): (usize, usize), t: u8, r: &Bit, (dx, dy): (i32, i32), same: bool, at: &[(i32, i32)], left: &mut i64) -> Option<Bit> {
    let mut o = Bit::new(w, h, left)?; let (mut near, mut far) = if t == 0 { (vec![(0, -1), (1, -1), (-1, 0)], vec![(0, -1), (1, -1), (-1, 0), (0, 0), (1, 0), (-1, 1), (0, 1), (1, 1)]) } else { (vec![(-1, -1), (0, -1), (1, -1), (-1, 0)], vec![(0, -1), (-1, 0), (0, 0), (1, 0), (0, 1), (1, 1)]) }; if t == 0 { near.push(*at.first()?); far.push(*at.get(1)?); }
    let twin = if t == 0 { 0x20 } else { 8 }; let mut ltp = false;
    for y in 0..h as i32 { if same { ltp ^= m.bit(&mut cx[twin]) == 1; } for x in 0..w as i32 {
        let (u, v) = (x - dx, y - dy); let all = if ltp { let c = r.get(u, v); (-1..2).all(|j| (-1..2).all(|i| r.get(u + i, v + j) == c)).then_some(c as u8) } else { None };
        let c = all.unwrap_or_else(|| { let k = near.iter().fold(0, |k, p| k << 1 | o.get(x + p.0, y + p.1)); m.bit(&mut cx[far.iter().fold(k, |k, p| k << 1 | r.get(u + p.0, v + p.1))]) }); o.b[y as usize * o.row + (x as usize >> 3)] |= c << (7 - (x & 7));
    } if m.dry() { break; } } Some(o)
}

// ---------- los números ----------
struct Raw<'a> { b: &'a [u8], i: usize }
impl Raw<'_> { fn get(&mut self, n: u32) -> u32 { let mut o = 0; for _ in 0..n { o = o << 1 | (self.b.get(self.i >> 3).copied().unwrap_or(0) >> (7 - (self.i & 7)) & 1) as u32; self.i += 1; } o } /** el byte por el que va, sin dejar ninguno a medias */ fn byte(&mut self) -> usize { self.i = (self.i + 7) & !7; self.i >> 3 } }
/// Desde qué número, cuántos bits tiene el código y cuántos vienen detrás: 32 es «de aquí para arriba», 33 «para abajo» y 34 «ninguno».
type Row = (i32, u32, u32);
struct Table { m: Map<(u32, u32), usize>, l: Vec<Row> }
impl Table {
    fn new(l: Vec<Row>) -> Table { let mut m = Map::default(); let mut c = 0u32; for n in 1..=32 { c <<= 1; for (i, r) in l.iter().enumerate() { if r.1 == n { m.insert((n, c), i); c = c.wrapping_add(1); } } } Table { m, l } }
    fn read(&self, r: &mut Raw) -> Option<i32> { let mut c = 0; for n in 1..=32 { c = c << 1 | r.get(1); if let Some(&i) = self.m.get(&(n, c)) { let (low, _, n) = self.l[i]; return match n { 34 => None, 33 => Some(low.wrapping_sub(r.get(32) as i32)), n => Some(low.wrapping_add(r.get(n) as i32)) }; } } None }
    /// Una que trae el propio archivo.
    fn own(b: &[u8]) -> Option<Table> { let f = *b.first()? as u32; let (ps, rs) = ((f >> 1 & 7) + 1, (f >> 4 & 7) + 1); let (low, high) = (b4(b, 1) as u32 as i32, b4(b, 5) as u32 as i32); let mut r = Raw { b: b.get(9..)?, i: 0 }; let mut l = vec![]; let mut at = low as i64; while at < high as i64 { if l.len() > 100_000 || r.i > r.b.len() * 8 { return None; } let (p, n) = (r.get(ps), r.get(rs)); if n > 31 { return None; } l.push((at as i32, p, n)); at += 1i64 << n; } l.push((low.wrapping_sub(1), r.get(ps), 33)); l.push((at as i32, r.get(ps), 32)); if f & 1 == 1 { l.push((0, r.get(ps), 34)); } Some(Table::new(l)) }
}
const STD: [&[Row]; 15] = [
    &[(0, 1, 4), (16, 2, 8), (272, 3, 16), (65808, 3, 32)], &[(0, 1, 0), (1, 2, 0), (2, 3, 0), (3, 4, 3), (11, 5, 6), (75, 6, 32), (0, 6, 34)], &[(-256, 8, 8), (0, 1, 0), (1, 2, 0), (2, 3, 0), (3, 4, 3), (11, 5, 6), (-257, 8, 33), (75, 7, 32), (0, 6, 34)],
    &[(1, 1, 0), (2, 2, 0), (3, 3, 0), (4, 4, 3), (12, 5, 6), (76, 5, 32)], &[(-255, 7, 8), (1, 1, 0), (2, 2, 0), (3, 3, 0), (4, 4, 3), (12, 5, 6), (-256, 7, 33), (76, 6, 32)],
    &[(-2048, 5, 10), (-1024, 4, 9), (-512, 4, 8), (-256, 4, 7), (-128, 5, 6), (-64, 5, 5), (-32, 4, 5), (0, 2, 7), (128, 3, 7), (256, 3, 8), (512, 4, 9), (1024, 4, 10), (-2049, 6, 33), (2048, 6, 32)], &[(-1024, 4, 9), (-512, 3, 8), (-256, 4, 7), (-128, 5, 6), (-64, 5, 5), (-32, 4, 5), (0, 4, 5), (32, 5, 5), (64, 5, 6), (128, 4, 7), (256, 3, 8), (512, 3, 9), (1024, 3, 10), (-1025, 5, 33), (2048, 5, 32)],
    &[(-15, 8, 3), (-7, 9, 1), (-5, 8, 1), (-3, 9, 0), (-2, 7, 0), (-1, 4, 0), (0, 2, 1), (2, 5, 0), (3, 6, 0), (4, 3, 4), (20, 6, 1), (22, 4, 4), (38, 4, 5), (70, 5, 6), (134, 5, 7), (262, 6, 7), (390, 7, 8), (646, 6, 10), (-16, 9, 33), (1670, 9, 32), (0, 2, 34)],
    &[(-31, 8, 4), (-15, 9, 2), (-11, 8, 2), (-7, 9, 1), (-5, 7, 1), (-3, 4, 1), (-1, 3, 1), (1, 3, 1), (3, 5, 1), (5, 6, 1), (7, 3, 5), (39, 6, 2), (43, 4, 5), (75, 4, 6), (139, 5, 7), (267, 5, 8), (523, 6, 8), (779, 7, 9), (1291, 6, 11), (-32, 9, 33), (3339, 9, 32), (0, 2, 34)],
    &[(-21, 7, 4), (-5, 8, 0), (-4, 7, 0), (-3, 5, 0), (-2, 2, 2), (2, 5, 0), (3, 6, 0), (4, 7, 0), (5, 8, 0), (6, 2, 6), (70, 5, 5), (102, 6, 5), (134, 6, 6), (198, 6, 7), (326, 6, 8), (582, 6, 9), (1094, 6, 10), (2118, 7, 11), (-22, 8, 33), (4166, 8, 32), (0, 2, 34)],
    &[(1, 1, 0), (2, 2, 1), (4, 4, 0), (5, 4, 1), (7, 5, 1), (9, 5, 2), (13, 6, 2), (17, 7, 2), (21, 7, 3), (29, 7, 4), (45, 7, 5), (77, 7, 6), (141, 7, 32)], &[(1, 1, 0), (2, 2, 0), (3, 3, 1), (5, 5, 0), (6, 5, 1), (8, 6, 1), (10, 7, 0), (11, 7, 1), (13, 7, 2), (17, 7, 3), (25, 7, 4), (41, 8, 5), (73, 8, 32)],
    &[(1, 1, 0), (2, 3, 0), (3, 4, 0), (4, 5, 0), (5, 4, 1), (7, 3, 3), (15, 6, 1), (17, 6, 2), (21, 6, 3), (29, 6, 4), (45, 6, 5), (77, 7, 6), (141, 7, 32)], &[(-2, 3, 0), (-1, 3, 0), (0, 1, 0), (1, 3, 0), (2, 3, 0)], &[(-24, 7, 4), (-8, 6, 2), (-4, 5, 1), (-2, 4, 0), (-1, 3, 0), (0, 1, 0), (1, 3, 0), (2, 4, 0), (3, 5, 1), (5, 6, 2), (9, 7, 4), (-25, 7, 33), (25, 7, 32)],
];
fn std(k: usize) -> Rc<Table> { Rc::new(Table::new(STD[k - 1].to_vec())) }
/// La que se pide de las de siempre, o la siguiente de las del archivo.
fn pick(v: usize, l: &[usize], own: &mut std::slice::Iter<Rc<Table>>) -> Option<Rc<Table>> { match l.get(v) { Some(&k) => Some(std(k)), None => own.next().cloned() } }
/// Cuántos bits hacen falta para numerar tantos.
fn width(n: usize) -> u32 { if n < 2 { 0 } else { usize::BITS - (n - 1).leading_zeros() } }
/// De donde salen los números de una región: con tablas o con el descompresor aritmético.
struct Tap<'a> { huff: bool, m: Mq<'a>, cx: Vec<[u8; 512]>, id: Vec<u8>, gr: Vec<u8>, r: Raw<'a> }
const DT: usize = 0; const FS: usize = 1; const DS: usize = 2; const IT: usize = 8; const RI: usize = 9; const DH: usize = 10; const DW: usize = 11; const EX: usize = 12; const AI: usize = 13;
impl<'a> Tap<'a> {
    fn new(huff: bool, b: &'a [u8], len: u32) -> Tap<'a> { Tap { huff, m: Mq::new(b), cx: vec![[0; 512]; 14], id: vec![0; if huff { 0 } else { 2 << len }], gr: vec![0; 1 << 13], r: Raw { b, i: 0 } } }
    fn int(&mut self, k: usize, t: Option<&Rc<Table>>) -> Option<i32> {
        if self.huff { return t?.read(&mut self.r); } let mut p = 1usize; let c = &mut self.cx[k]; let m = &mut self.m; let mut bit = || { let d = m.bit(&mut c[p]) as usize; p = if p < 256 { p << 1 | d } else { (p << 1 | d) & 511 | 256 }; d as i64 };
        let neg = bit() == 1; let (mut n, mut base) = (32, 4436); for (k, b) in [(2, 0), (4, 4), (6, 20), (8, 84), (12, 340)] { if bit() == 0 { (n, base) = (k, b); break; } } let v = (0..n).fold(0, |v, _| v << 1 | bit()) + base; if neg { if v == 0 { None } else { i32::try_from(-v).ok() } } else { i32::try_from(v).ok() }
    }
    fn name(&mut self, len: u32, t: Option<&Table>) -> Option<usize> { if self.huff { return match t { Some(t) => t.read(&mut self.r).map(|v| v as usize), None => Some(self.r.get(len) as usize) }; } let mut p = 1usize; for _ in 0..len { p = p << 1 | self.m.bit(&mut self.id[p]) as usize; } Some(p - (1 << len)) }
    /// Un retoque: con tablas, va en su propio trozo de datos.
    fn touch(&mut self, (w, h): (i64, i64), rt: u8, r: &Bit, d: (i32, i32), at: &[(i32, i32)], size: Option<&Rc<Table>>, left: &mut i64) -> Option<Bit> {
        let (w, h) = (usize::try_from(w).ok()?, usize::try_from(h).ok()?); if !self.huff { return refine(&mut self.m, &mut self.gr, (w, h), rt, r, d, false, at, left); } let n = usize::try_from(size?.read(&mut self.r)?).ok()?; let s = self.r.byte(); let b = self.r.b; let mut m = Mq::new(b.get(s..s.checked_add(n)?.min(b.len()))?); self.r.i = (s + n) * 8; refine(&mut m, &mut self.gr, (w, h), rt, r, d, false, at, left)
    }
}

// ---------- letras ----------
/// `t`: las tablas de DT, FS, DS, RDW, RDH, RDX, RDY y RSIZE.
struct Text { refine: bool, size: (usize, usize), n: usize, log: u32, dark: bool, op: u8, turned: bool, corner: u8, off: i64, rt: u8, at: At, t: Vec<Rc<Table>>, ids: Option<Table>, len: u32 }
fn text(p: &Text, s: &mut Tap, syms: &[Rc<Bit>], left: &mut i64) -> Option<Bit> {
    let mut o = Bit::new(p.size.0, p.size.1, left)?; if p.dark { o.b.fill(0xFF); } let g = |k: usize| p.t.get(k); let mut t = -((s.int(DT, g(0))? as i64) << p.log); let (mut first, mut n) = (0i64, 0);
    while n < p.n {
        t += (s.int(DT, g(0))? as i64) << p.log; first += s.int(FS, g(1))? as i64; let mut c = first;
        loop {
            let ct = if p.log == 0 { 0 } else if s.huff { s.r.get(p.log) as i64 } else { s.int(IT, None)? as i64 }; let id = s.name(p.len, p.ids.as_ref())?; let mut b = syms.get(id)?.clone(); let again = p.refine && if s.huff { s.r.get(1) == 1 } else { s.int(RI, None)? == 1 };
            if again { let mut v = [0i32; 4]; for (k, v) in v.iter_mut().enumerate() { *v = s.int(3 + k, g(3 + k))?; } let d = ((v[0] >> 1).wrapping_add(v[2]).clamp(-1 << 24, 1 << 24), (v[1] >> 1).wrapping_add(v[3]).clamp(-1 << 24, 1 << 24)); b = Rc::new(s.touch((b.w as i64 + v[0] as i64, b.h as i64 + v[1] as i64), p.rt, &b, d, &p.at, g(7), left)?); }
            let (w, h) = (b.w as i64 - 1, b.h as i64 - 1); let (right, low) = (p.corner >= 2, p.corner & 1 == 0); let ti = t + ct; if p.turned { if low { c += h; } } else if right { c += w; } let (x, y) = if p.turned { (ti, c) } else { (c, ti) }; if x.abs() > 1 << 40 || y.abs() > 1 << 40 { return None; }
            o.put(&b, if right { x - w } else { x }, if low { y - h } else { y }, p.op); *left -= (b.b.len() + 16) as i64; if *left < 0 { return None; } if p.turned { if !low { c += h; } } else if !right { c += w; } n += 1; match s.int(DS, g(2)) { Some(d) if n < p.n => c += d as i64 + p.off, _ => break }
        }
    } Some(o)
}
type Kept = (Vec<u8>, Vec<u8>);
/// Un muestrario de letras: las que ya hay de otros y las nuevas, y cuáles de todas se ofrecen.
fn symbols(b: &[u8], mut all: Vec<Rc<Bit>>, own: &[Rc<Table>], was: Option<&Kept>, left: &mut i64) -> Option<(Vec<Rc<Bit>>, Kept)> {
    let f = b2(b, 0); let (huff, agg, t, rt) = (f & 1 == 1, f & 2 != 0, f >> 10 & 3, (f >> 12 & 1) as u8); let mut i = 2; let at = if huff { vec![] } else { spots(b, &mut i, if t == 0 { 4 } else { 1 })? }; let rat = if agg && rt == 0 { spots(b, &mut i, 2)? } else { vec![] }; let fresh = b4(b, i + 4); let total = all.len() + fresh; if total > 1 << 20 { return None; } i += 8;
    let l = &mut own.iter(); let tabs = if huff { vec![pick(f >> 2 & 3, &[4, 5], l)?, pick(f >> 4 & 3, &[2, 3], l)?, pick(f >> 6 & 1, &[1], l)?, pick(f >> 7 & 1, &[1], l)?] } else { vec![] }; let g = |k: usize| tabs.get(k); let one = std(1); let fine = std(15);
    let len = width(total).max(huff as u32); let mut s = Tap::new(huff, b.get(i..)?, len); let mut gb = vec![0u8; 1 << 16]; if let (true, Some(k)) = (f & 0x100 != 0, was) { (gb, s.gr) = k.clone(); } let mut p = Text { refine: true, size: (0, 0), n: 0, log: 0, dark: false, op: 0, turned: false, corner: 1, off: 0, rt, at: rat, t: if huff { [11, 6, 8, 15, 15, 15, 15, 1].map(std).into() } else { vec![] }, ids: None, len };
    let mut high = 0i64; while all.len() < total {
        high += s.int(DH, g(0))? as i64; let mut wide = 0i64; let mut widths: Vec<usize> = vec![]; let h = usize::try_from(high).ok()?;
        while let Some(d) = s.int(DW, g(1)) {
            if all.len() + widths.len() >= total { return None; } wide += d as i64; let w = usize::try_from(wide).ok()?; if huff && !agg { widths.push(w); continue; }
            let b = if !agg { generic(&mut s.m, &mut gb, (w, h), t, false, &at, None, left)? } else { let n = s.int(AI, g(3))?; if n == 1 { let id = s.name(len, None)?; let d = (s.int(5, Some(&fine))?, s.int(6, Some(&fine))?); let r = all.get(id)?.clone(); s.touch((wide, high), rt, &r, d, &p.at, Some(&one), left)? } else { p.size = (w, h); p.n = usize::try_from(n).ok()?; text(&p, &mut s, &all, left)? } }; all.push(Rc::new(b)); if s.m.dry() && !huff { return None; }
        }
        // con tablas, todas las de la misma altura van juntas en una tira
        if huff && !agg { let sum: usize = widths.iter().sum(); let n = usize::try_from(s.int(0, g(2))?).ok()?; let at = s.r.byte(); let mut strip = Bit::new(sum, h, left)?; let d = s.r.b.get(at..)?; let used = if n == 0 { let m = strip.b.len(); strip.b.copy_from_slice(d.get(..m)?); m } else { strip.b = fax::inside(d.get(..n)?, sum, h).0; if strip.b.len() != strip.row * h { return None; } n }; s.r.i = (at + used) * 8; let mut x = 0; for w in widths { let mut c = Bit::new(w, h, left)?; c.put(&strip, -(x as i64), 0, 4); all.push(Rc::new(c)); x += w; } } else if huff && s.r.i > s.r.b.len() * 8 + 64 { return None; }
    }
    let mut out = vec![]; let (mut i, mut on, mut steps) = (0, false, 0); while i < total { let n = usize::try_from(s.int(EX, Some(&one))?).ok()?; steps += 1; if steps > total * 2 + 2 { return None; } if on { out.extend_from_slice(all.get(i..i + n)?); } i += n; on = !on; } Some((out, (gb, s.gr)))
}

// ---------- el archivo ----------
enum Seg { Syms(Vec<Rc<Bit>>, Kept), Pats(Vec<Bit>), Table(Rc<Table>), Part(Bit) }
/// Las filas de la imagen, con 1 para el negro.
pub fn decode(b: &[u8], shared: &[u8], w: usize, h: usize) -> Option<Vec<u8>> { let mut left = 1i64 << 30; let mut page = Bit::new(w, h, &mut left)?; let mut segs = Map::default(); for b in [shared, b] { run(b, &mut page, &mut segs, &mut left); } Some(page.b) }
fn run(b: &[u8], page: &mut Bit, segs: &mut Map<u32, Seg>, left: &mut i64) -> Option<()> {
    let mut i = 0;
    while i + 11 <= b.len() {
        let id = b4(b, i) as u32; let f = b[i + 4]; let mut n = (b[i + 5] >> 5) as usize; i += 6; if n == 7 { n = b4(b, i - 1) & 0x1FFF_FFFF; i += 3 + (n + 1).div_ceil(8); } let k = if id <= 256 { 1 } else if id <= 65536 { 2 } else { 4 }; let refs: Vec<u32> = b.get(i..i.checked_add(n * k)?)?.chunks_exact(k).map(|c| c.iter().fold(0, |a, v| a << 8 | *v as u32)).collect(); i += n * k + if f & 64 != 0 { 4 } else { 1 };
        let len = b4(b, i); i += 4; let d = b.get(i..)?; let d = &d[..len.min(d.len())]; i = i.saturating_add(len); let kind = f & 63; if let Some(s) = segment(kind, d, &refs, page, segs, left) { segs.insert(id, s); } if *left < 0 { return None; }
    } Some(())
}
fn segment(kind: u8, d: &[u8], refs: &[u32], page: &mut Bit, segs: &Map<u32, Seg>, left: &mut i64) -> Option<Seg> {
    let from = || refs.iter().filter_map(|r| segs.get(r)); let own: Vec<Rc<Table>> = from().filter_map(|s| if let Seg::Table(t) = s { Some(t.clone()) } else { None }).collect(); let syms = || -> Vec<Rc<Bit>> { from().flat_map(|s| if let Seg::Syms(l, _) = s { &l[..] } else { &[] }).cloned().collect() };
    match kind { 0 => { let was = from().filter_map(|s| if let Seg::Syms(_, k) = s { Some(k) } else { None }).last(); let (l, k) = symbols(d, syms(), &own, was, left)?; return Some(Seg::Syms(l, k)); } 48 => { if *d.get(16)? & 4 != 0 { page.b.fill(0xFF); } return None; } 53 => return Some(Seg::Table(Rc::new(Table::own(d)?))), 16 => {
        let f = d.first()?; let (w, h, n) = (*d.get(1)? as usize, *d.get(2)? as usize, b4(d, 3) + 1); if n > 1 << 16 || w == 0 { return None; } let t = (f >> 1 & 3) as usize; let d = d.get(7..)?; let all = if f & 1 == 1 { mmr(d, w * n, h, left)?.0 } else { generic(&mut Mq::new(d), &mut vec![0; 1 << 16], (w * n, h), t, false, &[(-(w as i32), 0), (-3, -1), (2, -2), (-2, -2)], None, left)? };
        return (0..n).map(|k| { let mut c = Bit::new(w, h, left)?; c.put(&all, -((k * w) as i64), 0, 4); Some(c) }).collect::<Option<_>>().map(Seg::Pats);
    } 4 | 6 | 7 | 20 | 22 | 23 | 36 | 38 | 39 | 40 | 42 | 43 => {} _ => return None }
    let (w, h, x, y, op) = (b4(d, 0), b4(d, 4), b4(d, 8) as u32 as i32, b4(d, 12) as u32 as i32, *d.get(16)? & 7); let d = &d[17..]; let f = *d.first()?;
    let r = match kind {
        36..=39 => { let t = (f >> 1 & 3) as usize; let mut i = 1; if f & 1 == 1 { mmr(&d[1..], w, h, left)?.0 } else { if f & 16 != 0 { return None; } let at = spots(d, &mut i, if t == 0 { 4 } else { 1 })?; generic(&mut Mq::new(&d[i..]), &mut vec![0; 1 << 16], (w, h), t, f & 8 != 0, &at, None, left)? } }
        40..=43 => { let mut i = 1; let at = if f & 1 == 0 { spots(d, &mut i, 2)? } else { vec![] }; let r = from().find_map(|s| if let Seg::Part(b) = s { Some(b) } else { None }); let d0 = if r.is_some() { (0, 0) } else { (-x, -y) }; refine(&mut Mq::new(&d[i..]), &mut vec![0; 1 << 13], (w, h), f & 1, r.unwrap_or(page), d0, f & 2 != 0, &at, left)? }
        20..=23 => {
            let pats = from().find_map(|s| if let Seg::Pats(p) = s { Some(p) } else { None })?; let first = pats.first()?; let v = |i: usize| b4(d, i) as u32 as i32 as i64; let (gw, gh, gx, gy, rx, ry) = (b4(d, 1), b4(d, 5), v(9), v(13), b2(d, 17) as i64, b2(d, 19) as i64); let mut o = Bit::new(w, h, left)?; if f & 128 != 0 { o.b.fill(0xFF); } let bits = width(pats.len()) as usize; let mut data = d.get(21..)?;
            let spot = |m: usize, n: usize| ((gx + m as i64 * ry + n as i64 * rx) >> 8, (gy + m as i64 * rx - n as i64 * ry) >> 8); let mut skip = None; if f & 8 != 0 { let mut s = Bit::new(gw, gh, left)?; for m in 0..gh { for n in 0..gw { let (x, y) = spot(m, n); if x + first.w as i64 <= 0 || x >= w as i64 || y + first.h as i64 <= 0 || y >= h as i64 { s.b[m * s.row + n / 8] |= 128 >> (n % 8); } } } skip = Some(s); }
            let t = (f >> 1 & 3) as usize; let mut mq = Mq::new(data); let mut cx = vec![0u8; 1 << 16]; let mut planes: Vec<Bit> = vec![]; for _ in 0..bits { let mut p = if f & 1 == 1 { let (p, n) = mmr(data, gw, gh, left)?; data = data.get(n..)?; p } else { generic(&mut mq, &mut cx, (gw, gh), t, false, &[(if t < 2 { 3 } else { 2 }, -1), (-3, -1), (2, -2), (-2, -2)], skip.as_ref(), left)? }; if let Some(l) = planes.last() { for (a, b) in p.b.iter_mut().zip(&l.b) { *a ^= b; } } planes.push(p); }
            for m in 0..gh { for n in 0..gw { let k = planes.iter().fold(0, |k, p| k << 1 | p.get(n as i32, m as i32)); let (x, y) = spot(m, n); o.put(&pats[k.min(pats.len() - 1)], x, y, f >> 4 & 7); } *left -= (gw * (first.b.len() + 8)) as i64; if *left < 0 { return None; } } o
        }
        _ => {
            let f = b2(d, 0); let huff = f & 1 == 1; let syms = syms(); let (again, rt) = (f & 2 != 0, (f >> 15) as u8); let mut i = 2; let mut t = vec![]; if huff { let g = b2(d, 2); i = 4; let l = &mut own.iter(); let (fs, ds, dt) = (pick(g & 3, &[6, 7], l)?, pick(g >> 2 & 3, &[8, 9, 10], l)?, pick(g >> 4 & 3, &[11, 12, 13], l)?); t = vec![dt, fs, ds]; for k in 0..4 { t.push(pick(g >> (6 + k * 2) & 3, &[14, 15], l)?); } t.push(pick(g >> 14 & 1, &[1], l)?); }
            let at = if again && rt == 0 { spots(d, &mut i, 2)? } else { vec![] }; let n = b4(d, i); let mut data = d.get(i + 4..)?; let len = width(syms.len()).max(huff as u32); let mut ids = None; if huff { let (l, used) = names(data, syms.len())?; ids = Some(l); data = data.get(used..)?; }
            let off = (f >> 10 & 31) as i64; let p = Text { refine: again, size: (w, h), n, log: (f >> 2 & 3) as u32, dark: f & 512 != 0, op: (f >> 7 & 3) as u8, turned: f & 64 != 0, corner: (f >> 4 & 3) as u8, off: if off > 15 { off - 32 } else { off }, rt, at, t, ids, len }; text(&p, &mut Tap::new(huff, data, len), &syms, left)?
        }
    }; if matches!(kind, 4 | 20 | 36 | 40) { return Some(Seg::Part(r)); } page.put(&r, x as i64, y as i64, op); None
}
fn mmr(d: &[u8], w: usize, h: usize, left: &mut i64) -> Option<(Bit, usize)> { let mut o = Bit::new(w, h, left)?; let (b, n) = fax::inside(d, w, h); if b.len() != o.b.len() { return None; } o.b = b; Some((o, n)) }
/// Los códigos de cada letra de una región con tablas, que también vienen comprimidos.
fn names(b: &[u8], n: usize) -> Option<(Table, usize)> {
    let mut r = Raw { b, i: 0 }; let runs = Table::new((0..35).map(|i| (i, r.get(4), 0)).collect()); let mut l: Vec<Row> = vec![]; while l.len() < n { let v = runs.read(&mut r)?; let (len, k) = match v { 32 => (l.last()?.1, 3 + r.get(2)), 33 => (0, 3 + r.get(3)), 34 => (0, 11 + r.get(7)), v => (v as u32, 1) }; for _ in 0..k { l.push((l.len() as i32, len, 0)); } } l.truncate(n); let used = r.byte(); Some((Table::new(l), used))
}
#[test] fn tablas_de_siempre() { for (k, t) in STD.iter().enumerate() { assert_eq!(t.iter().map(|r| 1u64 << (32 - r.1)).sum::<u64>(), 1 << 32, "{k}"); let l: Vec<&Row> = t.iter().filter(|r| r.2 < 32).collect(); for w in l.windows(2) { assert_eq!(w[0].0 + (1 << w[0].2), w[1].0, "{k}"); } if let Some(u) = t.iter().find(|r| r.2 == 32) { let z = l[l.len() - 1]; assert_eq!(z.0 + (1 << z.2), u.0); } if let Some(u) = t.iter().find(|r| r.2 == 33) { assert_eq!(u.0, l[0].0 - 1); } } }
