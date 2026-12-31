//! Sonido AAC (norma ISO/IEC 14496-3), perfil LC, escrito aquí. De cada trozo salen 1024 muestras por canal, ya mezcladas a dos canales.
//! límite: del AAC de baja calidad (HE, con «SBR») solo suena la mitad grave, que es AAC normal; sin acoplamiento ni predicción.
use crate::h264::{Bits, R, TAB};
use std::sync::OnceLock;
const BAD: &str = "sonido dañado";
pub const RATES: [u32; 13] = [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];
const DIM: [usize; 12] = [121, 81, 81, 81, 81, 81, 81, 64, 64, 169, 169, 289];

/// Un libro de códigos: tabla directa para los cortos y lista ordenada para los demás.
pub struct Book { quick: Vec<(u16, u8)>, long: Vec<(u32, u16, u8)> }
struct Tabs { books: Vec<Book>, swb: Vec<Vec<usize>>, win: [Vec<f32>; 4], pow: Vec<f32>, big: Turn, small: Turn }
fn tabs() -> &'static Tabs {
    static T: OnceLock<Tabs> = OnceLock::new();
    T.get_or_init(|| {
        let mut at = 9256; let mut books = vec![]; for (b, &n) in DIM.iter().enumerate() { let w = if b == 0 { 4 } else { 3 }; let mut l = vec![]; for i in 0..n { let r = &TAB[at..at + w]; l.push((r[1..].iter().rev().fold(0u32, |a, x| a << 8 | *x as u32) << (32 - r[0]), i as u16, r[0])); at += w; } books.push(Book::new(l)); }
        let mut swb = vec![]; while at < TAB.len() { let n = TAB[at] as usize; let mut v = vec![0]; for d in &TAB[at + 1..at + 1 + n] { v.push(v.last().unwrap() + *d as usize * 4); } swb.push(v); at += 1 + n; }
        let sine = |n: usize| (0..n).map(|i| (std::f64::consts::PI / (2 * n) as f64 * (i as f64 + 0.5)).sin() as f32).collect::<Vec<_>>();
        let kbd = |n: usize, a: f64| { let bes = |x: f64| { let (mut s, mut t) = (1f64, 1f64); for k in 1..60 { t *= (x / 2. / k as f64).powi(2); s += t; } s }; let w: Vec<f64> = (0..=n).map(|i| { let r = 2. * i as f64 / n as f64 - 1.; bes(std::f64::consts::PI * a * (1. - r * r).max(0.).sqrt()) }).collect(); let all: f64 = w.iter().sum(); let mut s = 0.; (0..n).map(|i| { s += w[i]; (s / all).sqrt() as f32 }).collect::<Vec<_>>() };
        Tabs { books, swb, win: [sine(1024), kbd(1024, 4.), sine(128), kbd(128, 6.)], pow: (0..8192).map(|i| (i as f64).powf(4. / 3.) as f32).collect(), big: Turn::new(2048), small: Turn::new(256) }
    })
}
impl Book {
    /// `l`: el código pegado a la izquierda de 32 bits, lo que significa y cuántos bits tiene.
    pub fn new(mut l: Vec<(u32, u16, u8)>) -> Book { let mut quick = vec![(0, 0); 512]; for &(c, i, len) in l.iter().filter(|c| c.2 <= 9) { let k = (c >> 23) as usize; quick[k..k + (1 << (9 - len))].fill((i, len)); } l.sort(); Book { quick, long: l } }
    #[inline] pub fn read(&self, b: &mut Bits) -> R<usize> { let w = b.peek(); let (i, l) = self.quick[(w >> 23) as usize]; if l > 0 { b.p += l as usize; return Ok(i as usize); } let k = self.long.partition_point(|e| e.0 <= w); let (c, i, l) = *self.long.get(k.wrapping_sub(1)).ok_or(BAD)?; if (w ^ c) >> (32 - l) != 0 { return Err(BAD); } b.p += l as usize; Ok(i as usize) }
}
/// Transformada de Fourier. La entrada va en el orden de `rev`.
pub struct Fft { root: Vec<(f32, f32)>, pub rev: Vec<u16> }
impl Fft {
    pub fn new(q: usize) -> Fft { let bits = q.trailing_zeros(); Fft { root: (0..q / 2).map(|k| { let v = k as f64 / q as f64 * 2. * std::f64::consts::PI; (v.cos() as f32, v.sin() as f32) }).collect(), rev: (0..q).map(|i| ((i as u16).reverse_bits() as u32 >> (16 - bits)) as u16).collect() } }
    pub fn run(&self, z: &mut [(f32, f32)]) { let q = z.len(); let mut m = 1; while m < q { let step = q / (2 * m); for i in (0..q).step_by(2 * m) { for j in 0..m { let (c, s) = self.root[j * step]; let (u, v) = (z[i + j], z[i + j + m]); let v = (v.0 * c - v.1 * s, v.0 * s + v.1 * c); z[i + j] = (u.0 + v.0, u.1 + v.1); z[i + j + m] = (u.0 - v.0, u.1 - v.1); } } m *= 2; } }
}

