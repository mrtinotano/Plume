//! Lo que las webs dibujan en un `<canvas>`: formas, trazos, letras, fotos y píxeles sueltos, con los mismos trazos y el mismo relleno que los SVG.
//! Uno hostil no puede hacer daño: hay topes de tamaño, de puntos y de memoria, y nada de lo que se pida se sale de sus píxeles.
// límite: sin `filter` ni WebGL, y las fotos muy encogidas se promedian cada vez; se añade si alguna web lo pide
use crate::page::{PIXELS, PIXELS_MAX};
use crate::paint::{self, Rect, font_at};
use crate::pics;
use crate::svg::{M, P, Path, UNIT, cover, det, mul, times, to, undo};
use crate::util::*;
use std::cell::{Cell, RefCell};
use std::f64::consts::TAU;
use std::rc::Rc;
use std::sync::atomic::Ordering;

pub const AREA: usize = 40_000_000;
/// Aparta sitio para `n` bytes de píxeles, si cabe.
fn room(n: usize) -> bool { PIXELS.fetch_add(n, Ordering::Relaxed) + n <= PIXELS_MAX || { PIXELS.fetch_sub(n, Ordering::Relaxed); false } }
/// Puntos de color, ya multiplicados por su alfa. Lo que ocupan se cuenta junto a las fotos de la página.
pub struct Pic { pub w: usize, pub h: usize, pub px: Vec<u32> }
impl Pic { pub fn new(w: usize, h: usize, make: impl FnOnce() -> Vec<u32>) -> Option<Pic> { (w * h > 0 && w * h <= AREA && room(w * h * 4)).then(|| Pic { w, h, px: make() }) } pub fn view(&self) -> View<'_> { View { w: self.w, h: self.h, px: &self.px } } }
impl Drop for Pic { fn drop(&mut self) { PIXELS.fetch_sub(self.w * self.h * 4, Ordering::Relaxed); } }
/// Puntos de otro sitio, para copiarlos: una foto, un vídeo u otro lienzo.
#[derive(Clone, Copy)] pub struct View<'a> { pub w: usize, pub h: usize, pub px: &'a [u32] }
/// Lo que deja ver un recorte que no es un rectángulo.
struct Mask { r: Rect, a: Vec<u8> }
impl Drop for Mask { fn drop(&mut self) { PIXELS.fetch_sub(self.a.len(), Ordering::Relaxed); } }

// ---------- con qué se pinta ----------
#[derive(Clone, Copy)] pub enum Way { Line([f32; 4]), Ring([f32; 6]), Cone([f32; 3]) }
pub struct Grad { pub way: Way, stops: Vec<(f32, u32)>, lut: Option<Rc<Vec<u32>>> }
impl Grad {
    pub fn new(way: Way) -> Grad { Grad { way, stops: vec![], lut: None } }
    pub fn stop(&mut self, at: f32, c: u32) { if self.stops.len() > 4096 { return; } let i = self.stops.partition_point(|s| s.0 <= at); self.stops.insert(i, (at, c)); self.lut = None; }
    fn table(&mut self) -> Rc<Vec<u32>> {
        let l = &self.stops; self.lut.get_or_insert_with(|| { let mut i = 0; Rc::new((0..1024).map(|k| { let t = k as f32 / 1023.; let Some(z) = l.last() else { return 0 }; while i + 1 < l.len() && l[i + 1].0 <= t { i += 1; } let a = l[i]; let b = l.get(i + 1).unwrap_or(z); if t <= a.0 || b.0 <= a.0 { return wet(a.1, 1.); } let f = (t - a.0) / (b.0 - a.0); let g = |s: u32| { let (x, y) = ((a.1 >> s & 255) as f32, (b.1 >> s & 255) as f32); ((x + (y - x) * f + 0.5) as u32) << s }; wet(g(24) | g(16) | g(8) | g(0), 1.) }).collect()) }).clone()
    }
}
pub struct Tile { pub pic: Pic, /** 1: a lo ancho; 2: a lo alto */ pub rep: u8, pub m: Cell<M>, /** lleva algo de otro sitio */ pub dirty: bool }
#[derive(Clone)] pub enum Fill { Flat(u32), Grad(Rc<RefCell<Grad>>), Tile(Rc<Tile>) }
/// Un color sin multiplicar, con la opacidad `a`, ya multiplicado.
fn wet(c: u32, a: f32) -> u32 { let k = ((c >> 24) as f32 * a + 0.5) as u32; times(c | 0xFF00_0000, k) }
/// Con qué se pinta cada punto. `m`: de la pantalla al dibujo.
enum Ink<'a> { Flat(u32), Blend { lut: Rc<Vec<u32>>, m: M, way: Way, a: u32 }, Pic { v: View<'a>, m: M, /** de dónde a dónde se puede mirar */ r: Rect, rep: Option<u8>, /** 0: punto por punto; 1: el más cercano; 2: entre cuatro; más: la media de tantos por tantos */ how: u8, a: u32 } }
/// Cuánto hay que mirar al encoger o agrandar una foto con esa transformación (de la pantalla a la foto).
fn how(m: &M, smooth: bool) -> u8 { if m[0] == 1. && m[1] == 0. && m[2] == 0. && m[3] == 1. && m[4].fract() == 0. && m[5].fract() == 0. { return 0; } if !smooth { return 1; } let k = m[0].hypot(m[1]).max(m[2].hypot(m[3])); if k <= 2. { 2 } else { k.ceil().min(16.) as u8 + 1 } }
impl Fill {
    fn ink(&self, m: &M, alpha: f32, smooth: bool) -> Ink<'_> {
        let a = (alpha * 255. + 0.5) as u32;
        match self {
            Fill::Flat(c) => Ink::Flat(wet(*c, alpha)),
            Fill::Grad(g) => { let mut g = g.borrow_mut(); let none = match g.way { Way::Line([a, b, c, d]) => a == c && b == d, Way::Ring([a, b, r, c, d, s]) => a == c && b == d && r == s, _ => false } || g.stops.is_empty(); match undo(m) { Some(m) if !none => Ink::Blend { lut: g.table(), m, way: g.way, a }, _ => Ink::Flat(0) } }
            Fill::Tile(t) => match undo(&mul(m, &t.m.get())) { Some(m) => { let v = t.pic.view(); let h = how(&m, smooth); Ink::Pic { v, m, r: [0, 0, v.w as i32, v.h as i32], rep: Some(t.rep), how: h.max(1), a } } None => Ink::Flat(0) },
        }
    }
}
impl Fill { /** El color de cada punto de una fila. */ pub(crate) fn row(&self, m: &M, y: usize, o: &mut [u32]) { self.ink(m, 1., true).span(0, y, o) } }
impl Ink<'_> {
    /// Los de una fila, de seguido. Una foto sin girar no necesita hacer todas las cuentas en cada punto.
    fn span(&self, x: usize, y: usize, o: &mut [u32]) {
        let fy = y as f32 + 0.5; let fx = |i: usize| (x + i) as f32 + 0.5;
        match self {
            Ink::Flat(c) => o.fill(*c),
            Ink::Pic { v, m, r, how: k @ 0..=2, rep: None, a } if m[1] == 0. && m[2] == 0. => {
                let line = |y: i32| &v.px[y.clamp(r[1], r[3] - 1) as usize * v.w..][..v.w]; let (l, h) = (r[0], r[2] - 1); let sy = fy * m[3] + m[5];
                if *k < 2 { let s = line(sy.floor() as i32); for (i, o) in o.iter_mut().enumerate() { *o = s[down(fx(i) * m[0] + m[4]).clamp(l, h) as usize]; } }
                else { let v = sy - 0.5; let j = v.floor(); let g = ((v - j) * 256.) as u32; let (p, q) = (line(j as i32), line(j as i32 + 1)); for (i, o) in o.iter_mut().enumerate() { let u = fx(i) * m[0] + m[4] - 0.5; let k = down(u); let f = ((u - k as f32) * 256.) as u32; let (a, b) = (k.clamp(l, h) as usize, (k + 1).clamp(l, h) as usize); *o = between(between(p[a], p[b], f), between(q[a], q[b], f), g); } }
                if *a != 255 { for o in o { *o = times(*o, *a); } }
            }
            _ => for (i, o) in o.iter_mut().enumerate() { *o = self.at(fx(i), fy); },
        }
    }
    /// El color de un punto de la pantalla.
    #[inline] fn at(&self, x: f32, y: f32) -> u32 {
        match self {
            Ink::Flat(c) => *c,
            Ink::Blend { lut, m, way, a } => {
                let (x, y) = to(m, (x, y)); let t = match *way {
                    Way::Line([x0, y0, x1, y1]) => { let (dx, dy) = (x1 - x0, y1 - y0); ((x - x0) * dx + (y - y0) * dy) / (dx * dx + dy * dy) }
                    Way::Cone([from, cx, cy]) => (((y - cy).atan2(x - cx) - from) / TAU as f32).rem_euclid(1.),
                    Way::Ring([x0, y0, r0, x1, y1, r1]) => { let (cx, cy, dr) = (x1 - x0, y1 - y0, r1 - r0); let (px, py) = (x - x0, y - y0); let (a, b, c) = (cx * cx + cy * cy - dr * dr, px * cx + py * cy + r0 * dr, px * px + py * py - r0 * r0); let ok = |t: f32| r0 + t * dr >= 0.; if a.abs() < 1e-6 { let t = c / (2. * b); if !t.is_finite() || !ok(t) { return 0; } t } else { let q = b * b - a * c; if q < 0. { return 0; } let q = q.sqrt(); let (u, v) = ((b + q) / a, (b - q) / a); let (u, v) = (u.max(v), u.min(v)); if ok(u) { u } else if ok(v) { v } else { return 0; } } }
                };
                let c = lut[(t.clamp(0., 1.) * 1023. + 0.5) as usize]; if *a == 255 { c } else { times(c, *a) }
            }
            Ink::Pic { v, m, r, rep, how, a } => {
                let get = |x: i32, y: i32| -> u32 { let (x, y) = match rep { None => (x.clamp(r[0], r[2] - 1), y.clamp(r[1], r[3] - 1)), Some(k) => { let x = if k & 1 != 0 { x.rem_euclid(r[2]) } else { x }; let y = if k & 2 != 0 { y.rem_euclid(r[3]) } else { y }; if x < 0 || y < 0 || x >= r[2] || y >= r[3] { return 0; } (x, y) } }; v.px[y as usize * v.w + x as usize] };
                let c = match *how {
                    0 | 1 => { let p = to(m, (x, y)); get(down(p.0), down(p.1)) }
                    2 => { let p = to(m, (x, y)); let (u, w) = (p.0 - 0.5, p.1 - 0.5); let (i, j) = (down(u), down(w)); let (f, g) = (((u - i as f32) * 256.) as u32, ((w - j as f32) * 256.) as u32); between(between(get(i, j), get(i + 1, j), f), between(get(i, j + 1), get(i + 1, j + 1), f), g) }
                    n => { let n = n as i32 - 1; let s = 1. / n as f32; let mut o = [0u32; 4]; for j in 0..n { for i in 0..n { let p = to(m, (x - 0.5 + (i as f32 + 0.5) * s, y - 0.5 + (j as f32 + 0.5) * s)); let c = get(down(p.0), down(p.1)); for (k, o) in o.iter_mut().enumerate() { *o += c >> (k * 8) & 255; } } } let q = (n * n) as u32; (0..4).fold(0, |c, k| c | (o[k] + q / 2) / q << (k * 8)) }
                };
                if *a == 255 { c } else { times(c, *a) }
            }
        }
    }
}

