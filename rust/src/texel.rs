//! Las texturas de los dibujos en 3D: cómo se guardan, cómo se leen los datos que manda la página y cómo se miran desde un programa.
use crate::lanes::{L, Tex, W};
use crate::page::{PIXELS, PIXELS_MAX};
use std::sync::{Arc, LazyLock, atomic::Ordering::Relaxed};

/// Los puntos de una imagen: rojo, verde, azul y opacidad de 8 bits (el rojo, abajo); con decimales; enteros; o profundidades.
#[derive(Clone)]
pub enum Px { B(Vec<u32>), F(Vec<[f32; 4]>), I(Vec<[u32; 4]>), D(Vec<f32>), /** está en la tarjeta gráfica: su número y lo que ocupa allí */ Far(Arc<crate::card::Id>, usize) }
pub struct Img { pub w: usize, pub h: usize, pub d: usize, pub px: Px, /** plantilla, si la lleva */ pub st: Vec<u8>, /** el formato con el que se pidió */ pub fmt: u32 }
/// Una textura puesta en su sitio, con cómo hay que mirarla. `img[cara][nivel]`.
#[derive(Clone)]
pub struct Unit { pub img: Vec<Vec<Option<Arc<Img>>>>, pub dim: u8, /** de cerca, mezclando */ pub mag: bool, /** de lejos: 1 mezcla, 2 usa los niveles, 4 mezcla entre niveles */ pub min: u8, /** 0 repite, 1 se queda en el borde, 2 espejo */ pub wrap: [u8; 3], /** comparación, o 0 */ pub cmp: u32, pub base: usize, pub top: usize, pub lod: [f32; 2], pub srgb: bool }

pub static LINEAR: LazyLock<[f32; 256]> = LazyLock::new(|| std::array::from_fn(|i| { let c = i as f32 / 255.; if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }));
pub fn srgb(c: f32) -> f32 { if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1. / 2.4) - 0.055 } }
pub fn pack(c: [f32; 4]) -> u32 { let f = |v: f32| (v.clamp(0., 1.) * 255. + 0.5) as u32; f(c[0]) | f(c[1]) << 8 | f(c[2]) << 16 | f(c[3]) << 24 }
#[inline(always)] pub fn open(c: u32) -> [f32; 4] { [(c & 255) as f32 / 255., (c >> 8 & 255) as f32 / 255., (c >> 16 & 255) as f32 / 255., (c >> 24) as f32 / 255.] }
impl Px {
    pub fn len(&self) -> usize { match self { Px::B(v) => v.len() * 4, Px::F(v) => v.len() * 16, Px::I(v) => v.len() * 16, Px::D(v) => v.len() * 4, Px::Far(_, n) => n / 4 } }
    pub fn new(class: u8, n: usize) -> Px { match class { 0 => Px::B(vec![0; n]), 1 => Px::F(vec![[0.; 4]; n]), 2 => Px::I(vec![[0; 4]; n]), _ => Px::D(vec![0.; n]) } }
}
/// Lo que ocupan cuenta para el tope de la página, junto con las fotos y los demás lienzos.
pub fn weigh(n: usize) -> bool { PIXELS.fetch_add(n, Relaxed) + n <= PIXELS_MAX || { PIXELS.fetch_sub(n, Relaxed); false } }
pub fn shed(n: usize) { PIXELS.fetch_sub(n, Relaxed); }
impl Drop for Img { fn drop(&mut self) { shed(self.px.len() + self.st.len()); } }
impl Clone for Img { fn clone(&self) -> Img { PIXELS.fetch_add(self.px.len() + self.st.len(), Relaxed); Img { px: self.px.clone(), st: self.st.clone(), ..*self } } }
impl Img {
    /// Una imagen a cero, si cabe.
    pub fn new(w: usize, h: usize, d: usize, class: u8, fmt: u32, st: bool) -> Option<Img> { let n = w.checked_mul(h)?.checked_mul(d)?; weigh(n.checked_mul(if class == 1 || class == 2 { 16 } else { 4 } + st as usize)?).then(|| Img { w, h, d, px: Px::new(class, n), st: vec![0; if st { n } else { 0 }], fmt }) }
    #[inline(always)] fn at(&self, i: usize, s: bool) -> [f32; 4] { match &self.px { Px::B(v) => { let c = v[i]; if s { let l = &*LINEAR; [l[(c & 255) as usize], l[(c >> 8 & 255) as usize], l[(c >> 16 & 255) as usize], (c >> 24) as f32 / 255.] } else { open(c) } } Px::F(v) => v[i], Px::I(v) => v[i].map(f32::from_bits), Px::D(v) => [v[i], 0., 0., 1.], Px::Far(..) => [0.; 4] } }
}
#[inline(always)] fn fold(i: i32, n: i32, w: u8) -> i32 { match w { 1 => i.clamp(0, n - 1), 0 => if (0..n).contains(&i) { i } else { i.rem_euclid(n) }, _ => { let k = i.rem_euclid(2 * n); if k < n { k } else { 2 * n - 1 - k } } } }
#[inline(always)] fn low(x: f32) -> f32 { let t = x as i32 as f32; t - ((t > x) as u32 as f32) }
/// Dónde cae `u` en una fila de `n` puntos: los dos vecinos y cuánto del segundo.
#[inline(always)] fn near(u: f32, n: usize, w: u8) -> (usize, usize, f32) { let u = if w == 0 { u - low(u) } else { u }; let x = u * n as f32 - 0.5; let l = low(x); let i = l as i32; (fold(i, n as i32, w) as usize, fold(i.saturating_add(1), n as i32, w) as usize, x - l) }
#[inline(always)] fn one(u: f32, n: usize, w: u8) -> usize { let u = if w == 0 { u - low(u) } else { u }; fold(low(u * n as f32) as i32, n as i32, w) as usize }
#[inline(always)] fn mix(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) }
/// Qué cara de un cubo se ve en esa dirección, y en qué punto.
fn face(x: f32, y: f32, z: f32) -> (usize, f32, f32) {
    let (ax, ay, az) = (x.abs(), y.abs(), z.abs()); let (f, s, t, m) = if ax >= ay && ax >= az { if x > 0. { (0, -z, -y, ax) } else { (1, z, -y, ax) } } else if ay >= az { if y > 0. { (2, x, z, ay) } else { (3, x, -z, ay) } } else if z > 0. { (4, x, -y, az) } else { (5, -x, -y, az) }; (f, (s / m + 1.) * 0.5, (t / m + 1.) * 0.5)
}
/// Esa dirección, vista en la cara que se diga.
fn onto(f: usize, x: f32, y: f32, z: f32) -> (f32, f32) { let (s, t, m) = match f { 0 | 1 => (z, y, x), 2 | 3 => (x, z, y), _ => (x, y, z) }; let m = m.abs().max(1e-9); (s / m * 0.5, t / m * 0.5) }
fn passes(func: u32, a: f32, b: f32) -> bool { match func { 0x200 => false, 0x201 => a < b, 0x202 => a == b, 0x203 => a <= b, 0x204 => a > b, 0x205 => a != b, 0x206 => a >= b, _ => true } }

