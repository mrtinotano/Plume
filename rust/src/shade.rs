//! Sombras de CSS: `box-shadow` y `text-shadow`. Se emborrona una mancha pequeña, con las esquinas y poco más, y al pintar se estira por el medio.
use crate::board::blur;
use crate::css::{CUR, Env, len_of, parse_color, split};
use crate::paint::{Canvas, Font, Rect, cover, fade, inter, mix, snug};
use crate::util::*;
use std::{cell::RefCell, rc::Rc};

/// Una sombra: cuánto se corre, cuánto se emborrona, cuánto crece y de qué color es.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shade { pub x: f32, pub y: f32, pub blur: f32, pub grow: f32, pub c: u32, /** hacia dentro de la caja */ pub inset: bool }
/// Las de un elemento, la primera encima. límite: cuatro como mucho; van dentro del estilo para poder animarlas
pub type Shades = [Shade; 4];
pub const NONE: Shades = [Shade { x: 0., y: 0., blur: 0., grow: 0., c: 0, inset: false }; 4];

/// Lee una lista; nada, si está mal escrita. `text`: las de las letras no crecen ni van por dentro.
pub fn list(c: &Env, v: &[u8], em: f32, text: bool) -> Option<Shades> {
    let mut o = NONE; if ieq(v, b"none") { return Some(o); } let mut l = vec![]; for g in split(v, b',').iter() {
        let (mut n, mut k, mut s) = ([0f32; 4], 0, Shade { c: CUR, ..NONE[0] }); for t in split(g, b' ').iter() {
            if ieq(t, b"inset") { s.inset = true; } else if let Some(x) = len_of(c, t, em).filter(|x| x.pct == 0.) { *n.get_mut(k)? = x.px.clamp(-1e5, 1e5); k += 1; } else { s.c = parse_color(c, t, 0)?; }
        }
        if k < 2 || n[2] < 0. || (text && (k > 3 || s.inset)) { return None; } (s.x, s.y, s.blur, s.grow) = (n[0], n[1], n[2], n[3]); l.push(s);
    }
    if l.is_empty() { return None; } if l.len() > o.len() { l.retain(Shade::seen); } for (o, s) in o.iter_mut().zip(l) { *o = s; } Some(o)
}
/// Como la escribe `getComputedStyle`. `px` y `color` escriben una medida y un color.
pub fn write(l: &Shades, text: bool, px: impl Fn(f32) -> String, color: impl Fn(u32) -> String) -> String {
    let n = l.iter().rposition(|s| *s != NONE[0]).map_or(0, |i| i + 1); if n == 0 { return "none".into(); }
    l[..n].iter().map(|s| format!("{} {} {} {}{}{}", color(s.c), px(s.x), px(s.y), px(s.blur), if text { String::new() } else { format!(" {}", px(s.grow)) }, if s.inset { " inset" } else { "" })).collect::<Vec<_>>().join(", ")
}
impl Shade {
    pub fn seen(&self) -> bool { self.c >> 24 != 0 || self.c == CUR }
    /// Hasta dónde llega como mucho fuera de la caja.
    fn far(&self) -> f32 { if self.c >> 24 == 0 || self.inset { 0. } else { self.x.abs().max(self.y.abs()) + self.grow.max(0.) + self.blur.max(0.) * 1.6 + 4. } }
}
/// Lo que sobresale la que más.
pub fn far(l: &Shades) -> f32 { l.iter().fold(0., |m, s| m.max(s.far())) }