/// De frecuencias a sonido (IMDCT), por medio de una transformada de Fourier de un cuarto del tamaño.
pub struct Turn { n: usize, tw: Vec<(f32, f32)>, fft: Fft }
impl Turn {
    pub fn new(n: usize) -> Turn { let q = n / 4; Turn { n, tw: (0..q).map(|k| { let v = (k as f64 + 0.125) / n as f64 * 2. * std::f64::consts::PI; (v.cos() as f32, v.sin() as f32) }).collect(), fft: Fft::new(q) } }
    /// `x`: la mitad del tamaño; `o`: el tamaño entero (8192 como mucho).
    pub fn run(&self, x: &[f32], o: &mut [f32]) {
        let (n, h, q, e) = (self.n, self.n / 2, self.n / 4, self.n / 8); let mut z = [(0f32, 0f32); 2048]; let z = &mut z[..q]; let g = 2. / n as f32;
        for k in 0..q { let (a, b) = (x[2 * k], x[h - 1 - 2 * k]); let (c, s) = self.tw[k]; z[self.fft.rev[k] as usize] = (b * c - a * s, a * c + b * s); }
        self.fft.run(z);
        for k in 0..q { let (r, i) = z[k]; let (c, s) = self.tw[k]; z[k] = ((r * c - i * s) * g, (i * c + r * s) * g); }
        for k in 0..e { o[2 * k] = z[e + k].1; o[2 * k + 1] = -z[e - 1 - k].0; o[q + 2 * k] = z[k].0; o[q + 2 * k + 1] = -z[q - 1 - k].1; o[h + 2 * k] = z[e + k].0; o[h + 2 * k + 1] = -z[e - 1 - k].1; o[h + q + 2 * k] = -z[k].1; o[h + q + 2 * k + 1] = z[q - 1 - k].0; }
    }
}

#[derive(Clone)] struct Chan { keep: Vec<f32>, shape: usize }
#[derive(Clone, Default)] struct Info { seq: u32, shape: usize, max: usize, groups: Vec<usize> }
struct Ics { i: Info, book: Vec<u8>, sf: Vec<i32>, x: Vec<f32>, tns: Vec<(usize, usize, Vec<f32>, bool)> }
pub struct Dec { pub rate: u32, pub chans: usize, ri: usize, state: Vec<Chan>, seed: u32 }