/// El entero de debajo. `floor` es una llamada en los procesadores de base; esto, tres instrucciones.
#[inline] fn down(v: f32) -> i32 { let i = v as i32; i - (i as f32 > v) as i32 }
/// Entre dos colores, a `f` partes de 256.
#[inline] 
fn between(a: u32, b: u32, f: u32) -> u32 { let h = |s: u32| ((a >> s & 0xFF_00FF) * (256 - f) + (b >> s & 0xFF_00FF) * f) >> 8 & 0xFF_00FF; h(0) | h(8) << 8 }

// ---------- cómo se mezcla ----------
pub const OPS: [&str; 26] = ["source-over", "source-in", "source-out", "source-atop", "destination-over", "destination-in", "destination-out", "destination-atop", "lighter", "copy", "xor", "multiply", "screen", "overlay", "darken", "lighten", "color-dodge", "color-burn", "hard-light", "soft-light", "difference", "exclusion", "hue", "saturation", "color", "luminosity"];
/// Las que también cambian lo que queda fuera de la forma.
fn wide(op: u8) -> bool { matches!(op, 1 | 2 | 5 | 7 | 9) }
/// Pone `s` sobre `d`, los dos ya multiplicados por su alfa.
pub(crate) fn blend(op: u8, d: u32, s: u32) -> u32 {
    let (sa, da) = (s >> 24, d >> 24);
    match op {
        0 => s + times(d, 255 - sa), 1 => times(s, da), 2 => times(s, 255 - da), 3 => times(s, da) + times(d, 255 - sa), 4 => d + times(s, 255 - da), 5 => times(d, sa), 6 => times(d, 255 - sa), 7 => times(d, sa) + times(s, 255 - da),
        8 => (0..4).fold(0, |c, k| c | ((d >> (k * 8) & 255) + (s >> (k * 8) & 255)).min(255) << (k * 8)), 9 => s, 10 => times(s, 255 - da) + times(d, 255 - sa),
        _ => {
            if sa == 0 { return d; } if da == 0 { return s; } let (a, b) = (sa as f32 / 255., da as f32 / 255.); let un = |c: u32, a: f32| -> [f32; 3] { [16, 8, 0].map(|k| ((c >> k & 255) as f32 / 255. / a).min(1.)) }; let (cs, cb) = (un(s, a), un(d, b));
            let hard = |b: f32, s: f32| if s <= 0.5 { 2. * b * s } else { let t = 2. * s - 1.; b + t - b * t }; let one = |b: f32, s: f32| match op {
                11 => b * s, 12 => b + s - b * s, 13 => hard(s, b), 14 => b.min(s), 15 => b.max(s), 16 => if b == 0. { 0. } else if s >= 1. { 1. } else { (b / (1. - s)).min(1.) }, 17 => if b >= 1. { 1. } else if s <= 0. { 0. } else { 1. - ((1. - b) / s).min(1.) }, 18 => hard(b, s),
                19 => if s <= 0.5 { b - (1. - 2. * s) * b * (1. - b) } else { b + (2. * s - 1.) * (if b <= 0.25 { ((16. * b - 12.) * b + 4.) * b } else { b.sqrt() } - b) }, 20 => (b - s).abs(), _ => b + s - 2. * b * s };
            let lum = |c: [f32; 3]| 0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]; let span = |c: [f32; 3]| c[0].max(c[1]).max(c[2]) - c[0].min(c[1]).min(c[2]);
            let set = |c: [f32; 3], l: f32| { let c = c.map(|v| v + l - lum(c)); let (l, n, x) = (lum(c), c[0].min(c[1]).min(c[2]), c[0].max(c[1]).max(c[2])); let c = if n < 0. { c.map(|v| l + (v - l) * l / (l - n)) } else { c }; if x > 1. { c.map(|v| l + (v - l) * (1. - l) / (x - l)) } else { c } };
            let sat = |c: [f32; 3], s: f32| { let (n, w) = (c[0].min(c[1]).min(c[2]), span(c)); if w > 0. { c.map(|v| (v - n) * s / w) } else { [0.; 3] } };
            let m = match op { 22 => set(sat(cs, span(cb)), lum(cb)), 23 => set(sat(cb, span(cs)), lum(cb)), 24 => set(cs, lum(cb)), 25 => set(cb, lum(cs)), _ => std::array::from_fn(|i| one(cb[i], cs[i])) };
            let f = |i: usize| ((cs[i] * a * (1. - b) + cb[i] * b * (1. - a) + a * b * m[i]).clamp(0., 1.) * 255. + 0.5) as u32; (((a + b - a * b) * 255. + 0.5) as u32) << 24 | f(0) << 16 | f(1) << 8 | f(2)
        }
    }
}

// ---------- formas ----------
/// Lo que se va a tapar, en puntos de pantalla.
enum Form { Box([f32; 4]), Poly(Vec<Vec<P>>, /** pares e impares */ bool), /** trozos de un trazo: tapan todos a la vez */ Line(Vec<Vec<P>>), /** letras ya dibujadas */ Marks([i32; 2], usize, Vec<u8>) }
impl Form {
    fn bounds(&self) -> [f32; 4] { match self { Form::Box(b) => *b, Form::Marks([x, y], w, a) => [*x as f32, *y as f32, (*x + *w as i32) as f32, (*y + (a.len() / w) as i32) as f32], Form::Poly(v, _) | Form::Line(v) => v.iter().flatten().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, p| [a[0].min(p.0), a[1].min(p.1), a[2].max(p.0), a[3].max(p.1)]) } }
    /// Recorre lo que tapa dentro de un recuadro de `w` por `h` que empieza en `o`: fila, columna, cuántos puntos y cuánto cubre cada uno (nada: del todo).
    fn rows(&self, o: [i32; 2], w: usize, h: usize, f: &mut dyn FnMut(usize, usize, usize, Option<&[u8]>)) {
        match self {
            Form::Box(b) => {
                let (x0, y0, x1, y1) = ((b[0] - o[0] as f32).clamp(0., w as f32), (b[1] - o[1] as f32).clamp(0., h as f32), (b[2] - o[0] as f32).clamp(0., w as f32), (b[3] - o[1] as f32).clamp(0., h as f32)); if !(x1 > x0 && y1 > y0) { return; } let near = |v: f32| (v - v.round()).abs() < 1e-3;
                if [x0, y0, x1, y1].into_iter().all(near) { let (l, r) = (x0.round() as usize, x1.round() as usize); if r > l { for y in y0.round() as usize..y1.round() as usize { f(y, l, r - l, None); } } return; }
                let part = |i: usize, a: f32, b: f32| ((i as f32 + 1.).min(b) - (i as f32).max(a)).clamp(0., 1.); let (l, r) = (x0 as usize, (x1.ceil() as usize).min(w)); let cols: Vec<f32> = (l..r).map(|i| part(i, x0, x1) * 255.).collect(); let mut row = vec![0u8; r - l]; let mut last = -1.;
                for y in y0 as usize..(y1.ceil() as usize).min(h) { let k = part(y, y0, y1); if k != last { last = k; for (o, c) in row.iter_mut().zip(&cols) { *o = (c * k + 0.5) as u8; } } f(y, l, r - l, Some(&row)); }
            }
            Form::Poly(v, even) => cover(v.iter().map(|p| &p[..]), Some(&[1., 0., 0., 1., -o[0] as f32, -o[1] as f32]), *even, w, h, |y, x, c| f(y, x, c.len(), Some(c))),
            Form::Line(v) => { let moved: Vec<Vec<P>>; let v = if o == [0, 0] { v } else { moved = v.iter().map(|p| p.iter().map(|q| (q.0 - o[0] as f32, q.1 - o[1] as f32)).collect()).collect(); &moved }; cover(v.iter().map(|p| &p[..]), None, false, w, h, |y, x, c| f(y, x, c.len(), Some(c))) }
            Form::Marks([x, y], n, a) => for (j, l) in a.chunks_exact(*n).enumerate() { let y = y + j as i32 - o[1]; let x = x - o[0]; if y < 0 || y as usize >= h { continue; } let s = (-x).clamp(0, *n as i32) as usize; let e = (w as i32 - x).clamp(0, *n as i32) as usize; if e > s { f(y as usize, (x + s as i32) as usize, e - s, Some(&l[s..e])); } },
        }
    }
}
/// Emborrona: tres medias seguidas se parecen a una campana.
pub(crate) fn blur(a: &mut [u8], w: usize, h: usize, sigma: f32) {
    let d = (sigma * 1.88 + 0.5) as usize; if d < 2 { return; } let mut line = vec![0u8; w.max(h)];
    for r in [d / 2, d / 2, (d - 1) / 2] {
        if r == 0 { continue; } let k = 2 * r + 1; let mut go = |at: usize, step: usize, n: usize| { for i in 0..n { line[i] = a[at + i * step]; } let mut s: usize = line[..r.min(n)].iter().map(|&v| v as usize).sum(); for i in 0..n { if i + r < n { s += line[i + r] as usize; } if i > r { s -= line[i - r - 1] as usize; } a[at + i * step] = ((s + k / 2) / k) as u8; } };
        for y in 0..h { go(y * w, 1, w); } for x in 0..w { go(x, w, h); }
    }
}