/// Una mancha ya emborronada, a veces hecha en pequeño: cada punto suyo son `k` de la pantalla. `e`: el margen que lleva alrededor.
struct Soft { a: Vec<u8>, w: usize, h: usize, k: f32, e: f32, /** lo que mide la forma, sin lo que se estira */ core: [f32; 2] }
thread_local! { static DONE: RefCell<Vec<([u32; 8], Rc<Soft>)>> = const { RefCell::new(vec![]) }; }
const KEEP: usize = 256 << 10;
/// Lo que se aleja un borde al emborronarlo, y un punto más que siempre queda vacío.
fn spill(s: f32) -> usize { let d = (s * 1.88 + 0.5) as usize; 1 + if d < 2 { 0 } else { d / 2 * 2 + (d - 1) / 2 } }
fn boxed(w: f32, h: f32, r: &[f32; 4], blurred: f32) -> Rc<Soft> {
    let s = blurred.max(0.) / 2.; let top = r.iter().fold(0f32, |a, &b| a.max(b)); let k = (s / 6.).floor().max((top / 512.).ceil()).max(1.); let s = s / k; let e = spill(s);
    let need = (2. * (e as f32 + top / k)).ceil() + 2.; let core = [(w / k).min(need), (h / k).min(need)]; let r = r.map(|q| q / k); let key = [core[0], core[1], r[0], r[1], r[2], r[3], s, k].map(f32::to_bits);
    if let Some(m) = DONE.with_borrow(|l| l.iter().find(|m| m.0 == key).map(|m| m.1.clone())) { return m; }
    let [w, h] = core.map(|v| v.ceil() as usize + 2 * e); let f = e as f32; let mut a = vec![0u8; w * h]; for j in e..h - e { for i in e..w - e { a[j * w + i] = (cover(i as f32 + 0.5, j as f32 + 0.5, [f, f, core[0], core[1]], &r) * 255. + 0.5) as u8; } } blur(&mut a, w, h, s);
    let m = Rc::new(Soft { a, w, h, k, e: f, core }); DONE.with_borrow_mut(|l| { l.push((key, m.clone())); while l.iter().map(|m| m.1.a.len()).sum::<usize>() > KEEP { l.remove(0); } }); m
}
impl Soft {
    /// Qué punto de la mancha cae a `a` puntos de pantalla de un borde de la forma y a `b` del otro.
    fn at(&self, a: f32, b: f32, i: usize) -> f32 { let (a, b, c) = (a / self.k, b / self.k, self.core[i]); self.e + if a <= c / 2. { a } else if b <= c / 2. { c - b } else { c / 2. } }
}
/// Las esquinas de una forma que ha crecido `d`: las que eran rectas, rectas se quedan.
fn grown(r: &[f32; 4], d: f32) -> [f32; 4] { r.map(|q| if q < 0.5 { 0. } else if d > q { q + d * (1. + (q / d - 1.).powi(3)) } else { (q + d).max(0.) }) }
fn whole(v: f32) -> f32 { if v == 0. { 0. } else { v.signum() * v.abs().round().max(1.) } }

/// Un trozo de `a`, siendo 65536 todo. Con 16 bits el procesador hace ocho de golpe; con 32, dos.
fn part(a: u16, b: u16) -> u16 { (a as u32 * b as u32 >> 16) as u16 }
/// Lo mismo que `mix` en una fila entera, color a color para que también vaya de golpe.
fn tone(row: &mut [u32], put: &[u16], ink: u32) {
    for (d, &a) in row.iter_mut().zip(put) { let (a, v) = (a as u32 & 255, *d); let f = |s: u32| { let t = (v >> s & 255) * (255 - a) + (ink >> s & 255) * a; (t + 128 + (t >> 8)) >> 8 << s }; *d = f(0) | f(8) | f(16); }
}

const NO: (i32, i32, bool) = (0, 0, false);
/// En la fila `j`, que toca la caja: hasta dónde no hay nada de ella, desde dónde y hasta dónde está entera, y desde dónde no hay nada otra vez.
fn sides(j: i32, b: [f32; 4], r: &[f32; 4]) -> [i32; 4] {
    let p = j as f32 + 0.5; let low = p > b[1] + b[3] / 2.; let y = if low { b[1] + b[3] - p } else { p - b[1] }; let at = |q: f32| if y >= q { (0., 0.) } else { let f = |z: f32| (q - (z * z - (q - y) * (q - y)).max(0.).sqrt()).max(0.); (f(q + 0.5), f((q - 0.5).max(0.))) };
    let ((a, c), (d, e)) = if low { (at(r[3]), at(r[2])) } else { (at(r[0]), at(r[1])) }; let full = (b[0] + c).ceil() as i32; [(b[0] + a).floor() as i32, full, ((b[0] + b[2] - e).floor() as i32).max(full), (b[0] + b[2] - d).ceil() as i32]
}