impl Unit {
    /// Mira un nivel. `z`: capa, o la tercera coordenada de las que tienen fondo.
    #[inline(always)]
    fn look(&self, f: usize, lv: usize, u: f32, v: f32, z: f32, soft: bool, cmp: Option<f32>) -> [f32; 4] {
        let Some(m) = self.img.get(f).and_then(|l| l.get(lv)).and_then(|m| m.as_deref()) else { return [0., 0., 0., 1.] }; let [ws, wt, wr] = self.wrap; let n = m.w * m.h;
        let get = |i: usize| { let c = m.at(i, self.srgb); match cmp { Some(r) => [passes(self.cmp, r, c[0]) as u8 as f32, 0., 0., 1.], None => c } };
        let flat = |o: usize| if soft { let (x0, x1, fx) = near(u, m.w, ws); let (y0, y1, fy) = near(v, m.h, wt); let (y0, y1) = (o + y0 * m.w, o + y1 * m.w); mix(mix(get(y0 + x0), get(y0 + x1), fx), mix(get(y1 + x0), get(y1 + x1), fx), fy) } else { get(o + one(v, m.h, wt) * m.w + one(u, m.w, ws)) };
        match self.dim { 2 if soft => { let (z0, z1, fz) = near(z, m.d, wr); mix(flat(z0 * n), flat(z1 * n), fz) } 2 => flat(one(z, m.d, wr) * n), 3 => flat(((z + 0.5).max(0.) as usize).min(m.d - 1) * n), _ => flat(0) }
    }
    #[inline(always)]
    fn pick(&self, f: usize, l: f32, u: f32, v: f32, z: f32, cmp: Option<f32>) -> [f32; 4] {
        let l = l.max(self.lod[0]).min(self.lod[1]); if !(l > 0.) { return self.look(f, self.base, u, v, z, self.mag, cmp); } let soft = self.min & 1 != 0; if self.min & 2 == 0 { return self.look(f, self.base, u, v, z, soft, cmp); }
        let q = self.base as f32 + l; if self.min & 4 == 0 { return self.look(f, ((q + 0.4999) as usize).min(self.top), u, v, z, soft, cmp); } let a = (q as usize).min(self.top); let b = (a + 1).min(self.top); let c = self.look(f, a, u, v, z, soft, cmp); let t = q - low(q); if a == b || t < 0.004 { c } else { mix(c, self.look(f, b, u, v, z, soft, cmp), t) }
    }
}
/// Un nivel de una textura plana de 8 bits, para los 64 puntos a la vez; cada grupo de 2×2 puede mirar uno distinto.
#[inline(always)]
fn sheet(m: &[&Img; W / 4], u: &[f32; W], v: &[f32; W], wrap: [u8; 3], soft: bool, o: &mut [[f32; W]; 4]) {
    let (mut w, mut h) = ([0f32; W], [0f32; W]); for i in 0..W / 4 { w[i * 4..][..4].fill(m[i].w as f32); h[i * 4..][..4].fill(m[i].h as f32); }
    let side = |u: &[f32; W], n: &[f32; W], w: u8| { let (mut a, mut b, mut f) = ([0i32; W], [0i32; W], [0f32; W]); let d = if soft { 0.5 } else { 0. };
        match w { 0 => for i in 0..W { let x = (u[i] - low(u[i])) * n[i] - d; let l = low(x); f[i] = x - l; let (l, n) = (l as i32, n[i] as i32); let q = l + 1; a[i] = if l < 0 { l + n } else if l >= n { 0 } else { l }; b[i] = if q >= n { 0 } else { q }; }, 1 => for i in 0..W { let x = u[i] * n[i] - d; let l = low(x); f[i] = x - l; let (l, n) = (l as i32, n[i] as i32 - 1); a[i] = l.max(0).min(n); b[i] = l.saturating_add(1).max(0).min(n); }, _ => for i in 0..W { let x = u[i] * n[i] - d; let l = low(x); f[i] = x - l; let (l, n) = (l as i32, n[i] as i32); a[i] = fold(l, n, 2); b[i] = fold(l.saturating_add(1), n, 2); } } (a, b, f) };
    let (x0, x1, fx) = side(u, &w, wrap[0]); let (y0, y1, fy) = side(v, &h, wrap[1]); let mut c = [[0u32; W]; 4]; for i in 0..W { let m = m[i / 4]; let Px::B(p) = &m.px else { return }; let (a, b) = (y0[i] as usize * m.w, y1[i] as usize * m.w); let (x0, x1) = (x0[i] as usize, x1[i] as usize); let g = |i: usize| p.get(i).copied().unwrap_or(0); c[0][i] = g(a + x0); if soft { c[1][i] = g(a + x1); c[2][i] = g(b + x0); c[3][i] = g(b + x1); } }
    for k in 0..4 { let s = k as u32 * 8; let o = &mut o[k]; if soft { for i in 0..W { let g = |j: usize| (c[j][i] >> s & 255) as i32 as f32; let (a, b) = (g(0), g(2)); let (a, b) = (a + (g(1) - a) * fx[i], b + (g(3) - b) * fx[i]); o[i] = (a + (b - a) * fy[i]) * (1. / 255.); } } else { for i in 0..W { o[i] = (c[0][i] >> s & 255) as i32 as f32 * (1. / 255.); } } }
}
/// El caso de siempre: una textura plana de 8 bits. Falso: no lo es.
#[inline(always)]
fn plain(t: &Tex, r: &mut [L], units: &[Option<Arc<Unit>>]) -> bool {
    if t.dim != 0 || t.kind > 2 || t.shadow { return false; } let s = r[t.s as usize][0]; if r[t.s as usize] != [s; W] { return false; } let Some(un) = units.get(s as usize).and_then(|u| u.as_deref()) else { return false }; if un.dim != 0 || un.srgb { return false; } let l = &un.img[0]; let Some(Some(m)) = l.get(un.base) else { return false }; if !matches!(m.px, Px::B(_)) { return false; }
    let f = |i: u32| r[i as usize].map(f32::from_bits); let (mut u, mut v) = (f(t.co[0]), f(t.co[1])); let (w, h) = (m.w as f32, m.h as f32); let mut lv = [0f32; W / 4];
    if un.min & 2 != 0 || (un.min & 1 != 0) != un.mag { if t.kind < 2 { for q in 0..W / 4 { let i = q * 4; let d = |a: usize| { let (x, y) = ((u[i + a] - u[i]) * w, (v[i + a] - v[i]) * h); x * x + y * y }; lv[q] = 0.5 * d(1).max(d(2)).max(1e-30).log2(); } } if t.kind > 0 { let b = r[t.l[0] as usize]; for q in 0..W / 4 { lv[q] += f32::from_bits(b[q * 4]); } } for l in &mut lv { *l = l.max(un.lod[0]).min(un.lod[1]); } }
    if t.off != [0; 3] { for i in 0..W { u[i] += t.off[0] as f32 / w; v[i] += t.off[1] as f32 / h; } }
    // Cada grupo mira de cerca o de lejos, y cada caso puede llevar su suavizado.
    let near = lv.iter().filter(|l| !(**l > 0.)).count(); let soft = if near == W / 4 { un.mag } else { un.min & 1 != 0 }; let mut a: [&Img; W / 4] = [m; W / 4]; let mut b = a; let mut k = [0f32; W / 4]; let mut two = false;
    if near < W / 4 && un.min & 2 != 0 { for q in 0..W / 4 { if !(lv[q] > 0.) { continue; } let x = un.base as f32 + lv[q]; let (i, j, t) = if un.min & 4 == 0 { let i = ((x + 0.4999) as usize).min(un.top); (i, i, 0.) } else { let i = (x as usize).min(un.top); (i, (i + 1).min(un.top), x - low(x)) }; let (Some(Some(x)), Some(Some(y))) = (l.get(i), l.get(j)) else { return false }; if !matches!((&x.px, &y.px), (Px::B(_), Px::B(_))) { return false; } (a[q], b[q], k[q]) = (x, y, t); two |= i != j && t > 0.004; } }
    let mut o = [[0f32; W]; 4]; sheet(&a, &u, &v, un.wrap, soft, &mut o); if two { let mut p = [[0f32; W]; 4]; sheet(&b, &u, &v, un.wrap, soft, &mut p); for c in 0..4 { for i in 0..W { o[c][i] += (p[c][i] - o[c][i]) * k[i / 4]; } } } if near > 0 && un.mag != soft { let mut p = [[0f32; W]; 4]; sheet(&[m; W / 4], &u, &v, un.wrap, un.mag, &mut p); for c in 0..4 { for i in 0..W { if !(lv[i / 4] > 0.) { o[c][i] = p[c][i]; } } } } for c in 0..4 { if t.d[c] != u32::MAX { r[t.d[c] as usize] = o[c].map(f32::to_bits); } } true
}
/// La orden de mirar una textura, para los 64 puntos.
#[inline(always)]
pub fn sample(t: &Tex, r: &mut [L], units: &[Option<Arc<Unit>>]) { if !plain(t, r, units) { any(t, r, units); } }
fn any(t: &Tex, r: &mut [L], units: &[Option<Arc<Unit>>]) {
    let g = |i: u32| r[i as usize]; let s = g(t.s); let mut co = [[0u32; W]; 4]; for (o, &i) in co.iter_mut().zip(&t.co) { *o = g(i); } let mut l = [[0u32; W]; 6]; for (o, &i) in l.iter_mut().zip(&t.l) { *o = g(i); } let cmp = t.shadow.then(|| g(t.cmp)); let mut out = [[0u32; W]; 4]; let f = f32::from_bits;
    for q in 0..W / 4 {
        let q = q * 4; let Some(un) = units.get(s[q] as usize).and_then(|u| u.as_ref()).filter(|u| u.dim == t.dim) else { for i in q..q + 4 { out[3][i] = 1f32.to_bits(); } continue }; let Some(m) = un.img[0].get(un.base).and_then(|m| m.as_deref()) else { for i in q..q + 4 { out[3][i] = 1f32.to_bits(); } continue }; let (w, h, d) = (m.w as f32, m.h as f32, m.d as f32);
        if t.kind >= 4 { for i in q..q + 4 {
            let lv = un.base + l[0][i].min(31) as usize; let m = un.img[0].get(lv).and_then(|m| m.as_deref()); if t.kind == 5 { let v = m.map_or([0; 3], |m| [m.w as u32, m.h as u32, m.d as u32]); for k in 0..3 { out[k][i] = v[k]; } continue; }
            let Some(m) = m else { continue }; let (x, y, z) = (co[0][i] as i32 + t.off[0], co[1][i] as i32 + t.off[1], if t.dim >= 2 { co[2][i] as i32 + t.off[2] } else { 0 }); if x < 0 || y < 0 || z < 0 || x as usize >= m.w || y as usize >= m.h || z as usize >= m.d { continue; } let c = m.at((z as usize * m.h + y as usize) * m.w + x as usize, un.srgb); for k in 0..4 { out[k][i] = c[k].to_bits(); }
        } continue; }
        let p: [[f32; 3]; 4] = std::array::from_fn(|i| [f(co[0][q + i]), f(co[1][q + i]), f(co[2][q + i])]);
        // Cuánto se aleja: lo que cambian las coordenadas de un punto al de al lado, en puntos de la textura.
        let mips = un.min & 2 != 0 || (un.min & 1 != 0) != un.mag; let far = |a: [f32; 3], b: [f32; 3]| 0.5 * (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).max(b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).max(1e-30).log2();
        let flat = |v: [f32; 3], fc: usize| if t.dim == 1 { let (a, b) = onto(fc, v[0], v[1], v[2]); [a * w, b * h, 0.] } else { [v[0] * w, v[1] * h, if t.dim == 2 { v[2] * d } else { 0. }] };
        let base = if t.kind < 2 && mips { let fc = if t.dim == 1 { face(p[0][0], p[0][1], p[0][2]).0 } else { 0 }; let e: [[f32; 3]; 3] = std::array::from_fn(|i| flat(p[i], fc)); let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]]; far(sub(e[1], e[0]), sub(e[2], e[0])) } else { 0. };
        for i in 0..4 {
            let j = q + i; let [mut u, mut v, z] = p[i]; let mut fc = 0;
            let lv = match t.kind { 0 => base, 1 => base + f(l[0][j]), 2 => f(l[0][j]), _ => if t.dim == 1 { let c = p[i]; let k = face(c[0], c[1], c[2]).0; let g = |o: usize| { let e = [c[0] + f(l[o][j]), c[1] + f(l[o + 1][j]), c[2] + f(l[o + 2][j])]; let (a, b) = (flat(e, k), flat(c, k)); [a[0] - b[0], a[1] - b[1], 0.] }; far(g(0), g(3)) } else { let g = |o: usize| [f(l[o][j]) * w, f(l[o + 1][j]) * h, f(l[o + 2][j]) * d]; far(g(0), g(3)) } };
            if t.dim == 1 { (fc, u, v) = face(u, v, z); } else if t.off != [0; 3] { u += t.off[0] as f32 / w; v += t.off[1] as f32 / h; }
            let c = un.pick(fc, lv, u, v, z, cmp.as_ref().map(|c| f(c[j]))); for k in 0..4 { out[k][j] = c[k].to_bits(); }
        }
    }
    for (k, o) in out.iter().enumerate() { if t.d[k] != u32::MAX { r[t.d[k] as usize] = *o; } }
}

