//! Sonido Vorbis, el de los archivos OGG (especificación «Vorbis I» de Xiph.Org), escrito aquí. Ya mezclado a dos canales.
//! No se fía de ningún número del archivo: libros, clases y tamaños se comprueban antes de usarlos.
use crate::aac::{Book, Turn};
use crate::h264::{Bits, R};
use std::sync::Arc;
const BAD: &str = "sonido dañado";

/// Aquí los bits se leen empezando por el de abajo de cada byte: dándoles la vuelta de antemano sirve el lector de siempre, y a los números se les da la vuelta otra vez.
fn flip(d: &[u8]) -> Vec<u8> { d.iter().map(|b| b.reverse_bits()).collect() }
fn u(b: &mut Bits, n: u32) -> u32 { if n == 0 { 0 } else { b.u(n).reverse_bits() >> (32 - n) } }
fn log(v: usize) -> u32 { usize::BITS - v.leading_zeros() }
struct Code { book: Option<Book>, dims: usize, /** los números que da cada código, uno tras otro */ vals: Vec<f32> }
impl Code { fn read(&self, b: &mut Bits) -> R<usize> { self.book.as_ref().ok_or(BAD)?.read(b) } fn at(&self, i: usize) -> &[f32] { &self.vals[i * self.dims..(i + 1) * self.dims] } }
#[derive(Default)] struct Class { dim: usize, sub: u32, main: usize, books: Vec<Option<usize>> }
struct Floor { parts: Vec<usize>, classes: Vec<Class>, mul: usize, xs: Vec<usize>, /** los puntos, de menor a mayor */ sort: Vec<usize>, /** por punto, los dos ya puestos entre los que cae */ near: Vec<[usize; 2]> }
struct Residue { kind: u32, from: usize, to: usize, size: usize, book: usize, books: Vec<[Option<usize>; 8]> }
struct Map { pairs: Vec<(usize, usize)>, mux: Vec<usize>, subs: Vec<(usize, usize)> }
/// Lo que dicen las cabeceras del archivo.
pub struct Setup { pub rate: u32, pub chans: usize, /** los dos tamaños de bloque */ pub size: [usize; 2], codes: Vec<Code>, floors: Vec<Floor>, residues: Vec<Residue>, maps: Vec<Map>, /** si es de bloque largo, y su mapa */ modes: Vec<(bool, usize)>, turns: [Turn; 2], wins: [Vec<f32>; 2], steps: Vec<f32> }

