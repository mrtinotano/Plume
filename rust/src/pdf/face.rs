//! Las letras de un PDF: las que trae dentro (TrueType, CFF, Type 1 y las dibujadas a mano) y, si no trae, las más parecidas del equipo.
use super::names::{self, Book};
use super::{Dict, Doc, Lex, Ob, Stream, Tok, find};
use crate::paint;
use crate::svg::{M, P, Path, UNIT, mul, to};
use crate::ttf::{self, Blob, b2, b4};
use crate::util::{Map, atom};
use std::cell::RefCell;
use std::rc::Rc;

/// Un trozo del archivo de letras.
type Bit = (usize, usize);
pub type Shape = Vec<Vec<P>>;
/// Lo que se separa una curva de sus rayas, en tamaños de letra: para texto normal y para letras enormes.
const TOL: [f32; 2] = [0.0007, 0.00005];

// ---------- el dibujante de letras de CFF y Type 1 ----------
struct Pen { p: Path, m: M, at: P, open: bool }
impl Pen {
    fn new(m: M, fine: bool) -> Pen { Pen { p: Path::new(TOL[fine as usize]), m, at: (0., 0.), open: false } }
    fn hop(&mut self, dx: f32, dy: f32) { self.shut(); self.at = (self.at.0 + dx, self.at.1 + dy); }
    fn begin(&mut self) { if !self.open { self.p.start(to(&self.m, self.at)); self.open = true; } }
    fn line(&mut self, dx: f32, dy: f32) { self.begin(); self.at = (self.at.0 + dx, self.at.1 + dy); self.p.line(to(&self.m, self.at)); }
    fn curve(&mut self, d: [f32; 6]) { self.begin(); let a = (self.at.0 + d[0], self.at.1 + d[1]); let b = (a.0 + d[2], a.1 + d[3]); let z = (b.0 + d[4], b.1 + d[5]); self.at = z; self.p.curve(to(&self.m, a), to(&self.m, b), to(&self.m, z)); }
    fn shut(&mut self) { if self.open { self.p.close(); self.open = false; } }
    fn done(mut self) -> Shape { self.shut(); self.p.v.into_iter().map(|v| v.0).filter(|v| v.len() > 2).collect() }
}