// ---------- formatos ----------
/// Cómo se guarda cada formato interno: clase (0 de 8 bits, 1 con decimales, 2 enteros, 3 profundidad), cuántas partes tiene y si es sRGB.
pub fn class(fmt: u32) -> Option<(u8, u8, bool)> {
    Some(match fmt {
        0x1908 | 0x8058 | 0x8056 | 0x8057 => (0, 4, false), 0x1907 | 0x8051 | 0x8D62 => (0, 3, false), 0x1906 => (0, 5, false), 0x1909 => (0, 6, false), 0x190A => (0, 7, false), 0x8229 | 0x1903 => (0, 1, false), 0x822B | 0x8227 => (0, 2, false), 0x8C43 | 0x8C42 => (0, 4, true), 0x8C41 | 0x8C40 => (0, 3, true),
        0x8814 | 0x881A | 0x8059 | 0x8F97 => (1, 4, false), 0x8815 | 0x881B | 0x8C3A | 0x8C3D | 0x8F96 => (1, 3, false), 0x822E | 0x822D | 0x8F94 => (1, 1, false), 0x8230 | 0x822F | 0x8F95 => (1, 2, false), 0x8816 | 0x881C => (1, 5, false), 0x8818 | 0x881E => (1, 6, false), 0x8819 | 0x881F => (1, 7, false),   // las de antes de tener tamaño: solo opacidad, gris, y las dos
        0x8D7C | 0x8D8E | 0x8D76 | 0x8D88 | 0x8D70 | 0x8D82 | 0x906F | 0x8D99 => (2, 4, false), 0x8D7D | 0x8D8F | 0x8D77 | 0x8D89 | 0x8D71 | 0x8D83 | 0x8D98 => (2, 3, false), 0x8232 | 0x8231 | 0x8234 | 0x8233 | 0x8236 | 0x8235 | 0x8D94 => (2, 1, false), 0x8238 | 0x8237 | 0x823A | 0x8239 | 0x823C | 0x823B | 0x8228 => (2, 2, false),
        0x83F0 => (0, 3, false), 0x83F1..=0x83F3 | 0x8E8C => (0, 4, false), 0x8C4C => (0, 3, true), 0x8C4D..=0x8C4F | 0x8E8D => (0, 4, true), 0x8DBB => (0, 1, false), 0x8DBD => (0, 2, false), 0x8DBC => (1, 1, false), 0x8DBE => (1, 2, false), 0x8E8E | 0x8E8F => (1, 3, false),   // los comprimidos
        0x1902 | 0x81A5 | 0x81A6 | 0x8CAC => (3, 1, false), 0x84F9 | 0x88F0 | 0x8CAD | 0x8D48 => (3, 9, false), _ => return None,
    })
}
/// Los comprimidos, en bloques de 4×4 puntos: lo que ocupa cada bloque y de cuáles son (del 1 al 7, como los cuentan las tarjetas). límite: los de los móviles (ETC y ASTC) no; las webs ya saben que en un ordenador no los hay
pub fn block(fmt: u32) -> Option<(usize, u8)> { Some(match fmt { 0x83F0 | 0x83F1 | 0x8C4C | 0x8C4D => (8, 1), 0x83F2 | 0x8C4E => (16, 2), 0x83F3 | 0x8C4F => (16, 3), 0x8DBB | 0x8DBC => (8, 4), 0x8DBD | 0x8DBE => (16, 5), 0x8E8E | 0x8E8F => (16, 6), 0x8E8C | 0x8E8D => (16, 7), _ => return None }) }
/// Con qué formato, y con qué tipos, puede mandar la página los datos de cada formato con tamaño. El primer tipo es también el que se le ofrece para leer lo dibujado.
pub fn feeds(fmt: u32) -> Option<(u32, &'static [u32])> {
    Some(match fmt {
        0x8051 | 0x8C41 => (0x1907, &[0x1401]), 0x8D62 => (0x1907, &[0x1401, 0x8363]), 0x8C3A => (0x1907, &[0x140B, 0x1406, 0x8C3B]), 0x8C3D => (0x1907, &[0x140B, 0x1406, 0x8C3E]), 0x881B => (0x1907, &[0x140B, 0x1406]), 0x8815 => (0x1907, &[0x1406]), 0x8F96 => (0x1907, &[0x1400]),
        0x8058 | 0x8C43 => (0x1908, &[0x1401]), 0x8057 => (0x1908, &[0x1401, 0x8034, 0x8368]), 0x8056 => (0x1908, &[0x1401, 0x8033]), 0x8059 => (0x1908, &[0x8368]), 0x881A => (0x1908, &[0x140B, 0x1406]), 0x8814 => (0x1908, &[0x1406]), 0x8F97 => (0x1908, &[0x1400]),
        0x8229 => (0x1903, &[0x1401]), 0x8F94 => (0x1903, &[0x1400]), 0x822D => (0x1903, &[0x140B, 0x1406]), 0x822E => (0x1903, &[0x1406]), 0x822B => (0x8227, &[0x1401]), 0x8F95 => (0x8227, &[0x1400]), 0x822F => (0x8227, &[0x140B, 0x1406]), 0x8230 => (0x8227, &[0x1406]),
        0x906F => (0x8D99, &[0x8368]), 0x81A5 => (0x1902, &[0x1403, 0x1405]), 0x81A6 => (0x1902, &[0x1405]), 0x8CAC => (0x1902, &[0x1406]), 0x88F0 => (0x84F9, &[0x84FA]), 0x8CAD => (0x84F9, &[0x8DAD]),
        _ if class(fmt)?.0 == 2 => ([0x8D94, 0x8228, 0x8D98, 0x8D99][class(fmt)?.1 as usize - 1], match (bits(fmt)[0], sign(fmt)) { (8, 1) => &[0x1400], (8, _) => &[0x1401], (16, 1) => &[0x1402], (16, _) => &[0x1403], (_, 1) => &[0x1404], _ => &[0x1405] }), _ => return None,
    })
}
/// Cuántos bits dice la norma que guarda cada parte: rojo, verde, azul, opacidad, profundidad y plantilla.
pub fn bits(fmt: u32) -> [u8; 6] {
    match fmt { 0x8056 => [4, 4, 4, 4, 0, 0], 0x8057 => [5, 5, 5, 1, 0, 0], 0x8D62 => [5, 6, 5, 0, 0, 0], 0x8059 | 0x906F => [10, 10, 10, 2, 0, 0], 0x8C3A => [11, 11, 10, 0, 0, 0], 0x8C3D => [9, 9, 9, 0, 0, 0], 0x1906 | 0x190A => [0, 0, 0, 8, 0, 0], 0x1909 => [0; 6], 0x81A5 => [0, 0, 0, 0, 16, 0], 0x1902 | 0x81A6 => [0, 0, 0, 0, 24, 0], 0x8CAC => [0, 0, 0, 0, 32, 0], 0x84F9 | 0x88F0 => [0, 0, 0, 0, 24, 8], 0x8CAD => [0, 0, 0, 0, 32, 8], 0x8D48 => [0, 0, 0, 0, 0, 8],
        _ => { let (c, n, _) = class(fmt).unwrap_or((0, 0, false)); let w = match fmt { 0x8F94..=0x8F97 | 0x8231 | 0x8232 | 0x8237 | 0x8238 | 0x8D7C | 0x8D7D | 0x8D8E | 0x8D8F => 8, 0x822D | 0x822F | 0x881A | 0x881B | 0x8233 | 0x8234 | 0x8239 | 0x823A | 0x8D76 | 0x8D77 | 0x8D88 | 0x8D89 => 16, _ if c == 0 => 8, _ => 32 }; std::array::from_fn(|i| if i < n as usize && i < 4 { w } else { 0 }) } }
}
/// Con qué números se mira desde un programa: 0 con decimales, 1 enteros, 2 enteros sin signo.
pub fn sign(fmt: u32) -> u8 { match class(fmt).map(|c| c.0) { Some(2) => if matches!(fmt, 0x8231 | 0x8233 | 0x8235 | 0x8237 | 0x8239 | 0x823B | 0x8D82 | 0x8D83 | 0x8D88 | 0x8D89 | 0x8D8E | 0x8D8F) { 1 } else { 2 }, _ => 0 } }
/// Los colores de pocos bits se guardan con ocho, pero sin más detalle del que se pidió.
fn coarse(c: u32, b: [u8; 6]) -> u32 { (0..4).fold(0, |o, i| { let m = (1u32 << b[i]) - 1; let v = c >> (i * 8) & 255; o | if m == 0 || m == 255 { v } else { ((v * m + 127) / 255 * 255 + m / 2) / m } << (i * 8) }) }
/// Los que no guardan todas las partes: qué se conserva y con qué se rellena.
pub fn holds(fmt: u32) -> (u32, u32) { match class(fmt).map_or(4, |c| c.1) { 3 => (0xFF_FFFF, 0xFF00_0000), 1 => (0xFF, 0xFF00_0000), 2 => (0xFFFF, 0xFF00_0000), 5 => (0xFF00_0000, 0), _ => (!0, 0) } }
/// De los colores de siempre (sRGB) a los de las pantallas P3.
pub fn to_p3(b: &mut [u8]) { let t: [f32; 256] = std::array::from_fn(|i| { let v = i as f32 / 255.; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }); let back = |v: f32| ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1. / 2.4) - 0.055 }) * 255.).round() as u8; for c in b.chunks_exact_mut(4) { let [r, g, b] = [0, 1, 2].map(|i| t[c[i] as usize]); c[0] = back(0.822_462 * r + 0.177_538 * g); c[1] = back(0.033_194 * r + 0.966_806 * g); c[2] = back(0.017_083 * r + 0.072_397 * g + 0.910_52 * b); } }
/// Un color, solo con las partes que guarda el formato.
pub fn only(fmt: u32, c: [f32; 4]) -> [f32; 4] { match class(fmt).map_or(4, |c| c.1) { 1 => [c[0], 0., 0., 1.], 2 => [c[0], c[1], 0., 1.], 3 | 6 => [c[0], c[1], c[2], 1.], 5 => [0., 0., 0., c[3]], _ => c } }
pub fn half(h: u16) -> f32 { let (s, e, m) = ((h as u32 >> 15) << 31, h as u32 >> 10 & 31, h as u32 & 1023); f32::from_bits(match e { 0 => return if s != 0 { -1. } else { 1. } * m as f32 / 16_777_216., 31 => s | 0x7F80_0000 | m << 13, _ => s | (e + 112) << 23 | m << 13 }) }
pub fn to_half(v: f32) -> u16 { let b = v.to_bits(); let s = (b >> 16 & 0x8000) as u16; let e = (b >> 23 & 255) as i32 - 112; if v != v { return s | 0x7E00; } if e >= 31 { return s | 0x7C00; } if e <= 0 { return s | (v.abs() * 16_777_216. + 0.5) as u16; } let r = (e as u32) << 10 | (b & 0x7F_FFFF) >> 13; s | (r + (b >> 12 & 1)) as u16 }
fn tiny(v: u32, m: u32) -> f32 { let (e, f) = (v >> m, v & ((1 << m) - 1)); let one = (1u32 << m) as f32; match e { 0 => f as f32 / one / 16384., 31 => if f == 0 { f32::INFINITY } else { f32::NAN }, _ => (1. + f as f32 / one) * 2f32.powi(e as i32 - 15) } }
/// Cuántas partes trae un formato de los datos de la página, y cuánto ocupa un punto con ese tipo.
pub fn shape(format: u32, ty: u32) -> Option<(usize, usize)> {
    let n = match format { 0x1908 | 0x8D99 | 0x8C42 => 4, 0x1907 | 0x8D98 | 0x8C40 => 3, 0x190A | 0x8227 | 0x8228 => 2, 0x1906 | 0x1909 | 0x1903 | 0x8D94 | 0x1902 => 1, 0x84F9 => 2, _ => return None };
    Some((n, match ty { 0x1401 | 0x1400 => n, 0x1403 | 0x1402 | 0x140B | 0x8D61 => n * 2, 0x1405 | 0x1404 | 0x1406 => n * 4, 0x8363 | 0x8033 | 0x8034 => 2, 0x8368 | 0x8C3B | 0x8C3E | 0x84FA => 4, 0x8DAD => 8, _ => return None }))
}
/// Lee un punto. Los enteros se devuelven tal cual, en bits.
fn read(b: &[u8], format: u32, ty: u32, n: usize, whole: bool) -> [f32; 4] {
    let u16_ = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]); let u32_ = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]); let mut v = [0f32; 4]; let i_ = |x: u32| f32::from_bits(x);
    match ty {
        0x8363 => { let c = u16_(0) as u32; v = [(c >> 11) as f32 / 31., (c >> 5 & 63) as f32 / 63., (c & 31) as f32 / 31., 1.]; return v; } 0x8033 => { let c = u16_(0) as u32; return [(c >> 12) as f32 / 15., (c >> 8 & 15) as f32 / 15., (c >> 4 & 15) as f32 / 15., (c & 15) as f32 / 15.]; } 0x8034 => { let c = u16_(0) as u32; return [(c >> 11) as f32 / 31., (c >> 6 & 31) as f32 / 31., (c >> 1 & 31) as f32 / 31., (c & 1) as f32]; }
        0x8368 => { let c = u32_(0); let p = [c & 1023, c >> 10 & 1023, c >> 20 & 1023, c >> 30]; return if whole { p.map(i_) } else { [p[0] as f32 / 1023., p[1] as f32 / 1023., p[2] as f32 / 1023., p[3] as f32 / 3.] }; }
        0x8C3B => { let c = u32_(0); return [tiny(c & 2047, 6), tiny(c >> 11 & 2047, 6), tiny(c >> 22, 5), 1.]; } 0x8C3E => { let c = u32_(0); let k = 2f32.powi((c >> 27) as i32 - 24); return [(c & 511) as f32 * k, (c >> 9 & 511) as f32 * k, (c >> 18 & 511) as f32 * k, 1.]; }
        0x84FA => { let c = u32_(0); return [(c >> 8) as f32 / 16_777_215., (c & 255) as f32, 0., 0.]; } 0x8DAD => return [f32::from_bits(u32_(0)), (u32_(4) & 255) as f32, 0., 0.], _ => {}
    }
    for (k, v) in v[..n].iter_mut().enumerate() {
        *v = match ty { 0x1401 => if whole { i_(b[k] as u32) } else { b[k] as f32 / 255. }, 0x1400 => if whole { i_(b[k] as i8 as i32 as u32) } else { (b[k] as i8 as f32 / 127.).max(-1.) }, 0x1403 => if whole { i_(u16_(k * 2) as u32) } else { u16_(k * 2) as f32 / 65535. }, 0x1402 => if whole { i_(u16_(k * 2) as i16 as i32 as u32) } else { (u16_(k * 2) as i16 as f32 / 32767.).max(-1.) },
            0x1405 => if whole { i_(u32_(k * 4)) } else { (u32_(k * 4) as f64 / 4_294_967_295.) as f32 }, 0x1404 => if whole { i_(u32_(k * 4)) } else { (u32_(k * 4) as i32 as f64 / 2_147_483_647.) as f32 }, 0x1406 => f32::from_bits(u32_(k * 4)), _ => half(u16_(k * 2)) };
    }
    let one = if whole { i_(1) } else { 1. }; match format { 0x1906 => [0., 0., 0., v[0]], 0x1909 => [v[0], v[0], v[0], 1.], 0x190A => [v[0], v[0], v[0], v[1]], _ => { if n < 4 { v[3] = one; } v } }
}
/// Cómo vienen colocados los datos: alineación, ancho y alto de fila, lo que se salta, del revés, y con la opacidad ya multiplicada.
#[derive(Clone, Copy)]
pub struct Way { pub align: usize, pub row: usize, pub tall: usize, pub skip: [usize; 3], pub flip: bool, pub wet: bool }
impl Way {
    /// Desde qué byte, cada cuántos hay otra fila, y cuántos datos hacen falta para un trozo de ese tamaño (`size`, los de cada punto).
    pub fn span(&self, [w, h, d]: [usize; 3], size: usize) -> (usize, usize, usize, usize) { let row = ((if self.row > 0 { self.row } else { w }) * size).div_ceil(self.align) * self.align; let tall = if self.tall > 0 { self.tall } else { h }; let from = (self.skip[2].min(1 << 11) * tall + self.skip[1]) * row + self.skip[0] * size; (from, row, tall, if w * h * d == 0 { 0 } else { from + ((d - 1) * tall + h - 1) * row + w * size }) }
}
/// Mete en la imagen un trozo de datos de la página. Falso: faltan datos.
pub fn put(m: &mut Img, [x, y, z]: [usize; 3], [w, h, d]: [usize; 3], format: u32, ty: u32, b: &[u8], way: &Way) -> bool {
    let Some((n, size)) = shape(format, ty) else { return false }; if w * h * d == 0 { return true; } let (from, row, tall, all) = way.span([w, h, d], size);
    if b.len() < all { return false; } let whole = matches!(format, 0x8D94 | 0x8228 | 0x8D98 | 0x8D99); let (keep, fill) = holds(m.fmt); let rough = matches!(m.fmt, 0x8056 | 0x8057 | 0x8D62).then(|| bits(m.fmt)); let has = class(m.fmt).map_or(4, |c| c.1 as usize); let part = |mut c: [f32; 4], one: f32| { if has < 4 { c[has..3].fill(0.); c[3] = one; } c }; let Img { w: mw, h: mh, px, st, .. } = m; let (mw, mh) = (*mw, *mh);
    for k in 0..d { for j in 0..h {
        let s = &b[from + (k * tall + j) * row..][..w * size]; let to = ((z + k) * mh + y + if way.flip { h - 1 - j } else { j }) * mw + x;
        match px {
            Px::B(v) => { let v = &mut v[to..to + w]; match (format, ty) {
                (0x1908 | 0x8C42, 0x1401) if !way.wet => for (o, s) in v.iter_mut().zip(s.chunks_exact(4)) { *o = u32::from_le_bytes([s[0], s[1], s[2], s[3]]); },
                (0x1907 | 0x8C40, 0x1401) => for (o, s) in v.iter_mut().zip(s.chunks_exact(3)) { *o = u32::from_le_bytes([s[0], s[1], s[2], 255]); }, (0x1906, 0x1401) => for (o, s) in v.iter_mut().zip(s) { *o = (*s as u32) << 24; }, (0x1909, 0x1401) => for (o, s) in v.iter_mut().zip(s) { *o = *s as u32 * 0x1_0101 | 0xFF00_0000; }, (0x1903, 0x1401) => for (o, s) in v.iter_mut().zip(s) { *o = *s as u32 | 0xFF00_0000; },
                _ => for (o, s) in v.iter_mut().zip(s.chunks_exact(size)) { let mut c = read(s, format, ty, n, false); if way.wet { for i in 0..3 { c[i] *= c[3]; } } *o = pack(c); } } if let Some(b) = rough { for o in v.iter_mut() { *o = coarse(*o, b); } } if keep != !0 { for o in v { *o = *o & keep | fill; } } }
            Px::F(v) => for (o, s) in v[to..to + w].iter_mut().zip(s.chunks_exact(size)) { let mut c = read(s, format, ty, n, false); if way.wet { for i in 0..3 { c[i] *= c[3]; } } *o = part(c, 1.); },
            Px::I(v) => for (o, s) in v[to..to + w].iter_mut().zip(s.chunks_exact(size)) { *o = part(read(s, format, ty, n, whole), f32::from_bits(1)).map(f32::to_bits); },
            Px::D(v) => for (i, s) in s.chunks_exact(size).enumerate() { let c = read(s, format, ty, n, false); v[to + i] = c[0].clamp(0., 1.); if format == 0x84F9 && !st.is_empty() { st[to + i] = c[1] as u8; } }, Px::Far(..) => return false,
        }
    } }
    true
}
/// Los niveles pequeños de una imagen, cada uno la mitad del anterior.
pub fn smaller(m: &Img, deep: bool) -> Option<Img> {
    if m.w == 1 && m.h == 1 && (!deep || m.d == 1) { return None; } let (w, h, d) = ((m.w / 2).max(1), (m.h / 2).max(1), if deep { (m.d / 2).max(1) } else { m.d }); let mut o = Img::new(w, h, d, match m.px { Px::B(_) => 0, Px::F(_) => 1, Px::I(_) => 2, _ => 3 }, m.fmt, false)?; let px = &mut o.px; let curve = class(m.fmt).is_some_and(|c| c.2);
    for z in 0..d { for y in 0..h { for x in 0..w {
        let (x0, y0) = (x * 2, y * 2); let (x1, y1) = ((x0 + 1).min(m.w - 1), (y0 + 1).min(m.h - 1)); let (z0, z1) = if deep { (z * 2, (z * 2 + 1).min(m.d - 1)) } else { (z, z) }; let i = |x: usize, y: usize, z: usize| (z * m.h + y) * m.w + x; let l = [i(x0, y0, z0), i(x1, y0, z0), i(x0, y1, z0), i(x1, y1, z0), i(x0, y0, z1), i(x1, y0, z1), i(x0, y1, z1), i(x1, y1, z1)]; let l = &l[..if deep { 8 } else { 4 }]; let to = (z * h + y) * w + x;
        match (&m.px, &mut *px) { (Px::B(v), Px::B(o)) if curve => { let mut s = [0f32; 4]; for &i in l { for k in 0..3 { s[k] += LINEAR[(v[i] >> (k * 8) & 255) as usize]; } s[3] += (v[i] >> 24) as f32 / 255.; } let s = s.map(|s| s / l.len() as f32); o[to] = pack([srgb(s[0]), srgb(s[1]), srgb(s[2]), s[3]]); } (Px::B(v), Px::B(o)) => { let k = l.len() as u32; let (mut a, mut b) = (0u32, 0u32); for &i in l { a += v[i] & 0xFF_00FF; b += v[i] >> 8 & 0xFF_00FF; } let r = |s: u32| ((s & 0xFFFF) + k / 2) / k | ((s >> 16) + k / 2) / k << 16; o[to] = r(a) | r(b) << 8; }
            (Px::F(v), Px::F(o)) => { let mut s = [0f32; 4]; for &i in l { for k in 0..4 { s[k] += v[i][k]; } } o[to] = s.map(|s| s / l.len() as f32); } (Px::I(v), Px::I(o)) => o[to] = v[l[0]], (Px::D(v), Px::D(o)) => o[to] = v[l[0]], _ => {} }
    } } }
    Some(o)
}
/// Para leer lo dibujado: un punto, en el formato que pide la página.
pub fn write(o: &mut Vec<u8>, m: &Img, i: usize, format: u32, ty: u32) {
    let n = shape(format, ty).map_or(4, |s| s.0); if let (Px::B(v), 0x1908, 0x1401) = (&m.px, format, ty) { o.extend(v[i].to_le_bytes()); return; } let c = m.at(i, false); let c = if format == 0x1906 { [c[3]; 4] } else { c };
    if let Px::I(v) = &m.px { if ty == 0x8368 { let c = v[i]; o.extend((c[0] & 1023 | (c[1] & 1023) << 10 | (c[2] & 1023) << 20 | c[3] << 30).to_le_bytes()); return; } for k in 0..n { let b = v[i][k].to_le_bytes(); o.extend(&b[..match ty { 0x1401 | 0x1400 => 1, 0x1403 | 0x1402 => 2, _ => 4 }]); } return; }
    match ty { 0x8368 => { let f = |v: f32, m: f32| (v.clamp(0., 1.) * m + 0.5) as u32; o.extend((f(c[0], 1023.) | f(c[1], 1023.) << 10 | f(c[2], 1023.) << 20 | f(c[3], 3.) << 30).to_le_bytes()); } 0x8363 => { let f = |v: f32, m: f32| (v.clamp(0., 1.) * m + 0.5) as u16; o.extend((f(c[0], 31.) << 11 | f(c[1], 63.) << 5 | f(c[2], 31.)).to_le_bytes()); } _ => for v in &c[..n] { match ty { 0x1406 => o.extend(v.to_le_bytes()), 0x140B | 0x8D61 => o.extend(to_half(*v).to_le_bytes()), 0x1400 => o.push((v.clamp(-1., 1.) * 127.) as i8 as u8), _ => o.push((v.clamp(0., 1.) * 255. + 0.5) as u8) } } }
}
