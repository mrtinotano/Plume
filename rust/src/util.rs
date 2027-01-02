//! Utilidades compartidas: nombres como enteros, trozos de texto y números.
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};
use std::ops::{Index, IndexMut};

/// Los nombres (etiquetas, atributos, clases, propiedades) son hashes de 64 bits: comparar es comparar un entero.
pub type Atom = u64;
const FNV: u64 = 1469598103934665603;
const PRIME: u64 = 1099511628211;

/// Sin distinguir mayúsculas.
pub const fn atom(s: &[u8]) -> Atom {
    let (mut h, mut i) = (FNV, 0);
    while i < s.len() { h = (h ^ s[i].to_ascii_lowercase() as u64).wrapping_mul(PRIME); i += 1; }
    h
}
/// Distinguiendo mayúsculas (clases e identificadores).
pub const fn exact(s: &[u8]) -> Atom {
    let (mut h, mut i) = (FNV, 0);
    while i < s.len() { h = (h ^ s[i] as u64).wrapping_mul(PRIME); i += 1; }
    h
}
#[macro_export]
macro_rules! a { ($s:literal) => { const { $crate::util::atom($s.as_bytes()) } } }
/// `match` sobre nombres: `sw!(tag; "p" | "div" => x, _ => y)`.
#[macro_export]
macro_rules! sw {
    ($e:expr; $($($s:literal)|+ => $b:expr,)* _ => $d:expr $(,)?) => {{ let t: u64 = $e; $(if $(t == $crate::a!($s))||+ { $b } else)* { $d } }};
}
#[macro_export]
macro_rules! is { ($e:expr, $($s:literal)|+) => {{ let t: u64 = $e; $(t == $crate::a!($s))||+ }} }

/// Las claves ya son hashes: no hace falta volver a mezclarlas.
#[derive(Default)]
pub struct IdHash(u64);
impl Hasher for IdHash {
    fn finish(&self) -> u64 { self.0 }
    fn write(&mut self, b: &[u8]) { for &c in b { self.0 = (self.0 ^ c as u64).wrapping_mul(PRIME); } }
    fn write_u64(&mut self, v: u64) { self.0 = self.0.rotate_left(23).wrapping_mul(PRIME) ^ v ^ v >> 32; }
    fn write_u32(&mut self, v: u32) { self.0 = self.0.rotate_left(23).wrapping_mul(PRIME) ^ (v as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15); }
}
pub type Map<K, V> = HashMap<K, V, BuildHasherDefault<IdHash>>;

/// Cuántas letras cuenta JavaScript en un texto.
pub fn units(s: &[u8]) -> usize { if s.is_ascii() { s.len() } else { s.iter().map(|&b| (b & 0xC0 != 0x80) as usize + (b >= 0xF0) as usize).sum() } }

/// Índice dentro de un árbol guardado en un vector.
pub type Id = u32;
pub const NONE: Id = u32::MAX;
pub struct Tree<T>(pub Vec<T>);
impl<T> Default for Tree<T> { fn default() -> Self { Tree(vec![]) } }
impl<T> Tree<T> { pub fn add(&mut self, t: T) -> Id { self.0.push(t); self.0.len() as Id - 1 } }
impl<T> Index<Id> for Tree<T> { type Output = T; fn index(&self, i: Id) -> &T { &self.0[i as usize] } }
impl<T> IndexMut<Id> for Tree<T> { fn index_mut(&mut self, i: Id) -> &mut T { &mut self.0[i as usize] } }
/// Recorre los hijos de `$p`; dentro se puede modificar el árbol y usar `continue`.
#[macro_export]
macro_rules! each {
    ($t:expr, $p:expr, $c:ident, $b:block) => {{ let mut nx = $t[$p].first; while nx != $crate::util::NONE { let $c = nx; nx = $t[$c].next; $b } }};
}

/// Trozo de un texto guardado aparte.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)]
pub struct Span { pub o: u32, pub l: u32 }
impl Span { pub fn is_empty(self) -> bool { self.l == 0 } pub fn of(self, b: &[u8]) -> &[u8] { &b[self.o as usize..(self.o + self.l) as usize] } }