// ---------- CFF ----------
#[derive(Default)] struct Priv { subrs: Vec<Bit>, m: Option<M>, /** con qué grupo de cambios empieza (CFF2) */ vs: usize }
pub struct Cff { b: Blob, /** qué trozo del archivo es */ at: Bit, chars: List, subrs: Vec<Bit>, privs: Vec<Priv>, /** de qué grupo es cada letra */ group: Vec<u8>, /** nombre (o número, en las de Asia) de cada letra */ sids: Vec<u16>, texts: Vec<Bit>, /** la letra de cada código, según el propio archivo */ code: Vec<u16>, m: M, pub asian: bool, /** dónde están, en el archivo entero, los cambios de las que traen todos los grosores (CFF2) */ pub store: usize }
/// Una lista de trozos sin copiarla: las letras chinas pasan de sesenta mil.
#[derive(Default)] struct List { at: usize, size: usize, n: usize, base: usize }
impl List {
    /// `big`: las de CFF2 cuentan con cuatro bytes.
    fn read(b: &[u8], at: &mut usize, big: bool) -> Option<List> {
        let k = if big { 4 } else { 2 }; b.get(*at..at.checked_add(k)?)?; let n = if big { b4(b, *at) } else { b2(b, *at) }; *at += k; if n == 0 { return Some(List::default()); } if n > b.len() { return None; }
        let size = *b.get(*at)? as usize; if !(1..=4).contains(&size) { return None; } let l = List { at: *at + 1, size, n, base: *at + (n + 1) * size }; let z = l.base + l.off(b, n)?; if z > b.len() { return None; } *at = z; Some(l)
    }
    fn off(&self, b: &[u8], i: usize) -> Option<usize> { let o = self.at + i * self.size; Some(b.get(o..o + self.size)?.iter().fold(0, |v, &c| v << 8 | c as usize)) }
    fn get(&self, b: &[u8], i: usize) -> Option<Bit> { if i >= self.n { return None; } let (a, z) = (self.base + self.off(b, i)?, self.base + self.off(b, i + 1)?); (a <= z && z <= b.len()).then_some((a, z)) }
}
fn index(b: &[u8], at: &mut usize, big: bool) -> Option<Vec<Bit>> { let l = List::read(b, at, big)?; (0..l.n).map(|i| l.get(b, i)).collect() }
/// Un diccionario CFF: números y luego la orden (las de dos bytes, a partir de 1200). En f64: con f32, las posiciones de más de 16 MB se redondean.
fn facts(b: &[u8]) -> Map<u32, Vec<f64>> {
    let (mut m, mut s, mut i) = (Map::default(), vec![], 0);
    while i < b.len() {
        let c = b[i] as i32; i += 1; let g = |k: usize| b.get(i + k).copied().unwrap_or(0) as i32;
        match c {
            0..=27 => { let k = if c == 12 { i += 1; 1200 + b.get(i - 1).copied().unwrap_or(0) as u32 } else { c as u32 }; m.insert(k, std::mem::take(&mut s)); } 28 => { s.push((g(0) << 8 | g(1)) as i16 as f64); i += 2; } 29 => { s.push((g(0) << 24 | g(1) << 16 | g(2) << 8 | g(3)) as f64); i += 4; }
            30 => { let mut t = String::new(); 'n: while let Some(&v) = b.get(i) { i += 1; for d in [v >> 4, v & 15] { match d { 0..=9 => t.push((b'0' + d) as char), 10 => t.push('.'), 11 => t.push('E'), 12 => t += "E-", 14 => t.push('-'), _ => break 'n } } } s.push(t.parse().unwrap_or(0.)); }
            32..=246 => s.push((c - 139) as f64), 247..=250 => { s.push(((c - 247) * 256 + g(0) + 108) as f64); i += 1; } 251..=254 => { s.push((-(c - 251) * 256 - g(0) - 108) as f64); i += 1; } _ => {}
        } if s.len() > 600 { break; }
    } m
}
impl Cff {
    pub fn new(blob: Blob, at: Bit) -> Option<Cff> {
        let b = blob.get(at.0..at.1)?; let big = *b.first()? == 2; let mut p = *b.get(2)? as usize; let (top, texts) = if big { let t = p; p += b2(b, 3); (facts(b.get(t..p)?), vec![]) } else { index(b, &mut p, false)?; let tops = index(b, &mut p, false)?; let t = tops.first()?; (facts(&b[t.0..t.1]), index(b, &mut p, false)?) }; let subrs = index(b, &mut p, big)?; let one = |m: &Map<u32, Vec<f64>>, k: u32| m.get(&k).and_then(|v| v.last()).map(|&v| v.max(0.) as usize);
        let chars = List::read(b, &mut one(&top, 17)?, big)?; let n = chars.n; let asian = big || top.contains_key(&1230); let mat = |m: &Map<u32, Vec<f64>>| m.get(&1207).filter(|v| v.len() == 6 && v[0] != 0.).map(|v| [0, 1, 2, 3, 4, 5].map(|i| v[i] as f32));
        let part = |m: &Map<u32, Vec<f64>>| { let mut r = Priv { m: mat(m), ..Default::default() }; if let Some([len, at]) = m.get(&18).map(|v| &v[..]) { let (len, at) = (len.max(0.) as usize, at.max(0.) as usize); if let Some(d) = b.get(at..at.saturating_add(len)) { let d = facts(d); r.vs = one(&d, 22).unwrap_or(0); if let Some(o) = one(&d, 19) { r.subrs = index(b, &mut (at + o), big).unwrap_or_default(); } } } r };
        let mut privs = vec![]; let mut group = vec![]; if asian { let mut p = one(&top, 1236)?; for x in index(b, &mut p, big)?.iter().take(256) { privs.push(part(&facts(&b[x.0..x.1]))); } if let Some(s) = one(&top, 1237) { match b.get(s)? { 0 => group = b.get(s + 1..s + 1 + n)?.to_vec(), 3 => { let k = b2(b, s + 1); group = vec![0; n]; for i in 0..k { let (a, z) = (b2(b, s + 3 + i * 3), b2(b, s + 6 + i * 3)); if let Some(g) = group.get_mut(a..z.min(n)) { g.fill(*b.get(s + 5 + i * 3)?); } } } 4 => { group = vec![0; n]; for i in 0..b4(b, s + 1).min(n) { let (a, z) = (b4(b, s + 5 + i * 6), b4(b, s + 11 + i * 6)); if let Some(g) = group.get_mut(a..z.min(n)) { g.fill(*b.get(s + 10 + i * 6)?); } } } _ => return None } } else if !big { return None; } } else { privs.push(part(&top)); }
        let mut sids: Vec<u16> = vec![0]; if !big { match one(&top, 15).unwrap_or(0) { 0..=2 => sids = (0..n as u32).map(|i| i as u16).collect(), at => { let k = *b.get(at)?; let mut p = at + 1; while sids.len() < n && p < b.len() { if k == 0 { sids.push(b2(b, p) as u16); p += 2; } else { let (f, l) = (b2(b, p), if k == 1 { p += 3; b.get(p - 1).copied().unwrap_or(0) as usize } else { p += 4; b2(b, p - 2) }); for i in 0..=l { if sids.len() < n { sids.push((f + i) as u16); } } } } } } }
        let m = mat(&top).unwrap_or([0.001, 0., 0., 0.001, 0., 0.]); let mut f = Cff { chars, subrs, privs, group, sids, texts, code: vec![], m, asian, store: if big { one(&top, 24).map_or(0, |o| at.0 + o + 2) } else { 0 }, b: blob.clone(), at };
        if !asian { let mut c = vec![0u16; 256]; match one(&top, 16).unwrap_or(0) { 0 | 1 => for (i, o) in c.iter_mut().enumerate() { if let Some(s) = names::sign(Book::Std, i as u8) { *o = f.named(&names::name(s)).unwrap_or(0); } }, at => { let k = *b.get(at)?; let mut g = 1u16; let mut p = at + 2; for _ in 0..*b.get(at + 1)? { let a = *b.get(p)? as usize; p += 1; if k & 127 == 0 { c[a] = g; g += 1; } else { for i in 0..=*b.get(p)? as usize { if let Some(o) = c.get_mut(a + i) { *o = g; } g = g.wrapping_add(1); } p += 1; } } if k & 128 != 0 { for i in 0..*b.get(p)? as usize { let (a, s) = (*b.get(p + 1 + i * 3)? as usize, b2(b, p + 2 + i * 3) as u16); if let Some(g) = f.sids.iter().position(|&x| x == s) { c[a] = g as u16; } } } } } f.code = c; } Some(f)
    }
    fn t(&self) -> &[u8] { &self.b[self.at.0..self.at.1] }
    fn label(&self, sid: u16) -> &[u8] { let k = sid as usize; if k < 391 { return names::KNOWN.split(' ').nth(k).unwrap().as_bytes(); } self.texts.get(k - 391).map_or(&[], |t| &self.t()[t.0..t.1]) }
    pub fn named(&self, n: &str) -> Option<u16> { let k = names::KNOWN.split(' ').position(|x| x == n).or_else(|| self.texts.iter().position(|t| &self.t()[t.0..t.1] == n.as_bytes()).map(|i| i + 391))? as u16; self.sids.iter().position(|&s| s == k).map(|g| g as u16) }
    /// La letra de un número de los de Asia.
    fn numbered(&self, cid: u32) -> u16 { if !self.asian { return cid as u16; } if self.sids.get(cid as usize) == Some(&(cid as u16)) { return cid as u16; } self.sids.iter().position(|&s| s as u32 == cid).unwrap_or(0) as u16 }
    /// `mix`: cuánto cuenta cada cambio con el grosor que se ha puesto.
    pub fn shape(&self, g: u16, fine: bool, mix: &[Vec<f32>]) -> Shape {
        let p = self.privs.get(self.group.get(g as usize).copied().unwrap_or(0) as usize); let m = match p.and_then(|p| p.m).filter(|_| self.asian) { Some(m) => if self.m[0] == 0.001 && m[0] != 1. { m } else { mul(&self.m, &m) }, None => self.m };
        let mut r = Two { f: self, subrs: p.map_or(&[], |p| &p.subrs), pen: Pen::new(m, fine), s: vec![], hints: 0, wide: self.t()[0] == 2, mem: [0.; 32], left: 200_000, mix, vs: p.map_or(0, |p| p.vs) }; if let Some(c) = self.chars.get(self.t(), g as usize) { r.run(c, 0); } r.pen.done()
    }
}
struct Two<'a> { f: &'a Cff, subrs: &'a [Bit], pen: Pen, s: Vec<f32>, hints: usize, /** ya se ha visto el ancho, que va suelto delante */ wide: bool, mem: [f32; 32], left: u32, mix: &'a [Vec<f32>], vs: usize }
impl Two<'_> {
    fn first(&mut self, odd: bool) { if !self.wide { self.wide = true; if odd && !self.s.is_empty() { self.s.remove(0); } } }
    /// Dice si la letra ha terminado.
    fn run(&mut self, (mut i, z): Bit, deep: u32) -> bool {
        let f = self.f; let b = f.t(); if deep > 12 { return true; }
        while i < z {
            let c = b[i] as i32; i += 1; self.left = self.left.saturating_sub(1); if self.left == 0 { return true; } let g = |k: usize| b.get(i + k).copied().unwrap_or(0) as i32; if self.s.len() > 520 { return true; }
            match c {
                28 => { self.s.push((g(0) << 8 | g(1)) as i16 as f32); i += 2; } 32..=246 => self.s.push((c - 139) as f32), 247..=250 => { self.s.push(((c - 247) * 256 + g(0) + 108) as f32); i += 1; } 251..=254 => { self.s.push((-(c - 251) * 256 - g(0) - 108) as f32); i += 1; } 255 => { self.s.push((g(0) << 24 | g(1) << 16 | g(2) << 8 | g(3)) as f32 / 65536.); i += 4; }
                1 | 3 | 18 | 23 => { self.first(self.s.len() & 1 == 1); self.hints += self.s.len() / 2; self.s.clear(); } 19 | 20 => { self.first(self.s.len() & 1 == 1); self.hints += self.s.len() / 2; self.s.clear(); i += self.hints.div_ceil(8); }
                21 => { self.first(self.s.len() > 2); if let [.., x, y] = self.s[..] { self.pen.hop(x, y); } self.s.clear(); } 22 | 4 => { self.first(self.s.len() > 1); if let Some(&v) = self.s.last() { if c == 22 { self.pen.hop(v, 0.) } else { self.pen.hop(0., v) } } self.s.clear(); }
                10 | 29 => { let l = if c == 10 { self.subrs } else { &f.subrs[..] }; let bias = if l.len() < 1240 { 107 } else if l.len() < 33900 { 1131 } else { 32768 }; let Some(k) = self.s.pop() else { return true }; let Some(&r) = usize::try_from(k as i32 + bias).ok().and_then(|k| l.get(k)) else { return true }; if self.run(r, deep + 1) { return true; } } 11 => return false,
                14 => { self.first(self.s.len() == 1 || self.s.len() == 5); if let [x, y, base, mark] = self.s[..] { self.pen.shut(); for (c, x, y) in [(base, 0., 0.), (mark, x, y)] { if let Some(g) = names::sign(Book::Std, c as u8).and_then(|s| f.named(&names::name(s))).and_then(|g| f.chars.get(b, g as usize)) { self.pen.at = (x, y); self.s.clear(); self.hints = 0; self.wide = false; self.run(g, deep + 6); self.pen.shut(); } } } self.pen.shut(); return true; }
                15 if f.store != 0 => self.vs = self.s.pop().unwrap_or(0.) as usize,
                16 if f.store != 0 => { let Some(w) = self.mix.get(self.vs) else { return true }; let n = self.s.pop().unwrap_or(0.) as usize; let Some(a) = n.checked_mul(w.len() + 1).and_then(|k| self.s.len().checked_sub(k)) else { return true }; for i in 0..n { self.s[a + i] += w.iter().zip(&self.s[a + n + i * w.len()..]).map(|(w, d)| w * d).sum::<f32>(); } self.s.truncate(a + n); }
                _ => {
                    let c = if c == 12 { i += 1; 1200 + b.get(i - 1).copied().unwrap_or(0) as i32 } else { c }; if (1203..=1230).contains(&c) { if self.sum(c).is_none() { return true; } continue; }
                    let s = std::mem::take(&mut self.s); let p = &mut self.pen; let n = s.len();
                    match c {
                        5 => for d in s.chunks_exact(2) { p.line(d[0], d[1]); }, 6 | 7 => for (k, &d) in s.iter().enumerate() { if (k & 1 == 0) == (c == 6) { p.line(d, 0.) } else { p.line(0., d) } }, 8 => for d in s.chunks_exact(6) { p.curve(d.try_into().unwrap()); },
                        24 if n >= 2 => { for d in s[..n - 2].chunks_exact(6) { p.curve(d.try_into().unwrap()); } p.line(s[n - 2], s[n - 1]); } 25 if n >= 6 => { for d in s[..n - 6].chunks_exact(2) { p.line(d[0], d[1]); } p.curve(s[n - 6..].try_into().unwrap()); }
                        26 | 27 => { let odd = n & 1; let mut k = if odd == 1 && n > 0 { s[0] } else { 0. }; for d in s[odd.min(n)..].chunks_exact(4) { p.curve(if c == 26 { [k, d[0], d[1], d[2], 0., d[3]] } else { [d[0], k, d[1], d[2], d[3], 0.] }); k = 0.; } }
                        30 | 31 => { let mut flat = c == 31; let l = n / 4; for (k, d) in s.chunks_exact(4).take(l).enumerate() { let e = if k + 1 == l && n % 4 == 1 { s[n - 1] } else { 0. }; p.curve(if flat { [d[0], 0., d[1], d[2], e, d[3]] } else { [0., d[0], d[1], d[2], d[3], e] }); flat = !flat; } }
                        1234 if n >= 7 => { p.curve([s[0], 0., s[1], s[2], s[3], 0.]); p.curve([s[4], 0., s[5], -s[2], s[6], 0.]); } 1235 if n >= 12 => { p.curve(s[..6].try_into().unwrap()); p.curve(s[6..12].try_into().unwrap()); } 1236 if n >= 9 => { p.curve([s[0], s[1], s[2], s[3], s[4], 0.]); p.curve([s[5], 0., s[6], s[7], s[8], -(s[1] + s[3] + s[7])]); }
                        1237 if n >= 11 => { let (x, y) = (s[0] + s[2] + s[4] + s[6] + s[8], s[1] + s[3] + s[5] + s[7] + s[9]); p.curve(s[..6].try_into().unwrap()); p.curve(if x.abs() > y.abs() { [s[6], s[7], s[8], s[9], s[10], -y] } else { [s[6], s[7], s[8], s[9], -x, s[10]] }); } _ => {}
                    }
                }
            }
        } false
    }
    fn sum(&mut self, c: i32) -> Option<()> {
        let s = &mut self.s; let two = |s: &mut Vec<f32>, f: fn(f32, f32) -> f32| { let b = s.pop()?; let a = s.pop()?; s.push(f(a, b)); Some(()) }; let yes = |b: bool| b as u8 as f32; let _ = yes;
        match c - 1200 {
            3 => two(s, |a, b| (a != 0. && b != 0.) as u8 as f32)?, 4 => two(s, |a, b| (a != 0. || b != 0.) as u8 as f32)?, 5 => { let v = s.pop()?; s.push((v == 0.) as u8 as f32); } 9 => { let v = s.pop()?; s.push(v.abs()); } 10 => two(s, |a, b| a + b)?, 11 => two(s, |a, b| a - b)?, 12 => two(s, |a, b| if b == 0. { 0. } else { a / b })?, 14 => { let v = s.pop()?; s.push(-v); } 15 => two(s, |a, b| (a == b) as u8 as f32)?, 18 => { s.pop()?; }
            20 => { let i = s.pop()? as usize; let v = s.pop()?; *self.mem.get_mut(i)? = v; } 21 => { let i = s.pop()? as usize; s.push(*self.mem.get(i)?); } 22 => { let (v2, v1, s2, s1) = (s.pop()?, s.pop()?, s.pop()?, s.pop()?); s.push(if v1 <= v2 { s1 } else { s2 }); } 23 => s.push(0.5), 24 => two(s, |a, b| a * b)?, 26 => { let v = s.pop()?; s.push(v.max(0.).sqrt()); } 27 => { let v = *s.last()?; s.push(v); }
            28 => { let n = s.len(); if n < 2 { return None; } s.swap(n - 1, n - 2); } 29 => { let i = s.pop()?.max(0.) as usize; let v = *s.get(s.len().checked_sub(i + 1)?)?; s.push(v); } 30 => { let (j, n) = (s.pop()? as i64, s.pop()?.max(0.) as usize); let k = s.len().checked_sub(n)?; if n > 0 { s[k..].rotate_right(j.rem_euclid(n as i64) as usize); } } _ => {}
        } Some(())
    }
}

