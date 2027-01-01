//! Letras propias: lee los archivos TrueType y OpenType y las dibuja, sin pedírselo al sistema.
//! Un archivo roto no puede hacer daño: lo que falte se lee como ceros, y todo lo que se repite tiene un tope.
// límite: contornos `glyf` y `CFF `; los `CFF2` (casi nadie los usa) se quedan fuera y sale la letra de repuesto
use crate::util::*;

/// Un archivo de letras: del equipo, que se queda a la vista, o de una web, que se va con ella.
#[derive(Clone)]
pub enum Blob { Here(&'static [u8]), Web(std::rc::Rc<Vec<u8>>) }
impl std::ops::Deref for Blob { type Target = [u8]; fn deref(&self) -> &[u8] { match self { Blob::Here(b) => b, Blob::Web(b) => b } } }
pub fn b2(b: &[u8], o: usize) -> usize { b.get(o..o + 2).map_or(0, |x| (x[0] as usize) << 8 | x[1] as usize) }
pub fn s2(b: &[u8], o: usize) -> i32 { b2(b, o) as u16 as i16 as i32 }
pub fn b4(b: &[u8], o: usize) -> usize { b2(b, o) << 16 | b2(b, o + 2) }
fn f14(b: &[u8], o: usize) -> f32 { s2(b, o) as f32 / 16384. }
/// Posición del primero de `n` registros de `step` bytes cuya clave no es menor que `want`.
pub fn seek(n: usize, want: usize, key: impl Fn(usize) -> usize) -> Option<usize> { let (mut a, mut z) = (0, n); while a < z { let m = (a + z) / 2; if key(m) < want { a = m + 1; } else { z = m; } } (a < n).then_some(a) }

mod colr;
/// Una letra ya dibujada: cobertura de rojo, verde y azul por separado o, en los emojis, color con transparencia.
pub struct Bits { pub x: i32, pub y: i32, pub w: i32, pub h: i32, pub color: bool, pub a: Box<[u8]> }
#[derive(Clone, Copy)]
struct P { x: f32, y: f32, on: bool, end: bool }
/// Cómo se quiere una letra: tamaño, desplazamiento horizontal dentro del píxel, y si hay que engordarla o inclinarla porque no haya archivo de esa forma.
#[derive(Clone, Copy)]
pub struct Cut { pub px: f32, pub sub: f32, pub bold: bool, pub slant: bool, pub lcd: bool }

pub struct Face { pub b: Blob, glyf: usize, loca: usize, hmtx: usize, cmap: usize, pub gsub: usize, pub gpos: usize, pub gdef: usize, pub morx: usize, colr: usize, cpal: usize, /** los emojis en foto: dónde está cada uno y las fotos, y los de Apple */ photos: [usize; 3], pub em: f32, long: bool, nh: usize, ng: usize, symbol: bool, asc: f32, desc: f32, gap: f32, /** alturas que deben caer justo en un píxel: la recta y la de las letras redondas, que se pasan un poco */ zones: Vec<(f32, f32)>, /** en los archivos que traen todos los grosores, en qué punto de cada eje se está */ axes: Vec<f32>, gvar: usize, /** dónde empieza en el archivo, que puede traer varias */ at: usize, /** los contornos, cuando no son `glyf` */ cff: Option<std::rc::Rc<crate::pdf::face::Cff>>, /** y lo que cuenta en ellos cada cambio de grosor */ mix: Vec<Vec<f32>>, pub id: u16 }

/// Las tablas del archivo que empieza en `at`.
fn table(b: &[u8], at: usize, tag: &[u8; 4]) -> usize { (0..b2(b, at + 4).min(200)).map(|i| at + 12 + i * 16).find(|&o| b.get(o..o + 4) == Some(tag)).map_or(0, |o| b4(b, o + 8)) }
/// Dónde empieza cada una de las letras de un archivo (los .ttc traen varias).
fn starts(b: &[u8]) -> Vec<usize> { if b.starts_with(b"ttcf") { (0..b4(b, 8).min(64)).map(|i| b4(b, 12 + i * 4)).collect() } else { vec![0] } }

/// Cuánto cuenta cada cambio de un archivo que trae todos los grosores en ese punto de sus ejes, por grupos.
fn mix(b: &[u8], s: usize, axes: &[f32]) -> Vec<Vec<f32>> {
    if s == 0 { return vec![]; } let r = s + b4(b, s + 2); let (na, nr) = (b2(b, r).min(64), b2(b, r + 2));
    (0..b2(b, s + 6).min(256)).map(|i| { let d = s + b4(b, s + 8 + i * 4); (0..b2(b, d + 4).min(512)).map(|j| { let k = b2(b, d + 6 + j * 2); if k >= nr { return 0.; } (0..na).map(|a| {
        let o = r + 4 + (k * na + a) * 6; let (lo, p, hi) = (f14(b, o), f14(b, o + 2), f14(b, o + 4)); let c = axes.get(a).copied().unwrap_or(0.); if p == 0. || c == p || lo > p || p > hi || lo < 0. && hi > 0. { 1. } else if c <= lo || c >= hi { 0. } else if c < p { (c - lo) / (p - lo) } else { (hi - c) / (hi - p) }
    }).product() }).collect() }).collect()
}

/// El número de la letra de un signo, según la lista que empieza en `o`.
pub fn glyph(b: &[u8], o: usize, c: usize) -> u16 {
    match b2(b, o) { 0 => return b.get(o + 6 + c).filter(|_| c < 256).map_or(0, |&g| g as u16), 6 => { let f = b2(b, o + 6); return if c >= f && c - f < b2(b, o + 8) { b2(b, o + 10 + (c - f) * 2) as u16 } else { 0 }; } 4 | 12 => {} _ => return 0 }
    if b2(b, o) == 12 { let n = b4(b, o + 12); let r = |i: usize| o + 16 + i * 12; return seek(n, c, |i| b4(b, r(i) + 4)).filter(|&i| b4(b, r(i)) <= c).map_or(0, |i| (b4(b, r(i) + 8) + c - b4(b, r(i))) as u16); }
    if c > 0xFFFF { return 0; } let n = b2(b, o + 6) / 2; let Some(i) = seek(n, c, |i| b2(b, o + 14 + i * 2)) else { return 0 }; let (st, dl, ro) = (o + 16 + n * 2 + i * 2, o + 16 + n * 4 + i * 2, o + 16 + n * 6 + i * 2); let s = b2(b, st); if s > c { return 0; }
    match b2(b, ro) { 0 => (c + b2(b, dl)) as u16, r => match b2(b, ro + r + (c - s) * 2) { 0 => 0, g => (g + b2(b, dl)) as u16 } }
}

/// De qué grosor a cuál llega un archivo que los trae todos.
fn reach(b: &[u8], at: usize) -> Option<(u16, u16)> { let v = table(b, at, b"fvar"); if v == 0 || table(b, at, b"gvar") == 0 && table(b, at, b"CFF2") == 0 { return None; } let w = |o| b2(b, o).clamp(1, 1000) as u16; (0..b2(b, v + 8).min(64)).map(|i| v + b2(b, v + 4) + i * b2(b, v + 10)).find(|&a| b.get(a..a + 4) == Some(b"wght")).map(|a| (w(a + 4), w(a + 12))).filter(|r| r.0 <= r.1) }
/// Lo que se apunta de un archivo en el índice: familia, posición, grosor (o de cuál a cuál) y si es cursiva. Una letra puede estar en dos familias («Segoe UI» y «Segoe UI Light»).
pub fn about(b: &[u8]) -> Vec<(String, usize, (u16, u16), bool)> {
    let mut out = vec![];
    for at in starts(b) {
        let (name, os2) = (table(b, at, b"name"), table(b, at, b"OS/2")); if name == 0 || table(b, at, b"cmap") == 0 || [b"glyf", b"CFF ", b"CFF2", b"CBDT", b"sbix"].iter().all(|t| table(b, at, t) == 0) { continue; } let text = name + b2(b, name + 4);
        let read = |id: usize| { let mut best: Option<(u8, String)> = None; for i in 0..b2(b, name + 2).min(2000) { let r = name + 6 + i * 12; let (p, lang) = (b2(b, r), b2(b, r + 4)); if b2(b, r + 6) != id { continue; } let rank = match (p, lang) { (3, 0x409) => 0, (3, _) | (0, _) => 1, _ => 2 }; if best.as_ref().is_some_and(|x| x.0 <= rank) { continue; }
            let o = text + b2(b, r + 10); let Some(s) = b.get(o..o + b2(b, r + 8)) else { continue }; best = Some((rank, if p == 1 { s.text() } else { String::from_utf16_lossy(&s.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()) })); } best.map(|x| x.1).filter(|s| !s.is_empty() && s.len() < 100 && !s.contains(['\t', '\n'])) };
        let (w, it) = (match b2(b, os2 + 4) as u16 { 0 => 400, w @ 1..=9 => w * 100, w => w.min(1000) }, b2(b, os2 + 62) & 0x201 != 0); let w = reach(b, at).unwrap_or((w, w)); let (one, two) = (read(1), read(16)); if two.is_some() && two != one { out.push((two.unwrap(), at, w, it)); } if let Some(n) = one { out.push((n, at, w, it)); }
    }
    out
}

/// Los puntos que nombra un cambio de grosor; `None`: todos.
fn spots(b: &[u8], p: &mut usize) -> Option<Vec<usize>> {
    let mut u = || { *p += 1; b.at(*p - 1) as usize }; let mut n = u(); if n == 0 { return None; } if n & 128 != 0 { n = (n & 127) << 8 | u(); } let (mut l, mut v) = (Vec::with_capacity(n), 0);
    while l.len() < n { let c = u(); for _ in 0..(c & 127) + 1 { v += if c & 128 != 0 { u() << 8 | u() } else { u() }; l.push(v); } } l.truncate(n); Some(l)
}
/// Cuánto se mueven, por un eje.
fn steps(b: &[u8], p: &mut usize, n: usize) -> Vec<f32> {
    let mut l = Vec::with_capacity(n); while l.len() < n { let c = b.at(*p); *p += 1; for _ in 0..(c & 63) + 1 { l.push(if c & 128 != 0 { 0. } else if c & 64 != 0 { *p += 2; s2(b, *p - 2) as f32 } else { *p += 1; b.at(*p - 1) as i8 as f32 }); } } l.truncate(n); l
}
/// En una vuelta del contorno, mueve los puntos que el archivo no nombra según los dos vecinos que sí.
fn spread(raw: &[(f32, f32)], d: &mut [Option<(f32, f32)>]) {
    let at: Vec<usize> = (0..d.len()).filter(|&i| d[i].is_some()).collect(); let n = d.len(); let one = |p: f32, a: f32, b: f32, da: f32, db: f32| { let (a, b, da, db) = if a <= b { (a, b, da, db) } else { (b, a, db, da) }; if a == b { if da == db { da } else { 0. } } else if p <= a { da } else if p >= b { db } else { da + (p - a) * (db - da) / (b - a) } };
    for (k, &i) in at.iter().enumerate() { let j = at[(k + 1) % at.len()]; let (a, b) = (d[i].unwrap(), d[j].unwrap()); let mut q = (i + 1) % n; while q != j && q != i { d[q] = Some((one(raw[q].0, raw[i].0, raw[j].0, a.0, b.0), one(raw[q].1, raw[i].1, raw[j].1, a.1, b.1))); q = (q + 1) % n; } }
}

impl Face {
    pub fn new(blob: Blob, at: usize, id: u16) -> Option<Face> {
        let b = &*blob; let t = |n| table(b, at, n); if [b"hhea", b"cmap"].iter().any(|n| t(n) == 0) { return None; } Face::loose(blob, at, id).filter(|f| f.glyf != 0 || f.cff.is_some() || f.photos != [0; 3])
    }
    /// Los que van dentro de un PDF pueden venir sin lista de signos: las letras se piden por su número.
    pub fn loose(blob: Blob, at: usize, id: u16) -> Option<Face> {
        let b = &*blob; let t = |n| table(b, at, n); let (head, hhea, os2, cm) = (t(b"head"), t(b"hhea"), t(b"OS/2"), t(b"cmap")); if head == 0 { return None; }
        // la lista de signos: mejor la completa (3,10) que la corta (3,1); la de símbolos (3,0) guarda los suyos a partir de F000
        let (mut cmap, mut best) = (0, 0); for i in 0..b2(b, cm + 2).min(100) { let r = cm + 4 + i * 8; let o = cm + b4(b, r + 4); let k = match (b2(b, r), b2(b, r + 2), b2(b, o)) { (3, 10, 12) => 5, (0, _, 12) => 4, (3, 1, 4) => 3, (0, _, 4) => 2, (3, 0, 4) => 1, _ => 0 }; if k > best { (cmap, best) = (o, k); } }
        let (wa, wd) = (b2(b, os2 + 74) as f32, b2(b, os2 + 76) as f32); let (ha, hd, hg) = (s2(b, hhea + 4) as f32, -s2(b, hhea + 6) as f32, s2(b, hhea + 8) as f32); let (asc, desc) = if os2 != 0 && wa + wd > 0. { (wa, wd) } else { (ha, hd) };
        let cff = (t(b"glyf") == 0).then(|| (0..b2(b, at + 4).min(200)).map(|i| at + 12 + i * 16).find(|&o| matches!(b.get(o..o + 4), Some(b"CFF " | b"CFF2")))).flatten().and_then(|o| { let a = b4(b, o + 8); crate::pdf::face::Cff::new(blob.clone(), (a, a + b4(b, o + 12))) }).map(std::rc::Rc::new);
        let mut f = Face { b: blob.clone(), at, mix: cff.as_ref().map_or(vec![], |c| mix(b, c.store, &[])), cff, glyf: t(b"glyf"), loca: t(b"loca"), hmtx: t(b"hmtx"), cmap, gsub: t(b"GSUB"), gpos: t(b"GPOS"), gdef: t(b"GDEF"), morx: t(b"morx"), colr: t(b"COLR"), cpal: t(b"CPAL"), photos: [t(b"CBLC"), t(b"CBDT"), t(b"sbix")], em: (b2(b, head + 18) as f32).max(16.), long: b2(b, head + 50) != 0, nh: b2(b, hhea + 34), ng: b2(b, t(b"maxp") + 4), symbol: best == 1, asc, desc, gap: (hg - (asc + desc - ha - hd)).max(0.), zones: vec![], axes: vec![], gvar: 0, id };
        let (lo, hi) = (|f: &Face, c: char| f.box_of(f.gid(c)).map(|b| b[1]), |f: &Face, c: char| f.box_of(f.gid(c)).map(|b| b[3]));
        let z = [(Some(0.), lo(&f, 'o')), (hi(&f, 'x'), hi(&f, 'o')), (hi(&f, 'H'), hi(&f, 'O')), (hi(&f, 'd'), hi(&f, 'f')), (hi(&f, '7'), hi(&f, '0')), (lo(&f, 'p'), lo(&f, 'g'))]; f.zones = z.into_iter().filter_map(|(a, b)| { let a = a?; Some((a, b.filter(|b| (b - a).abs() < f.em / 20.).unwrap_or(a))) }).collect(); Some(f)
    }
    /// Alto por encima y por debajo de la línea, y espacio extra, como los cuenta Windows.
    pub fn heights(&self, px: i32) -> (i32, i32, i32) { let k = px as f32 / self.em; (round(self.asc * k).max(1), round(self.desc * k).max(0), round(self.gap * k)) }
    pub fn gid(&self, c: char) -> u16 { let c = c as usize; let g = self.look(c); if g == 0 && self.symbol && c < 0x100 { self.look(0xF000 + c) } else { g } }
    fn look(&self, c: usize) -> u16 {
        if self.cmap == 0 { 0 } else { glyph(&self.b, self.cmap, c) }
    }
    /// Lo que avanza una letra, en unidades del archivo.
    pub fn adv(&self, g: u16) -> i32 {
        if self.nh == 0 { return self.em as i32 / 2; } let w = b2(&self.b, self.hmtx + (g as usize).min(self.nh - 1) * 4) as i32; if self.axes.is_empty() { return w; }
        let n = self.spot(g).map_or(0, |o| self.size(o)); self.moves(g, n, &[], &[]).map_or(w, |d| w + round(d[n + 1].0 - d[n].0))
    }
    /// Cuántos puntos tiene o, si se compone de otras letras, cuántas son.
    fn size(&self, o: usize) -> usize {
        let b = &*self.b; let n = s2(b, o); if n == 0 { return 0; } if n > 0 { return b2(b, o + 8 + n as usize * 2) + 1; }
        let mut p = o + 10; for i in 1..200 { let f = b2(b, p); if f & 0x20 == 0 { return i; } p += 4 + if f & 1 != 0 { 4 } else { 2 } + if f & 8 != 0 { 2 } else if f & 0x40 != 0 { 4 } else if f & 0x80 != 0 { 8 } else { 0 }; } 200
    }
    /// Pone el grosor en un archivo que los trae todos.
    // límite: en las CFF2, lo que avanza cada letra no cambia con el grosor (en las chinas es siempre lo mismo)
    // límite: solo el grosor; el ancho, la inclinación y el tamaño óptico se quedan en lo normal
    pub fn weigh(mut self, w: u16) -> Face {
        let b = &*self.b; let t = |n| table(b, self.at, n); let (fv, av, gv) = (t(b"fvar"), t(b"avar"), t(b"gvar")); let n = b2(b, fv + 8); let store = self.cff.as_ref().map_or(0, |c| c.store); if fv == 0 || n > 64 || store == 0 && (gv == 0 || n != b2(b, gv + 4)) { return self; } let mut at = av + 8;
        let axes: Vec<f32> = (0..n).map(|i| {
            let a = fv + b2(b, fv + 4) + i * b2(b, fv + 10); let fx = |o: usize| b4(b, a + o) as u32 as i32 as f32 / 65536.; let (lo, mid, hi) = (fx(4), fx(8), fx(12)); let mut v = 0.; if b.get(a..a + 4) == Some(b"wght") { let w = (w as f32).max(lo).min(hi); v = if w < mid { (w - mid) / (mid - lo) } else if w > mid { (w - mid) / (hi - mid) } else { 0. }; }
            if av != 0 { let m = b2(b, at); let q = |k: usize| (f14(b, at + 2 + k * 4), f14(b, at + 4 + k * 4)); if let Some(k) = (1..m).find(|&k| q(k).0 >= v) { let (a, z) = (q(k - 1), q(k)); if z.0 > a.0 { v = a.1 + (v - a.0) * (z.1 - a.1) / (z.0 - a.0); } } at += 2 + m * 4; } v
        }).collect(); if store != 0 { self.mix = mix(b, store, &axes); } else if axes.iter().any(|&v| v != 0.) { self.axes = axes; self.gvar = gv; } self
    }
    /// Cuánto se mueve cada punto con el grosor que se ha puesto; los cuatro últimos son los márgenes. `raw` y `ends`: los puntos y dónde acaba cada vuelta, para repartir entre los que el archivo no nombra.
    fn moves(&self, g: u16, n: usize, raw: &[(f32, f32)], ends: &[usize]) -> Option<Vec<(f32, f32)>> {
        let (b, o, ax) = (&*self.b, self.gvar, self.axes.len()); if ax == 0 || g as usize >= b2(b, o + 12) { return None; } let at = |i: usize| o + b4(b, o + 16) + if b2(b, o + 14) & 1 != 0 { b4(b, o + 20 + i * 4) } else { b2(b, o + 20 + i * 2) * 2 };
        let v = b.get(at(g as usize)..at(g as usize + 1)).filter(|v| v.len() > 4)?; let (count, mut data, mut h, all) = (b2(v, 0), b2(v, 2), 4, n + 4); let shared = if count & 0x8000 != 0 { spots(v, &mut data) } else { None }; let mut out = vec![(0f32, 0f32); all];
        for _ in 0..(count & 0xFFF).min(500) {
            let (size, i) = (b2(v, h), b2(v, h + 2)); h += 4; let peak = if i & 0x8000 != 0 { h += ax * 2; (v, h - ax * 2) } else { (b, o + b4(b, o + 8) + (i & 0xFFF) * ax * 2) }; let mid = if i & 0x4000 != 0 { h += ax * 4; Some(h - ax * 4) } else { None };
            let k: f32 = self.axes.iter().enumerate().map(|(j, &c)| { let p = f14(peak.0, peak.1 + j * 2); if p == 0. || c == p { return 1.; } let (lo, hi) = mid.map_or((p.min(0.), p.max(0.)), |m| (f14(v, m + j * 2), f14(v, m + ax * 2 + j * 2))); if c <= lo || c >= hi { 0. } else if c < p { (c - lo) / (p - lo) } else { (hi - c) / (hi - p) } }).product();
            let mut q = data; data += size; if k == 0. { continue; } let l = if i & 0x2000 != 0 { spots(v, &mut q) } else { shared.clone() }; let m = l.as_ref().map_or(all, |l| l.len()); let (x, y) = (steps(v, &mut q, m), steps(v, &mut q, m));
            let Some(l) = l else { for (o, (x, y)) in out.iter_mut().zip(x.iter().zip(&y)) { *o = (o.0 + x * k, o.1 + y * k); } continue }; let mut d = vec![None; all]; for (&i, (&x, &y)) in l.iter().zip(x.iter().zip(&y)) { if i < all { d[i] = Some((x * k, y * k)); } }
            let mut from = 0; for &e in ends { if e < from || e >= n { break; } spread(&raw[from..=e], &mut d[from..=e]); from = e + 1; } for (o, d) in out.iter_mut().zip(d) { if let Some(d) = d { *o = (o.0 + d.0, o.1 + d.1); } }
        } Some(out)
    }
    fn spot(&self, g: u16) -> Option<usize> { let g = g as usize; if g >= self.ng || self.glyf == 0 { return None; } let at = |i: usize| if self.long { b4(&self.b, self.loca + i * 4) } else { b2(&self.b, self.loca + i * 2) * 2 }; let (a, z) = (at(g), at(g + 1)); (z > a).then_some(self.glyf + a) }
    /// El recuadro de una letra: izquierda, abajo, derecha, arriba.
    fn box_of(&self, g: u16) -> Option<[f32; 4]> { if g == 0 { return None; } if self.cff.is_some() { let mut v = vec![]; self.points(g, [0.; 6], 0, &mut v); return (!v.is_empty()).then(|| v.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |r, p| [r[0].min(p.x), r[1].min(p.y), r[2].max(p.x), r[3].max(p.y)])); } let o = self.spot(g)?; Some([2, 4, 6, 8].map(|k| s2(&self.b, o + k) as f32)) }
    /// Los puntos del contorno. `m`: giro, tamaño y desplazamiento de las que se componen de otras.
    fn points(&self, g: u16, m: [f32; 6], deep: u8, out: &mut Vec<P>) {
        // estos giran al revés que los otros, y `fit` mira hacia dónde va cada borde
        if let Some(c) = &self.cff { for l in c.shape(g, true, &self.mix) { let n = l.len(); out.extend(l.iter().rev().enumerate().map(|(i, p)| P { x: p.0 * self.em, y: p.1 * self.em, on: true, end: i + 1 == n })); } return; }
        let Some(o) = self.spot(g) else { return }; let b = &*self.b; if deep > 6 || out.len() > 60_000 { return; } let n = s2(b, o);
        if n < 0 {
            let mut p = o + 10; let d = self.moves(g, self.size(o), &[], &[]);
            for i in 0..200 {
                let (fl, sub) = (b2(b, p), b2(b, p + 2) as u16); p += 4; let (x, y) = if fl & 1 != 0 { p += 4; (s2(b, p - 4), s2(b, p - 2)) } else { p += 2; (b.at(p - 2) as i8 as i32, b.at(p - 1) as i8 as i32) }; let mut f = || { p += 2; s2(b, p - 2) as f32 / 16384. };
                let k = if fl & 8 != 0 { let s = f(); [s, 0., 0., s] } else if fl & 0x40 != 0 { [f(), 0., 0., f()] } else if fl & 0x80 != 0 { [f(), f(), f(), f()] } else { [1., 0., 0., 1.] }; let (x, y) = if fl & 2 != 0 { let d = d.as_ref().and_then(|d| d.get(i)).copied().unwrap_or_default(); (x as f32 + d.0, y as f32 + d.1) } else { (0., 0.) };
                self.points(sub, [m[0] * k[0] + m[2] * k[1], m[1] * k[0] + m[3] * k[1], m[0] * k[2] + m[2] * k[3], m[1] * k[2] + m[3] * k[3], m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5]], deep + 1, out); if fl & 0x20 == 0 { return; }
            } return;
        }
        let n = n as usize; if n == 0 { return; } let ends = o + 10; let total = b2(b, ends + n * 2 - 2) + 1; let mut p = ends + n * 2; p += 2 + b2(b, p); if p >= b.len() { return; } let mut flags = Vec::with_capacity(total.min(b.len() - p));
        while flags.len() < total { if p >= b.len() { return; } let f = b.at(p); p += 1; flags.push(f); if f & 8 != 0 { for _ in 0..b.at(p) { if flags.len() < total { flags.push(f); } } p += 1; } }
        let mut axis = |short: u8, same: u8| { let mut v = 0; flags.iter().map(|&f| { if f & short != 0 { let d = b.at(p) as i32; p += 1; v += if f & same != 0 { d } else { -d }; } else if f & same == 0 { v += s2(b, p); p += 2; } v as f32 }).collect::<Vec<_>>() };
        let (mut xs, mut ys) = (axis(2, 16), axis(4, 32)); let mut e = 0;
        if !self.axes.is_empty() { let raw: Vec<_> = xs.iter().copied().zip(ys.iter().copied()).collect(); let ends: Vec<_> = (0..n).map(|i| b2(b, ends + i * 2)).collect(); if let Some(d) = self.moves(g, total, &raw, &ends) { for i in 0..total { xs[i] += d[i].0 - d[total].0; ys[i] += d[i].1; } } }
        for i in 0..total { let end = i == b2(b, ends + e * 2); if end { e += 1; } let (x, y) = (xs[i], ys[i]); out.push(P { x: m[0] * x + m[2] * y + m[4], y: m[1] * x + m[3] * y + m[5], on: flags[i] & 1 != 0, end }); }
    }
    /// Ajusta las alturas a los píxeles, para que las rectas salgan nítidas y no a medias entre dos filas. A lo ancho no se toca nada: ahí ya hay el triple de detalle.
    fn fit(&self, v: &mut [P], k: f32) {
        // trazos horizontales: un borde de abajo (va hacia la izquierda) con el primero de arriba que tenga encima
        let (mut lows, mut tops) = (vec![], vec![]); let mut first = 0; let far = self.em / 14.;
        for i in 0..v.len() { let j = if v[i].end { std::mem::replace(&mut first, i + 1) } else { i + 1 }; let Some(q) = v.get(j) else { break }; let (dx, dy) = (q.x - v[i].x, q.y - v[i].y); if dy.abs() * 24. <= dx.abs() && dx.abs() >= far { let y = (v[i].y + q.y) / 2.; if dx < 0. { &mut lows } else { &mut tops }.push(y); } }
        for l in [&mut lows, &mut tops] { l.sort_by(f32::total_cmp); l.dedup_by(|a, b| (*a - *b).abs() < 1.); }
        let zone = |y: f32| self.zones.iter().find(|z| y >= z.0.min(z.1) - 1. && y <= z.0.max(z.1) + 1.).map(|z| { let p = z.0 * k; let p = if z.0 > 0. { (p + 0.55).floor() } else { p.round() }; p + ((y - z.0) * k).round() });
        let mut pin: Vec<(f32, f32)> = vec![]; let thin = |t: f32| if t < 1.6 { 1. } else { t.round() };
        for &a in &lows {
            let t = tops.iter().copied().find(|t| *t > a && (*t - a) < self.em / 5.); let Some(t) = t else { if let Some(z) = zone(a) { pin.push((a, z)); } continue }; if lows.iter().any(|&l| l > a && l < t) { continue; } let w = thin((t - a) * k);
            let (lo, hi) = match (zone(a), zone(t)) { (Some(l), _) => (l, l + w), (_, Some(h)) => (h - w, h), _ => { let l = ((a + t) / 2. * k - w / 2.).round(); (l, l + w) } }; pin.push((a, lo)); pin.push((t, hi));
        }
        for &t in &tops { if !pin.iter().any(|p| p.0 == t) { if let Some(z) = zone(t) { pin.push((t, z)); } } }
        let (lo, hi) = v.iter().fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y))); for y in [lo, hi] { if !pin.iter().any(|p| (p.0 - y).abs() < 0.01) { if let Some(z) = zone(y) { pin.push((y, z)); } } }
        pin.sort_by(|a, b| a.0.total_cmp(&b.0)); let mut ok: Vec<(f32, f32)> = vec![]; for p in pin { if ok.last().is_none_or(|l| p.0 - l.0 > 0.01 && p.1 >= l.1 + if (p.0 - l.0) * k > 0.7 { 1. } else { 0. }) { ok.push(p); } }
        for p in v { let y = p.y; let i = ok.partition_point(|q| q.0 < y); p.y = match (i.checked_sub(1).map(|i| ok[i]), ok.get(i)) { (Some(a), Some(b)) => a.1 + (y - a.0) / (b.0 - a.0) * (b.1 - a.1), (Some(a), None) | (None, Some(&a)) => a.1 + (y - a.0) * k, _ => y * k }; }
    }
    /// El contorno en píxeles, con la vertical hacia abajo; nada si la letra es un hueco.
    fn shape(&self, g: u16, c: &Cut) -> Vec<P> {
        let mut v = vec![]; self.points(g, [1., 0., 0., 1., 0., 0.], 0, &mut v); let k = c.px / self.em; if c.px < 60. && self.colr == 0 { self.fit(&mut v, k); } else { for p in &mut v { p.y *= k; } }
        for p in &mut v { p.x = p.x * k + c.sub + if c.slant { p.y * 0.21 } else { 0. }; p.y = -p.y; } if c.bold { let d = (c.px / 24.).max(0.6); let n = v.len(); for i in 0..n { let p = v[i]; v.push(P { x: p.x + d, ..p }); } } v
    }
    /// El contorno sin ajustar a los píxeles, en polígonos que se añaden a `out`.
    pub fn outline(&self, g: u16, px: f32, x: f32, y: f32, out: &mut Vec<Vec<(f32, f32)>>) {
        let mut v = vec![]; self.points(g, [1., 0., 0., 1., 0., 0.], 0, &mut v); let k = px / self.em; let cur = std::cell::RefCell::new(vec![]);
        trace(&v, |p| (p.x * k + x, y - p.y * k), |a, g, b| { let mut c = cur.borrow_mut(); let n = if g.is_some() { 6 } else { 1 }; for i in 1..=n { let t = i as f32 / n as f32; let u = 1. - t; let g = g.unwrap_or(b); c.push(if n == 1 { b } else { (u * u * a.0 + 2. * u * t * g.0 + t * t * b.0, u * u * a.1 + 2. * u * t * g.1 + t * t * b.1) }); } }, || out.push(cur.take()));
    }
    pub fn draw(&self, g: u16, c: &Cut) -> Option<Bits> {
        if let Some(b) = self.shaded(g, c).or_else(|| self.painted(g, c)).or_else(|| self.pictured(g, c)) { return Some(b); }
        let v = self.shape(g, c); let s = if c.lcd { 3. } else { 1. }; let (r, a) = ink(&v, s)?; if !c.lcd { return Some(Bits { x: r[0], y: r[1], w: r[2], h: r[3], color: false, a: a.iter().flat_map(|&v| [v; 3]).collect() }); }
        // un píxel tiene tres luces: cada una mira su tercio y un poco de los de al lado, para que no se vean colores
        let (x0, w) = (r[0].div_euclid(3) - 1, r[2] as usize); let x1 = (r[0] + r[2]).div_euclid(3) + 2; let (nw, skip) = ((x1 - x0) as usize, (r[0] - x0 * 3) as usize); let mut o = vec![0u8; nw * 3 * r[3] as usize];
        for y in 0..r[3] as usize { let (src, dst) = (&a[y * w..][..w], &mut o[y * nw * 3..][..nw * 3]); for (i, &c) in src.iter().enumerate() { if c > 0 { let c = c as u32; for (j, f) in [8u32, 77, 86, 77, 8].into_iter().enumerate() { let d = &mut dst[i + skip + j - 2]; *d = (*d as u32 + (c * f + 128 >> 8)).min(255) as u8; } } } }
        Some(Bits { x: x0, y: r[1], w: nw as i32, h: r[3], color: false, a: o.into() })
    }
    /// Un emoji en foto, como los de Android y Linux (`CBDT`) y los de Apple (`sbix`), llevado al tamaño de la letra.
    fn pictured(&self, g: u16, c: &Cut) -> Option<Bits> {
        let (file, k, x, top) = self.photo(g as usize, c.px)?; let (w, h) = crate::pics::size(file)?; let n = |v: u32| (v as f32 * k).round().clamp(1., 2048.) as i32; let (w, h) = (n(w), n(h)); let px = crate::pics::decode(file, w, h)?;
        Some(Bits { x: (x * k + c.sub).round() as i32, y: -(top * k).round() as i32, w, h, color: true, a: px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]).collect() })
    }
    /// El archivo de la foto, cuánto hay que encogerla, y lo que se aparta de la pluma: a la derecha, y hacia arriba hasta su borde de arriba.
    fn photo(&self, g: usize, px: f32) -> Option<(&[u8], f32, f32, f32)> {
        let b = &*self.b; let [lc, dt, sb] = self.photos; let best = |p: usize| if p as f32 >= px { p } else { 9999 - p };   // la más pequeña de las que no hay que agrandar
        if lc != 0 {
            let z = (0..b4(b, lc + 4).min(64)).map(|i| lc + 8 + i * 48).filter(|&z| (b2(b, z + 40)..=b2(b, z + 42)).contains(&g) && b.at(z + 46) == 32).min_by_key(|&z| best(b.at(z + 45) as usize))?; let list = lc + b4(b, z); let e = (0..b4(b, z + 8).min(4000)).map(|i| list + i * 8).find(|&e| (b2(b, e)..=b2(b, e + 2)).contains(&g))?; let (i, t) = (g - b2(b, e), list + b4(b, e + 4));
            let named = |n: usize, at: usize, by: usize| seek(b4(b, n).min(70_000), g, |k| b2(b, at + k * by)).filter(|k| b2(b, at + k * by) == g); let (o, m) = match b2(b, t) { 1 => (b4(b, t + 8 + i * 4), 0), 2 => (i * b4(b, t + 8), t + 12), 3 => (b2(b, t + 8 + i * 2), 0), 4 => (b2(b, t + 14 + named(t + 8, t + 12, 4)? * 4), 0), 5 => (named(t + 20, t + 24, 2)? * b4(b, t + 8), t + 12), _ => return None };
            let o = dt + b4(b, t + 4) + o; let (m, d) = match b2(b, t + 2) { 17 => (o, o + 5), 18 => (o, o + 8), 19 => (m, o), _ => return None }; let n = |i: usize| b.at(m + i) as i8 as f32; return Some((b.get(d + 4..)?.get(..b4(b, d))?, px / (b.at(z + 45) as f32).max(1.), n(2), n(3)));
        }
        if sb == 0 || g >= self.ng { return None; } let mut l: Vec<usize> = (0..b4(b, sb + 4).min(64)).map(|i| sb + b4(b, sb + 8 + i * 4)).collect(); l.sort_by_key(|&s| best(b2(b, s)));   // alguno no está en todos los tamaños: el siguiente mejor
        l.into_iter().find_map(|s| { let mut g = g; for _ in 0..3 { let e = b.get(s + b4(b, s + 4 + g * 4)..s + b4(b, s + 8 + g * 4)).filter(|e| e.len() > 9)?; if &e[4..8] == b"dupe" { g = b2(e, 8).min(self.ng - 1); continue; } return Some((&e[8..], px / (b2(b, s) as f32).max(1.), s2(e, 0) as f32, s2(e, 2) as f32 + crate::pics::size(&e[8..])?.1 as f32)); } None })
    }
    /// Un emoji: varias siluetas de un color, una encima de otra.
    fn painted(&self, g: u16, c: &Cut) -> Option<Bits> {
        let (b, o) = (&*self.b, self.colr); if o == 0 { return None; } let r = |i: usize| o + b4(b, o + 4) + i * 6; let i = seek(b2(b, o + 2), g as usize, |i| b2(b, r(i)))?; if b2(b, r(i)) != g as usize { return None; } let (from, n) = (b2(b, r(i) + 2), b2(b, r(i) + 4).min(500));
        let l: Vec<_> = (from..from + n).filter_map(|k| { let p = o + b4(b, o + 8) + k * 4; let v = self.shape(b2(b, p) as u16, &Cut { bold: false, ..*c }); let q = b2(b, p + 2); let e = self.cpal + b4(b, self.cpal + 8) + (b2(b, self.cpal + 12) + q) * 4; Some((ink(&v, 1.)?, if q == 0xFFFF { [0, 0, 0, 255] } else { [b.at(e + 2), b.at(e + 1), b.at(e), b.at(e + 3)] })) }).collect();
        let f = l.first()?.0.0; let [x0, y0, x1, y1] = l.iter().fold([f[0], f[1], f[0], f[1]], |a, ((r, _), _)| [a[0].min(r[0]), a[1].min(r[1]), a[2].max(r[0] + r[2]), a[3].max(r[1] + r[3])]); let (w, h) = (x1 - x0, y1 - y0); let mut out = vec![0u8; (w * h * 4) as usize];
        for ((r, a), rgb) in &l { for y in 0..r[3] { for x in 0..r[2] { let c = a[(y * r[2] + x) as usize] as u32 * rgb[3] as u32 / 255; if c == 0 { continue; } let d = &mut out[(((y + r[1] - y0) * w + x + r[0] - x0) * 4) as usize..][..4]; for k in 0..4 { let s = if k == 3 { 255 } else { rgb[k] as u32 }; d[k] = ((d[k] as u32 * (255 - c) + s * c + 127) / 255) as u8; } } } }
        Some(Bits { x: x0, y: y0, w, h, color: true, a: out.into() })
    }
}