// ---------- el lienzo ----------
#[derive(Clone)] pub struct Letter { pub fam: u16, pub px: f32, pub weight: u16, pub italic: bool, /** la lista de familias, como se escribió */ pub name: Rc<str> }
#[derive(Clone)] pub struct Clip { r: Rect, mask: Option<Rc<Mask>> }
/// Todo lo que guardan `save` y `restore`.
#[derive(Clone)] pub struct Look { pub m: M, pub fill: Fill, pub line: Fill, pub alpha: f32, pub op: u8, pub wide: f32, pub cap: u8, pub join: u8, pub limit: f32, pub dash: Rc<[f32]>, pub off: f32, pub shade: u32, pub blur: f32, pub sx: f32, pub sy: f32, pub font: Letter, pub align: u8, pub base: u8, pub rtl: u8, pub smooth: bool, pub fine: u8, pub space: f32, clip: Clip }
pub struct Board { /** qué es, si es un mapa de imagen: 0 no lo es, 1 con la opacidad ya multiplicada, 2 guardado sin multiplicar, 3 guardado multiplicado pero se quiere sin ella */ pub flat: u8, pub w: usize, pub h: usize, pic: Option<Pic>, /** ya tiene quien dibuje en él */ pub live: bool, /** sin transparencia */ pub solid: bool, /** lleva algo de otro sitio: no se puede leer */ pub tainted: bool, pub s: Look, stack: Vec<Look>, pub path: Path, /** entre qué filas ha cambiado desde que se pintó */ pub rows: Option<[usize; 2]>, /** quien dibuja en 3D en él */ pub gl: Option<Rc<RefCell<crate::gl::Gl>>> }
pub fn road(tol: f32) -> Path { Path::new(tol) }
fn fresh(w: usize, h: usize) -> Look { Look { m: UNIT, fill: Fill::Flat(0xFF00_0000), line: Fill::Flat(0xFF00_0000), alpha: 1., op: 0, wide: 1., cap: 0, join: 0, limit: 10., dash: [].into(), off: 0., shade: 0, blur: 0., sx: 0., sy: 0., font: Letter { fam: paint::font_family(b"sans-serif"), px: 10., weight: 400, italic: false, name: "sans-serif".into() }, align: 0, base: 0, rtl: 0, smooth: true, fine: 0, space: 0., clip: Clip { r: [0, 0, w as i32, h as i32], mask: None } } }
const TOL: f32 = 0.08;
/// Los puntos de un trayecto, transformados.
pub fn moved(p: &Path, m: &M) -> Path { let mut o = Path::new(TOL); o.n = p.n; o.tips = p.tips.iter().map(|&q| to(m, q)).collect(); o.v = p.v.iter().map(|(v, c)| (v.iter().map(|&q| to(m, q)).collect(), *c)).collect(); o }
/// Mueve la pluma; dos movimientos seguidos son uno.
pub fn hop(p: &mut Path, m: &M, q: P) { let q = to(m, q); match p.v.last_mut() { Some((v, false)) if v.len() == 1 => v[0] = q, _ => p.start(q) } }
pub fn line(p: &mut Path, m: &M, q: P) { let q = to(m, q); if p.v.is_empty() { p.start(q); } else { p.line(q); } }
/// Un arco de elipse, unido con una raya a lo que hubiera.
#[allow(clippy::too_many_arguments)]
pub fn arc(p: &mut Path, m: &M, c: P, rx: f32, ry: f32, turn: f32, a0: f64, a1: f64, back: bool) {
    let d = a1 - a0; let d = if !back && d >= TAU { TAU } else if back && d <= -TAU { -TAU } else if !back && d < 0. { TAU - (-d) % TAU } else if back && d > 0. { d % TAU - TAU } else { d }; let (s, k) = turn.sin_cos();
    let at = |a: f64| { let (y, x) = a.sin_cos(); let (x, y) = (x as f32 * rx, y as f32 * ry); (c.0 + x * k - y * s, c.1 + x * s + y * k) }; line(p, m, at(a0)); if d == 0. { return; }
    let r = rx.max(ry) * m[0].hypot(m[1]).max(m[2].hypot(m[3])); let n = (d.abs() as f32 / (2. * (1. - (p.tol / r.max(p.tol)).min(0.3)).acos())).ceil().clamp(1., 500.) as i32; for i in 1..=n { line(p, m, at(if i == n { if d.abs() == TAU { a0 } else { a0 + d } } else { a0 + d * i as f64 / n as f64 })); }
}
pub fn arc_to(p: &mut Path, m: &M, a: P, b: P, r: f32) {
    if p.v.is_empty() { hop(p, m, a); } let Some(u) = undo(m) else { return }; let o = to(&u, p.at()); let (x0, y0, x1, y1) = (o.0 - a.0, o.1 - a.1, b.0 - a.0, b.1 - a.1); let (l0, l1) = (x0.hypot(y0), x1.hypot(y1)); let cross = x0 * y1 - y0 * x1; if l0 < 1e-6 || l1 < 1e-6 || r == 0. || cross.abs() < 1e-6 * l0 * l1 { line(p, m, a); return; }
    let cos = ((x0 * x1 + y0 * y1) / (l0 * l1)).clamp(-1., 1.); let half = cos.acos() / 2.; let t = r / half.tan(); let (p0, p1) = ((a.0 + x0 / l0 * t, a.1 + y0 / l0 * t), (a.0 + x1 / l1 * t, a.1 + y1 / l1 * t)); let k = r / half.sin(); let (mx, my) = (x0 / l0 + x1 / l1, y0 / l0 + y1 / l1); let l = mx.hypot(my).max(1e-9); let c = (a.0 + mx / l * k, a.1 + my / l * k);
    let g = |q: P| ((q.1 - c.1) as f64).atan2((q.0 - c.0) as f64); arc(p, m, c, r, r, 0., g(p0), g(p1), cross > 0.);
}
pub fn rect(p: &mut Path, m: &M, x: f32, y: f32, w: f32, h: f32) { p.start(to(m, (x, y))); for q in [(x + w, y), (x + w, y + h), (x, y + h)] { p.line(to(m, q)); } p.close(); }
/// Un rectángulo con las esquinas redondas: arriba a la izquierda, arriba a la derecha, abajo a la derecha y abajo a la izquierda.
pub fn round_rect(p: &mut Path, m: &M, [mut x, mut y, mut w, mut h]: [f32; 4], mut r: [f32; 4]) {
    if w < 0. { x += w; w = -w; r = [r[1], r[0], r[3], r[2]]; } if h < 0. { y += h; h = -h; r = [r[3], r[2], r[1], r[0]]; } let k = [(r[0] + r[1], w), (r[1] + r[2], h), (r[2] + r[3], w), (r[3] + r[0], h)].iter().fold(1f32, |k, &(s, l)| if s > l { k.min(l / s) } else { k }); let r = r.map(|v| v * k); let q = TAU / 4.;
    p.start(to(m, (x + r[0], y))); for (i, c) in [(x + w - r[1], y + r[1]), (x + w - r[2], y + h - r[2]), (x + r[3], y + h - r[3]), (x + r[0], y + r[0])].into_iter().enumerate() { let r = r[(i + 1) & 3]; let a = q * (i as f64 - 1.); arc(p, m, c, r, r, 0., a, a + q, false); } p.close(); hop(p, m, (x, y));
}
/// ¿Está el punto dentro? Lo que dicen las vueltas que da el contorno a su alrededor.
pub fn inside<'a>(v: impl Iterator<Item = &'a [P]>, q: P, even: bool) -> bool { let mut t = 0; for p in v { let Some(mut a) = p.last() else { continue }; for b in p { if (a.1 <= q.1) != (b.1 <= q.1) && a.0 + (q.1 - a.1) * (b.0 - a.0) / (b.1 - a.1) > q.0 { t += if b.1 > a.1 { 1 } else { -1 }; } a = b; } } if even { t & 1 != 0 } else { t != 0 } }
/// Los que por sí solos o con su marca se ven en color.
fn vivid(s: &str) -> bool { !s.is_ascii() && s.chars().any(paint::emoji) || s.contains('\u{FE0F}') }

impl Board {
    pub fn new(w: usize, h: usize) -> Board { Board { flat: 0, w, h, pic: None, live: false, solid: false, tainted: false, s: fresh(w, h), stack: vec![], path: Path::new(TOL), rows: Some([0, h]), gl: None } }
    /// Otro tamaño, o el mismo: se queda en blanco y como recién hecho.
    pub fn reset(&mut self, w: usize, h: usize) { if (self.w, self.h) == (w, h) && self.gl.is_some() { return; } let (live, solid, gl) = (self.live, self.solid, self.gl.take()); *self = Board { live, solid, gl, ..Board::new(w, h) }; if let Some(g) = &self.gl { g.borrow_mut().resize(w, h); } }
    /// Trae lo que se haya dibujado en 3D.
    pub fn sync(&mut self) { let Some(g) = self.gl.clone() else { return }; let mut g = g.borrow_mut(); if !g.fresh || (g.w, g.h) != (self.w, self.h) { return; } if let Some(p) = self.wake() { g.show(&mut p.px); } }
    /// Va a salir en pantalla: se trae y, si la página no pidió conservarlo, el dibujo 3D empieza en limpio.
    pub fn present(&mut self) { if self.gl.as_ref().is_some_and(|g| g.borrow().fresh) { self.sync(); self.rows = Some([0, self.h]); if let Some(g) = &self.gl { g.borrow_mut().shown(false); } } }
    /// La tarjeta se ha ido, y se ha notado al enseñar lo dibujado y no en una orden de la página: lo dice una vez.
    pub fn gone(&self) -> bool { self.gl.as_ref().is_some_and(|g| { let mut g = g.borrow_mut(); g.lost && !std::mem::replace(&mut g.said, true) }) }
    pub fn save(&mut self) { if self.stack.len() < 10_000 { self.stack.push(self.s.clone()); } }
    pub fn restore(&mut self) { if let Some(s) = self.stack.pop() { self.s = s; } }
    /// Sus píxeles; hasta que no se dibuja no ocupan nada.
    fn wake(&mut self) -> Option<&mut Pic> { if self.pic.is_none() { let n = self.w * self.h; let c = if self.solid { 0xFF00_0000 } else { 0 }; self.pic = Pic::new(self.w, self.h, || vec![c; n]); } self.pic.as_mut() }
    pub fn pic(&self) -> Option<&Pic> { self.pic.as_ref() }
    /// Se lleva los píxeles y lo deja en blanco.
    pub fn take(&mut self) -> Option<Pic> { self.wake()?; self.rows = Some([0, self.h]); if let Some(g) = &self.gl { g.borrow_mut().shown(true); } self.pic.take() }
    pub fn give(&mut self, p: Pic) { (self.w, self.h) = (p.w, p.h); self.s.clip.r = [0, 0, p.w as i32, p.h as i32]; self.pic = Some(p); self.rows = Some([0, self.h]); }

