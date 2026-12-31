//! Dibujos SVG hechos con código propio, al tamaño exacto en que se ven: formas, trazos, degradados, recortes y texto.
//! Uno hostil no puede hacer daño: hay topes de elementos, de puntos y de anidamiento, y lo que no se entiende se salta.
// límite: sin filtros, motivos ni animaciones, y `mask` se toma como un recorte; se añade lo que haga falta
use crate::css::{self, CUR, Display, Env, Paint, Style, Styles};
use crate::html::{self, DOC, Dom};
use crate::paint::{Rect, font_at};
use crate::util::*;
use crate::{a, is, sw};

pub(crate) type P = (f32, f32);
/// Una transformación: x' = a·x + c·y + e, y' = b·x + d·y + f.
pub(crate) type M = [f32; 6];
pub(crate) const UNIT: M = [1., 0., 0., 1., 0., 0.];
/// Primero `b` y después `a`.
pub(crate) fn mul(a: &M, b: &M) -> M { let p = |x: f32, y: f32| (a[0] * x + a[2] * y, a[1] * x + a[3] * y); let (u, v, o) = (p(b[0], b[1]), p(b[2], b[3]), p(b[4], b[5])); [u.0, u.1, v.0, v.1, o.0 + a[4], o.1 + a[5]] }
pub(crate) fn to(m: &M, p: P) -> P { (m[0] * p.0 + m[2] * p.1 + m[4], m[1] * p.0 + m[3] * p.1 + m[5]) }
pub(crate) fn det(m: &M) -> f32 { m[0] * m[3] - m[1] * m[2] }
pub(crate) fn undo(m: &M) -> Option<M> { let k = det(m); if !(k.abs() > 1e-12 && k.is_finite()) { return None; } let [a, b, c, d, e, f] = *m; Some([d / k, -b / k, -c / k, a / k, (c * f - d * e) / k, (b * e - a * f) / k]) }

// ---------- números y trayectos ----------
/// Números seguidos, como los escribe un trayecto: `1.5.5-3e2` son cuatro.
struct Nums<'a>(&'a [u8]);
impl Nums<'_> {
    fn skip(&mut self) { while let [c, r @ ..] = self.0 { if *c == b',' || c.is_ascii_whitespace() { self.0 = r; } else { break; } } }
    fn num(&mut self) -> Option<f32> {
        self.skip(); let s = self.0; let at = |i: usize| s.get(i).copied().unwrap_or(0); let mut i = matches!(at(0), b'+' | b'-') as usize; let from = i; while at(i).is_ascii_digit() { i += 1; } if at(i) == b'.' { i += 1; while at(i).is_ascii_digit() { i += 1; } } if i == from || (i == from + 1 && at(from) == b'.') { return None; }
        if at(i) | 32 == b'e' { let j = i + 1 + matches!(at(i + 1), b'+' | b'-') as usize; if at(j).is_ascii_digit() { i = j; while at(i).is_ascii_digit() { i += 1; } } }
        let v: f32 = std::str::from_utf8(&s[..i]).ok()?.parse().ok()?; self.0 = &s[i..]; v.is_finite().then(|| v.clamp(-1e7, 1e7))
    }
    fn flag(&mut self) -> Option<bool> { self.skip(); let (c, r) = self.0.split_first()?; self.0 = r; match c { b'0' => Some(false), b'1' => Some(true), _ => None } }
    fn pair(&mut self) -> Option<P> { Some((self.num()?, self.num()?)) }
}
fn nums(s: &[u8]) -> Vec<f32> { let mut n = Nums(s); std::iter::from_fn(|| n.num()).take(4096).collect() }
/// Una medida en puntos del dibujo; los porcentajes, de `whole`.
fn len(s: &[u8], whole: f32) -> Option<f32> { let mut n = Nums(s); let v = n.num()?; let u = n.0.trim_ascii(); Some(v * match u { b"%" => whole / 100., b"pt" => 4. / 3., b"pc" | b"em" | b"rem" => 16., b"ex" => 8., b"mm" => 96. / 25.4, b"cm" => 96. / 2.54, b"in" => 96., _ => 1. }) }