// ---------- Type 1 ----------
pub struct Old { subrs: Vec<Vec<u8>>, chars: Map<u64, Vec<u8>>, code: Vec<String>, m: M }
/// Descifra: así venían los tipos de letra para que no se pudieran copiar.
fn veil(b: &[u8], mut r: u16, skip: usize) -> Vec<u8> { let mut o: Vec<u8> = b.iter().map(|&c| { let p = c ^ (r >> 8) as u8; r = (c as u16).wrapping_add(r).wrapping_mul(52845).wrapping_add(22719); p }).collect(); o.drain(..skip.min(o.len())); o }
fn key(n: &[u8]) -> u64 { crate::util::exact(n) }
impl Old {
    pub fn new(b: &[u8]) -> Option<Old> {
        let mut b = b.to_vec(); if b.first() == Some(&0x80) { let (mut o, mut i) = (vec![], 0); while b.get(i) == Some(&0x80) && b.get(i + 1).is_some_and(|&k| k < 3) { let n = u32::from_le_bytes(b.get(i + 2..i + 6)?.try_into().ok()?) as usize; o.extend_from_slice(b.get(i + 6..)?.get(..n).unwrap_or(&b[i + 6..])); i = i.saturating_add(6).saturating_add(n); } b = o; }
        let e = find(&b, b"eexec", 0)?; let head = &b[..e]; let mut s = e + 5; while b.get(s).is_some_and(|c| matches!(c, 32 | 9 | 10 | 13)) { s += 1; } let body = &b[s..];
        let body = if body.len() >= 4 && body[..4].iter().all(|c| c.is_ascii_hexdigit()) { let (mut o, mut h) = (vec![], None); for &c in body { if let Some(v) = (c as char).to_digit(16) { h = match h { None => Some(v), Some(a) => { o.push((a * 16 + v) as u8); None } }; } else if !c.is_ascii_whitespace() { break; } } o } else { body.to_vec() }; let p = veil(&body, 55665, 4);
        let mut m = [0.001, 0., 0., 0.001, 0., 0.]; if let Some(k) = find(head, b"/FontMatrix", 0) { let mut l = Lex::new(head, k + 11, false); if let Tok::Ob(o) = l.next(0) { let v: Vec<f32> = o.list().iter().filter_map(|x| x.num()).collect(); if v.len() == 6 && v[0] != 0. { m.copy_from_slice(&v); } } }
        let mut code: Vec<String> = vec![String::new(); 256]; if let Some(k) = find(head, b"/Encoding", 0) { let mut l = Lex::new(head, k + 9, false); if l.says(b"StandardEncoding") { for (i, c) in code.iter_mut().enumerate() { if let Some(s) = names::sign(Book::Std, i as u8) { *c = names::name(s); } } } else { for _ in 0..6000 { match l.next(0) { Tok::Word(a, z) if &head[a..z] == b"dup" => if let (Tok::Ob(Ob::Num(n)), Tok::Ob(Ob::Name(s))) = (l.next(0), l.next(0)) { if let Some(c) = code.get_mut(n as usize) { *c = String::from_utf8_lossy(&s).into(); } }, Tok::Word(a, z) if matches!(&head[a..z], b"def" | b"readonly") => break, Tok::End => break, _ => {} } } } }
        let four = find(&p, b"/lenIV", 0).and_then(|k| Lex::new(&p, k + 6, false).uint()).unwrap_or(4); let mut f = Old { subrs: vec![], chars: Map::default(), code, m };
        // el número de bytes, una orden corta (RD o -|), un espacio, y los bytes
        let blob = |l: &mut Lex| -> Option<Vec<u8>> { let n = l.uint()?; if n > 65535 { return None; } l.skip(); while p.get(l.i).is_some_and(|&c| !super::blank(c)) { l.i += 1; } let s = l.i + 1; let r = p.get(s..s + n)?; l.i = s + n; Some(if four < 64 { veil(r, 4330, four) } else { r.to_vec() }) };
        let c = find(&p, b"/CharStrings", 0)?; if let Some(k) = find(&p[..c], b"/Subrs", 0) { let mut l = Lex::new(&p, k + 6, false); let n = l.uint().unwrap_or(0).min(65536); while l.i < c { match l.next(0) { Tok::Word(a, z) if &p[a..z] == b"dup" => { let Some(i) = l.uint() else { break }; let Some(s) = blob(&mut l) else { break }; if i < n { if f.subrs.len() <= i { f.subrs.resize(i + 1, vec![]); } f.subrs[i] = s; } } Tok::End => break, _ => {} } if l.b.get(l.i).is_none() { break; } if f.subrs.len() == n && n > 0 { break; } } }
        let mut l = Lex::new(&p, c + 12, false); loop { match l.next(0) { Tok::Ob(Ob::Name(n)) => if let Some(s) = blob(&mut l) { f.chars.insert(key(&n), s); }, Tok::Word(a, z) if &p[a..z] == b"end" => if !f.chars.is_empty() { break; }, Tok::End => break, _ => {} } } (!f.chars.is_empty()).then_some(f)
    }
    fn shape(&self, n: u64, fine: bool) -> Shape { let mut r = One { f: self, pen: Pen::new(self.m, fine), s: vec![], ps: vec![], flex: None, left: 200_000 }; if let Some(c) = self.chars.get(&n) { r.run(c, 0); } r.pen.done() }
}
struct One<'a> { f: &'a Old, pen: Pen, s: Vec<f32>, ps: Vec<f32>, /** los puntos de una curva casi recta */ flex: Option<Vec<P>>, left: u32 }
impl One<'_> {
    fn hop(&mut self, x: f32, y: f32) { if let Some(f) = &mut self.flex { self.pen.at = (self.pen.at.0 + x, self.pen.at.1 + y); f.push(self.pen.at); } else { self.pen.hop(x, y); } }
    fn run(&mut self, b: &[u8], deep: u32) -> bool {
        let mut i = 0; if deep > 12 { return true; }
        while i < b.len() {
            let c = b[i] as i32; i += 1; self.left = self.left.saturating_sub(1); if self.left == 0 || self.s.len() > 300 { return true; } let g = |k: usize| b.get(i + k).copied().unwrap_or(0) as i32;
            match c {
                32..=246 => self.s.push((c - 139) as f32), 247..=250 => { self.s.push(((c - 247) * 256 + g(0) + 108) as f32); i += 1; } 251..=254 => { self.s.push((-(c - 251) * 256 - g(0) - 108) as f32); i += 1; } 255 => { self.s.push((g(0) << 24 | g(1) << 16 | g(2) << 8 | g(3)) as f32); i += 4; }
                10 => { let Some(k) = self.s.pop() else { return true }; let f = self.f; let Some(r) = f.subrs.get(k.max(0.) as usize) else { return true }; if self.run(r, deep + 1) { return true; } } 11 => return false, 14 => { self.pen.shut(); return true; }
                12 => { i += 1; match b.get(i - 1).copied().unwrap_or(0) {
                    12 => { let (Some(b), Some(a)) = (self.s.pop(), self.s.pop()) else { return true }; self.s.push(if b == 0. { 0. } else { a / b }); } 17 => { let v = self.ps.pop().unwrap_or(0.); self.s.push(v); }
                    16 => {
                        let (Some(k), Some(n)) = (self.s.pop(), self.s.pop()) else { return true }; let at = self.s.len().saturating_sub(n.max(0.) as usize); let mut a = self.s.split_off(at);
                        match k as i32 { 1 => self.flex = Some(vec![]), 2 => {} 0 => { if let Some(p) = self.flex.take().filter(|p| p.len() >= 7) { let o = self.pen.p.v.last().map_or(p[0], |_| self.pen.at); let _ = o; self.pen.begin(); for q in [&p[1..4], &p[4..7]] { let m = self.pen.m; self.pen.p.curve(to(&m, q[0]), to(&m, q[1]), to(&m, q[2])); } self.pen.at = p[6]; } self.ps = vec![self.pen.at.1, self.pen.at.0]; } _ => { a.reverse(); self.ps = a; } }
                    }
                    6 => { if let [_, x, y, base, mark] = self.s[..] { let f = self.f; let o = self.pen.at.0; self.s.clear(); for (c, x, y) in [(base, 0., 0.), (mark, x, y)] { if let Some(r) = names::sign(Book::Std, c as u8).and_then(|s| f.chars.get(&key(names::name(s).as_bytes()))) { let mut p = One { f, pen: Pen::new(mul(&f.m, &[1., 0., 0., 1., x, y]), false), s: vec![], ps: vec![], flex: None, left: self.left / 2 }; if deep < 2 { p.run(r, deep + 10); } p.pen.shut(); self.pen.p.v.append(&mut p.pen.p.v); } } let _ = o; } return true; }
                    7 => { if let [x, y, ..] = self.s[..] { self.pen.at = (x, y); } self.s.clear(); } _ => self.s.clear()
                } }
                _ => {
                    let s = std::mem::take(&mut self.s);
                    match (c, &s[..]) {
                        (13, [x, ..]) => self.pen.at = (*x, 0.), (21, [.., x, y]) => self.hop(*x, *y), (22, [.., x]) => self.hop(*x, 0.), (4, [.., y]) => self.hop(0., *y), (5, [x, y, ..]) => self.pen.line(*x, *y), (6, [x, ..]) => self.pen.line(*x, 0.), (7, [y, ..]) => self.pen.line(0., *y), (9, _) => self.pen.shut(),
                        (8, [a, b, c, d, e, f, ..]) => self.pen.curve([*a, *b, *c, *d, *e, *f]), (30, [a, b, c, d, ..]) => self.pen.curve([0., *a, *b, *c, *d, 0.]), (31, [a, b, c, d, ..]) => self.pen.curve([*a, 0., *b, *c, 0., *d]), _ => {}
                    }
                }
            }
        } false
    }
}