impl Canvas {
    /// Pone la mancha en `r` con ese color. De cada fila, `spans` dice qué trozos se pintan y en cuáles hay que preguntar a `keep`, punto por punto, cuánto queda. `flip`: lo que no es mancha.
    #[allow(clippy::too_many_arguments)]
    fn wash(&mut self, m: &Soft, r: Rect, u: impl Fn(f32) -> f32, v: impl Fn(f32) -> f32, ink: u32, flip: bool, spans: impl Fn(i32) -> [(i32, i32, bool); 4], keep: impl Fn(f32, f32) -> f32) {
        let k = self.clip; let r = [r[0].max(k[0]), r[1].max(k[1]), r[2].min(k[2]), r[3].min(k[3])]; if r[2] <= r[0] || r[3] <= r[1] || ink >> 24 == 0 { return; }
        let spot = |t: f32, n: usize| { let t = (t - 0.5).clamp(0., n as f32 - 1.); let i = (t as usize).min(n - 2); (i, ((t - i as f32) * 256.) as u32) }; let cols: Vec<(usize, u32)> = (r[0]..r[2]).map(|x| spot(u(x as f32 + 0.5), m.w)).collect();
        // cada fila de la mancha se estira una sola vez, y las de la pantalla salen de mezclar dos: así se hacen de golpe
        let n = cols.len(); let wide = |o: &mut [u16], j: usize| { let l = &m.a[j * m.w..][..m.w]; for (o, &(c, f)) in o.iter_mut().zip(&cols) { *o = (l[c] as u32 * (256 - f) + l[c + 1] as u32 * f) as u16; } }; let mut two = [vec![0u16; n], vec![0u16; n]]; let mut has = [usize::MAX; 2];
        let (mut put, mut last, al) = (vec![0u16; n], (usize::MAX, 0), ((ink >> 24) * 257) as u16); for y in r[1]..r[3] {
            let (j, f) = spot(v(y as f32 + 0.5), m.h); if last != (j, f) {
                last = (j, f); if has[1] == j { two.swap(0, 1); has.swap(0, 1); } for i in 0..2 { if has[i] != j + i { has[i] = j + i; wide(&mut two[i], j + i); } }
                let (a, b) = (&two[0][..n], &two[1][..n]); let (g, f) = (((256 - f) * 255) as u16, (f * 255) as u16); for ((o, &a), &b) in put[..n].iter_mut().zip(a).zip(b) { let v = part(a, g) + part(b, f); let v = part(if flip { 65025u16.saturating_sub(v) } else { v }, al); *o = (v + (v >> 8) + 128) >> 8; }
            }
            let row = self.row(y, r[0], r[2]); for (a, b, ask) in spans(y) {
                let [a, b] = [a, b].map(|x| (x.clamp(r[0], r[2]) - r[0]) as usize); if b <= a { continue; } if !ask { tone(&mut row[a..b], &put[a..b], ink); continue; }
                for i in a..b { if put[i] > 0 { let a = put[i] as f32 * keep((r[0] + i as i32) as f32 + 0.5, y as f32 + 0.5); row[i] = mix(row[i], ink, (a + 0.5) as u32); } }
            }
        }
    }
    /// La sombra de una caja: por fuera, sin pintar nunca debajo de ella, o por dentro del borde, de grosores `bw`.
    pub fn shadow(&mut self, [x, y, w, h]: [f32; 4], r: &[f32; 4], bw: &[f32; 4], s: &Shade, alpha: f32) {
        let ink = fade(s.c, alpha); if ink >> 24 == 0 || !(w > 0. && h > 0.) { return; } let b = [x.round(), y.round(), w.round(), h.round()]; let r = snug(r, b[2], b[3]).0; let (dx, dy, g) = (s.x.round(), s.y.round(), whole(s.grow));
        if !s.inset {
            let q = [b[0] + dx - g, b[1] + dy - g, b[2] + 2. * g, b[3] + 2. * g]; if q[2] <= 0. || q[3] <= 0. || (dx == 0. && dy == 0. && g <= 0. && s.blur <= 0.) { return; }
            let m = boxed(q[2], q[3], &snug(&grown(&r, g), q[2], q[3]).0, s.blur); let e = m.e * m.k; let to = inter(self.clip, q[0] - e, q[1] - e, q[2] + 2. * e, q[3] + 2. * e);
            let all = (to[0], to[2]); let spans = |j: i32| { if (j as f32) < b[1] || j as f32 >= b[1] + b[3] { return [(all.0, all.1, false), NO, NO, NO]; } let [k0, h0, h1, k1] = sides(j, b, &r); [(all.0, k0, false), (k0, h0, true), (h1, k1, true), (k1, all.1, false)] };
            self.wash(&m, to, |p| m.at(p - q[0], q[0] + q[2] - p, 0), |p| m.at(p - q[1], q[1] + q[3] - p, 1), ink, false, spans, |x, y| 1. - cover(x, y, b, &r).min(1.)); return;
        }
        let p = [b[0] + bw[3], b[1] + bw[0], b[2] - bw[1] - bw[3], b[3] - bw[0] - bw[2]]; if p[2] <= 0. || p[3] <= 0. { return; } let ir: [f32; 4] = std::array::from_fn(|i| (r[i] - bw[i].max(bw[(i + 3) & 3])).max(0.));
        let q = [p[0] + dx + g, p[1] + dy + g, p[2] - 2. * g, p[3] - 2. * g]; if q[2] <= 0. || q[3] <= 0. { self.rrect(p[0], p[1], p[2], p[3], &ir, ink, None); return; }
        let hr = snug(&grown(&ir, -g), q[2], q[3]).0; let m = boxed(q[2], q[3], &hr, s.blur); let top = |r: &[f32; 4]| r.iter().fold(0f32, |a, &b| a.max(b)); let d = m.e * m.k + top(&hr) + 1.;
        let spans = |j: i32| { let [k0, f0, f1, k1] = sides(j, p, &ir); let y = j as f32; let (a, z) = ((q[0] + d).ceil() as i32, (q[0] + q[2] - d).floor() as i32); let (a, z) = if y >= q[1] + d && y + 1. <= q[1] + q[3] - d && z > a { (a, z) } else { (f1, f1) }; [(k0, f0, true), (f0, a.min(f1), false), (z.max(f0), f1, false), (f1, k1, true)] };
        self.wash(&m, inter(self.clip, p[0], p[1], p[2], p[3]), |v| m.at(v - q[0], q[0] + q[2] - v, 0), |v| m.at(v - q[1], q[1] + q[3] - v, 1), ink, true, spans, |x, y| cover(x, y, p, &ir));
    }
    /// La sombra de un texto que ocupa `w`.
    #[allow(clippy::too_many_arguments)]
    pub fn text_shadow(&mut self, f: &Font, x: f32, y: f32, w: f32, t: &str, letter: f32, s: &Shade, alpha: f32) {
        let ink = fade(s.c, alpha); if ink >> 24 == 0 { return; } let sig = s.blur.max(0.) / 2.; let k = (sig / 6.).floor().max(1.) as i32; let sig = sig / k as f32; let e = spill(sig) as i32; if e < 2 { self.text(f, x + s.x, y + s.y, t, ink, letter); return; }
        let (dx, dy, p) = (s.x.round(), s.y.round(), f.spec.1 as f32 * 0.4); let g = (e * k) as f32; let c = self.clip; let near = inter([c[0] - dx as i32 - e * k, c[1] - dy as i32 - e * k, c[2] - dx as i32 + e * k, c[3] - dy as i32 + e * k], x - p, y - p, w + 2. * p, (f.asc + f.desc) as f32 + 2. * p); let (tw, th) = (near[2] - near[0], near[3] - near[1]); if tw <= 0 || th <= 0 { return; }
        let Some(mut z) = Canvas::new(tw, th) else { return }; z.gray = true; z.text(f, x - near[0] as f32, y - near[1] as f32, t, 0xFFFF_FFFF, letter); let core = [(tw + k - 1) / k, (th + k - 1) / k]; let [mw, mh] = core.map(|v| (v + 2 * e) as usize); let mut sum = vec![0u32; mw * mh];
        for (j, l) in z.px.chunks_exact(tw as usize).enumerate() { let o = (j / k as usize + e as usize) * mw + e as usize; for (i, p) in l.iter().enumerate() { sum[o + i / k as usize] += p & 255; } } let mut a: Vec<u8> = sum.iter().map(|&v| (v / (k * k) as u32) as u8).collect(); blur(&mut a, mw, mh, sig);
        let m = Soft { a, w: mw, h: mh, k: k as f32, e: e as f32, core: core.map(|v| v as f32) }; let (l, u) = (near[0] as f32 + dx, near[1] as f32 + dy); let to = inter(self.clip, l - g, u - g, tw as f32 + 2. * g + k as f32, th as f32 + 2. * g + k as f32);
        self.wash(&m, to, |v| m.e + (v - l) / m.k, |v| m.e + (v - u) / m.k, ink, false, |_| [(to[0], to[2], false), NO, NO, NO], |_, _| 1.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const INK: u32 = 0xFF00_0000;
    fn draw(b: [f32; 4], r: f32, s: Shade) -> Canvas { let mut c = Canvas::new(400, 300).unwrap(); c.px.fill(0xFF_FFFF); c.shadow(b, &[r; 4], &[2.; 4], &s, 1.); c }
    fn dark(c: &Canvas, x: i32, y: i32) -> f32 { 1. - (c.px[(y * c.w + x) as usize] & 255) as f32 / 255. }
    #[test]
    fn leer() {
        let env = Env { s: 1., vw: 800., vh: 600., rem: 16., paper: false, cq: [0.; 2] }; let f = |v: &str, t: bool| list(&env, v.as_bytes(), 10., t).map(|l| write(&l, t, |v| format!("{v}"), |c| if c == CUR { "actual".into() } else { format!("{c:x}") }));
        for (v, t, o) in [("none", false, Some("none")), ("0 1px 2px red", false, Some("ffff0000 0 1 2 0")), ("inset 1em -2px #0000004d, 0 0 0 3px rgb(1 2 3 / 50%)", false, Some("4d000000 10 -2 0 0 inset, 80010203 0 0 0 3")), ("1px 1px", true, Some("actual 1 1 0")), ("0 0 #0000, 0 0 #0000, 0 0 #0000, 0 1px red, 0 2px red", false, Some("ffff0000 0 1 0 0, ffff0000 0 2 0 0")),
            ("1px", false, None), ("1px 1px -1px", false, None), ("1px 1px 1px 1px 1px", false, None), ("1px 1px 1px 1px red", true, None), ("inset 1px 1px", true, None), ("1px 1px nada", false, None), ("", false, None), ("1px 10% red", false, None)] { assert_eq!(f(v, t).as_deref(), o, "{v}"); }
    }
    #[test]
    fn forma() {
        // el borde recto cae como una campana, con cualquier emborronado, y a la mitad justo en el borde
        for blur in [4f32, 9., 20., 60., 130.] {
            let c = draw([100., -900., 900., 2000.], 0., Shade { x: -20., blur, c: INK, ..NONE[0] }); let sig = blur / 2.; for x in (0..100).step_by(3) {
                let z = (x as f32 + 0.5 - 80.) / sig; let n = 4000; let want: f32 = (0..n).map(|i| { let d = (z + 8.).max(0.) / n as f32; let t = (i as f32 + 0.5) * d - 8.; (-t * t / 2.).exp() * d }).sum::<f32>() / std::f32::consts::TAU.sqrt(); assert!((dark(&c, x, 150) - want).abs() < 0.035, "{blur} {x}: {} {want}", dark(&c, x, 150)); }
        }
        // debajo de la caja no hay nada, y más allá de lo prometido tampoco; una esquina vale lo mismo en las cuatro
        for (blur, grow, r) in [(0., 5., 0.), (0., 5., 20.), (10., 0., 8.), (30., -6., 0.), (70., 10., 60.)] {
            let s = Shade { blur, grow, c: INK, ..NONE[0] }; let c = draw([140., 90., 120., 120.], r, s); let e = far(&[s, NONE[0], NONE[0], NONE[0]]); let mut some = false;
            for y in 0..300 { for x in 0..400 { let d = dark(&c, x, y); some |= d > 0.05; let (h, v) = (399 - x, 299 - y); assert!((d - dark(&c, h, y)).abs() < 0.02 && (d - dark(&c, x, v)).abs() < 0.02, "{blur} {x} {y}"); let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5); if d > 0. { assert!(cover(fx, fy, [140., 90., 120., 120.], &[r; 4]) < 1., "debajo {blur} {x} {y}"); assert!(fx > 140. - e && fx < 260. + e && fy > 90. - e && fy < 210. + e, "lejos {blur} {x} {y}"); } } } assert!(some, "{blur}");
        }
        let c = draw([100., 100., 100., 100.], 0., Shade { grow: 3., c: INK, ..NONE[0] }); assert_eq!([(96, 150), (97, 150), (99, 150), (100, 150), (202, 150), (203, 150), (97, 97)].map(|(x, y)| dark(&c, x, y)), [0., 1., 1., 0., 1., 0., 1.]);
        // por dentro: dentro del borde, oscura junto a él y nada en medio
        let c = draw([100., 100., 200., 100.], 10., Shade { blur: 10., c: INK, inset: true, ..NONE[0] }); assert_eq!([(101, 150), (99, 150), (200, 150)].map(|(x, y)| dark(&c, x, y)), [0.; 3]); assert!((dark(&c, 102, 150) - 0.5).abs() < 0.1 && dark(&c, 104, 150) < dark(&c, 102, 150) && dark(&c, 104, 150) > 0.05); let c = draw([100., 100., 200., 100.], 0., Shade { grow: 60., c: INK, inset: true, ..NONE[0] }); assert_eq!((dark(&c, 200, 150), dark(&c, 100, 150)), (1., 0.));
    }
    #[test]
    fn lados() {
        // lo que dice de cada fila es lo que diría `cover` punto por punto
        for (b, r) in [([10., 5., 60., 40.], [0.; 4]), ([10., 5., 60., 40.], [20.; 4]), ([10., 5., 60., 41.], [3., 17., 24.3, 0.]), ([0., 0., 41., 41.], [20.5; 4]), ([3., 3., 5., 5.], [2.5, 0.4, 1., 2.]), ([0., 0., 1., 1.], [0.5; 4])] {
            for j in b[1] as i32..(b[1] + b[3]) as i32 { let [k0, h0, h1, k1] = sides(j, b, &r); let mut ask = 0; for i in -5..90 { let c = cover(i as f32 + 0.5, j as f32 + 0.5, b, &r); if i < k0 || i >= k1 { assert!(c <= 0.001, "{b:?} {r:?} {i} {j} {c}"); } else if i >= h0 && i < h1 { assert!(c >= 0.999, "{b:?} {r:?} {i} {j} {c}"); } else if c > 0.001 && c < 0.999 { ask += 1; } } assert!((h0 - k0) + (k1 - h1) <= ask + 8, "{b:?} {j}: pregunta de más"); }
        }
    }
    #[test]
    fn absurdos() {
        let t = std::time::Instant::now(); let bad = [0., -1., 0.3, 7., 1e5, -1e5, f32::NAN, f32::INFINITY, 1e9]; for i in 0..bad.len().pow(3) { let g = |k: usize| bad[i / bad.len().pow(k as u32) % bad.len()]; let s = Shade { x: g(0), y: g(1), blur: g(2), grow: g(1), c: INK, inset: i % 2 == 0 }; draw([g(0), 5., g(2), g(1)], g(2), s); draw([5., 5., 300., 200.], g(0).abs().min(150.), s); }
        assert!(t.elapsed().as_secs() < 40, "{:?}", t.elapsed()); DONE.with_borrow(|l| assert!(l.iter().map(|m| m.1.a.len()).sum::<usize>() <= KEEP));
    }
}