/// Un trayecto ya hecho de rayas rectas: cada trozo con sus puntos, y si se cierra. `tol`: cuánto puede separarse de la curva.
pub(crate) struct Path { pub v: Vec<(Vec<P>, bool)>, pub tol: f32, pub n: usize, /** donde una curva da media vuelta: ahí el trazo es redondo, no una esquina */ pub tips: Vec<P> }
pub(crate) const POINTS: usize = 400_000;
impl Path {
    pub fn new(tol: f32) -> Path { Path { v: vec![], tol: tol.max(1e-6), n: 0, tips: vec![] } }
    pub fn start(&mut self, p: P) { self.n += 1; if self.n <= POINTS { self.v.push((vec![p], false)); } }
    pub fn line(&mut self, p: P) { self.n += 1; if self.n > POINTS { return; } if let Some((v, closed)) = self.v.last_mut() { if *closed { let q = v[0]; self.v.push((vec![q, p], false)); } else { v.push(p); } } }
    pub fn at(&self) -> P { self.v.last().map_or((0., 0.), |(v, closed)| if *closed { v[0] } else { *v.last().unwrap() }) }
    pub fn curve(&mut self, a: P, b: P, z: P) {
        let o = self.at(); let bend = |p: P, q: P, r: P| (p.0 - 2. * q.0 + r.0).hypot(p.1 - 2. * q.1 + r.1); let n = (0.75 * bend(o, a, b).max(bend(a, b, z)) / self.tol).sqrt().ceil().clamp(1., 100.) as i32;
        let (mut was, mut dir) = (o, (0f32, 0f32));
        for i in 1..=n {
            let t = i as f32 / n as f32; let u = 1. - t; let (k0, k1, k2, k3) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t); let p = if i == n { z } else { (k0 * o.0 + k1 * a.0 + k2 * b.0 + k3 * z.0, k0 * o.1 + k1 * a.1 + k2 * b.1 + k3 * z.1) }; self.line(p);
            let d = (p.0 - was.0, p.1 - was.1); if d.0 * dir.0 + d.1 * dir.1 < 0.7 * d.0.hypot(d.1) * dir.0.hypot(dir.1) && self.tips.len() < 1000 { self.tips.push(was); } (was, dir) = (p, d);
        }
    }
    pub fn quad(&mut self, c: P, z: P) { let o = self.at(); let k = |p: P| (p.0 + (c.0 - p.0) * 2. / 3., p.1 + (c.1 - p.1) * 2. / 3.); self.curve(k(o), k(z), z); }
    /// Arco de elipse de aquí a `z`.
    pub(crate) fn arc(&mut self, rx: f32, ry: f32, turn: f32, large: bool, sweep: bool, z: P) {
        let o = self.at(); let (mut rx, mut ry) = (rx.abs(), ry.abs()); if rx < 1e-6 || ry < 1e-6 || o == z { self.line(z); return; } let (sn, cs) = turn.to_radians().sin_cos();
        let (dx, dy) = ((o.0 - z.0) / 2., (o.1 - z.1) / 2.); let (x, y) = (cs * dx + sn * dy, cs * dy - sn * dx); let k = (x / rx).powi(2) + (y / ry).powi(2); if k > 1. { rx *= k.sqrt(); ry *= k.sqrt(); }
        let (a, b) = ((rx * y).powi(2), (ry * x).powi(2)); let mut k = (((rx * ry).powi(2) - a - b) / (a + b)).max(0.).sqrt(); if large == sweep { k = -k; } let (cx, cy) = (k * rx * y / ry, -k * ry * x / rx);
        let (a0, a1) = (((y - cy) / ry).atan2((x - cx) / rx), ((-y - cy) / ry).atan2((-x - cx) / rx)); let mut da = a1 - a0; let full = std::f32::consts::TAU; if sweep && da < 0. { da += full; } if !sweep && da > 0. { da -= full; }
        let (mx, my) = (cs * cx - sn * cy + (o.0 + z.0) / 2., sn * cx + cs * cy + (o.1 + z.1) / 2.); let n = (da.abs() / (2. * (1. - (self.tol / rx.max(ry)).min(0.5)).acos())).ceil().clamp(1., 200.) as i32;
        for i in 1..=n { let (s, c) = (a0 + da * i as f32 / n as f32).sin_cos(); self.line(if i == n { z } else { (mx + cs * rx * c - sn * ry * s, my + sn * rx * c + cs * ry * s) }); }
    }
    pub fn close(&mut self) { if let Some(l) = self.v.last_mut() { l.1 = true; } }
    pub(crate) fn oval(&mut self, cx: f32, cy: f32, rx: f32, ry: f32) { if rx <= 0. || ry <= 0. { return; } self.start((cx + rx, cy)); self.arc(rx, ry, 0., false, true, (cx - rx, cy)); self.arc(rx, ry, 0., false, true, (cx + rx, cy)); self.close(); }
    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, rx: f32, ry: f32) {
        if w <= 0. || h <= 0. { return; } let (rx, ry) = (rx.clamp(0., w / 2.), ry.clamp(0., h / 2.)); self.start((x + rx, y));
        for (l, c) in [((x + w - rx, y), (x + w, y + ry)), ((x + w, y + h - ry), (x + w - rx, y + h)), ((x + rx, y + h), (x, y + h - ry)), ((x, y + ry), (x + rx, y))] { self.line(l); if rx > 0. && ry > 0. { self.arc(rx, ry, 0., false, true, c); } } self.close();
    }
    /// El atributo `d`. Si algo no se entiende, se queda con lo leído hasta ahí.
    pub fn read(&mut self, s: &[u8]) { let mut n = Nums(s); let _ = self.commands(&mut n); }
    fn commands(&mut self, n: &mut Nums) -> Option<()> {
        let (mut op, mut last, mut ctl) = (0u8, 0u8, (0., 0.));
        loop {
            n.skip(); let &c = n.0.first()?; if c.is_ascii_alphabetic() { op = c; n.0 = &n.0[1..]; } else if op | 32 == b'm' { op -= 1; } else if op | 32 == b'z' { return None; }   // más pares tras una M son rayas
            let o = self.at(); let rel = if op.is_ascii_lowercase() { o } else { (0., 0.) }; let k = op | 32; if self.v.is_empty() && k != b'm' { return None; } let add = |p: P| (p.0 + rel.0, p.1 + rel.1); let back = |yes: bool| if yes { (2. * o.0 - ctl.0, 2. * o.1 - ctl.1) } else { o };
            match k {
                b'm' => { let p = add(n.pair()?); self.start(p); } b'l' => { let p = add(n.pair()?); self.line(p); } b'h' => { let x = n.num()? + rel.0; self.line((x, o.1)); } b'v' => { let y = n.num()? + rel.1; self.line((o.0, y)); } b'z' => self.close(),
                b'c' => { let (a, b, z) = (add(n.pair()?), add(n.pair()?), add(n.pair()?)); self.curve(a, b, z); ctl = b; } b's' => { let a = back(matches!(last, b'c' | b's')); let (b, z) = (add(n.pair()?), add(n.pair()?)); self.curve(a, b, z); ctl = b; }
                b'q' => { let (c, z) = (add(n.pair()?), add(n.pair()?)); self.quad(c, z); ctl = c; } b't' => { let c = back(matches!(last, b'q' | b't')); let z = add(n.pair()?); self.quad(c, z); ctl = c; }
                b'a' => { let (rx, ry, turn) = (n.num()?, n.num()?, n.num()?); let (l, s) = (n.flag()?, n.flag()?); let z = add(n.pair()?); self.arc(rx, ry, turn, l, s, z); }
                _ => return None,
            }
            last = k; if self.n > POINTS { return None; }
        }
    }
    /// Recuadro: izquierda, arriba, ancho y alto.
    pub fn bounds(&self) -> [f32; 4] { let [l, t, r, b] = self.v.iter().flat_map(|s| &s.0).fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, p| [a[0].min(p.0), a[1].min(p.1), a[2].max(p.0), a[3].max(p.1)]); if r < l { [0.; 4] } else { [l, t, r - l, b - t] } }
    /// Su largo; y el punto que cae a esa distancia del principio.
    pub fn walk(&self, at: f32) -> (f32, P) {
        let (mut sum, mut p) = (0., self.v.first().map_or((0., 0.), |v| v.0[0])); let mut done = false;
        for (v, closed) in &self.v { for (&a, &b) in v.iter().zip(v[1..].iter().chain(closed.then_some(&v[0]))) { let l = (b.0 - a.0).hypot(b.1 - a.1); if !done && l > 0. { if at <= sum + l { let k = ((at - sum) / l).clamp(0., 1.); p = (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k); done = true; } else { p = b; } } sum += l; } } (sum, p)
    }
    /// Lo parte en rayas de los largos de `d`, empezando `off` más adelante.
    pub fn dash(&self, d: &[f32], off: f32) -> Path {
        let mut o = Path::new(self.tol); o.tips = self.tips.clone(); let sum: f32 = d.iter().sum(); if !(sum > self.tol) { return o; } let len = if d.len() % 2 == 1 { sum * 2. } else { sum };
        for (v, closed) in &self.v {
            let (mut i, mut left) = (0, off.rem_euclid(len)); while left >= d[i % d.len()] { left -= d[i % d.len()]; i += 1; } left = d[i % d.len()] - left; if i % 2 == 0 { o.start(v[0]); }
            for (&a, &b) in v.iter().zip(v[1..].iter().chain(closed.then_some(&v[0]))) { let l = (b.0 - a.0).hypot(b.1 - a.1); let mut at = 0.; while l - at > left { at += left; let p = (a.0 + (b.0 - a.0) * at / l, a.1 + (b.1 - a.1) * at / l); if i % 2 == 0 { o.line(p); } else { o.start(p); } i += 1; left = d[i % d.len()].max(self.tol / 4.); o.n += 1; if o.n > POINTS { return o; } } left -= l - at; if i % 2 == 0 { o.line(b); } }
        } o
    }
    /// El contorno de un trazo de ancho `w`: un polígono por raya, por unión y por punta; rellenos a la vez, se funden. `cap` y `join`: 0 recta, 1 redonda, 2 cuadrada o cortada.
    pub fn stroke(&self, w: f32, cap: u8, join: u8, limit: f32, out: &mut Vec<Vec<P>>) {
        let r = w / 2.; let k = (std::f32::consts::PI / (1. - (self.tol / r).min(0.3)).acos()).ceil().clamp(8., 64.) as i32; let disc = |c: P| (0..k).map(|i| { let (s, n) = (std::f32::consts::TAU * i as f32 / k as f32).sin_cos(); (c.0 + r * n, c.1 + r * s) }).collect::<Vec<_>>();
        for (v, closed) in &self.v {
            let mut p: Vec<P> = Vec::with_capacity(v.len() + 1); for &q in v { if p.last().is_none_or(|l| (l.0 - q.0).abs() + (l.1 - q.1).abs() > 1e-6) { p.push(q); } } let closed = *closed && p.len() > 1; if closed && p[0] != p[p.len() - 1] { let q = p[0]; p.push(q); }
            if p.len() < 2 { match cap { 1 => out.push(disc(p[0])), 2 => { let (x, y) = p[0]; out.push(vec![(x - r, y - r), (x + r, y - r), (x + r, y + r), (x - r, y + r)]); } _ => {} } continue; }
            let dir: Vec<P> = p.windows(2).map(|s| { let (x, y) = (s[1].0 - s[0].0, s[1].1 - s[0].1); let l = x.hypot(y); (x / l * r, y / l * r) }).collect(); let n = dir.len();
            for (i, &(x, y)) in dir.iter().enumerate() {
                let (mut a, mut b) = (p[i], p[i + 1]); if cap == 2 && !closed { if i == 0 { a = (a.0 - x, a.1 - y); } if i == n - 1 { b = (b.0 + x, b.1 + y); } } out.push(vec![(a.0 + y, a.1 - x), (b.0 + y, b.1 - x), (b.0 - y, b.1 + x), (a.0 - y, a.1 + x)]);
                let Some(&(u, v)) = dir.get(i + 1).or(if closed { Some(&dir[0]) } else { None }) else { continue }; let c = p[i + 1]; let (cross, dot) = (x * v - y * u, x * u + y * v); if cross.abs() < r * r * 1e-4 && dot > 0. { continue; }
                if (join == 1 && dot < r * r * 0.97) || (dot < r * r * 0.7 && self.tips.contains(&c)) { out.push(disc(c)); continue; } let s = if cross > 0. { 1. } else { -1. }; let (q, z) = ((c.0 + y * s, c.1 - x * s), (c.0 + v * s, c.1 - u * s)); let mut t = vec![c, q];
                let cos = dot / (r * r); if join == 0 && (1. + cos) * limit * limit >= 2. { let k = 1. / (1. + cos); t.push((c.0 + (y + v) * s * k, c.1 - (x + u) * s * k)); } t.push(z); out.push(t);
            }
            if cap == 1 && !closed { out.push(disc(p[0])); out.push(disc(p[n])); }
        }
    }
}
/// El atributo `transform`.
fn transform(s: &[u8]) -> M {
    let (mut m, mut p) = (UNIT, 0);
    while let Some(o) = s.findc(b'(', p) {
        let e = s.findc(b')', o).unwrap_or(s.len()); let v = nums(&s[o + 1..e]); let g = |i: usize| v.get(i).copied(); let x = g(0).unwrap_or(0.); let name = s[p..o].trim_ascii_end(); let name = &name[name.iter().rposition(|c| !c.is_ascii_alphabetic()).map_or(0, |i| i + 1)..]; p = (e + 1).min(s.len());
        let t = sw!(atom(name);
            "matrix" => match v[..] { [a, b, c, d, e, f] => [a, b, c, d, e, f], _ => return m }, "translate" => [1., 0., 0., 1., x, g(1).unwrap_or(0.)], "scale" => [g(0).unwrap_or(1.), 0., 0., g(1).or(g(0)).unwrap_or(1.), 0., 0.],
            "rotate" => { let (s, c) = x.to_radians().sin_cos(); let (cx, cy) = (g(1).unwrap_or(0.), g(2).unwrap_or(0.)); [c, s, -s, c, cx - c * cx + s * cy, cy - s * cx - c * cy] }, "skewx" => [1., 0., x.to_radians().tan(), 1., 0., 0.], "skewy" => [1., x.to_radians().tan(), 0., 1., 0., 0.], _ => continue);
        m = mul(&m, &t);
    } m
}
pub fn view_box(s: &[u8]) -> Option<[f32; 4]> { match nums(s)[..] { [x, y, w, h] if w > 0. && h > 0. => Some([x, y, w, h]), _ => None } }
/// Encaja el recuadro del dibujo en `w` por `h`, según `preserveAspectRatio`.
fn fit([x, y, bw, bh]: [f32; 4], w: f32, h: f32, how: &[u8]) -> M {
    let (mut sx, mut sy) = (w / bw, h / bh); if how.has(b"none") { return [sx, 0., 0., sy, -x * sx, -y * sy]; } let k = if how.has(b"slice") { sx.max(sy) } else { sx.min(sy) }; (sx, sy) = (k, k);
    let side = |min: bool, max: bool| if min { 0. } else if max { 1. } else { 0.5 }; [sx, 0., 0., sy, (w - bw * k) * side(how.has(b"xMin"), how.has(b"xMax")) - x * k, (h - bh * k) * side(how.has(b"YMin"), how.has(b"YMax")) - y * k]
}