// ---------- listas de códigos ----------
/// De códigos a números de letra, o a texto.
#[derive(Default)] struct Codes { /** cuántos bytes, y desde dónde hasta dónde */ spans: Vec<(usize, u32, u32)>, /** ordenados: desde, hasta, y en qué se convierte el primero */ runs: Vec<(u32, u32, u32)>, text: Map<u32, String>, /** los códigos son ya signos de Unicode, o de una de las páginas antiguas de Windows */ page: Option<u32> }
fn wide(s: &[u8]) -> String { String::from_utf16_lossy(&s.chunks(2).map(|c| (c[0] as u16) << 8 | c.get(1).copied().unwrap_or(0) as u16).collect::<Vec<_>>()) }
impl Codes {
    fn read(doc: &Doc, o: &Ob, deep: u32) -> Codes {
        let mut c = Codes::default();
        if let Ob::Name(n) = o {
            let n = String::from_utf8_lossy(n); let two = |p| Codes { spans: vec![(2, 0, 0xFFFF)], page: p, ..Default::default() }; if n.starts_with("Identity") { return two(None); } if n.contains("UCS2") || n.contains("UTF16") { return two(Some(0)); }
            // límite: sin las tablas de Adobe para Asia, el código se pasa a texto y se busca ese signo; con letras incrustadas que van por número no basta
            let (p, lead): (u32, &[(u32, u32)]) = if n.contains("RKSJ") { (932, &[(0x81, 0x9F), (0xE0, 0xFC)]) } else if n.contains("GB") { (936, &[(0x81, 0xFE)]) } else if n.contains("B5") || n.contains("CNS") { (950, &[(0x81, 0xFE)]) } else if n.contains("KSC") { (949, &[(0x81, 0xFE)]) } else if n.contains("EUC") { (20932, &[(0x8E, 0x8E), (0xA1, 0xFE)]) } else { return two(None) };
            c.page = Some(p); c.spans.extend(lead.iter().map(|&(a, z)| (2, a << 8 | 0x40, z << 8 | 0xFE))); c.spans.push((1, 0, 0xFF)); return c;
        }
        let Ob::Stream(s) = o else { return c }; if let (Some(d), true) = (Some(&s.d), deep < 5) { let u = doc.at(d, "UseCMap"); if !u.nil() { c = Codes::read(doc, &u, deep + 1); } } let b = doc.plain(s); let mut l = Lex::new(&b, 0, false); let v = |s: &[u8]| s.iter().take(4).fold(0u32, |v, &c| v << 8 | c as u32); let mut last = Ob::Nil;
        loop {
            match l.next(0) {
                Tok::Ob(o) => last = o, Tok::End => break, Tok::Shut(_) => {}
                Tok::Word(a, z) => { let w = &b[a..z]; let mut each = |n: usize, f: &mut dyn FnMut(&[Ob])| { let mut r = vec![]; loop { match l.next(0) { Tok::Ob(o) => { r.push(o); if r.len() == n { f(&r); r.clear(); } } Tok::Shut(_) => {} _ => break } } };
                    match w {
                        b"usecmap" if deep < 5 => { let k = Codes::read(doc, &last, deep + 1); c.spans.extend(k.spans); c.runs.extend(k.runs); c.page = c.page.or(k.page); }
                        b"begincodespacerange" => each(2, &mut |r| c.spans.push((r[0].str().len().clamp(1, 4), v(r[0].str()), v(r[1].str())))), b"begincidrange" => each(3, &mut |r| c.runs.push((v(r[0].str()), v(r[1].str()), r[2].int().unwrap_or(0) as u32))), b"begincidchar" => each(2, &mut |r| c.runs.push((v(r[0].str()), v(r[0].str()), r[1].int().unwrap_or(0) as u32))),
                        b"beginbfchar" => each(2, &mut |r| { c.text.insert(v(r[0].str()), if let Ob::Name(n) = &r[1] { names::text(&String::from_utf8_lossy(n)).unwrap_or_default() } else { wide(r[1].str()) }); }),
                        b"beginbfrange" => each(3, &mut |r| { let (a, z) = (v(r[0].str()), v(r[1].str())); if z < a || z - a > 0xFFFF || c.text.len() > 1 << 18 { return; } if let Ob::List(l) = &r[2] { for (i, t) in l.iter().enumerate().take((z - a) as usize + 1) { c.text.insert(a + i as u32, wide(t.str())); } return; } let mut t = r[2].str().to_vec(); if t.is_empty() { return; } for k in a..=z { c.text.insert(k, wide(&t)); let n = t.len(); let low = if n > 1 { (t[n - 2] as u16) << 8 | t[n - 1] as u16 } else { t[0] as u16 }.wrapping_add(1); if n > 1 { t[n - 2] = (low >> 8) as u8; } t[n - 1] = low as u8; } }), _ => {}
                    } }
            } if c.runs.len() > 1 << 18 { break; }
        } c.runs.sort_unstable(); c
    }
    /// El código que empieza ahí y cuántos bytes ocupa.
    fn next(&self, s: &[u8]) -> (u32, usize) {
        let mut v = 0u32; for n in 1..=s.len().min(4) { v = v << 8 | s[n - 1] as u32; if self.spans.iter().any(|&(k, a, z)| k == n && (0..n).all(|i| { let (x, a, z) = (v >> (i * 8) & 255, a >> (i * 8) & 255, z >> (i * 8) & 255); x >= a && x <= z })) { return (v, n); } }
        let n = self.spans.iter().map(|s| s.0).min().unwrap_or(2).min(s.len()); (s[..n].iter().fold(0, |v, &c| v << 8 | c as u32), n)
    }
    fn cid(&self, c: u32) -> u32 { if self.runs.is_empty() { return c; } let i = self.runs.partition_point(|r| r.0 <= c); self.runs[..i].iter().rev().take(8).find(|r| c <= r.1).map_or(0, |r| r.2 + c - r.0) }
}