/// Textos sin repetidos: los iguales comparten sitio y se comparan por posición.
#[derive(Default)]
pub struct Strs { pub buf: Vec<u8>, ix: Map<u64, Span>, /** trozos ya puestos en su sitio: `*{transition-duration:0s}` pasa por todos los elementos */ pub made: Map<(u64, Span, u32), Span> }
impl Strs {
    pub fn put(&mut self, s: &[u8]) -> Span {
        if s.is_empty() { return Span::default(); }
        let h = exact(s);
        if let Some(&p) = self.ix.get(&h) { if p.of(&self.buf) == s { return p; } }
        let p = Span { o: self.buf.len() as u32, l: s.len() as u32 };
        self.buf.extend_from_slice(s); self.ix.insert(h, p); p
    }
    pub fn get(&self, p: Span) -> &[u8] { p.of(&self.buf) }
    /// Ya no se añadirá nada más: suelta el índice.
    pub fn seal(&mut self) { self.ix = Map::default(); self.made = Map::default(); self.buf.shrink_to_fit(); }
}

pub fn ws(c: u8) -> bool { c.is_ascii_whitespace() }
pub fn hexv(c: u8) -> Option<u32> { (c as char).to_digit(16) }
pub fn ieq(a: &[u8], b: &[u8]) -> bool { a.eq_ignore_ascii_case(b) }
pub fn istarts(s: &[u8], p: &[u8]) -> bool { s.len() >= p.len() && ieq(&s[..p.len()], p) }

/// Búsquedas sobre bytes: el HTML y el CSS se cortan por cualquier sitio, también en mitad de una letra.
pub trait Bytes {
    fn at(&self, i: usize) -> u8;
    fn from(&self, i: usize) -> &[u8];
    fn cut(&self, a: usize, b: usize) -> &[u8];
    fn find(&self, n: &[u8], from: usize) -> Option<usize>;
    fn ifind(&self, n: &[u8], from: usize) -> Option<usize>;
    fn findc(&self, c: u8, from: usize) -> Option<usize>;
    fn has(&self, n: &[u8]) -> bool;
    fn unquote(&self) -> &[u8];
    fn text(&self) -> String;
}
impl Bytes for [u8] {
    /// Byte en `i`, o 0 si se sale.
    fn at(&self, i: usize) -> u8 { self.get(i).copied().unwrap_or(0) }
    fn from(&self, i: usize) -> &[u8] { &self[i.min(self.len())..] }
    fn cut(&self, a: usize, b: usize) -> &[u8] { let b = b.min(self.len()); &self[a.min(b)..b] }
    fn find(&self, n: &[u8], from: usize) -> Option<usize> {
        let (&f, mut i) = (n.first()?, from);
        while let Some(p) = self.findc(f, i) { if self[p..].starts_with(n) { return Some(p); } i = p + 1; }
        None
    }
    fn ifind(&self, n: &[u8], from: usize) -> Option<usize> {
        if n.is_empty() || self.len() < n.len() { return None; }
        let f = n[0].to_ascii_lowercase();
        (from..=self.len() - n.len()).find(|&i| self[i].to_ascii_lowercase() == f && ieq(&self[i..i + n.len()], n))
    }
    fn findc(&self, c: u8, from: usize) -> Option<usize> { self.get(from..)?.iter().position(|&x| x == c).map(|p| p + from) }
    fn has(&self, n: &[u8]) -> bool { self.find(n, 0).is_some() }
    fn unquote(&self) -> &[u8] { if self.len() > 1 && (self[0] == b'"' || self[0] == b'\'') { &self[1..self.len() - 1] } else { self } }
    fn text(&self) -> String { String::from_utf8_lossy(self).into_owned() }
}

/// Número al principio del texto.
pub fn num(s: &[u8]) -> Option<f32> {
    let mut i = s.iter().take_while(|&&c| ws(c)).count();
    let neg = s.at(i) == b'-';
    if neg || s.at(i) == b'+' { i += 1; }
    let (mut v, mut any) = (0f64, false);
    while s.at(i).is_ascii_digit() { v = v * 10. + (s[i] - b'0') as f64; any = true; i += 1; }
    if s.at(i) == b'.' {
        i += 1; let mut f = 0.1;
        while s.at(i).is_ascii_digit() { v += (s[i] - b'0') as f64 * f; f /= 10.; any = true; i += 1; }
    }
    any.then(|| (if neg { -v.min(1e7) } else { v.min(1e7) }) as f32)
}
pub fn numd(s: &[u8], def: f32) -> f32 { num(s).unwrap_or(def) }

pub fn put_utf8(o: &mut Vec<u8>, cp: u32) {
    let c = char::from_u32(cp).filter(|&c| c != '\0').unwrap_or('\u{FFFD}');
    o.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
}
pub fn escape_html(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;") }
/// Al más cercano y, en medio, siempre hacia abajo de la página: así da lo mismo pintar entero que a franjas (`f32::round` se aleja del cero, y −0,5 no iría con 191,5).
pub fn snap(v: f32) -> f32 { (v + 0.5).floor() }
pub fn round(v: f32) -> i32 { snap(v) as i32 }