// ---------- relleno ----------
/// Con qué se pinta: un color o un degradado. Los colores, ya multiplicados por su opacidad.
enum Dye { Flat(u32), Blend { lut: Vec<u32>, m: M, round: bool, spread: u8 } }
pub(crate) fn times(c: u32, a: u32) -> u32 { let f = |v: u32| { let v = v * a + 0x80_0080; (v + (v >> 8 & 0xFF_00FF)) >> 8 & 0xFF_00FF }; f(c & 0xFF_00FF) | f(c >> 8 & 0xFF_00FF) << 8 }
fn soak(c: u32, a: f32) -> u32 { let a = ((c >> 24) as f32 * a.clamp(0., 1.) + 0.5) as u32; times(c | 0xFF00_0000, a) }
struct Edge { y0: f32, y1: f32, x: f32, k: f32, dir: i32 }
/// Recorre lo que tapan unos polígonos, en puntos de pantalla: `f(fila, columna, cobertura de 0 a 255 de ahí en adelante)`.
pub(crate) fn cover<'a>(polys: impl Iterator<Item = &'a [P]>, m: Option<&M>, even: bool, w: usize, h: usize, mut f: impl FnMut(usize, usize, &[u8])) {
    let mut l: Vec<Edge> = vec![]; let (mut top, mut bot, mut left, mut right) = (h as f32, 0f32, w as f32, 0f32);
    for p in polys {
        let q = |p: P| m.map_or(p, |m| to(m, p)); let mut a = q(*p.last().unwrap()); let turned = m.is_none() && p.iter().zip(p[1..].iter().chain(&p[..1])).map(|(a, b)| a.0 * b.1 - a.1 * b.0).sum::<f32>() < 0.;
        for &b in p { let b = q(b); if a.1 != b.1 && a.0.is_finite() && b.0.is_finite() && a.1.is_finite() && b.1.is_finite() { let (t, u, dir) = if a.1 < b.1 { (a, b, 1) } else { (b, a, -1) }; if u.1 > 0. && t.1 < h as f32 { l.push(Edge { y0: t.1, y1: u.1, x: t.0, k: (u.0 - t.0) / (u.1 - t.1), dir: if turned { -dir } else { dir } }); top = top.min(t.1); bot = bot.max(u.1); left = left.min(t.0.min(u.0)); right = right.max(t.0.max(u.0)); } } a = b; }
    }
    if l.is_empty() || right <= 0. || left >= w as f32 { return; } l.sort_unstable_by(|a, b| a.y0.total_cmp(&b.y0)); let (r0, r1) = (top.max(0.) as usize, (bot.ceil() as usize).min(h)); let (c0, c1) = (left.max(0.) as usize, (right.ceil() as usize).min(w)); if c1 <= c0 { return; }
    let subs = if r1 - r0 <= 64 { 16 } else { 8 }; let each = 1. / subs as f32; let (mut acc, mut row, mut on, mut next, mut xs) = (vec![0f32; c1 - c0 + 2], vec![0u8; c1 - c0], Vec::<usize>::new(), 0, Vec::<(f32, i32)>::new()); let max = (c1 - c0) as f32; let mut work = 100_000_000usize;   // un trayecto hecho para tardar horas se queda a medias
    for r in r0..r1 {
        while next < l.len() && l[next].y0 < r as f32 + 1. { on.push(next); next += 1; } on.retain(|&i| l[i].y1 > r as f32); if on.is_empty() { continue; } work = work.saturating_sub(on.len() * subs); if work == 0 { return; }
        let (mut lo, mut hi) = (usize::MAX, 0);
        for s in 0..subs {
            let y = r as f32 + (s as f32 + 0.5) * each; xs.clear(); xs.extend(on.iter().map(|&i| &l[i]).filter(|e| e.y0 <= y && e.y1 > y).map(|e| (e.x + (y - e.y0) * e.k - c0 as f32, e.dir))); xs.sort_unstable_by(|a, b| a.0.total_cmp(&b.0)); let mut turn = 0;
            for &(x, d) in &xs { let was = if even { turn & 1 != 0 } else { turn != 0 }; turn += d; let now = if even { turn & 1 != 0 } else { turn != 0 }; if was != now { let x = x.clamp(0., max); let i = x as usize; let t = x - i as f32; let v = if now { each } else { -each }; acc[i] += v * (1. - t); acc[i + 1] += v * t; lo = lo.min(i); hi = hi.max(i + 2); } }
        }
        if lo >= hi { continue; } let mut sum = 0f32; for (o, v) in row[lo..hi.min(c1 - c0)].iter_mut().zip(&mut acc[lo..]) { sum += *v; *v = 0.; *o = (sum * 255. + 0.5) as u8; } for v in &mut acc[c1 - c0..] { *v = 0.; } if lo < c1 - c0 { f(r, c0 + lo, &row[lo..hi.min(c1 - c0)]); }   // solo lo que toca: una raya larga y fina no recorre todo su cuadro
    }
}