/// Recorre un contorno, raya a raya: de dónde, por dónde se curva si se curva, y hasta dónde. `end`: al acabar cada vuelta.
fn trace(v: &[P], q: impl Fn(&P) -> (f32, f32), mut f: impl FnMut((f32, f32), Option<(f32, f32)>, (f32, f32)), mut end: impl FnMut()) {
    let mid = |a: (f32, f32), b: (f32, f32)| ((a.0 + b.0) / 2., (a.1 + b.1) / 2.); let mut i = 0;
    while i < v.len() {
        let e = v[i..].iter().position(|p| p.end).map_or(v.len(), |e| i + e + 1); let c = &v[i..e]; i = e; if c.len() < 2 { continue; }
        let n = c.len(); let st = c.iter().position(|p| p.on); let from = st.map_or_else(|| mid(q(&c[n - 1]), q(&c[0])), |k| q(&c[k])); let k0 = st.map_or(0, |k| k + 1); let (mut at, mut ctl) = (from, None);
        for k in 0..if st.is_some() { n - 1 } else { n } { let p = &c[(k0 + k) % n]; let z = q(p); match (ctl, p.on) { (None, true) => { f(at, None, z); at = z; } (None, false) => ctl = Some(z), (Some(g), true) => { f(at, Some(g), z); at = z; ctl = None; } (Some(g), false) => { let m = mid(g, z); f(at, Some(g), m); at = m; ctl = Some(z); } } }
        f(at, ctl, from); end();
    }
}
/// Rellena un contorno: cuánto tapa de cada píxel, de 0 a 255, y su recuadro. `s`: cuántas veces más detalle a lo ancho.
fn ink(v: &[P], s: f32) -> Option<([i32; 4], Vec<u8>)> {
    let [x0, y0, x1, y1] = v.iter().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, p| [a[0].min(p.x * s), a[1].min(p.y), a[2].max(p.x * s), a[3].max(p.y)]); if !(x1 > x0 && y1 > y0 && x0 > -1e5 && y0 > -1e5) { return None; }
    let (l, t) = (x0.floor(), y0.floor()); let (w, h) = ((x1.ceil() - l) as usize, (y1.ceil() - t) as usize); if w * h > 1 << 24 { return None; } let mut a = Ink { w: w + 2, h, a: vec![0.; (w + 2) * h] };
    trace(v, |p| (p.x * s - l, p.y - t), |p, g, q| match g { Some(g) => a.curve(p, g, q), None => a.line(p, q) }, || ());
    let mut o = Vec::with_capacity(w * h); for r in a.a.chunks_exact(w + 2) { let mut sum = 0f32; for c in &r[..w] { sum += c; o.push((sum.abs().min(1.) * 255. + 0.5) as u8); } } Some(([l as i32, t as i32, w as i32, h as i32], o))
}
/// Cada raya apunta cuánto cambia lo tapado en las casillas por las que pasa; sumando la fila de izquierda a derecha sale el relleno exacto.
struct Ink { w: usize, h: usize, a: Vec<f32> }
impl Ink {
    fn curve(&mut self, a: (f32, f32), c: (f32, f32), b: (f32, f32)) {
        let bend = ((a.0 - 2. * c.0 + b.0).powi(2) + (a.1 - 2. * c.1 + b.1).powi(2)).sqrt(); let n = (bend * 1.5).sqrt().ceil().clamp(1., 40.); let mut p = a;
        for i in 1..=n as i32 { let t = i as f32 / n; let u = 1. - t; let q = (u * u * a.0 + 2. * u * t * c.0 + t * t * b.0, u * u * a.1 + 2. * u * t * c.1 + t * t * b.1); self.line(p, q); p = q; }
    }
    fn line(&mut self, a: (f32, f32), b: (f32, f32)) {
        if a.1 == b.1 { return; } let (dir, a, b) = if a.1 < b.1 { (1., a, b) } else { (-1., b, a) }; let step = (b.0 - a.0) / (b.1 - a.1); let mut x = a.0; let max = (self.w - 2) as f32;
        for y in a.1.max(0.) as usize..(b.1.ceil() as usize).min(self.h) {
            let yf = y as f32; let dy = (yf + 1.).min(b.1) - yf.max(a.1); let nx = x + step * dy; let d = dy * dir; let (x0, x1) = if x < nx { (x, nx) } else { (nx, x) }; let (x0, x1) = (x0.clamp(0., max), x1.clamp(0., max)); x = nx;
            let r = &mut self.a[y * self.w..][..self.w]; let i0 = x0 as usize; let i1 = x1.ceil() as usize;
            if i1 <= i0 + 1 { let m = d * ((x0 + x1) / 2. - i0 as f32); r[i0] += d - m; r[i0 + 1] += m; continue; }
            let s = 1. / (x1 - x0); let f0 = x0 - i0 as f32; let a0 = 0.5 * s * (1. - f0) * (1. - f0); let f1 = x1 - i1 as f32 + 1.; let am = 0.5 * s * f1 * f1; r[i0] += d * a0;
            if i1 == i0 + 2 { r[i0 + 1] += d * (1. - a0 - am); } else { let a1 = s * (1.5 - f0); r[i0 + 1] += d * (a1 - a0); for c in &mut r[i0 + 2..i1 - 1] { *c += d * s; } r[i1 - 1] += d * (1. - a1 - (i1 - i0 - 3) as f32 * s - am); } r[i1] += d * am;
        }
    }
}
/// Un archivo de letras con una sola foto, de las dos maneras: sale a su tamaño y en su sitio, también si falta en el tamaño que mejor iba. Y uno roto no tumba nada.
#[cfg(test)] #[test] fn emojis_en_foto() {
    let w4 = |n: u32| n.to_be_bytes().to_vec(); let w2 = |n: u16| n.to_be_bytes().to_vec(); let mut bmp = b"BM".to_vec(); for v in [54u32 + 16, 0, 54, 40, 2, 2, 1 | 32 << 16, 0, 16, 0, 0, 0, 0] { bmp.extend(v.to_le_bytes()); } for v in [0xFFFF_0000u32, 0xFFFF_0000, 0xFF00_00FF, 0xFF00_00FF] { bmp.extend(v.to_le_bytes()); }
    let (mut head, mut hhea, mut maxp) = (vec![0; 54], vec![0; 36], vec![0; 6]); head[18] = 4; (hhea[4], hhea[35]) = (4, 1); maxp[5] = 2; let cmap = [w2(0), w2(1), w2(3), w2(10), w4(12), w2(12), w2(0), w4(28), w4(0), w4(1), w4(0x1F600), w4(0x1F600), w4(1)].concat(); let hmtx = [w2(1024), w2(0)].concat();
    let list = [w2(1), w2(1), w4(8), w2(1), w2(17), w4(4), w4(0), w4(0)].concat(); let mut size = [w4(56), w4(0), w4(1), w4(0)].concat(); size.extend([0; 24]); size.extend([w2(1), w2(1)].concat()); size.extend([2, 2, 32, 1]); let cblc = [w4(0x30000), w4(1), size, list].concat(); let cbdt = [w4(0x30000), vec![2, 2, 1, 2, 2], w4(bmp.len() as u32), bmp.clone()].concat();
    let one = [w2(2), w2(72), w4(16), w4(16), w4(24 + bmp.len() as u32), w2(1), w2(0), b"bmp ".to_vec(), bmp].concat(); let sbix = [w2(1), w2(1), w4(1), w4(12), one.clone()].concat(); let both = [w2(1), w2(1), w4(2), w4(16), w4(16 + one.len() as u32), one, w2(4), w2(72), w4(16), w4(16), w4(16)].concat(); let font = |more: Vec<(&[u8; 4], Vec<u8>)>| { let l = [vec![(b"cmap", cmap.clone()), (b"head", head.clone()), (b"hhea", hhea.clone()), (b"hmtx", hmtx.clone()), (b"maxp", maxp.clone())], more].concat(); let mut o = [w4(0x10000), w2(l.len() as u16), vec![0; 6]].concat(); let mut at = 12 + l.len() * 16; for (n, d) in &l { o.extend([n.to_vec(), w4(0), w4(at as u32), w4(d.len() as u32)].concat()); at += d.len(); } for (_, d) in l { o.extend(d); } o };
    let cut = Cut { px: 4., sub: 0., bold: false, slant: false, lcd: false }; for b in [font(vec![(b"CBDT", cbdt), (b"CBLC", cblc)]), font(vec![(b"sbix", sbix)]), font(vec![(b"sbix", both)])] {
        let open = |b: &[u8]| Face::new(Blob::Web(b.to_vec().into()), 0, 0); let f = open(&b).unwrap(); assert_eq!((f.gid('😀'), f.gid('a')), (1, 0)); let p = f.draw(1, &cut).unwrap(); assert_eq!(([p.x, p.y, p.w, p.h], p.color), ([2, -4, 4, 4], true)); assert_eq!((&p.a[..4], &p.a[60..]), (&[0, 0, 255, 255][..], &[255, 0, 0, 255][..])); assert!(f.draw(0, &cut).is_none());
        for i in 0..b.len() { for v in [0, 1, 255] { let mut x = b.clone(); x[i] = v; if let Some(f) = open(&x) { f.draw(f.gid('😀'), &cut); } } if let Some(f) = open(&b[..i]) { f.draw(1, &cut); } }
    }
}
/// Una letra CFF2 (las chinas de Android): un cuadro que mide 500 en fina y 900 en gruesa. Y el archivo, roto byte a byte, no tumba nada ni se eterniza.
#[cfg(test)] #[test] fn letras_cff2() {
    let w4 = |n: usize| (n as u32).to_be_bytes().to_vec(); let w2 = |n: i32| (n as u16).to_be_bytes().to_vec(); let num = |n: i32| [vec![28], w2(n)].concat(); let big = |n: usize| [vec![29], w4(n)].concat(); let list = |l: &[Vec<u8>]| { let mut o = [w4(l.len()), vec![1, 1]].concat(); let mut n = 1; for x in l { n += x.len() as u8; o.push(n); } for x in l { o.extend(x); } o };
    let shape = [num(0), num(0), vec![21], [500, 500, -500, 400, 0, -400, 3].map(num).concat(), vec![16, 6]].concat(); let store = [w2(1), w4(12), w2(1), w4(22), w2(1), w2(1), w2(0), w2(16384), w2(16384), w2(0), w2(0), w2(1), w2(0)].concat();
    let chars = list(&[vec![], shape]); let at = 5 + 19 + 4; let fonts = list(&[[big(0), big(0), vec![18]].concat()]); let (a, z) = (at + chars.len(), at + chars.len() + fonts.len()); let cff = [vec![2, 0, 5], w2(19), big(at), vec![17], big(a), vec![12, 36], big(z), vec![24], w4(0), chars, fonts, w2(store.len() as i32), store].concat();
    let (mut head, mut hhea, mut maxp) = (vec![0; 54], vec![0; 36], vec![0; 6]); head[18] = 4; (hhea[4], hhea[35]) = (4, 1); maxp[5] = 2; let cmap = [w2(0), w2(1), w2(3), w2(10), w4(12), w2(12), w2(0), w4(28), w4(0), w4(1), w4(0x65E5), w4(0x65E5), w4(1)].concat(); let fvar = [w4(0x10000), w2(16), w2(2), w2(1), w2(20), w2(0), w2(4), b"wght".to_vec(), w4(100 << 16), w4(100 << 16), w4(900 << 16), w4(256)].concat(); let name = [w2(0), w2(1), w2(18), w2(3), w2(1), w2(0x409), w2(1), w2(2), w2(0), w2(80)].concat();
    let l = [(b"CFF2", cff), (b"cmap", cmap), (b"fvar", fvar), (b"head", head), (b"hhea", hhea), (b"hmtx", [w2(1024), w2(0)].concat()), (b"maxp", maxp), (b"name", name)]; let mut b = [b"OTTO".to_vec(), w2(l.len() as i32), vec![0; 6]].concat(); let mut at = 12 + l.len() * 16; for (n, d) in &l { b.extend([n.to_vec(), w4(0), w4(at), w4(d.len())].concat()); at += d.len(); } for (_, d) in l { b.extend(d); }
    assert_eq!(about(&b), [("P".to_string(), 0, (100, 900), false)]); let open = |b: &[u8], w: u16| Face::new(Blob::Web(b.to_vec().into()), 0, 0).map(|f| f.weigh(w)); let wide = |w: u16| { let f = open(&b, w).unwrap(); f.box_of(f.gid('日')).unwrap().map(|v| (v * 1000. / 1024.).round()) }; assert_eq!((wide(100), wide(500), wide(900)), ([0., 0., 500., 500.], [0., 0., 700., 500.], [0., 0., 900., 500.]));
    for i in 0..b.len() { for v in [0, 1, 32, 255] { let mut x = b.clone(); x[i] = v; about(&x); if let Some(f) = open(&x, 700) { f.box_of(1); } } if let Some(f) = open(&b[..i], 700) { f.box_of(1); } }
}