    /// Una fila de puntos, ya dentro del lienzo. `cov`: cuánto tapa cada uno.
    fn row(&mut self, y: usize, mut x: usize, mut n: usize, mut cov: Option<&[u8]>, ink: &Ink) {
        let k = self.s.clip.r; if (y as i32) < k[1] || y as i32 >= k[3] { return; } let cut = (k[0] as usize).saturating_sub(x); if cut >= n { return; } x += cut; n -= cut; cov = cov.map(|c| &c[cut..]); n = n.min((k[2] as usize).saturating_sub(x)); if n == 0 { return; }
        let (Some(p), op, solid) = (self.pic.as_mut(), self.s.op, self.solid as u32 * 0xFF00_0000) else { return }; let d = &mut p.px[y * p.w + x..][..n]; self.rows = Some(self.rows.map_or([y, y + 1], |r| [r[0].min(y), r[1].max(y + 1)]));
        let mask = self.s.clip.mask.as_ref().map(|m| { let w = (m.r[2] - m.r[0]) as usize; &m.a[(y - m.r[1] as usize) * w + x - m.r[0] as usize..][..n] });
        if op == 0 && cov.is_none() && mask.is_none() { match ink {
            Ink::Flat(c) => { if c >> 24 == 255 { d.fill(*c); } else if *c != 0 { for d in d { *d = *c + times(*d, 255 - (c >> 24)); } } return; }
            Ink::Pic { v, m, r, how: 0, rep: None, a: 255 } => { let (i, j) = (x as i32 + m[4] as i32, y as i32 + m[5] as i32); if i >= r[0] && j >= r[1] && i + n as i32 <= r[2] && j < r[3] { for (d, &s) in d.iter_mut().zip(&v.px[j as usize * v.w + i as usize..]) { if s >> 24 == 255 { *d = s; } else if s != 0 { *d = s + times(*d, 255 - (s >> 24)); } } return; } }
            _ => {}
        } }
        let mut dye = [0u32; 256];   // a trozos: primero el tinte, luego lo que tapa y al final la mezcla
        for (i, d) in d.chunks_mut(256).enumerate() {
            let (at, dye) = (i * 256, &mut dye[..d.len()]); ink.span(x + at, y, dye); for m in [cov, mask].into_iter().flatten() { for (s, &a) in dye.iter_mut().zip(&m[at..]) { if a < 255 { *s = times(*s, a as u32); } } }
            if op == 0 { for (d, &s) in d.iter_mut().zip(&*dye) { if s >> 24 == 255 { *d = s; } else if s != 0 { *d = s + times(*d, 255 - (s >> 24)) | solid; } } } else { for (i, (d, &s)) in d.iter_mut().zip(&*dye).enumerate() { if cov.is_none_or(|c| c[at + i] > 0) && mask.is_none_or(|m| m[at + i] > 0) { *d = blend(op, *d, s) | solid; } } }
        }
    }
    fn lay(&mut self, form: &Form, ink: &Ink) {
        let k = self.s.clip.r; if k[2] <= k[0] || k[3] <= k[1] || self.wake().is_none() { return; } let far = wide(self.s.op);
        if self.s.shade >> 24 != 0 && !far && (self.s.blur > 0. || self.s.sx != 0. || self.s.sy != 0.) { self.shadow(form, ink); }
        if !far { form.rows([0, 0], k[2] as usize, k[3] as usize, &mut |y, x, n, c| self.row(y, x, n, c, ink)); return; }
        let (w, h) = ((k[2] - k[0]) as usize, (k[3] - k[1]) as usize); let mut l = vec![0u32; w * h]; form.rows([k[0], k[1]], w, h, &mut |y, x, n, c| for i in 0..n { let s = ink.at((k[0] as usize + x + i) as f32 + 0.5, (k[1] as usize + y) as f32 + 0.5); l[y * w + x + i] = c.map_or(s, |c| times(s, c[i] as u32)); });
        let (op, solid, mask) = (self.s.op, self.solid as u32 * 0xFF00_0000, self.s.clip.mask.clone()); let Some(p) = &mut self.pic else { return }; self.rows = Some(self.rows.map_or([k[1] as usize, k[3] as usize], |r| [r[0].min(k[1] as usize), r[1].max(k[3] as usize)]));
        for y in 0..h { let at = (y + k[1] as usize) * p.w + k[0] as usize; for x in 0..w { let d = &mut p.px[at + x]; let r = blend(op, *d, l[y * w + x]) | solid; let a = mask.as_ref().map_or(255, |m| m.a[y * w + x] as u32); *d = if a == 255 { r } else { times(r, a) + times(*d, 255 - a) }; } }
    }
    /// La sombra: la forma, corrida, emborronada y de un solo color.
    fn shadow(&mut self, form: &Form, ink: &Ink) {
        let (k, sigma) = (self.s.clip.r, (self.s.blur / 2.).min(200.)); let (sx, sy) = (round(self.s.sx.clamp(-1e6, 1e6)), round(self.s.sy.clamp(-1e6, 1e6))); let e = (sigma * 3.).ceil() as i32 + 1; let b = form.bounds(); let q = |v: f32| v.clamp(-1e7, 1e7) as i32;
        let r = [(k[0] - sx - e).max(q(b[0].floor()) - e), (k[1] - sy - e).max(q(b[1].floor()) - e), (k[2] - sx + e).min(q(b[2].ceil()) + e), (k[3] - sy + e).min(q(b[3].ceil()) + e)]; if r[2] <= r[0] || r[3] <= r[1] { return; } let (w, h) = ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize); if w * h > AREA * 2 { return; }
        let mut a = vec![0u8; w * h]; form.rows([r[0], r[1]], w, h, &mut |y, x, n, c| for i in 0..n { let s = if let Ink::Flat(c) = ink { *c } else { ink.at((r[0] + (x + i) as i32) as f32 + 0.5, (r[1] + y as i32) as f32 + 0.5) } >> 24; a[y * w + x + i] = c.map_or(s, |c| s * c[i] as u32 / 255) as u8; }); blur(&mut a, w, h, sigma);
        let dye = Ink::Flat(wet(self.s.shade, 1.)); let x = r[0] + sx; let (s, e) = ((-x).clamp(0, w as i32) as usize, (self.w as i32 - x).clamp(0, w as i32) as usize); if e <= s { return; } for (y, l) in a.chunks_exact(w).enumerate() { let y = y as i32 + r[1] + sy; if y >= 0 { self.row(y as usize, (x + s as i32) as usize, e - s, Some(&l[s..e]), &dye); } }
    }
    fn dyed(&mut self, form: &Form, line: bool) { let f = if line { &self.s.line } else { &self.s.fill }.clone(); if let Fill::Tile(t) = &f { self.tainted |= t.dirty; } let ink = f.ink(&self.s.m, self.s.alpha, self.s.smooth); self.lay(form, &ink); }
    /// Rellena un trayecto que ya está en puntos de pantalla.
    pub fn fill(&mut self, p: &Path, even: bool) { let v = p.v.iter().map(|v| v.0.clone()).filter(|v| v.len() > 2).collect(); self.dyed(&Form::Poly(v, even), false); }
    /// Los polígonos de su trazo.
    fn outline(&self, p: &Path) -> Vec<Vec<P>> {
        let (s, m) = (&self.s, &self.s.m); let k = det(m).abs().sqrt(); if !(k > 1e-6) { return vec![]; } let even = (m[0].hypot(m[1]) - m[2].hypot(m[3])).abs() < k * 1e-3 && (m[0] * m[2] + m[1] * m[3]).abs() < k * k * 1e-3; let (u, k) = if even { (UNIT, k) } else { (undo(m).unwrap_or(UNIT), 1.) };
        let mut q = Path::new(TOL / if even { 1. } else { det(m).abs().sqrt() }); q.v = p.v.iter().filter(|v| v.1 || v.0.len() > 1).map(|(v, c)| (v.iter().map(|&p| to(&u, p)).collect(), *c)).collect(); q.n = p.n; q.tips = p.tips.iter().map(|&p| to(&u, p)).collect(); let dash: Vec<f32> = s.dash.iter().map(|d| d * k).collect(); if dash.iter().sum::<f32>() > q.tol { q = q.dash(&dash, s.off * k); }
        let many = q.n > 20_000; let mut o = vec![]; q.stroke(s.wide * k, if many { 0 } else { s.cap }, if many { 2 } else { s.join }, s.limit, &mut o); if !even { for v in &mut o { for q in v { *q = to(m, *q); } } } o
    }
    pub fn stroke(&mut self, p: &Path) { let v = self.outline(p); self.dyed(&Form::Line(v), true); }
    pub fn on_stroke(&self, p: &Path, q: P) -> bool { self.outline(p).iter().any(|v| inside(std::iter::once(&v[..]), q, false)) }
    /// Desde ahora solo se dibuja dentro.
    pub fn clip(&mut self, p: &Path, even: bool) {
        let b = p.bounds(); let k = self.s.clip.r; let q = |v: f32| v.clamp(-1e6, 1e6); let flat = p.v.len() == 1 && { let v = &p.v[0].0; let n = v.len(); (n == 4 || n == 5 && v[0] == v[4]) && (0..4).all(|i| { let (a, b) = (v[i], v[(i + 1) & 3]); if (i & 1 == 0) == (v[0].1 == v[1].1) { a.1 == b.1 } else { a.0 == b.0 } }) };   // un rectángulo derecho no necesita máscara
        let r = if p.v.is_empty() { [0; 4] } else if flat { [round(q(b[0])), round(q(b[1])), round(q(b[0] + b[2])), round(q(b[1] + b[3]))] } else { [q(b[0]).floor() as i32, q(b[1]).floor() as i32, q(b[0] + b[2]).ceil() as i32, q(b[1] + b[3]).ceil() as i32] }; let r = [r[0].max(k[0]), r[1].max(k[1]), r[2].min(k[2]), r[3].min(k[3])]; if r[2] <= r[0] || r[3] <= r[1] { self.s.clip = Clip { r: [0; 4], mask: None }; return; }
        if flat && self.s.clip.mask.is_none() { self.s.clip.r = r; return; } let (w, h) = ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize); if !room(w * h) { self.s.clip = Clip { r: [0; 4], mask: None }; return; }
        let mut a = vec![if flat { 255 } else { 0u8 }; w * h]; if !flat { cover(p.v.iter().map(|v| &v.0[..]), Some(&[1., 0., 0., 1., -r[0] as f32, -r[1] as f32]), even, w, h, |y, x, c| a[y * w + x..][..c.len()].copy_from_slice(c)); }
        if let Some(m) = &self.s.clip.mask { let mw = (m.r[2] - m.r[0]) as usize; for y in 0..h { let o = &m.a[(y + (r[1] - m.r[1]) as usize) * mw + (r[0] - m.r[0]) as usize..][..w]; for (a, b) in a[y * w..][..w].iter_mut().zip(o) { *a = (*a as u32 * *b as u32 / 255) as u8; } } } self.s.clip = Clip { r, mask: Some(Rc::new(Mask { r, a })) };
    }
    /// Entre qué filas y columnas se puede dibujar.
    pub fn frame(&self) -> Rect { self.s.clip.r }
    /// El recorte de ahora, para volver a él.
    pub fn hold(&self) -> Clip { self.s.clip.clone() }
    pub fn trim(&mut self, c: Clip) { self.s.clip = c; }
    /// Añade al recorte una máscara del tamaño del lienzo: cuánto deja ver de cada punto.
    pub fn soften(&mut self, soft: &[u8]) {
        let r = self.s.clip.r; if r[2] <= r[0] || r[3] <= r[1] { return; } let (w, h) = ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize); if soft.len() < self.w * self.h || !room(w * h) { self.s.clip = Clip { r: [0; 4], mask: None }; return; }
        let mut a = Vec::with_capacity(w * h); for y in 0..h { a.extend_from_slice(&soft[(y + r[1] as usize) * self.w + r[0] as usize..][..w]); } if let Some(m) = &self.s.clip.mask { for (a, &b) in a.iter_mut().zip(&m.a) { *a = (*a as u32 * b as u32 / 255) as u8; } } self.s.clip.mask = Some(Rc::new(Mask { r, a }));
    }
    /// Un rectángulo del dibujo, en la pantalla.
    fn square(&self, m: &M, [x, y, w, h]: [f32; 4]) -> Form { let c = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)].map(|p| to(m, p)); if m[1] == 0. && m[2] == 0. || m[0] == 0. && m[3] == 0. { Form::Box([c[0].0.min(c[2].0), c[0].1.min(c[2].1), c[0].0.max(c[2].0), c[0].1.max(c[2].1)]) } else { Form::Poly(vec![c.into()], false) } }
    pub fn fill_rect(&mut self, r: [f32; 4]) { let f = self.square(&self.s.m, r); self.dyed(&f, false); }
    pub fn clear_rect(&mut self, r: [f32; 4]) {
        let k = self.s.clip.r; if self.pic.is_none() || k[2] <= k[0] || k[3] <= k[1] { return; } let f = self.square(&self.s.m, r); let c = self.solid as u32 * 0xFF00_0000;
        if let (Form::Box(b), None) = (&f, &self.s.clip.mask) { if b.iter().all(|v| (v - v.round()).abs() < 1e-3) { let q = |v: f32, a: i32, z: i32| (v.round() as i32).clamp(a, z) as usize; let (l, t, r, e) = (q(b[0], k[0], k[2]), q(b[1], k[1], k[3]), q(b[2], k[0], k[2]), q(b[3], k[1], k[3])); if r > l && e > t { let p = self.pic.as_mut().unwrap(); for y in t..e { p.px[y * p.w + l..y * p.w + r].fill(c); } self.rows = Some(self.rows.map_or([t, e], |o| [o[0].min(t), o[1].max(e)])); } return; } }
        let (op, shade) = (std::mem::replace(&mut self.s.op, 6), std::mem::replace(&mut self.s.shade, 0)); self.lay(&f, &Ink::Flat(0xFF00_0000)); (self.s.op, self.s.shade) = (op, shade);
    }
    pub fn stroke_rect(&mut self, [x, y, w, h]: [f32; 4]) { let mut p = Path::new(TOL); rect(&mut p, &self.s.m, x, y, w, h); self.stroke(&p); }
    /// Copia el trozo `[x, y, ancho, alto]` de otra imagen en otro del dibujo.
    pub fn picture(&mut self, v: View, src: [f32; 4], dst: [f32; 4]) {
        let flip = |r: [f32; 4]| -> [f32; 4] { [r[0].min(r[0] + r[2]), r[1].min(r[1] + r[3]), r[2].abs(), r[3].abs()] }; let ([sx, sy, sw, sh], [dx, dy, dw, dh]) = (flip(src), flip(dst)); if !(sw > 0. && sh > 0. && dw > 0. && dh > 0.) || v.w * v.h == 0 { return; } let (kx, ky) = (dw / sw, dh / sh);
        let (x0, y0, x1, y1) = (sx.max(0.), sy.max(0.), (sx + sw).min(v.w as f32), (sy + sh).min(v.h as f32)); if x1 <= x0 || y1 <= y0 { return; } let put = [kx, 0., 0., ky, dx - sx * kx, dy - sy * ky]; let m = mul(&self.s.m, &put); let Some(u) = undo(&m) else { return }; let form = self.square(&m, [x0, y0, x1 - x0, y1 - y0]);
        let ink = Ink::Pic { v, m: u, r: [x0.floor() as i32, y0.floor() as i32, x1.ceil() as i32, y1.ceil() as i32], rep: None, how: how(&u, self.s.smooth), a: (self.s.alpha * 255. + 0.5) as u32 }; self.lay(&form, &ink);
    }

    // ---------- letras ----------
    fn measure(&self, s: &str) -> f32 { const BIG: i32 = 64; let l = &self.s.font; font_at(l.fam, BIG, l.weight, l.italic).width(s) * l.px / BIG as f32 + self.s.space * s.chars().count() as f32 }
    /// Lo que sube y lo que baja la letra desde la raya en que se apoya.
    fn tall(&self) -> (f32, f32) { let l = &self.s.font; let f = font_at(l.fam, 64, l.weight, l.italic); (f.asc as f32 * l.px / 64., f.desc as f32 * l.px / 64.) }
    fn shift(&self) -> f32 { let (a, d) = self.tall(); let e = self.s.font.px / (a + d).max(1e-3); match self.s.base { 1 => a * e, 2 => a * 0.8, 3 => (a - d) * e / 2., 4 | 5 => -d * e, _ => 0. } }
    fn lead(&self, w: f32) -> f32 { let back = self.s.rtl == 2; match self.s.align { 1 => if back { 0. } else { w }, 3 => w, 4 => w / 2., 2 => 0., _ => if back { w } else { 0. } } }
    /// Ancho; cuánto ocupa a la izquierda, a la derecha, arriba y abajo; lo que sube y baja la letra; y lo mismo, de su cuadro.
    pub fn metrics(&self, s: &str) -> [f32; 9] {
        let s = &plain(s); let w = self.measure(s); let (a, d) = self.tall(); let l = &self.s.font; let k = l.px / 64.; let (v, _) = font_at(l.fam, 64, l.weight, l.italic).outline(s); let [x0, y0, x1, y1] = v.iter().flatten().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, p| [a[0].min(p.0), a[1].min(p.1), a[2].max(p.0), a[3].max(p.1)]);
        let (dx, dy, e) = (self.lead(w), self.shift(), l.px / (a + d).max(1e-3)); let b = if x1 < x0 { [0.; 4] } else { [dx - x0 * k, x1 * k - dx, -y0 * k - dy, y1 * k + dy] }; [w, b[0], b[1], b[2], b[3], a - dy, d + dy, a * e - dy, d * e + dy]
    }
    pub fn text(&mut self, s: &str, x: f32, y: f32, max: Option<f32>, stroke: bool) {
        let s = &plain(s); let l = self.s.font.clone(); if s.is_empty() || !(l.px > 0.) || max.is_some_and(|m| !(m > 0.)) { return; } let w = self.measure(s); let k = max.map_or(1., |m| if w > m { m / w } else { 1. }); let m = mul(&self.s.m, &[k, 0., 0., 1., x - self.lead(w) * k, y + self.shift()]);
        let (px, plain) = (l.px * m[3], m[1] == 0. && m[2] == 0. && m[0] == m[3] && m[0] > 0.); let flat = plain && !stroke && (4. ..=48.).contains(&px) && (px - px.round()).abs() <= px * 0.02; let color = !stroke && vivid(s);
        if flat || color {   // con las mismas letras, ya dibujadas, que usa la página
            let px = if flat { px.round() } else { (l.px * det(&m).abs().sqrt()).round().clamp(4., 200.) }; let f = font_at(l.fam, px as i32, l.weight, l.italic); let sp = self.s.space * px / l.px; let wide = f.width(s) + sp * s.chars().count() as f32; let pad = px * 0.5 + 2.; let shaded = self.s.shade >> 24 != 0; let (ox, base) = if flat { (m[4], round(m[5].clamp(-1e6, 1e6))) } else { (0., 0) };
            let q = |v: f32| v.clamp(-1e6, 1e6) as i32; let mut r = [q((ox - pad).floor()), base - f.asc - pad as i32, q((ox + wide + pad).ceil()), base + f.desc + pad as i32]; if flat && !shaded { let c = self.s.clip.r; r = [r[0].max(c[0]), r[1].max(c[1]), r[2].min(c[2]), r[3].min(c[3])]; } if r[2] <= r[0] || r[3] <= r[1] || (r[2] - r[0]) as i64 * (r[3] - r[1]) as i64 > 16 << 20 { return; } let n = (r[2] - r[0]) as usize;
            let c = if let Fill::Flat(c) = self.s.fill { c | 0xFF00_0000 } else { 0xFF00_0000 }; if !color { let dark = (c >> 16 & 255) * 54 + (c >> 8 & 255) * 183 + (c & 255) * 19 < 128 << 8; let (ink, back) = if dark { (0xFF00_0000, 0xFFFF_FFFF) } else { (0xFFFF_FFFF, 0xFF00_0000) }; let a = paint::marks(&f, s, ox, base, r, ink, back, sp).into_iter().map(|p| if dark { 255 - p as u8 } else { p as u8 }).collect(); self.dyed(&Form::Marks([r[0], r[1]], n, a), false); return; }
            // sobre negro y sobre blanco: lo que cambia dice cuánto se transparenta
            let (dark, light) = (paint::marks(&f, s, ox, base, r, c, 0xFF00_0000, sp), paint::marks(&f, s, ox, base, r, c, 0xFFFF_FFFF, sp)); let px2: Vec<u32> = dark.iter().zip(&light).map(|(&d, &l)| { let a = 255 - (l >> 8 & 255).saturating_sub(d >> 8 & 255); let g = |k: u32| (d >> k & 255).min(a) << k; a << 24 | g(16) | g(8) | g(0) }).collect();
            let (w, h) = (n, px2.len() / n); let v = View { w, h, px: &px2 }; let keep = (self.s.m, self.s.alpha); if let Fill::Flat(c) = self.s.fill { self.s.alpha *= (c >> 24) as f32 / 255.; } let e = l.px / px; self.s.m = if flat { UNIT } else { mul(&m, &[e, 0., 0., e, 0., 0.]) }; self.picture(v, [0., 0., w as f32, h as f32], [r[0] as f32, r[1] as f32, w as f32, h as f32]); (self.s.m, self.s.alpha) = keep; return;
        }
        let f = font_at(l.fam, 64, l.weight, l.italic); let e = l.px / 64.; let m = mul(&m, &[e, 0., 0., e, 0., 0.]); let mut p = Path::new(TOL); let mut add = |s: &str, x: f32| -> f32 { let (v, w) = f.outline(s); p.n += v.iter().map(|v| v.len()).sum::<usize>(); p.v.extend(v.into_iter().map(|v| (v.into_iter().map(|q| to(&m, (q.0 + x, q.1))).collect(), true))); w };
        if self.s.space == 0. { add(s, 0.); } else { let mut x = 0.; let mut b = [0; 4]; for c in s.chars().take(20_000) { x += add(c.encode_utf8(&mut b), x) + self.s.space / e; } } if stroke { self.stroke(&p); } else { self.fill(&p, false); }
    }

    // ---------- píxeles ----------
    /// Los de un rectángulo, en rojo, verde, azul y alfa sin multiplicar; fuera del lienzo, transparentes.
    pub fn read(&self, x: i64, y: i64, w: usize, h: usize) -> Vec<u8> {
        let mut o = vec![0u8; w * h * 4]; let Some(p) = &self.pic else { if self.solid { for (i, c) in o.chunks_exact_mut(4).enumerate() { let (a, b) = (x + (i % w) as i64, y + (i / w) as i64); if a >= 0 && b >= 0 && a < self.w as i64 && b < self.h as i64 { c[3] = 255; } } } return o }; let (l, r) = (x.clamp(0, p.w as i64), (x + w as i64).clamp(0, p.w as i64)); if r <= l { return o; }
        for j in y.max(0)..(y + h as i64).min(p.h as i64) { let s = &p.px[j as usize * p.w + l as usize..j as usize * p.w + r as usize]; let at = ((j - y) as usize * w + (l - x) as usize) * 4; for (d, &c) in o[at..].chunks_exact_mut(4).zip(s) { d.copy_from_slice(&if self.flat == 2 { [(c >> 16) as u8, (c >> 8) as u8, c as u8, (c >> 24) as u8] } else { dry(c) }); } } o
    }
    /// Pone los de `b`, de `w` puntos de ancho, en (x, y): solo el trozo `r`.
    pub fn write(&mut self, b: &[u8], w: usize, x: i64, y: i64, r: [i64; 4]) {
        let raw = self.flat == 2; let solid = self.solid as u32 * 0xFF00_0000; let (bw, bh) = (self.w as i64, self.h as i64); let h = (b.len() / 4).checked_div(w).unwrap_or(0) as i64; let r = [r[0].max(0).max(-x), r[1].max(0).max(-y), r[2].min(w as i64).min(bw - x), r[3].min(h).min(bh - y)]; if r[2] <= r[0] || r[3] <= r[1] { return; } let Some(p) = self.wake() else { return };
        for j in r[1]..r[3] { let s = &b[(j as usize * w + r[0] as usize) * 4..(j as usize * w + r[2] as usize) * 4]; let d = &mut p.px[((y + j) * bw + x + r[0]) as usize..]; for (d, s) in d.iter_mut().zip(s.chunks_exact(4)) { let c = (s[0] as u32) << 16 | (s[1] as u32) << 8 | s[2] as u32; *d = if raw { c | (s[3] as u32) << 24 } else { times(c | 0xFF00_0000, s[3] as u32) | solid }; } }
        let (a, z) = ((y + r[1]) as usize, (y + r[3]) as usize); self.rows = Some(self.rows.map_or([a, z], |r| [r[0].min(a), r[1].max(z)]));
    }
    pub fn png(&self) -> Vec<u8> { png(self.w, self.h, &self.read(0, 0, self.w, self.h)) }
    /// Cómo se ve a `w` por `h`: solo el trozo `r`.
    pub fn show(&self, w: i32, h: i32, r: Rect, smooth: bool) -> Vec<u32> {
        let Some(p) = &self.pic else { return vec![] }; let v = p.view(); let m = [v.w as f32 / w as f32, 0., 0., v.h as f32 / h as f32, 0., 0.]; let lim = [0, 0, v.w as i32, v.h as i32]; let ink = Ink::Pic { v, m, r: lim, rep: None, how: how(&m, smooth), a: 255 }; let n = (r[2] - r[0]).max(0) as usize; if n > 0 && how(&m, smooth) == 2 { return soft(v, w, h, r); } let mut o = vec![0; n * (r[3] - r[1]).max(0) as usize]; if n > 0 { for (y, l) in (r[1] as usize..).zip(o.chunks_exact_mut(n)) { ink.span(r[0] as usize, y, l); } } o
    }
}
/// Una imagen a otro tamaño, sin girar, mezclando los cuatro puntos de alrededor. Es lo que más se repite en un juego: primero las dos filas (varios puntos a la vez) y luego las columnas.
fn soft(v: View, w: i32, h: i32, r: Rect) -> Vec<u32> {
    if v.w == 0 || v.h == 0 || v.px.len() < v.w * v.h { return vec![0; (r[2] - r[0]).max(0) as usize * (r[3] - r[1]).max(0) as usize]; }
    // para cada punto, entre cuáles cae y cuánto del segundo (de 0 a 256)
    let steps = |a: i32, b: i32, from: usize, to: i32| -> Vec<(u32, u32, u32)> { let k = from as f32 / to as f32; let last = from as i32 - 1; (a..b).map(|i| { let u = (i as f32 + 0.5) * k - 0.5; let f = u.floor(); (((f as i32).clamp(0, last)) as u32, ((f as i32 + 1).clamp(0, last)) as u32, ((u - f) * 256. + 0.5) as u32) }).collect() };
    const M: u32 = 0xFF_00FF; let mix = |a: u32, b: u32, t: u32| { let s = 256 - t; ((a & M) * s + (b & M) * t + 0x80_0080) >> 8 & M | ((a >> 8 & M) * s + (b >> 8 & M) * t + 0x80_0080) & !M };
    let (cols, rows) = (steps(r[0], r[2], v.w, w), steps(r[1], r[3], v.h, h)); if cols.is_empty() { return vec![]; } let (c0, c1) = (cols[0].0 as usize, cols[cols.len() - 1].1 as usize + 1); let mut line = vec![0u32; c1 - c0]; let mut o = Vec::with_capacity(cols.len() * rows.len()); let mut was = None;
    for q in rows { if was != Some(q) { let (a, b) = (&v.px[q.0 as usize * v.w..][c0..c1], &v.px[q.1 as usize * v.w..][c0..c1]); for ((l, &a), &b) in line.iter_mut().zip(a).zip(b) { *l = mix(a, b, q.2); } was = Some(q); } o.extend(cols.iter().map(|c| mix(line[c.0 as usize - c0], line[c.1 as usize - c0], c.2))); } o
}
/// Los saltos de línea y tabuladores, como espacios.
fn plain(s: &str) -> String { s.chars().take(100_000).map(|c| if matches!(c, '\t' | '\n' | '\r' | '\x0b' | '\x0c') { ' ' } else { c }).collect() }
fn dry(c: u32) -> [u8; 4] { let a = c >> 24; if a == 0 { return [0; 4]; } let f = |k: u32| (((c >> k & 255) * 255 + a / 2) / a).min(255) as u8; [f(16), f(8), f(0), a as u8] }
/// Un archivo PNG con esos puntos (rojo, verde, azul y alfa).
// límite: sin comprimir; ocupa más, pero se hace en nada
pub fn png(w: usize, h: usize, b: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity(b.len() + h); for l in b.chunks_exact((w * 4).max(1)) { raw.push(0); raw.extend_from_slice(l); } let mut o = b"\x89PNG\r\n\x1a\n".to_vec(); let mut head = vec![]; head.extend((w as u32).to_be_bytes()); head.extend((h as u32).to_be_bytes()); head.extend([8, 6, 0, 0, 0]);
    for (k, d) in [(b"IHDR", head), (b"IDAT", pics::zip(&raw, "deflate")), (b"IEND", vec![])] { o.extend((d.len() as u32).to_be_bytes()); let at = o.len(); o.extend(k); o.extend(d); let c = pics::crc(&o[at..]); o.extend(c.to_be_bytes()); } o
}