// ---------- el dibujo ----------
struct Pen<'a> { d: &'a Dom, sty: &'a Styles, env: Env, out: Vec<u32>, w: usize, h: usize, /** lo que deja ver el recorte actual */ clip: Option<Vec<u8>>, /** al recortar solo importa la forma */ shape: Option<Vec<u8>>, /** puntos que aún se pueden pintar */ ink: usize, unit: f32, /** dentro de un `<use>`: el estilo lo hereda de donde se usa, no de donde está escrito */ used: bool, left: usize, box_: P }
/// El identificador de un `url(#nombre)`.
fn link(s: &[u8]) -> Option<u32> { let s = s.trim_ascii(); let s = s.strip_prefix(b"url(")?; let s = &s[..s.findc(b')', 0)?]; Some(exact(s.trim_ascii().unquote().strip_prefix(b"#")?) as u32) }
impl<'a> Pen<'a> {
    fn look(&self, n: Id, par: &Style) -> Style { if !self.used { if let Some(&[i, ..]) = self.sty.of.get(n as usize) { if i != NONE { let mut s = self.sty.v[i as usize]; s.i.font_px /= self.unit; s.i.letter /= self.unit; return s; } } } css::loose(&self.env, self.d, n, par) }
    fn find(&self, id: u32) -> Option<Id> { if id == 0 { return None; } self.d.all(DOC).find(|&n| self.d.n[n].id as u32 == id) }
    fn num(&self, n: Id, k: Atom, whole: f32) -> f32 { len(self.d.attr(n, k), whole).unwrap_or(0.) }
    /// Una propiedad escrita como atributo o en `style`; con `up`, también en los de fuera.
    fn prop(&self, n: Id, name: &str, up: bool) -> &'a [u8] {
        for u in self.d.up(n).take(if up { 40 } else { 1 }) { let s = self.d.attr(u, a!("style")); let mut p = 0; while let Some(i) = s.find(name.as_bytes(), p) { p = i + name.len(); let r = s[p..].trim_ascii_start(); if (i == 0 || matches!(s[i - 1], b';' | b' ')) && r.first() == Some(&b':') { return r[1..r.findc(b';', 0).unwrap_or(r.len())].trim_ascii(); } } let v = self.d.attr(u, atom(name.as_bytes())); if !v.is_empty() { return v; } } &[]
    }
    fn href(&self, n: Id) -> &'a [u8] { let v = self.d.attr(n, a!("href")); if v.is_empty() { self.d.attr(n, a!("xlink:href")) } else { v } }
    fn kids(&mut self, n: Id, s: &Style, m: &M, deep: u32) { let mut c = self.d.n[n].first; while c != NONE { if self.d.n[c].tag != 0 { self.node(c, s, m, deep + 1); } c = self.d.n[c].next; } }
    /// Lo de dentro de un `<svg>` o un `<symbol>`, que tienen sus propias medidas.
    fn inner(&mut self, n: Id, s: &Style, m: &M, w: f32, h: f32, deep: u32) { let vb = view_box(self.d.attr(n, a!("viewbox"))); let m = vb.map_or(*m, |v| mul(m, &fit(v, w, h, self.d.attr(n, a!("preserveaspectratio"))))); let keep = std::mem::replace(&mut self.box_, vb.map_or((w, h), |v| (v[2], v[3]))); self.kids(n, s, &m, deep); self.box_ = keep; }
    fn node(&mut self, n: Id, par: &Style, m: &M, deep: u32) {
        let d = self.d; let tag = d.n[n].tag; if self.left == 0 || self.ink == 0 || deep > 40 { return; } self.left -= 1;
        let drawn = is!(tag, "path" | "rect" | "circle" | "ellipse" | "line" | "polyline" | "polygon" | "text"); if !drawn && !is!(tag, "g" | "a" | "svg" | "use" | "switch") { return; }
        let s = self.look(n, par); if s.display == Display::None { return; } let t = d.attr(n, a!("transform")); let m = &if t.is_empty() { *m } else { mul(m, &transform(t)) }; let (bw, bh) = self.box_; let side = (bw + bh) / 2.;
        let keep = [self.prop(n, "clip-path", false), self.prop(n, "mask", false)].into_iter().find_map(link).and_then(|id| self.find(id)).and_then(|c| self.cut(c, m, deep)).map(|v| self.clip.replace(v));
        sw!(tag;
            "g" | "a" => self.kids(n, &s, m, deep), "switch" => if let Some(c) = d.kids(n).find(|&c| d.n[c].tag != 0) { self.node(c, &s, m, deep + 1); },
            "svg" => { let g = |k: Atom, whole: f32| len(d.attr(n, k), whole).unwrap_or(whole); let (w, h) = (g(a!("width"), bw), g(a!("height"), bh)); let at = [1., 0., 0., 1., self.num(n, a!("x"), bw), self.num(n, a!("y"), bh)]; self.inner(n, &s, &mul(m, &at), w, h, deep); },
            "use" => if let Some(o) = self.href(n).strip_prefix(b"#").and_then(|i| self.find(exact(i) as u32)) {   // límite: solo dibujos de la misma página, no de otro archivo
                let m = mul(m, &[1., 0., 0., 1., self.num(n, a!("x"), bw), self.num(n, a!("y"), bh)]); let was = std::mem::replace(&mut self.used, true);
                if is!(d.n[o].tag, "symbol" | "svg") { let t = self.look(o, &s); let g = |k: Atom, whole: f32| len(d.attr(n, k), whole).or_else(|| len(d.attr(o, k), whole)).unwrap_or(whole); let (w, h) = (g(a!("width"), bw), g(a!("height"), bh)); self.inner(o, &t, &m, w, h, deep + 1); } else { self.node(o, &s, &m, deep + 1); } self.used = was;
            },
            "text" => self.text(n, &s, m, deep),
            _ => {
                let mut p = Path::new(0.05 / det(m).abs().sqrt().max(1e-6)); let g = |k: Atom, whole: f32| len(d.attr(n, k), whole).unwrap_or(0.);
                sw!(tag;
                    "path" => p.read(d.attr(n, a!("d"))), "circle" => { let r = g(a!("r"), side); p.oval(g(a!("cx"), bw), g(a!("cy"), bh), r, r); }, "ellipse" => p.oval(g(a!("cx"), bw), g(a!("cy"), bh), g(a!("rx"), bw), g(a!("ry"), bh)),
                    "rect" => { let r = |k: Atom, whole: f32| len(d.attr(n, k), whole); let (rx, ry) = (r(a!("rx"), bw), r(a!("ry"), bh)); p.rect(g(a!("x"), bw), g(a!("y"), bh), g(a!("width"), bw), g(a!("height"), bh), rx.or(ry).unwrap_or(0.), ry.or(rx).unwrap_or(0.)); },
                    "line" => { p.start((g(a!("x1"), bw), g(a!("y1"), bh))); p.line((g(a!("x2"), bw), g(a!("y2"), bh))); }, _ => { for (i, q) in nums(d.attr(n, a!("points"))).chunks_exact(2).enumerate() { let q = (q[0], q[1]); if i == 0 { p.start(q); } else { p.line(q); } } if is!(tag, "polygon") { p.close(); } });
                self.left = self.left.saturating_sub(p.n / 200); self.paint(n, &s, &p, m);   // los puntos también gastan: un trayecto enorme copiado mil veces
            });
        if let Some(old) = keep { self.clip = old; }
    }
    /// Lo que deja ver un `<clipPath>` (su forma) o un `<mask>` (lo claro que sea lo que lleva dentro).
    fn cut(&mut self, c: Id, m: &M, deep: u32) -> Option<Vec<u8>> {
        let mask = is!(self.d.n[c].tag, "mask"); let unit = self.d.attr(c, if mask { a!("maskcontentunits") } else { a!("clippathunits") }); if self.shape.is_some() || deep > 30 || unit == b"objectBoundingBox" { return None; } self.ink = self.ink.saturating_sub(self.w * self.h);
        let m = mul(m, &transform(self.d.attr(c, a!("transform")))); let was = std::mem::replace(&mut self.used, true); let old = self.clip.take(); let mut v = if mask {
            let out = std::mem::replace(&mut self.out, vec![0; self.w * self.h]); let s = self.look(c, &Style::INITIAL); self.kids(c, &s, &m, deep); std::mem::replace(&mut self.out, out).into_iter().map(|p| (((p >> 16 & 255) * 54 + (p >> 8 & 255) * 183 + (p & 255) * 19) >> 8) as u8).collect()
        } else { self.shape = Some(vec![0; self.w * self.h]); self.kids(c, &Style::INITIAL, &m, deep); self.shape.take().unwrap() };
        self.used = was; if let Some(o) = &old { for (a, b) in v.iter_mut().zip(o) { *a = (*a as u32 * *b as u32 / 255) as u8; } } self.clip = old; Some(v)
    }
    fn lay<'p>(&mut self, polys: impl Iterator<Item = &'p [P]>, m: Option<&M>, even: bool, dye: &Dye) {
        let (w, out, clip, ink) = (self.w, &mut self.out, &self.clip, &mut self.ink); if let Some(s) = &mut self.shape { cover(polys, m, even, w, self.h, |y, x, c| for (o, &c) in s[y * w + x..].iter_mut().zip(c) { *o = (*o).max(c); }); return; }
        cover(polys, m, even, w, self.h, |y, x, c| {
            *ink = ink.saturating_sub(c.len()); let at = y * w + x; let k = clip.as_ref().map(|k| &k[at..at + c.len()]);
            for (i, (o, &c)) in out[at..].iter_mut().zip(c).enumerate() {
                if c == 0 { continue; } let c = k.map_or(c as u32, |k| k[i] as u32 * c as u32 / 255);
                let p = match dye { Dye::Flat(p) => *p, Dye::Blend { lut, m, round, spread } => { let (u, v) = to(m, ((x + i) as f32 + 0.5, y as f32 + 0.5)); let t = if *round { u.hypot(v) } else { u }; let t = match spread { 1 => t.rem_euclid(1.), 2 => 1. - (t.rem_euclid(2.) - 1.).abs(), _ => t }; lut[(t.clamp(0., 1.) * 255. + 0.5) as usize] } };
                let p = if c == 255 { p } else { times(p, c) }; *o = if p >> 24 == 255 { p } else { p + times(*o, 255 - (p >> 24)) };
            }
        });
    }
    fn dye(&self, k: &Paint, s: &Style, a: f32, m: &M, b: [f32; 4]) -> Option<Dye> {
        if self.shape.is_some() { return (k.c >> 24 != 0 || k.id != 0).then_some(Dye::Flat(0)); }
        if k.id != 0 { if let Some(g) = self.find(k.id).filter(|&g| is!(self.d.n[g].tag, "lineargradient" | "radialgradient")) { return self.blend(g, a, m, b); } } let c = if k.c == CUR { s.i.color } else { k.c }; (c >> 24 != 0 && a > 0.).then(|| Dye::Flat(soak(c, a)))
    }
    fn blend(&self, g: Id, a: f32, m: &M, [bx, by, bw, bh]: [f32; 4]) -> Option<Dye> {
        let d = self.d; let mut line = vec![g]; while line.len() < 6 { match self.href(line[line.len() - 1]).strip_prefix(b"#").and_then(|i| self.find(exact(i) as u32)) { Some(o) if !line.contains(&o) => line.push(o), _ => break } }   // lo que no dice uno lo dice el que cita
        let get = |k: Atom| line.iter().map(|&n| d.attr(n, k)).find(|v| !v.is_empty()).unwrap_or(&[]); let own = line.iter().copied().find(|&n| d.kids(n).any(|c| is!(d.n[c].tag, "stop")))?;
        let mut stops: Vec<(f32, u32)> = vec![]; for c in d.kids(own).filter(|&c| is!(d.n[c].tag, "stop")).take(256) { let s = self.look(c, &Style::INITIAL); let k = if s.bg == 0 && self.prop(c, "stop-color", false).is_empty() { 0xFF00_0000 } else { s.bg }; let at = len(d.attr(c, a!("offset")), 1.).unwrap_or(0.).clamp(0., 1.).max(stops.last().map_or(0., |l| l.0)); stops.push((at, soak(k, s.shrink * a))); }   // en una parada, `bg` y `shrink` son su color y su opacidad
        let last = stops.last()?.1; if stops.len() == 1 { return Some(Dye::Flat(last)); } let user = get(a!("gradientunits")) == b"userSpaceOnUse"; let (w, h) = if user { self.box_ } else { (1., 1.) }; let v = |k: Atom, whole: f32, or: f32| len(get(k), whole).unwrap_or(or * whole);
        let round = is!(d.n[g].tag, "radialgradient"); let g = if round { let r = v(a!("r"), if user { (w + h) / 2. } else { 1. }, 0.5); [r, 0., 0., r, v(a!("cx"), w, 0.5), v(a!("cy"), h, 0.5)] } else { let (x, y) = (v(a!("x1"), w, 0.), v(a!("y1"), h, 0.)); let (dx, dy) = (v(a!("x2"), w, 1.) - x, v(a!("y2"), h, 0.) - y); [dx, dy, -dy, dx, x, y] };   // límite: el foco de los redondos, siempre en el centro
        let mut t = if user { *m } else { mul(m, &[bw, 0., 0., bh, bx, by]) }; t = mul(&t, &transform(get(a!("gradienttransform")))); let Some(m) = undo(&mul(&t, &g)) else { return Some(Dye::Flat(last)) };
        let mut i = 0; let lut = (0..256).map(|k| { let t = k as f32 / 255.; while i + 1 < stops.len() && stops[i + 1].0 <= t { i += 1; } let (a, b) = (stops[i], stops[(i + 1).min(stops.len() - 1)]); if t <= a.0 || b.0 <= a.0 { return a.1; } let q = ((t - a.0) / (b.0 - a.0) * 255. + 0.5) as u32; times(a.1, 255 - q) + times(b.1, q) }).collect();
        Some(Dye::Blend { lut, m, round, spread: match get(a!("spreadmethod")) { b"repeat" => 1, b"reflect" => 2, _ => 0 } })
    }
    fn paint(&mut self, n: Id, s: &Style, p: &Path, m: &M) {
        if !s.i.visible || p.v.is_empty() { return; } let (i, b) = (&s.i, p.bounds());
        if let Some(k) = self.dye(&i.fill, s, i.alpha * i.fill_a, m, b) { let even = i.pen & 1 != 0 || (self.shape.is_some() && self.prop(n, "clip-rule", true) == b"evenodd"); self.lay(p.v.iter().map(|v| &v.0[..]), Some(m), even, &k); }
        if i.stroke_w > 0. && self.shape.is_none() { if let Some(k) = self.dye(&i.stroke, s, i.alpha * i.stroke_a, m, b) {
            let dash: Vec<f32> = nums(self.prop(n, "stroke-dasharray", true)).into_iter().map(|v| v.max(0.)).take(32).collect(); let cut; let p = if dash.is_empty() { p } else { cut = p.dash(&dash, len(self.prop(n, "stroke-dashoffset", true), 1.).unwrap_or(0.)); &cut };
            let limit = len(self.prop(n, "stroke-miterlimit", true), 1.).unwrap_or(4.); let mut o = vec![]; let many = p.n > 20_000; p.stroke(i.stroke_w, i.pen >> 1 & 3, if many { 2 } else { i.pen >> 3 & 3 }, limit, &mut o); for v in &mut o { for q in v { *q = to(m, *q); } } self.lay(o.iter().map(|v| &v[..]), None, false, &k);
        } }
    }
    fn text(&mut self, n: Id, s: &Style, m: &M, deep: u32) {
        struct Bit { p: Path, w: f32, dy: f32, s: Style } let (mut at, mut dy, mut l) = ((self.num(n, a!("x"), self.box_.0), self.num(n, a!("y"), self.box_.1)), 0., Vec::<Bit>::new());
        let flush = |z: &mut Self, l: &mut Vec<Bit>, at: &mut P| { let w: f32 = l.iter().map(|b| b.w).sum(); let mut x = at.0 - match z.prop(n, "text-anchor", true) { b"middle" => w / 2., b"end" => w, _ => 0. }; for b in l.drain(..) { z.paint(n, &b.s, &b.p, &mul(m, &[1., 0., 0., 1., x, at.1 + b.dy])); x += b.w; } at.0 = x; };
        let mut todo: Vec<(Id, Style, u32)> = self.d.kids(n).map(|c| (c, *s, deep)).collect(); todo.reverse(); let mut gap = true; at.0 += self.num(n, a!("dx"), 1.); dy += self.num(n, a!("dy"), 1.);
        while let Some((c, s, deep)) = todo.pop() {
            if self.left == 0 || deep > 40 { return; } self.left -= 1;
            if self.d.n[c].tag != 0 {
                if !is!(self.d.n[c].tag, "tspan" | "a" | "textpath") { continue; } let s = self.look(c, &s); if s.display == Display::None { continue; } let (x, y) = (self.d.attr(c, a!("x")), self.d.attr(c, a!("y")));
                if !x.is_empty() || !y.is_empty() { flush(self, &mut l, &mut at); if let Some(v) = len(x, self.box_.0) { at.0 = v; } if let Some(v) = len(y, self.box_.1) { at.1 = v; dy = 0.; } gap = true; } dy += self.num(c, a!("dy"), 1.); let dx = self.num(c, a!("dx"), 1.); if dx != 0. { l.push(Bit { p: Path::new(1.), w: dx, dy, s }); }
                let k: Vec<_> = self.d.kids(c).map(|c| (c, s, deep + 1)).collect(); todo.extend(k.into_iter().rev()); continue;
            }
            let t = self.d.text_of(c).text(); let mut o = String::new(); for ch in t.chars().take(4000) { if ch.is_whitespace() { if !gap { o.push(' '); } gap = true; } else { o.push(ch); gap = false; } } if o.is_empty() { continue; }
            const BIG: i32 = 64; let k = s.i.font_px / BIG as f32; let (v, w) = font_at(s.i.family, BIG, s.i.weight, s.i.italic).outline(&o); let mut p = Path::new(1.); p.v = v.into_iter().map(|v| (v.into_iter().map(|q| (q.0 * k, q.1 * k)).collect(), true)).collect(); l.push(Bit { p, w: w * k + s.i.letter * o.chars().count() as f32, dy, s });
        }
        flush(self, &mut l, &mut at);
    }
}
/// Dibuja un `<svg>` de una página que ocupa `size` puntos de pantalla: solo el trozo `win`. `unit`: puntos de pantalla por cada uno del dibujo si no dice sus medidas.
pub fn draw(d: &Dom, sty: &Styles, root: Id, size: P, win: Rect, unit: f32) -> Vec<u32> {
    let (w, h) = ((win[2] - win[0]).max(0) as usize, (win[3] - win[1]).max(0) as usize); let mut p = Pen { d, sty, env: Env { s: 1., vw: size.0, vh: size.1, rem: 16., paper: false, cq: [0.; 2] }, ink: 800_000_000, unit, out: vec![0; w * h], w, h, clip: None, shape: None, used: false, left: 20_000, box_: (size.0 / unit, size.1 / unit) };
    let s = p.look(root, &Style::INITIAL); let at = [1., 0., 0., 1., -win[0] as f32, -win[1] as f32];
    if view_box(d.attr(root, a!("viewbox"))).is_some() { p.inner(root, &s, &at, size.0, size.1, 0); } else { p.kids(root, &s, &mul(&at, &[unit, 0., 0., unit, 0., 0.]), 0); } p.out
}