impl Dec {
    /// `cfg`: la ficha del sonido que va en la cabecera del archivo.
    pub fn new(cfg: &[u8]) -> R<Dec> {
        let mut b = Bits::new(cfg); let kind = |b: &mut Bits| { let k = b.u(5); if k == 31 { 32 + b.u(6) } else { k } }; let freq = |b: &mut Bits| { let i = b.u(4) as usize; if i == 15 { let r = b.u(24); (r, RATES.iter().enumerate().min_by_key(|(_, v)| v.abs_diff(r)).unwrap().0) } else { (RATES.get(i).copied().unwrap_or(0), i) } };
        let mut k = kind(&mut b); let (rate, ri) = freq(&mut b); let chans = b.u(4) as usize; if k == 5 || k == 29 { freq(&mut b); k = kind(&mut b); } if k != 2 { return Err("sonido de una clase que no se sabe leer"); } if b.bit() { return Err("sonido de tamaño raro"); } if rate == 0 || ri > 12 || chans > 7 { return Err(BAD); }
        Ok(Dec { rate, chans, ri, state: vec![], seed: 1 })
    }
    pub fn reset(&mut self) { self.state.clear(); }
    /// Un trozo entero: muestras alternas de izquierda y derecha, entre -1 y 1.
    pub fn frame(&mut self, d: &[u8]) -> R<Vec<[f32; 2]>> {
        let mut b = Bits::new(d); let b = &mut b; let mut out = vec![[0f32; 2]; 1024]; let mut n = 0; let mut seen = 0;
        loop { if b.over() { return Err(BAD); } match b.u(3) {
            k @ (0 | 3) => { b.u(4); let (gain, i) = (b.u(8), None); let mut s = self.ics(b, gain, i)?; self.noise(&mut [&mut s], &[]); shape(&mut s, self.ri); let v = self.time(n, &s); n += 1; let (l, r) = if k == 3 { (0., 0.) } else { spot(self.chans, seen) }; seen += 1; for (o, v) in out.iter_mut().zip(v) { o[0] += v * l; o[1] += v * r; } }
            1 => { b.u(4); let mut ms = vec![]; let common = if b.bit() { let i = self.info(b)?; let k = b.u(2); let n = i.max * i.groups.len(); ms = match k { 1 => (0..n).map(|_| b.bit()).collect(), 2 => vec![true; n], 3 => return Err(BAD), _ => vec![false; n] }; Some(i) } else { None };
                let g = b.u(8); let mut l = self.ics(b, g, common.clone())?; let g = b.u(8); let mut r = self.ics(b, g, common)?; self.noise(&mut [&mut l, &mut r], &ms); pair(&mut l, &mut r, &ms, self.ri); shape(&mut l, self.ri); shape(&mut r, self.ri);
                for s in [&l, &r] { let v = self.time(n, s); n += 1; let (a, z) = spot(self.chans, seen); seen += 1; for (o, v) in out.iter_mut().zip(v) { o[0] += v * a; o[1] += v * z; } } }
            2 => return Err("sonido con canales acoplados"), 4 => { b.u(4); let al = b.bit(); let mut n = b.u(8) as usize; if n == 255 { n += b.u(8) as usize; } if al { b.align(); } b.p += n * 8; }
            5 => { b.u(10); let l: Vec<u32> = [4, 4, 4, 2, 3, 4].iter().map(|n| b.u(*n)).collect(); if b.bit() { b.u(4); } if b.bit() { b.u(4); } if b.bit() { b.u(3); } b.p += ((l[0] + l[1] + l[2] + l[5]) * 5 + (l[3] + l[4]) * 4) as usize; b.align(); let n = b.u(8) as usize; b.p += n * 8; }
            6 => { let mut n = b.u(4) as usize; if n == 15 { n = 14 + b.u(8) as usize; } b.p += n * 8; } _ => break,
        } if n > 8 { return Err(BAD); } } Ok(out)
    }
    fn info(&self, b: &mut Bits) -> R<Info> {
        b.bit(); let seq = b.u(2); let shape = b.bit() as usize; let mut i = Info { seq, shape, max: 0, groups: vec![1] }; if seq == 2 { i.max = b.u(4) as usize; for _ in 0..7 { if b.bit() { *i.groups.last_mut().unwrap() += 1; } else { i.groups.push(1); } } } else { i.max = b.u(6) as usize; if b.bit() { return Err("sonido con predicción"); } }
        if i.max >= bands(self.ri, seq == 2).len() { return Err(BAD); } Ok(i)
    }
    fn ics(&mut self, b: &mut Bits, gain: u32, i: Option<Info>) -> R<Ics> {
        let t = tabs(); let i = match i { Some(i) => i, None => self.info(b)? }; let short = i.seq == 2; let swb = bands(self.ri, short); let all = i.max * i.groups.len(); let mut book = vec![0u8; all]; let bits = if short { 3 } else { 5 };
        for g in 0..i.groups.len() { let mut k = 0; while k < i.max { let c = b.u(4) as u8; let mut n = 0; loop { let v = b.u(bits) as usize; n += v; if v != (1 << bits) - 1 || b.over() { break; } } if c == 12 || k + n > i.max || n == 0 && b.over() { return Err(BAD); } book[g * i.max + k..g * i.max + k + n].fill(c); k += n; if n == 0 { return Err(BAD); } } }
        let mut sf = vec![0i32; all]; let (mut g, mut pos, mut nrg, mut first) = (gain as i32, 0, gain as i32 - 90, true);
        for (s, &c) in sf.iter_mut().zip(&book) { *s = match c { 0 => 0, 14 | 15 => { pos += t.books[0].read(b)? as i32 - 60; pos.clamp(-155, 100) } 13 => { nrg += if first { first = false; b.u(9) as i32 - 256 } else { t.books[0].read(b)? as i32 - 60 }; nrg.clamp(-100, 155) } _ => { g += t.books[0].read(b)? as i32 - 60; if !(0..256).contains(&g) { return Err(BAD); } g } }; }
        let mut pulse = vec![]; if b.bit() { if short { return Err(BAD); } let n = b.u(2) + 1; let mut at = *swb.get(b.u(6) as usize).ok_or(BAD)?; for _ in 0..n { at += b.u(5) as usize; pulse.push((at, b.u(4) as f32)); } if at > 1023 { return Err(BAD); } }
        let mut tns = vec![]; if b.bit() { for w in 0..if short { 8 } else { 1 } { let n = b.u(if short { 1 } else { 2 }); if n == 0 { continue; } let res = b.u(1) + 3; let mut top = swb.len() - 1; for _ in 0..n { let len = b.u(if short { 4 } else { 6 }) as usize; let ord = b.u(if short { 3 } else { 5 }) as usize; let low = top.saturating_sub(len); if ord > 0 { if ord > if short { 7 } else { 12 } { return Err(BAD); } let down = b.bit(); let nb = res - b.u(1);
            let iq = [((1 << (res - 1)) as f32 - 0.5) / std::f32::consts::FRAC_PI_2, ((1 << (res - 1)) as f32 + 0.5) / std::f32::consts::FRAC_PI_2]; let mut a = vec![0f32; ord + 1]; a[0] = 1.; for m in 1..=ord { let v = b.u(nb) as i32; let v = if v >= 1 << (nb - 1) { v - (1 << nb) } else { v }; let k = (v as f32 / iq[(v < 0) as usize]).sin(); let old = a.clone(); for i in 1..m { a[i] = old[i] + k * old[m - i]; } a[m] = k; } let _ = w; let lim = |k: usize| swb[k.min(cap(self.ri, short)).min(i.max)]; let (s, e) = (lim(low), lim(top)); if e > s { tns.push((w * 128 + s, w * 128 + e, a, down)); } } top = low; } } }
        if b.bit() { return Err("sonido con ganancia variable"); }
        let mut x = vec![0f32; 1024]; let mut w0 = 0;
        for (g, &gl) in i.groups.iter().enumerate() { for k in 0..i.max { let c = book[g * i.max + k]; if c == 0 || c > 11 { continue; } let s = 2f32.powf(0.25 * (sf[g * i.max + k] - 100) as f32); let bk = &t.books[c as usize];
            for w in w0..w0 + gl { let mut p = w * 128 + swb[k]; let end = w * 128 + swb[k + 1]; while p < end { let v = bk.read(b)?; let mut q = [0i32; 4]; let n = if c < 5 { q = [v / 27, v / 9 % 3, v / 3 % 3, v % 3].map(|v| v as i32); 4 } else { let m = [9, 9, 8, 8, 13, 13, 17][c as usize - 5]; q[0] = (v / m) as i32; q[1] = (v % m) as i32; 2 };
                match c { 1 | 2 => for v in &mut q { *v -= 1; }, 5 | 6 => for v in &mut q[..2] { *v -= 4; }, _ => { let mut neg = [false; 4]; for j in 0..n { if q[j] != 0 { neg[j] = b.bit(); } } if c == 11 { for v in &mut q[..2] { if *v == 16 { let mut z = 4; while b.bit() { z += 1; if z > 12 { return Err(BAD); } } *v = (1 << z) + b.u(z) as i32; } } } for j in 0..n { if neg[j] { q[j] = -q[j]; } } } }
                for (o, v) in x[p..p + n].iter_mut().zip(q) { *o = v as f32; } p += n; }
                for (j, v) in x[w * 128 + swb[k]..end].iter_mut().enumerate() { let mut q = *v; if !pulse.is_empty() { for (at, a) in &pulse { if *at == swb[k] + j { q += if q > 0. { *a } else { -*a }; } } } let m = t.pow[(q.abs() as usize).min(8191)] * s; *v = if q < 0. { -m } else { m }; } } } w0 += gl; }
        if b.over() { return Err(BAD); } Ok(Ics { i, book, sf, x, tns })
    }
    /// Donde solo se dijo «aquí hay ruido, así de fuerte», se pone ruido.
    fn noise(&mut self, l: &mut [&mut Ics], ms: &[bool]) {
        for c in 0..l.len() { let (max, groups) = (l[c].i.max, l[c].i.groups.clone()); let swb = bands(self.ri, l[c].i.seq == 2); let mut w0 = 0; for (g, gl) in groups.iter().enumerate() { for k in 0..max { let j = g * max + k; if l[c].book[j] != 13 { continue; } let s = 2f32.powf(0.25 * l[c].sf[j] as f32); for w in w0..w0 + gl { let r = w * 128 + swb[k]..w * 128 + swb[k + 1];
            if c == 1 && ms.get(j) == Some(&true) && l[0].book.get(j) == Some(&13) { let (a, z) = l.split_at_mut(1); let v: Vec<f32> = a[0].x[r.clone()].to_vec(); let e = 2f32.powf(0.25 * (z[0].sf[j] - a[0].sf[j]) as f32); for (o, v) in z[0].x[r].iter_mut().zip(v) { *o = v * e; } continue; }
            let mut e = 0.; for v in &mut l[c].x[r.clone()] { self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223); *v = self.seed as i32 as f32 / 2147483648.; e += *v * *v; } let k = s / e.max(1e-20).sqrt(); for v in &mut l[c].x[r] { *v *= k; } } } w0 += gl; } }
    }
    /// Pasa el canal `n` de frecuencias a sonido y lo empalma con lo anterior.
    fn time(&mut self, n: usize, s: &Ics) -> Vec<f32> {
        let t = tabs(); while self.state.len() <= n { self.state.push(Chan { keep: vec![0.; 1024], shape: s.i.shape }); } let c = &mut self.state[n]; let (old, new) = (c.shape, s.i.shape); c.shape = new; let mut o = vec![0f32; 2048]; let up = |v: &mut [f32], w: &[f32]| for (v, w) in v.iter_mut().zip(w) { *v *= w; }; let down = |v: &mut [f32], w: &[f32]| for (v, w) in v.iter_mut().zip(w.iter().rev()) { *v *= w; };
        if s.i.seq == 2 { let mut z = [0f32; 256]; for w in 0..8 { t.small.run(&s.x[w * 128..w * 128 + 128], &mut z); up(&mut z[..128], &t.win[2 + if w == 0 { old } else { new }]); down(&mut z[128..], &t.win[2 + new]); for (o, v) in o[448 + w * 128..].iter_mut().zip(&z) { *o += v; } } }
        else { t.big.run(&s.x, &mut o); if s.i.seq == 3 { o[..448].fill(0.); up(&mut o[448..576], &t.win[2 + old]); } else { up(&mut o[..1024], &t.win[old]); } if s.i.seq == 1 { down(&mut o[1472..1600], &t.win[2 + new]); o[1600..].fill(0.); } else { down(&mut o[1024..], &t.win[new]); } }
        let v = (0..1024).map(|i| (o[i] + c.keep[i]) / 32768.).collect(); c.keep.copy_from_slice(&o[1024..]); v
    }
}
/// Dónde empieza cada banda de frecuencias.
fn bands(ri: usize, short: bool) -> &'static [usize] { &tabs().swb[if short { 7 + [0, 0, 0, 1, 1, 1, 2, 2, 3, 3, 3, 4, 4][ri] } else { [0, 0, 1, 2, 2, 3, 4, 4, 5, 5, 5, 6, 6][ri] }] }
/// Hasta qué banda llega el retoque de `shape`.
fn cap(ri: usize, short: bool) -> usize { if short { [9, 9, 10, 14, 14, 14, 14, 14, 14, 14, 14, 14, 14][ri] } else { [31, 31, 34, 40, 42, 51, 46, 46, 42, 42, 42, 39, 39][ri] } }
/// Qué parte de cada canal va a cada oído: según cuántos hay y en qué orden llegan (centro, delante, detrás).
fn spot(chans: usize, i: usize) -> (f32, f32) { const H: f32 = std::f32::consts::FRAC_1_SQRT_2; match (chans, i) { (0..=1, _) if chans == 1 => (1., 1.), (0 | 2, 0) => (1., 0.), (0 | 2, 1) => (0., 1.), (3.., 0) => (H * 0.6, H * 0.6), (3.., 1) => (0.6, 0.), (3.., 2) => (0., 0.6), (4, _) => (H * 0.4, H * 0.4), (_, i) if i % 2 == 1 => (H * 0.6, 0.), _ => (0., H * 0.6) } }
/// Los dos canales, cuando uno se escribió a partir del otro.
fn pair(l: &mut Ics, r: &mut Ics, ms: &[bool], ri: usize) {
    let swb = bands(ri, r.i.seq == 2); let max = r.i.max; let mut w0 = 0; for (g, gl) in r.i.groups.iter().enumerate() { for k in 0..max { let j = g * max + k; let on = ms.get(j) == Some(&true); let c = r.book[j]; let side = c >= 14; if !side && (!on || c == 13 || l.book.get(j) == Some(&13)) { continue; } let f = 0.5f32.powf(0.25 * r.sf[j] as f32) * if (c == 15) != (on && !ms.is_empty()) { 1. } else { -1. };
        for w in w0..w0 + gl { let q = w * 128 + swb[k]..w * 128 + swb[k + 1]; for (a, b) in l.x[q.clone()].iter_mut().zip(&mut r.x[q]) { if side { *b = *a * f; } else { let (m, s) = (*a, *b); *a = m + s; *b = m - s; } } } } w0 += gl; }
}
/// Retoque de la forma del sonido en el tiempo (TNS): un filtro a lo largo de las frecuencias.
fn shape(s: &mut Ics, _: usize) { for (a, e, lpc, down) in &s.tns { let n = e - a; for i in 0..n { let at = |i: usize| if *down { e - 1 - i } else { a + i }; let mut v = s.x[at(i)]; for (k, c) in lpc.iter().enumerate().skip(1).take(i) { v -= c * s.x[at(i - k)]; } s.x[at(i)] = v; } } }