#[cfg(test)]
mod tests {
    use super::*;
    fn px(b: &Board, x: i64, y: i64) -> [u8; 4] { b.read(x, y, 1, 1).try_into().unwrap() }
    #[test]
    fn formas() {
        let mut b = Board::new(60, 40); assert_eq!(px(&b, 0, 0), [0; 4]); assert!(b.pic.is_none()); b.s.fill = Fill::Flat(0xFFFF_0000); b.fill_rect([10., 10., 20., 10.]); assert_eq!((px(&b, 10, 10), px(&b, 29, 19), px(&b, 30, 10), px(&b, 9, 10)), ([255, 0, 0, 255], [255, 0, 0, 255], [0; 4], [0; 4])); assert_eq!(b.rows, Some([0, 40]));
        b.rows = None; b.fill_rect([40.5, 5., 2., 1.]); assert_eq!(b.rows, Some([5, 6])); assert_eq!((px(&b, 40, 5)[3], px(&b, 41, 5)[3], px(&b, 42, 5)[3]), (128, 255, 128)); b.clear_rect([0., 0., 60., 40.]); assert_eq!(px(&b, 15, 15), [0; 4]);
        // un círculo entero, con vuelta y sin ella, y media vuelta
        for back in [false, true] { let mut p = road(TOL); arc(&mut p, &UNIT, (30., 20.), 10., 10., 0., 0., TAU, back); b.fill(&p, false); assert_eq!((px(&b, 30, 20)[3], px(&b, 30, 11)[3], px(&b, 38, 12)[3], px(&b, 30, 31)[3]), (255, 255, 0, 0), "{back}"); b.clear_rect([0., 0., 60., 40.]); }
        let mut p = road(TOL); arc(&mut p, &UNIT, (30., 20.), 10., 10., 0., 0., TAU / 2., false); b.fill(&p, false); assert_eq!((px(&b, 30, 25)[3], px(&b, 30, 15)[3]), (255, 0)); b.clear_rect([0., 0., 60., 40.]);
        // trazo derecho, de rayas, y con la escala distinta a lo ancho y a lo alto
        let mut p = road(TOL); hop(&mut p, &UNIT, (5., 20.)); line(&mut p, &UNIT, (55., 20.)); b.s.wide = 4.; b.s.line = Fill::Flat(0xFF00_FF00); b.stroke(&p); assert_eq!((px(&b, 30, 18), px(&b, 30, 21), px(&b, 30, 17)[3], px(&b, 4, 20)[3]), ([0, 255, 0, 255], [0, 255, 0, 255], 0, 0)); b.clear_rect([0., 0., 60., 40.]);
        b.s.dash = [5., 5.].into(); b.stroke(&p); assert_eq!((px(&b, 7, 20)[3], px(&b, 12, 20)[3], px(&b, 17, 20)[3]), (255, 0, 255)); b.s.dash = [].into(); b.clear_rect([0., 0., 60., 40.]); b.s.m = [4., 0., 0., 1., 0., 0.]; let mut p = road(TOL); hop(&mut p, &b.s.m, (5., 5.)); line(&mut p, &b.s.m, (5., 35.)); b.s.wide = 2.; b.stroke(&p); assert_eq!((px(&b, 16, 20)[3], px(&b, 23, 20)[3], px(&b, 24, 20)[3]), (255, 255, 0));
        assert!(b.on_stroke(&p, (17., 20.)) && !b.on_stroke(&p, (26., 20.))); let mut p = road(TOL); rect(&mut p, &UNIT, 0., 0., 10., 10.); rect(&mut p, &UNIT, 2., 2., 6., 6.); let l = || p.v.iter().map(|v| &v.0[..]); assert!(inside(l(), (5., 5.), false) && !inside(l(), (5., 5.), true) && inside(l(), (1., 1.), true) && !inside(l(), (11., 5.), false));
    }
    #[test]
    fn mezclas() {
        // cada modo, con un punto opaco debajo y otro encima
        let (d, s) = (0xFF40_80C0u32, 0xFFC0_4020u32); let r = |op: &str| blend(OPS.iter().position(|o| *o == op).unwrap() as u8, d, s); assert_eq!((r("source-over"), r("destination-over"), r("destination-out"), r("source-in"), r("xor"), r("copy")), (s, d, 0, s, 0, s)); assert_eq!((r("lighter"), r("darken"), r("lighten"), r("difference")), (0xFFFF_C0E0, 0xFF40_4020, 0xFFC0_80C0, 0xFF80_40A0)); let m = r("multiply"); assert!(((m >> 16 & 255) as i32 - 48).abs() < 2 && ((m & 255) as i32 - 24).abs() < 2, "{m:x}");
        for op in 0..26 { for d in [0, 0xFF12_3456, 0x8040_2010, 0x0101_0101] { for s in [0, 0xFFFF_FFFF, 0x8080_0000, 0x0100_0000] { let r = blend(op, d, s); let a = r >> 24; assert!((0..3).all(|k| (r >> (k * 8) & 255) <= a + 1), "{} {d:x} {s:x} {r:x}", OPS[op as usize]); } } }
        // los que tocan lo de fuera, y el recorte, que lo protege
        let mut b = Board::new(20, 20); b.s.fill = Fill::Flat(0xFF00_00FF); b.fill_rect([0., 0., 20., 20.]); let mut p = road(TOL); arc(&mut p, &UNIT, (10., 10.), 8., 8., 0., 0., TAU, false); b.save(); b.clip(&p, false); b.s.op = 9; b.s.fill = Fill::Flat(0xFFFF_0000); b.fill_rect([8., 8., 4., 4.]); assert_eq!((px(&b, 10, 10), px(&b, 5, 10), px(&b, 0, 0)), ([255, 0, 0, 255], [0; 4], [0, 0, 255, 255]));
        b.restore(); let mut p = road(TOL); rect(&mut p, &UNIT, 2., 2., 5., 5.); b.clip(&p, false); assert!(b.s.clip.mask.is_none()); b.s.fill = Fill::Flat(0x8000_FF00); b.fill_rect([0., 0., 20., 20.]); assert_eq!((px(&b, 0, 0), px(&b, 3, 3)), ([0, 0, 255, 255], [0, 128, 127, 255]));
    }
    #[test]
    fn tintes() {
        let mut b = Board::new(100, 20); let g = Rc::new(RefCell::new(Grad::new(Way::Line([0., 0., 100., 0.])))); g.borrow_mut().stop(1., 0xFFFF_FFFF); g.borrow_mut().stop(0., 0xFF00_0000); b.s.fill = Fill::Grad(g); b.fill_rect([0., 0., 100., 20.]); assert!(px(&b, 0, 0)[0] < 4 && (px(&b, 50, 5)[0] as i32 - 128).abs() < 4 && px(&b, 99, 9)[0] > 250);
        let g = Rc::new(RefCell::new(Grad::new(Way::Ring([50., 10., 0., 50., 10., 10.])))); g.borrow_mut().stop(0., 0xFFFF_0000); g.borrow_mut().stop(1., 0x00FF_0000); b.clear_rect([0., 0., 100., 20.]); b.s.fill = Fill::Grad(g); b.fill_rect([0., 0., 100., 20.]); assert!(px(&b, 50, 10)[3] > 235 && (px(&b, 55, 10)[3] as i32 - 120).abs() < 20 && px(&b, 65, 10)[3] == 0, "{:?} {:?}", px(&b, 50, 10), px(&b, 55, 10));
        // un motivo que se repite, una foto ampliada sin suavizar, y otra encogida mucho
        let two = Pic::new(2, 1, || vec![0xFFFF_0000, 0xFF00_00FF]).unwrap(); let v: Vec<u32> = two.px.clone(); let t = Rc::new(Tile { pic: two, rep: 3, m: Cell::new(UNIT), dirty: true }); b.s.fill = Fill::Tile(t); b.fill_rect([0., 0., 4., 1.]); assert_eq!((px(&b, 0, 0)[0], px(&b, 1, 0)[2], px(&b, 2, 0)[0]), (255, 255, 255)); assert!(b.tainted);
        let v = View { w: 2, h: 1, px: &v }; b.s.smooth = false; b.picture(v, [0., 0., 2., 1.], [0., 0., 20., 10.]); assert_eq!((px(&b, 9, 5), px(&b, 10, 5)), ([255, 0, 0, 255], [0, 0, 255, 255])); b.s.smooth = true; let big: Vec<u32> = (0..6400).map(|i| if (i / 80 + i % 80) % 2 == 0 { 0xFFFF_FFFF } else { 0xFF00_0000 }).collect(); b.picture(View { w: 80, h: 80, px: &big }, [0., 0., 80., 80.], [0., 0., 10., 10.]); assert!((px(&b, 5, 5)[0] as i32 - 128).abs() < 8, "{:?}", px(&b, 5, 5));
        // la sombra cae al lado, y lo que se lee es lo que se puso
        b.reset(40, 20); b.s.shade = 0xFF00_0000; b.s.sx = 20.; b.fill_rect([2., 2., 10., 10.]); assert_eq!((px(&b, 25, 5), px(&b, 15, 5)[3]), ([0, 0, 0, 255], 0)); b.s.blur = 6.; b.clear_rect([0., 0., 40., 20.]); b.fill_rect([2., 2., 10., 10.]); let a = px(&b, 21, 7)[3]; assert!(a > 30 && a < 150, "{a}");
        let img = [10u8, 20, 30, 255, 40, 50, 60, 128]; b.write(&img, 2, 39, 19, [0, 0, 2, 1]); assert_eq!(px(&b, 39, 19), [10, 20, 30, 255]); b.write(&img, 2, -1, 0, [0, 0, 2, 1]); let p = px(&b, 0, 0); assert!(p[3] == 128 && (p[0] as i32 - 40).abs() < 2); let f = b.png(); assert_eq!(pics::size(&f), Some((40, 20))); assert_eq!(pics::decode(&f, 40, 20).unwrap()[19 * 40 + 39], 0xFF0A_141E);
    }
    #[test]
    fn letras() {
        let mut b = Board::new(200, 60); b.s.font.px = 20.; let m = b.metrics("Hola"); assert!(m[0] > 25. && m[0] < 60. && m[3] > 10. && m[3] < 20. && m[4] < 6., "{m:?}"); let ink = |b: &Board, r: [usize; 4]| b.read(r[0] as i64, r[1] as i64, r[2], r[3]).chunks_exact(4).map(|p| p[3] as u32).sum::<u32>() / 255;
        b.text("Hola", 10., 40., None, false); let one = ink(&b, [0, 0, 200, 60]); assert!(one > 60 && ink(&b, [0, 0, 9, 60]) == 0 && ink(&b, [0, 41, 200, 19]) == 0, "{one}"); b.clear_rect([0., 0., 200., 60.]); b.s.align = 1; b.text("Hola", 190., 40., None, false); assert!(ink(&b, [120, 0, 80, 60]) > 60 && ink(&b, [0, 0, 120, 60]) == 0);
        // inclinada, con contorno, y un dibujo de color
        b.reset(200, 60); b.s.font.px = 20.; b.s.m = [0.9, 0.2, -0.2, 0.9, 20., 0.]; b.text("Hola", 10., 40., None, false); let two = ink(&b, [0, 0, 200, 60]); assert!(two > one / 2 && two < one * 2, "{one} {two}"); b.reset(200, 60); b.s.font.px = 40.; b.text("H", 10., 45., None, true); assert!(ink(&b, [0, 0, 200, 60]) > 30);
    }
    /// Pase lo que pase, ni se cae ni se sale ni tarda.
    #[test]
    fn abusos() {
        let mut b = Board::new(300, 200); let bad = [0., -1e30, 1e30, f32::MAX, 1e-30, 300., -5.5]; let t = std::time::Instant::now();
        for i in 0..bad.len().pow(3) { let g = |k: usize| bad[i / bad.len().pow(k as u32) % bad.len()]; let r = [g(0), g(1), g(2), g(0)]; b.s.wide = g(1).abs().min(1e6); b.s.blur = g(2).abs(); b.s.shade = if i % 3 == 0 { 0xFF00_0000 } else { 0 }; b.s.sx = g(0); b.s.m = if i % 2 == 0 { UNIT } else { [g(2), 0.5, g(1), 1., 0., 3.] }; b.fill_rect(r); b.stroke_rect(r); b.clear_rect(r); let m = b.s.m; let mut p = road(TOL); arc(&mut p, &m, (g(0), g(1)), g(2).abs(), 5., 0.3, g(0) as f64, g(1) as f64, i % 2 == 0); arc_to(&mut p, &m, (g(1), g(2)), (g(0), 4.), g(2).abs()); round_rect(&mut p, &m, r, [5., g(1).abs(), 0., 3.]); b.fill(&p, true); if i % 7 == 0 { b.save(); b.clip(&p, false); } let v = [0xFFFF_FFFF; 4]; b.picture(View { w: 2, h: 2, px: &v }, [0., 0., 2., 2.], r); b.text("a😀", g(0), g(1), Some(g(2)), i % 2 == 0); if i % 7 == 0 { b.restore(); } }
        let t1 = t.elapsed(); assert!(b.pic.as_ref().unwrap().px.len() == 60_000); let mut p = road(TOL); for i in 0..500_000usize { line(&mut p, &UNIT, ((i * 7919 % 300) as f32, (i * 104_729 % 200) as f32)); } b.s = fresh(300, 200); b.s.cap = 1; b.s.join = 1; b.stroke(&p); let t2 = t.elapsed(); b.fill(&p, false); assert!(t.elapsed().as_secs() < 40, "{t1:?} {t2:?} {:?}", t.elapsed());   // tarda de 6 a 22 s según el núcleo que le toque
        assert!(Pic::new(100_000, 100_000, Vec::new).is_none()); let mut b = Board::new(30_000, 30_000); b.fill_rect([0., 0., 10., 10.]); assert!(b.pic.is_none());
    }
    /// El cambio de tamaño rápido da lo mismo que el de siempre.
    #[test] fn otro_tamano() {
        let px: Vec<u32> = (0..37 * 23u32).map(|i| { let a = 128 + i % 128; let f = |k: u32| (i * k + (i >> 3) * 5) % (a + 1); a << 24 | f(7) << 16 | f(3) << 8 | f(11) }).collect(); let v = View { w: 37, h: 23, px: &px };
        for (w, h, r) in [(60, 40, [0, 0, 60, 40]), (30, 20, [3, 4, 29, 20]), (19, 12, [0, 0, 19, 12]), (37, 40, [5, 7, 37, 11]), (200, 23, [150, 0, 200, 23])] {
            let m = [37. / w as f32, 0., 0., 23. / h as f32, 0., 0.]; let ink = Ink::Pic { v, m, r: [0, 0, 37, 23], rep: None, how: 2, a: 255 }; let n = (r[2] - r[0]) as usize; let mut o = vec![0; n * (r[3] - r[1]) as usize]; for (y, l) in (r[1] as usize..).zip(o.chunks_exact_mut(n)) { ink.span(r[0] as usize, y, l); }
            for (i, (a, b)) in o.iter().zip(soft(v, w, h, r)).enumerate() { for k in [0, 8, 16, 24] { assert!(((a >> k & 255) as i32 - (b >> k & 255) as i32).abs() < 4, "{w}x{h} {i}: {a:08x} {b:08x}"); } }
        } assert!(soft(View { w: 0, h: 0, px: &[] }, 5, 5, [0, 0, 5, 5]).iter().all(|p| *p == 0));
    }
    /// Una curva que da media vuelta acaba redonda; una esquina de verdad, en pico.
    #[test] fn picos() {
        let far = |f: &dyn Fn(&mut Path)| { let mut b = Board::new(200, 100); b.s.wide = 20.; let mut p = Path::new(TOL); hop(&mut p, &UNIT, (150., 50.)); f(&mut p); b.stroke(&p); let q = b.pic().unwrap(); (0..200).find(|&x| (0..100).any(|y| q.px[y * 200 + x] >> 24 > 128)).unwrap() };
        assert!((86..=92).contains(&far(&|p| p.curve((80., 50.5), (80., 51.), (150., 51.))))); assert!(far(&|p| { line(p, &UNIT, (97., 50.)); line(p, &UNIT, (150., 62.)); }) < 80);
    }
    /// Cuánto tarda: `cargo test board::tests::coste -- --ignored --nocapture`.
    #[test] #[ignore] fn coste() {
        let (w, h) = (1300usize, 866usize); let px: Vec<u32> = (0..w * h).map(|i| 0xFF00_0000 | i as u32 & 0xFFFFFF).collect(); let half: Vec<u32> = px.iter().map(|&c| times(c, 128)).collect(); let mut b = Board::new(w, h); let (v, s) = (View { w, h, px: &px }, View { w, h, px: &half }); let (fw, fh) = (w as f32, h as f32); let all = [0., 0., fw, fh];
        let mut t = |n: &str, f: &mut dyn FnMut(&mut Board)| { b.reset(w, h); f(&mut b); let mut l: Vec<f64> = (0..15).map(|_| { let t = std::time::Instant::now(); f(&mut b); t.elapsed().as_secs_f64() * 1e3 }).collect(); l.sort_by(f64::total_cmp); println!("{n:32} {:.2} ms", l[7]); };
        t("copia igual", &mut |b| b.picture(v, all, all)); t("copia medio transparente", &mut |b| b.picture(s, all, all)); t("copia casi igual", &mut |b| b.picture(v, all, [0., 0., fw, fh + 0.7])); t("ampliada", &mut |b| b.picture(v, [0., 0., 650., 433.], all)); t("ampliada a cuadros", &mut |b| { b.s.smooth = false; b.picture(v, [0., 0., 650., 433.], all) }); t("reducida a la mitad", &mut |b| b.picture(v, all, [0., 0., 650., 433.])); t("con alfa", &mut |b| { b.s.alpha = 0.5; b.picture(v, all, all) });
        t("girada", &mut |b| { b.s.m = [0.99, 0.1, -0.1, 0.99, 0., 0.]; b.picture(v, all, all) }); t("mil figuras de 32", &mut |b| for i in 0..1000 { b.picture(v, [64., 64., 32., 32.], [(i * 37 % 1200) as f32, (i * 53 % 800) as f32, 32., 32.]) }); t("mil figuras giradas", &mut |b| for i in 0..1000 { b.s.m = [0.8, 0.6, -0.6, 0.8, (i * 37 % 1200) as f32, (i * 53 % 800) as f32]; b.picture(v, [64., 64., 32., 32.], [0., 0., 32., 32.]) });
        t("enseñado a 1,25", &mut |b| { b.picture(v, all, all); std::hint::black_box(b.show(1625, 1082, [0, 0, 1625, 1082], true)); }); t("color liso", &mut |b| b.fill_rect(all)); t("multiplicar", &mut |b| { b.s.op = 11; b.picture(s, all, all) }); let g = Grad::new(Way::Line([0., 0., fw, fh])); let g = Rc::new(RefCell::new(g)); g.borrow_mut().stop(0., 0xFF00_0000); g.borrow_mut().stop(1., 0xFFFF_FFFF); t("degradado", &mut |b| { b.s.fill = Fill::Grad(g.clone()); b.fill_rect(all) });
        t("mil círculos", &mut |b| for i in 0..1000 { let mut p = Path::new(TOL); arc(&mut p, &UNIT, ((i * 37 % 1200) as f32, (i * 53 % 800) as f32), 10., 10., 0., 0., TAU, false); b.fill(&p, false); }); t("mil rayas", &mut |b| for i in 0..1000 { let mut p = Path::new(TOL); hop(&mut p, &UNIT, ((i * 37 % 1200) as f32, 0.)); line(&mut p, &UNIT, ((i * 53 % 1200) as f32, 800.)); b.stroke(&p); }); t("mil textos", &mut |b| for i in 0..1000 { b.text("Hola 123", (i * 37 % 1200) as f32, (i * 53 % 800) as f32, None, false) }); t("sombra grande", &mut |b| { b.s.shade = 0xFF00_0000; b.s.blur = 20.; b.fill_rect([50., 50., 800., 600.]) });
    }
}