// ---------- archivos sueltos ----------
/// Dónde empieza el `<svg>`: delante solo puede haber la cabecera XML, comentarios y el tipo de documento.
fn start(b: &[u8]) -> Option<usize> {
    let mut p = if b.starts_with(b"\xEF\xBB\xBF") { 3 } else { 0 };
    loop {
        while b.get(p)?.is_ascii_whitespace() { p += 1; } let r = &b[p..]; if r.starts_with(b"<svg") { return r.get(4).filter(|c| c.is_ascii_whitespace() || matches!(c, b'>' | b'/')).map(|_| p); }
        p += if r.starts_with(b"<?") { r.find(b"?>", 0)? + 2 } else if r.starts_with(b"<!--") { r.find(b"-->", 4)? + 3 } else if r.starts_with(b"<!") { let e = r.findc(b'>', 0)?; if r[..e].contains(&b'[') { let k = r.findc(b']', 0)?; r.findc(b'>', k)? + 1 } else { e + 1 } } else { return None };
    }
}
/// Medidas de un archivo SVG; nada si no lo es.
pub fn size(b: &[u8]) -> Option<(u32, u32)> {
    let o = start(b)?; let (mut e, mut q) = (o, 0); while e < b.len() { let c = b[e]; if q != 0 { if c == q { q = 0; } } else if matches!(c, b'"' | b'\'') { q = c; } else if c == b'>' { break; } e += 1; }
    let r = html::parse([&b[o..e], b">"].concat(), ""); let d = &r.dom; let n = d.all(DOC).find(|&n| is!(d.n[n].tag, "svg"))?; let v = view_box(d.attr(n, a!("viewbox"))); let g = |k: Atom| Some(d.attr(n, k)).filter(|s| !s.ends_with(b"%")).and_then(|s| len(s, 0.)).filter(|&x| x > 0.);
    let (w, h) = match (g(a!("width")), g(a!("height")), v) { (Some(w), Some(h), _) => (w, h), (Some(w), None, Some(v)) => (w, w * v[3] / v[2]), (None, Some(h), Some(v)) => (h * v[2] / v[3], h), (_, _, Some(v)) => (v[2], v[3]), (w, h, _) => (w.unwrap_or(300.), h.unwrap_or(150.)) };
    let k = |v: f32| v.round().clamp(1., 60_000.) as u32; Some((k(w), k(h)))
}
/// Lo dibuja a `w` por `h`, con los colores ya multiplicados por su opacidad.
pub fn decode(b: &[u8], w: i32, h: i32) -> Option<Vec<u32>> {
    let (o, (sw, sh)) = (start(b)?, size(b)?); let r = html::parse(b[o..].to_vec(), ""); let mut d = r.dom; let root = d.all(DOC).find(|&n| is!(d.n[n].tag, "svg"))?; let env = Env { s: 1., vw: w as f32, vh: h as f32, rem: 16., paper: false, cq: [0.; 2] };
    let sty = if r.sheets.is_empty() { Styles::default() } else { css::compute(&d, &r.sheets, &[], &[], "", env, &mut css::Parsed::default(), &mut Default::default(), &mut Default::default()) }; if d.attr(root, a!("viewbox")).is_empty() { d.set_attr(root, a!("viewbox"), format!("0 0 {sw} {sh}").as_bytes()); }
    Some(draw(&d, &sty, root, (w as f32, h as f32), [0, 0, w, h], 1.))
}