// ---------- una fuente ----------
enum Src { Ttf(Box<ttf::Face>), Cff(Box<Cff>), Old(Box<Old>), /** del equipo: familia, grosor y cursiva */ Here(u16, u16, bool) }
/// Las que se dibujan con las mismas órdenes que una página.
pub struct Hand { pub m: M, pub procs: Vec<Option<Rc<Stream>>>, pub res: Ob }
#[derive(Clone, Copy)] pub struct Glyph { pub code: u32, /** el espacio de un solo byte, al que se le suma lo que se separan las palabras */ pub gap: bool, pub w: f32, /** en vertical: de dónde cuelga y cuánto baja */ pub v: Option<[f32; 3]> }
pub struct Font { src: Option<Src>, pub hand: Option<Hand>, /** de códigos a letras del archivo, en las de un solo byte */ gids: Vec<u16>, signs: Vec<String>, old: Vec<u64>, codes: Option<Codes>, says: Option<Codes>, /** de números a letras, en las de Asia */ map: Option<Vec<u8>>, w: Map<u32, f32>, dw: f32, tall: Option<(f32, f32, Map<u32, [f32; 3]>)>, memo: RefCell<Map<u32, Rc<Shape>>> }
pub fn matrix(v: &[f32]) -> Option<M> { (v.len() >= 6).then(|| [v[0], v[1], v[2], v[3], v[4], v[5]]) }
impl Font {
    pub fn read(doc: &Doc, d: &Dict) -> Font {
        let kind = doc.at(d, "Subtype"); let asian = kind.is("Type0"); let kid = if asian { doc.val(doc.at(d, "DescendantFonts").list().first().unwrap_or(&Ob::Nil)) } else { Ob::Nil }; let k = kid.dict().unwrap_or(d); let desc = doc.at(k, "FontDescriptor"); let desc = desc.dict();
        let base = String::from_utf8_lossy(doc.at(d, "BaseFont").name()).into_owned(); let flags = desc.and_then(|f| doc.at(f, "Flags").int()).unwrap_or(0); let bare = |s: &str| s.split_once('+').filter(|x| x.0.len() == 6).map_or(s.to_string(), |x| x.1.to_string()); let base = bare(&base);
        let mut f = Font { src: None, hand: None, gids: vec![], signs: vec![], old: vec![], codes: None, says: None, map: None, w: Map::default(), dw: 0., tall: None, memo: Default::default() }; let to = doc.at(d, "ToUnicode"); if matches!(to, Ob::Stream(_)) { f.says = Some(Codes::read(doc, &to, 0)).filter(|c| !c.text.is_empty()); }
        if let Some(Ob::Stream(s)) = desc.map(|x| ["FontFile3", "FontFile2", "FontFile"].iter().map(|k| doc.at(x, k)).find(|o| !o.nil()).unwrap_or_default()) { f.src = open(doc.plain(&s)); }
        let own = f.src.is_some(); if !own && !kind.is("Type3") { f.src = Some(like(&base, flags, desc.and_then(|x| doc.at(x, "FontWeight").num()).unwrap_or(0.), desc.and_then(|x| doc.at(x, "ItalicAngle").num()).unwrap_or(0.) != 0.)); }
        if asian { f.many(doc, d, k); return f; }
        // las de un byte: qué signo y qué letra es cada código
        let enc = doc.at(d, "Encoding"); let low = base.to_ascii_lowercase(); let book = |o: &Ob| match o.name() { b"WinAnsiEncoding" => Some(Book::Win), b"MacRomanEncoding" => Some(Book::Mac), b"StandardEncoding" => Some(Book::Std), _ => None }; let given = book(&enc).or_else(|| book(&doc.at(enc.dict()?, "BaseEncoding")));
        let shapes = if low.starts_with("symbol") { Some(Book::Sym) } else if low.contains("dingbats") { Some(Book::Zapf) } else { None }; let own_code: Option<Vec<String>> = match &f.src { Some(Src::Old(t)) => Some(t.code.clone()), Some(Src::Cff(c)) if !c.asian => Some(c.code.iter().map(|&g| if g == 0 { String::new() } else { String::from_utf8_lossy(c.label(c.sids.get(g as usize).copied().unwrap_or(0))).into() }).collect()), _ => None };
        let mut name: Vec<String> = match (&own_code, given, shapes) { (Some(l), None, _) => l.clone(), (_, _, Some(b)) if !own => (0..=255).map(|c| names::sign(b, c).map_or(String::new(), names::name)).collect(), _ => { let b = given.unwrap_or(Book::Std); (0..=255).map(|c| names::sign(b, c).map_or(String::new(), names::name)).collect() } };
        let mut some = given.is_some(); if let Some(e) = enc.dict() { let mut at = 0usize; for x in doc.at(e, "Differences").list() { match doc.val(x) { Ob::Num(n) => at = n.max(0.) as usize, Ob::Name(n) => { if let Some(o) = name.get_mut(at) { *o = String::from_utf8_lossy(&n).into(); some = true; } at += 1; } _ => {} } } }
        f.signs = name.iter().enumerate().map(|(i, n)| { if let (Some(b), None) = (shapes, names::text(n)) { return names::sign(b, i as u8).map_or(String::new(), Into::into); } names::text(n).unwrap_or_default() }).collect();
        match &f.src {
            Some(Src::Ttf(t)) => f.gids = simple(t, &name, some, flags & 4 != 0), Some(Src::Cff(c)) => f.gids = (0..256).map(|i| if name[i].is_empty() { if own_code.is_some() { c.code.get(i).copied().unwrap_or(0) } else { 0 } } else { c.named(&name[i]).unwrap_or_else(|| c.code.get(i).copied().unwrap_or(0)) }).collect(),
            Some(Src::Old(t)) => f.old = (0..256).map(|i| { let k = key(name[i].as_bytes()); if t.chars.contains_key(&k) { k } else { key(t.code[i].as_bytes()) } }).collect(), _ => {}
        }
        if let (Some(Src::Ttf(_)), true) = (&f.src, f.says.is_none() && !some) { for (i, s) in f.signs.iter_mut().enumerate() { if let Some(c) = names::sign(Book::Win, i as u8) { *s = c.into(); } } }
        let first = doc.at(d, "FirstChar").int().unwrap_or(0).clamp(0, 255) as u32; let ws = doc.at(d, "Widths"); let mut unit = 0.001; let miss = desc.and_then(|x| doc.at(x, "MissingWidth").num());
        if kind.is("Type3") { let m = matrix(&doc.nums(d.get("FontMatrix"))).unwrap_or([0.001, 0., 0., 0.001, 0., 0.]); unit = m[0]; let p = doc.at(d, "CharProcs"); let procs = (0..256).map(|i| match p.dict().filter(|_| !name[i].is_empty()).map(|p| doc.at(p, &name[i])) { Some(Ob::Stream(s)) => Some(s), _ => None }).collect(); f.hand = Some(Hand { m, procs, res: doc.at(d, "Resources") }); }
        if !ws.list().is_empty() { for (i, w) in ws.list().iter().enumerate().take(256) { if let Some(w) = doc.val(w).num() { f.w.insert(first + i as u32, w * unit); } } f.dw = miss.unwrap_or(0.) * unit; } else { for c in 0..256u32 { let w = f.natural(c); f.w.insert(c, if w > 0. { w } else { miss.unwrap_or(0.) * unit }); } } f
    }
    /// Las de muchos signos: las de Asia y casi todas las que hacen hoy los programas.
    fn many(&mut self, doc: &Doc, d: &Dict, k: &Dict) {
        let e = doc.at(d, "Encoding"); let mut c = Codes::read(doc, &e, 0); if c.spans.is_empty() { c.spans.push((2, 0, 0xFFFF)); } let tall = e.name().ends_with(b"V") || e.dict().is_some_and(|x| doc.at(x, "WMode").int() == Some(1)); self.codes = Some(c); self.dw = doc.at(k, "DW").num().unwrap_or(1000.) / 1000.; if let Ob::Stream(s) = doc.at(k, "CIDToGIDMap") { self.map = Some(doc.plain(&s)); }
        let runs = |o: Ob, n: usize, f: &mut dyn FnMut(u32, &[f32])| { let l: Vec<Ob> = o.list().iter().map(|x| doc.val(x)).collect(); let mut i = 0; while i + 1 < l.len() { let Some(a) = l[i].int() else { i += 1; continue }; if let Ob::List(v) = &l[i + 1] { let v: Vec<f32> = v.iter().filter_map(|x| doc.val(x).num()).collect(); for (j, w) in v.chunks_exact(n).enumerate() { f(a as u32 + j as u32, w); } i += 2; } else { let Some(z) = l[i + 1].int() else { break }; let w: Vec<f32> = l[i + 2..].iter().take(n).filter_map(|x| x.num()).collect(); if w.len() < n { break; } for c in a..=z.min(a + 65535) { f(c as u32, &w); } i += 2 + n; } } };
        let mut w = Map::default(); runs(doc.at(k, "W"), 1, &mut |c, v| { w.insert(c, v[0] / 1000.); }); self.w = w; if tall { let v = doc.nums(k.get("DW2")); let mut m = Map::default(); runs(doc.at(k, "W2"), 3, &mut |c, v| { m.insert(c, [v[1] / 1000., v[2] / 1000., v[0] / 1000.]); }); self.tall = Some((v.first().unwrap_or(&880.) / 1000., v.get(1).unwrap_or(&-1000.) / 1000., m)); }
    }
    pub fn tall(&self) -> bool { self.tall.is_some() }
    pub fn split(&self, s: &[u8]) -> Vec<Glyph> {
        let Some(c) = &self.codes else { return s.iter().map(|&b| Glyph { code: b as u32, gap: b == 32, w: self.w.get(&(b as u32)).copied().unwrap_or(self.dw), v: None }).collect() }; let (mut o, mut i) = (Vec::with_capacity(s.len() / 2), 0);
        while i < s.len() { let (v, n) = c.next(&s[i..]); i += n.max(1); let cid = c.cid(v); let w = self.w.get(&cid).copied().unwrap_or(self.dw); o.push(Glyph { code: v, gap: n == 1 && v == 32, w, v: self.tall.as_ref().map(|t| t.2.get(&cid).copied().unwrap_or([w / 2., t.0, t.1])) }); } o
    }
    /// Lo que pone, para copiarlo y buscarlo.
    pub fn text(&self, c: u32) -> String {
        if let Some(t) = self.says.as_ref().and_then(|s| s.text.get(&c)) { return t.clone(); } let Some(k) = &self.codes else { return self.signs.get(c as usize).cloned().unwrap_or_default() };
        match k.page { Some(0) => char::from_u32(c).map_or(String::new(), Into::into), Some(p) => crate::charset::Charset::of(match p { 932 => "sjis", 936 => "gbk", 950 => "big5", 949 => "euc-kr", _ => "euc-jp" }).map_or(String::new(), |s| s.text(&if c > 255 { vec![(c >> 8) as u8, c as u8] } else { vec![c as u8] })), None => match &self.src { Some(Src::Ttf(t)) if self.says.is_none() => back(t, self.gid(c)), _ => String::new() } }
    }
    fn gid(&self, c: u32) -> u16 {
        let Some(k) = &self.codes else { return self.gids.get(c as usize).copied().unwrap_or(0) }; let cid = k.cid(c); if let Some(m) = &self.map { return b2(m, cid as usize * 2) as u16; }
        match &self.src { Some(Src::Cff(f)) => f.numbered(cid), Some(Src::Ttf(t)) if k.page.is_some() => self.text(c).chars().next().map_or(0, |c| t.gid(c)), _ => cid as u16 }
    }
    /// Lo que avanza según el archivo de letras.
    fn natural(&self, c: u32) -> f32 { match &self.src { Some(Src::Here(f, w, it)) => paint::font_at(*f, 1000, *w, *it).width(&self.text(c)) / 1000., Some(Src::Ttf(t)) => t.adv(self.gid(c)) as f32 / t.em, _ => 0. } }
    /// El contorno de una letra a tamaño 1, con la vertical hacia arriba. `big`: se va a ver enorme.
    pub fn shape(&self, g: &Glyph, big: bool) -> Rc<Shape> {
        let k = g.code << 1 | big as u32; if let Some(s) = self.memo.borrow().get(&k) { return s.clone(); }
        let s = match &self.src {
            Some(Src::Ttf(t)) => { let mut o = vec![]; t.outline(self.gid(g.code), 1., 0., 0., &mut o); for p in o.iter_mut().flatten() { p.1 = -p.1; } o } Some(Src::Cff(f)) => f.shape(self.gid(g.code), big, &[]), Some(Src::Old(f)) => self.old.get(g.code as usize).map_or(vec![], |&n| f.shape(n, big)),
            // las del equipo, encogidas si son más anchas que las que tocaban
            Some(Src::Here(f, w, it)) => { let t = self.text(g.code); let (mut o, adv) = paint::font_at(*f, 1000, *w, *it).outline(&t); let k = if g.w > 0.01 && adv > 1. { let k = g.w * 1000. / adv; if k < 0.98 { k.max(0.4) } else { 1. } } else { 1. }; for p in o.iter_mut().flatten() { *p = (p.0 * k / 1000., -p.1 / 1000.); } o } None => vec![]
        }; let s = Rc::new(s); let mut m = self.memo.borrow_mut(); if m.len() > 4000 { m.clear(); } m.insert(k, s.clone()); s
    }
}
/// Qué archivo es se mira por dentro: los nombres de dentro del PDF mienten a menudo.
fn open(b: Vec<u8>) -> Option<Src> {
    if b.starts_with(b"%!") || b.first() == Some(&0x80) || find(&b[..b.len().min(8192)], b"eexec", 0).is_some() { return Old::new(&b).map(|f| Src::Old(Box::new(f))); } if b.starts_with(b"OTTO") { let n = b2(&b, 4); let r = (0..n).map(|i| 12 + i * 16).find(|&r| b.get(r..r + 4) == Some(b"CFF "))?; let (a, l) = (b4(&b, r + 8), b4(&b, r + 12)); let z = (a + l).min(b.len()); return Cff::new(Blob::Web(Rc::new(b)), (a, z)).map(|f| Src::Cff(Box::new(f))); }
    if b.starts_with(&[0, 1, 0, 0]) || b.starts_with(b"true") || b.starts_with(b"ttcf") { let at = if b.starts_with(b"ttcf") { b4(&b, 12) } else { 0 }; return ttf::Face::loose(Blob::Web(Rc::new(b)), at, 0).map(|f| Src::Ttf(Box::new(f))); } if b.first() == Some(&1) { let n = b.len(); return Cff::new(Blob::Web(Rc::new(b)), (0, n)).map(|f| Src::Cff(Box::new(f))); } None
}
/// Las listas de signos de un archivo TrueType: la normal, la de símbolos y la de los Mac.
fn lists(t: &ttf::Face) -> [usize; 3] { let b = &*t.b; let at = (0..b2(b, 4).min(200)).map(|i| 12 + i * 16).find(|&o| b.get(o..o + 4) == Some(b"cmap")).map_or(0, |o| b4(b, o + 8)); let mut l = [0; 3]; if at == 0 { return l; } for i in 0..b2(b, at + 2).min(100) { let r = at + 4 + i * 8; let o = at + b4(b, r + 4); match (b2(b, r), b2(b, r + 2)) { (3, 1 | 10) | (0, _) => if l[0] == 0 || b2(b, r) == 3 { l[0] = o; }, (3, 0) => l[1] = o, (1, 0) => l[2] = o, _ => {} } } l }
fn simple(t: &ttf::Face, name: &[String], some: bool, symbols: bool) -> Vec<u16> {
    let b = &*t.b; let [uni, sym, mac] = lists(t); let look = |o: usize, c: usize| if o == 0 { 0 } else { ttf::glyph(b, o, c) }; let mut posts: Option<Map<u64, u16>> = None;
    (0..256usize).map(|c| {
        let raw = || { for k in [0xF000 + c, c, 0xF100 + c, 0xF200 + c] { let g = look(sym, k); if g != 0 { return g; } } look(mac, c) };
        if (symbols && sym != 0) || !some { let g = raw(); if g != 0 { return g; } }
        let n = &name[c]; if !n.is_empty() {
            if let Some(s) = names::text(n) { let s = s.chars().next().unwrap_or('\0'); let g = look(uni, if n == "fi" { 0xFB01 } else if n == "fl" { 0xFB02 } else { s as usize }); if g != 0 { return g; } if let Some(k) = (0..=255).find(|&k| names::sign(Book::Mac, k) == Some(s)) { let g = look(mac, k as usize); if g != 0 { return g; } } }
            let g = posts.get_or_insert_with(|| labels(b)).get(&atom(n.as_bytes())).copied().unwrap_or(0); if g != 0 { return g; } if let Some(g) = n.trim_start_matches(|c: char| c.is_ascii_alphabetic()).parse::<u16>().ok().filter(|_| names::text(n).is_none()) { return g; }
        } let g = raw(); if g != 0 { return g; } let g = look(uni, names::sign(Book::Win, c as u8).map_or(c, |c| c as usize)); if g == 0 && uni + sym + mac == 0 { c as u16 } else { g }
    }).collect()
}
/// Los nombres que un archivo TrueType da a sus letras.
fn labels(b: &[u8]) -> Map<u64, u16> {
    let mut m = Map::default(); let o = (0..b2(b, 4).min(200)).map(|i| 12 + i * 16).find(|&o| b.get(o..o + 4) == Some(b"post")).map_or(0, |o| b4(b, o + 8)); if o == 0 || b4(b, o) != 0x2_0000 { return m; } let n = b2(b, o + 32); let mut at = o + 34 + n * 2; let mut l = vec![]; while let Some(s) = b.get(at).and_then(|&k| b.get(at + 1..at + 1 + k as usize)) { l.push(s); at += 1 + s.len(); if l.len() > 65535 { break; } }
    for g in 0..n { let k = b2(b, o + 34 + g * 2); if let Some(s) = k.checked_sub(258).and_then(|k| l.get(k)) { m.insert(atom(s), g as u16); } } m
}
/// El signo de una letra, buscado al revés en la lista del archivo: para copiar de los PDF que no lo dicen.
fn back(t: &ttf::Face, g: u16) -> String { if g == 0 { return String::new(); } (0x20..0x2100u32).chain(0xFB00..0xFB07).filter_map(char::from_u32).find(|&c| t.gid(c) == g).map_or(String::new(), Into::into) }
/// La letra del equipo que más se parece a una que el PDF nombra y no trae.
fn like(name: &str, flags: i64, weight: f32, italic: bool) -> Src {
    let low = name.to_ascii_lowercase(); let has = |l: &[&str]| l.iter().any(|k| low.contains(k)); let bold = has(&["bold", "black", "heavy", "demi"]) || flags & 1 << 18 != 0 || weight >= 600.; let it = has(&["italic", "oblique"]) || flags & 64 != 0 || italic;
    let head = name.split(['-', ',']).next().unwrap_or(""); let head = head.trim_end_matches("MT").trim_end_matches("PS"); let mut camel = String::new(); let mut was = ' '; for c in head.chars() { if c.is_ascii_uppercase() && was.is_ascii_lowercase() { camel.push(' '); } camel.push(c); was = c; }
    let serif = has(&["times", "serif", "roman", "georgia", "garamond", "palatino", "bookman", "century", "minion", "cambria", "cmr", "nimbusrom", "ming", "mincho", "song"]) && !has(&["sans"]); let mono = flags & 1 != 0 || has(&["courier", "mono", "consol", "typewriter", "cmtt"]); let sans = has(&["helvetica", "arial", "sans", "calibri", "verdana", "tahoma", "gothic"]);
    let list = if low.starts_with("symbol") { "'Times New Roman', serif".to_string() } else if low.contains("dingbats") { "'Segoe UI Symbol', sans-serif".into() } else if low.starts_with("helvetica") || low.starts_with("arial") { "Arial, sans-serif".into() } else if low.starts_with("times") { "'Times New Roman', serif".into() } else if low.starts_with("courier") { "'Courier New', monospace".into() } else { format!("'{}', '{}', {}", camel.replace(['\'', ','], ""), head.replace(['\'', ','], ""), if mono { "'Courier New', monospace" } else if serif || (flags & 2 != 0 && !sans) { "serif" } else { "sans-serif" }) };
    Src::Here(paint::font_family(list.as_bytes()), if bold { 700 } else { 400 }, it)
}
pub const FLAT: M = UNIT;