/// La primera cabecera: frecuencia, canales, velocidad y tamaños de bloque.
pub fn first(p: &[u8]) -> R<(u32, usize, u32, [usize; 2])> {
    if p.len() < 30 || &p[..7] != b"\x01vorbis" || p[7..11] != [0; 4] { return Err(BAD); } let n = |i: usize| u32::from_le_bytes(p[i..i + 4].try_into().unwrap()); let (a, z) = (p[28] & 15, p[28] >> 4); if !(1..=8).contains(&p[11]) || !(4000..=192_000).contains(&n(12)) || !(6..=13).contains(&a) || !(a..=13).contains(&z) { return Err(BAD); } Ok((n(12), p[11] as usize, n(20), [1 << a, 1 << z]))
}
impl Setup {
    pub fn new(id: &[u8], p: &[u8]) -> R<Setup> {
        let (rate, chans, _, size) = first(id)?; if p.len() < 8 || &p[..7] != b"\x05vorbis" { return Err(BAD); } let d = flip(&p[7..]); let mut b = Bits::new(&d); let b = &mut b; let mut room = 1usize << 21;
        let codes = (0..u(b, 8) + 1).map(|_| code(b, &mut room)).collect::<R<Vec<_>>>()?; for _ in 0..u(b, 6) + 1 { if u(b, 16) != 0 { return Err(BAD); } } let has = |i: u32| if (i as usize) < codes.len() { Ok(i as usize) } else { Err(BAD) };
        let floors = (0..u(b, 6) + 1).map(|_| {
            if u(b, 16) != 1 { return Err("sonido OGG de los primeros, que no se sabe leer"); } let parts: Vec<usize> = (0..u(b, 5)).map(|_| u(b, 4) as usize).collect(); let mut classes = vec![]; for _ in 0..parts.iter().map(|p| p + 1).max().unwrap_or(0) { let (dim, sub) = (u(b, 3) as usize + 1, u(b, 2)); let main = if sub > 0 { has(u(b, 8))? } else { 0 }; let books = (0..1 << sub).map(|_| match u(b, 8) { 0 => Ok(None), i => has(i - 1).map(Some) }).collect::<R<_>>()?; classes.push(Class { dim, sub, main, books }); }
            let mul = u(b, 2) as usize + 1; let bits = u(b, 4); let mut xs = vec![0, 1 << bits]; for &p in &parts { for _ in 0..classes[p].dim { xs.push(u(b, bits) as usize); } } if xs.len() > 65 { return Err(BAD); } let mut sort: Vec<usize> = (0..xs.len()).collect(); sort.sort_by_key(|&i| xs[i]); if sort.windows(2).any(|w| xs[w[0]] == xs[w[1]]) { return Err(BAD); }
            let near = (0..xs.len()).map(|i| if i < 2 { [0, 1] } else { let l = (0..i).filter(|&j| xs[j] < xs[i]).max_by_key(|&j| xs[j]).unwrap_or(0); let h = (0..i).filter(|&j| xs[j] > xs[i]).min_by_key(|&j| xs[j]).unwrap_or(1); [l, h] }).collect(); Ok(Floor { parts, classes, mul, xs, sort, near })
        }).collect::<R<Vec<_>>>()?;
        let residues = (0..u(b, 6) + 1).map(|_| {
            let kind = u(b, 16); if kind > 2 { return Err(BAD); } let (from, to, size, n, book) = (u(b, 24) as usize, u(b, 24) as usize, u(b, 24) as usize + 1, u(b, 6) as usize + 1, has(u(b, 8))?); let sets: Vec<u32> = (0..n).map(|_| { let l = u(b, 3); if u(b, 1) != 0 { u(b, 5) << 3 | l } else { l } }).collect(); let c = &codes[book]; if c.dims == 0 || to < from { return Err(BAD); }
            let mut books = vec![]; for s in sets { let mut l = [None; 8]; for (i, o) in l.iter_mut().enumerate() { if s >> i & 1 != 0 { let k = has(u(b, 8))?; let c = &codes[k]; if c.vals.is_empty() || size % c.dims != 0 { return Err(BAD); } *o = Some(k); } } books.push(l); } Ok(Residue { kind, from, to, size, book, books })
        }).collect::<R<Vec<_>>>()?;
        let maps = (0..u(b, 6) + 1).map(|_| {
            if u(b, 16) != 0 { return Err(BAD); } let subs = if u(b, 1) != 0 { u(b, 4) as usize + 1 } else { 1 }; let mut pairs = vec![]; if u(b, 1) != 0 { let w = log(chans - 1); for _ in 0..u(b, 8) + 1 { let (m, a) = (u(b, w) as usize, u(b, w) as usize); if m == a || m >= chans || a >= chans { return Err(BAD); } pairs.push((m, a)); } } if u(b, 2) != 0 { return Err(BAD); }
            let mux: Vec<usize> = (0..chans).map(|_| if subs > 1 { u(b, 4) as usize } else { 0 }).collect(); if mux.iter().any(|m| *m >= subs) { return Err(BAD); } let subs = (0..subs).map(|_| { u(b, 8); let (f, r) = (u(b, 8) as usize, u(b, 8) as usize); if f < floors.len() && r < residues.len() { Ok((f, r)) } else { Err(BAD) } }).collect::<R<_>>()?; Ok(Map { pairs, mux, subs })
        }).collect::<R<Vec<_>>>()?;
        let modes = (0..u(b, 6) + 1).map(|_| { let long = u(b, 1) != 0; if u(b, 32) != 0 { return Err(BAD); } let m = u(b, 8) as usize; if m < maps.len() { Ok((long, m)) } else { Err(BAD) } }).collect::<R<Vec<_>>>()?; if u(b, 1) != 1 || b.over() { return Err(BAD); }
        let win = |n: usize| (0..n / 2).map(|i| { let s = ((i as f64 + 0.5) / n as f64 * std::f64::consts::PI).sin(); (std::f64::consts::FRAC_PI_2 * s * s).sin() as f32 }).collect::<Vec<_>>();
        Ok(Setup { rate, chans, size, codes, floors, residues, maps, modes, turns: size.map(Turn::new), wins: size.map(win), steps: (0..256).map(|i| 10f64.powf((i as f64 - 255.) * 140. / 256. / 20.) as f32).collect() })
    }
    /// De qué tamaño es el bloque de ese trozo, sin descifrarlo: con el de antes dice cuántas muestras salen.
    pub fn block(&self, p: &[u8]) -> Option<usize> { let d = [p.first()?.reverse_bits(), p.get(1).map_or(0, |b| b.reverse_bits())]; let mut b = Bits::new(&d); if b.bit() { return None; } let m = u(&mut b, log(self.modes.len() - 1)) as usize; Some(self.size[self.modes.get(m)?.0 as usize]) }
}
/// Un libro: qué significa cada código. `room`: cuántos números más se aceptan entre todos.
fn code(b: &mut Bits, room: &mut usize) -> R<Code> {
    if u(b, 24) != 0x564342 { return Err(BAD); } let (dims, n) = (u(b, 16) as usize, u(b, 24) as usize); if n == 0 || n > 65_536.min(*room) || dims == 0 && n > 1 { return Err(BAD); } *room -= n; let mut lens = vec![0u8; n];
    if b.bit() { let mut len = u(b, 5) + 1; let mut i = 0; while i < n { let k = u(b, log(n - i)) as usize; if len > 32 || i + k > n || b.over() { return Err(BAD); } lens[i..i + k].fill(len as u8); i += k; len += 1; } } else { let some = b.bit(); for l in &mut lens { if !some || b.bit() { *l = u(b, 5) as u8 + 1; } } } if b.over() { return Err(BAD); }
    // Cada código es el primero libre de su longitud, de izquierda a derecha.
    let mut free = [0u32; 33]; let mut l = vec![]; let used = lens.iter().filter(|l| **l > 0).count(); for (i, &len) in lens.iter().enumerate().filter(|l| *l.1 > 0) {
        let len = len as usize; if l.is_empty() { l.push((0, i as u16, len as u8)); for (k, f) in free.iter_mut().enumerate().take(len + 1).skip(1) { *f = 1 << (32 - k); } continue; }
        let mut z = len; while z > 0 && free[z] == 0 { z -= 1; } if z == 0 { return Err(BAD); } let c = std::mem::take(&mut free[z]); l.push((c, i as u16, len as u8)); for k in z + 1..=len { if free[k] != 0 { return Err(BAD); } free[k] = c + (1 << (32 - k)); }
    }
    if used == 1 { let (_, i, len) = l[0]; if len == 1 { l.push((1 << 31, i, 1)); } }   // con uno solo valen los dos bits
    let kind = u(b, 4); let mut vals = vec![]; if kind > 2 { return Err(BAD); } if kind > 0 {
        let float = |v: u32| { let m = (v & 0x1F_FFFF) as f64 * if v >> 31 != 0 { -1. } else { 1. }; (m * 2f64.powi((v >> 21 & 0x3FF) as i32 - 788)) as f32 }; let (min, step, bits, sum) = (float(u(b, 32)), float(u(b, 32)), u(b, 4) + 1, u(b, 1) != 0); if dims == 0 { return Err(BAD); } let total = n.checked_mul(dims).filter(|t| t <= room).ok_or(BAD)?; *room -= total;
        let many = if kind == 1 { let mut r = (n as f64).powf(1. / dims as f64).floor() as usize; while (r + 1).checked_pow(dims as u32).is_some_and(|v| v <= n) { r += 1; } while r > 1 && r.checked_pow(dims as u32).is_none_or(|v| v > n) { r -= 1; } r.max(1) } else { total }; if many > b.d.len() * 8 { return Err(BAD); }
        let m: Vec<f32> = (0..many).map(|_| u(b, bits) as f32).collect(); vals.reserve_exact(total); for i in 0..n { let (mut last, mut div) = (0., 1usize); for j in 0..dims { let k = if kind == 1 { let k = i / div % many; div = div.saturating_mul(many); k } else { i * dims + j }; let v = m[k] * step + min + last; if sum { last = v; } vals.push(v); } }
    } if b.over() { return Err(BAD); }
    Ok(Code { book: (used > 0).then(|| Book::new(l)), dims, vals })
}
pub struct Dec { s: Arc<Setup>, keep: Vec<Vec<f32>>, /** tamaño del bloque de antes (0: aún no hay) */ last: usize }
impl Dec {
    pub fn new(s: Arc<Setup>) -> Dec { Dec { keep: vec![vec![]; s.chans], s, last: 0 } }
    pub fn frame(&mut self, p: &[u8]) -> R<Vec<[f32; 2]>> {
        let s = self.s.clone(); let s = &*s; let d = flip(p); let mut b = Bits::new(&d); let b = &mut b; if b.bit() { return Err(BAD); } let (long, map) = *s.modes.get(u(b, log(s.modes.len() - 1)) as usize).ok_or(BAD)?; let n = s.size[long as usize]; let h = n / 2; let sides = if long { [b.bit(), b.bit()] } else { [false; 2] }; let map = &s.maps[map];
        let mut lines = vec![]; for c in 0..s.chans { lines.push(s.floors[map.subs[map.mux[c]].0].read(b, &s.codes)); } let mut live: Vec<bool> = lines.iter().map(|l| l.is_some()).collect(); for &(m, a) in &map.pairs { if live[m] || live[a] { (live[m], live[a]) = (true, true); } }
        let mut x = vec![vec![0f32; h]; s.chans]; for (i, &(_, r)) in map.subs.iter().enumerate() { let who: Vec<usize> = (0..s.chans).filter(|&c| map.mux[c] == i).collect(); if !who.is_empty() { s.residues[r].read(b, &s.codes, &who, &live, &mut x, h); } }
        for &(m, a) in map.pairs.iter().rev() { let mut v = std::mem::take(&mut x[a]); for (m, a) in x[m].iter_mut().zip(&mut v) { let (p, q) = (*m, *a); (*m, *a) = match (p > 0., q > 0.) { (true, true) => (p, p - q), (true, false) => (p + q, p), (false, true) => (p, p + q), _ => (p - q, p) }; } x[a] = v; }
        let mut out = vec![]; let many = if self.last > 0 { self.last / 4 + n / 4 } else { 0 }; out.resize(many, [0f32; 2]); let mut y = vec![0f32; n];
        for c in 0..s.chans {
            if let Some(l) = &lines[c] { s.floors[map.subs[map.mux[c]].0].draw(l, &mut x[c], &s.steps); s.turns[long as usize].run(&x[c], &mut y); let g = h as f32; for v in &mut y { *v *= g; } } else { y.fill(0.); }
            // Las dos mitades llevan la pendiente del más corto de los dos bloques que se juntan.
            let slope = |far: bool| &s.wins[(long && far) as usize]; let w = slope(sides[0]); let at = n / 4 - w.len() / 2; y[..at].fill(0.); for (v, w) in y[at..at + w.len()].iter_mut().zip(w) { *v *= w; } let w = slope(sides[1]); let at = h + n / 4 - w.len() / 2; for (v, w) in y[at..at + w.len()].iter_mut().zip(w.iter().rev()) { *v *= w; } y[at + w.len()..].fill(0.);
            if many > 0 { let (l, r) = side(s.chans, c); let keep = &self.keep[c]; let ka = keep.len(); let from = |i: usize| -> f32 { let mut v = keep.get(i).copied().unwrap_or(0.); let j = i as isize + h as isize / 2 - ka as isize / 2; if (0..h as isize).contains(&j) { v += y[j as usize]; } v }; for (i, o) in out.iter_mut().enumerate() { let v = from(i); o[0] += v * l; o[1] += v * r; } }
            self.keep[c] = y[h..].to_vec();
        } self.last = n; Ok(out)
    }
}
/// Cuánto de cada canal va a la izquierda y a la derecha.
fn side(n: usize, c: usize) -> (f32, f32) { const H: f32 = 0.7; match (n, c) { (1, _) => (1., 1.), (2, 0) => (1., 0.), (2, _) => (0., 1.), (4, _) => if c & 1 == 0 { (0.6, 0.) } else { (0., 0.6) }, (_, 0) => (0.6, 0.), (_, 1) => (0.6 * H, 0.6 * H), (_, 2) => (0., 0.6), (_, 3) => (0.6 * H, 0.), (_, 4) => (0., 0.6 * H), _ => (0.3, 0.3) } }
impl Floor {
    /// El contorno de las frecuencias: una línea quebrada. `None`: ese canal calla.
    fn read(&self, b: &mut Bits, codes: &[Code]) -> Option<Vec<Option<i32>>> {
        if !b.bit() { return None; } let range = [256, 128, 86, 64][self.mul - 1]; let w = log(range - 1); let mut y = vec![u(b, w) as i32, u(b, w) as i32]; for &p in &self.parts { let c = &self.classes[p]; let mut v = if c.sub > 0 { codes[c.main].read(b).ok()? } else { 0 }; for _ in 0..c.dim { let k = c.books[v & ((1 << c.sub) - 1)]; v >>= c.sub; y.push(match k { Some(k) => codes[k].read(b).ok()? as i32, None => 0 }); } } if b.over() { return None; }
        let r = range as i32; let mut z = vec![y[0], y[1]]; let mut on = vec![true; y.len()]; for i in 2..y.len() { let [l, h] = self.near[i]; let (x0, x1, y0, y1) = (self.xs[l] as i32, self.xs[h] as i32, z[l], z[h]); let guess = y0 + (y1 - y0).signum() * ((y1 - y0).abs() * (self.xs[i] as i32 - x0) / (x1 - x0)); let v = y[i]; let (up, down) = (r - guess, guess); let room = up.min(down) * 2;
            if v == 0 { on[i] = false; z.push(guess); } else { on[l] = true; on[h] = true; z.push((if v >= room { if up > down { v - down + guess } else { guess - v + up - 1 } } else if v & 1 != 0 { guess - (v + 1) / 2 } else { guess + v / 2 }).clamp(0, r - 1)); } }
        Some(z.into_iter().zip(on).map(|(z, on)| on.then_some(z)).collect())
    }
    /// Pone cada frecuencia a la altura de la línea.
    fn draw(&self, l: &[Option<i32>], x: &mut [f32], steps: &[f32]) {
        let n = x.len(); let m = self.mul as i32; let (mut x0, mut y0) = (0usize, l[0].unwrap_or(0) * m); let at = |y: i32| steps[y.clamp(0, 255) as usize]; for &i in &self.sort[1..] { let Some(y1) = l[i] else { continue }; let (x1, y1) = (self.xs[i], y1 * m); if x0 < n {
            let (dy, adx) = (y1 - y0, (x1 - x0) as i32); let base = dy / adx; let ady = dy.abs() - base.abs() * adx; let (mut y, mut e) = (y0, 0); for v in &mut x[x0..x1.min(n)] { *v *= at(y); y += base; e += ady; if e >= adx { e -= adx; y += dy.signum(); } } } (x0, y0) = (x1, y1); }
        if x0 < n { let g = at(y0); for v in &mut x[x0..] { *v *= g; } }
    }
}
impl Residue {
    /// El detalle de cada frecuencia, en varias pasadas. Si el trozo se acaba antes de tiempo, vale lo leído.
    fn read(&self, b: &mut Bits, codes: &[Code], who: &[usize], live: &[bool], x: &mut [Vec<f32>], h: usize) {
        let two = self.kind == 2; if two && !who.iter().any(|&c| live[c]) { return; } let lanes = if two { 1 } else { who.len() }; let all = if two { h * who.len() } else { h }; let (from, to) = (self.from.min(all), self.to.min(all)); let parts = (to - from) / self.size; if parts == 0 { return; }
        let main = &codes[self.book]; let k = self.books.len(); let mut class = vec![vec![0u8; parts + main.dims]; lanes]; let on = |j: usize| two || live[who[j]];
        for pass in 0..8 { let mut p = 0; while p < parts {
            if pass == 0 { for j in (0..lanes).filter(|&j| on(j)) { let Ok(mut v) = main.read(b) else { return }; if b.over() { return; } for i in (0..main.dims).rev() { class[j][p + i] = (v % k) as u8; v /= k; } } }
            for _ in 0..main.dims { if p >= parts { break; } for j in (0..lanes).filter(|&j| on(j)) { let Some(c) = self.books[class[j][p] as usize][pass] else { continue }; let c = &codes[c]; let at = from + p * self.size;
                match self.kind {
                    0 => { let n = self.size / c.dims; let o = &mut x[who[j]]; for i in 0..n { let Ok(v) = c.read(b) else { return }; for (q, v) in c.at(v).iter().enumerate() { o[at + i + q * n] += v; } } }
                    1 => { let o = &mut x[who[j]][at..at + self.size]; for o in o.chunks_exact_mut(c.dims) { let Ok(v) = c.read(b) else { return }; for (o, v) in o.iter_mut().zip(c.at(v)) { *o += v; } } }
                    _ => { let m = who.len(); let (mut ch, mut i) = (at % m, at / m); for _ in 0..self.size / c.dims { let Ok(v) = c.read(b) else { return }; for v in c.at(v) { x[who[ch]][i] += v; ch += 1; if ch == m { ch = 0; i += 1; } } } }
                } } p += 1; }
            if b.over() { return; } } }
    }
}
