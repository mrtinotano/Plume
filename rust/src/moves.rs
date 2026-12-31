//! Lo que se mueve: transformaciones, transiciones y animaciones.
//! La opacidad y las transformaciones se ponen al pintar, sin tocar estilos ni colocación. Lo demás vuelve a calcular solo el elemento que cambia.
use crate::css::{self, Calc, Env, Len, Parsed, Style, Styles, fn_args, len_of, parse_num, scan_to, split};
use crate::html::Dom;
use crate::layout::{Lay, Ty};
use crate::svg::{M, mul, to};
use crate::util::*;
use crate::sw;
use std::borrow::Cow;
use std::rc::Rc;

// ---------- transformaciones ----------
const ONE: M = [1., 0., 0., 1., 0., 0.];
/// Los trozos de `Style::tr`, y detrás el punto de giro.
pub fn slot_of(p: Atom) -> Option<usize> { sw!(p; "translate" => Some(0), "rotate" => Some(1), "scale" => Some(2), "transform" => Some(3), "transform-origin" => Some(4), _ => None) }
/// Un paso de una transformación. `Flip`: un giro en 3D, visto de frente (en vertical si es cierto).
// límite: el 3D se aplana elemento a elemento, sin perspectiva ni caras ocultas
#[derive(Clone, Copy, PartialEq)]
enum F { Move(Len, Len), Grow(f32, f32), Turn(f32), Skew(f32, f32), Flip(f32, bool), Any(M) }
impl F {
    fn m(&self, (w, h): (f32, f32)) -> M { match *self { F::Move(x, y) => [1., 0., 0., 1., x.at(w), y.at(h)], F::Grow(x, y) => [x, 0., 0., y, 0., 0.], F::Turn(a) => [a.cos(), a.sin(), -a.sin(), a.cos(), 0., 0.], F::Skew(x, y) => [1., y.tan(), x.tan(), 1., 0., 0.], F::Flip(a, true) => [a.cos(), 0., 0., 1., 0., 0.], F::Flip(a, _) => [1., 0., 0., a.cos(), 0., 0.], F::Any(m) => m } }
    fn like(&self, o: &F) -> bool { match (self, o) { (F::Any(_), _) | (_, F::Any(_)) => false, (F::Flip(_, a), F::Flip(_, b)) => a == b, _ => std::mem::discriminant(self) == std::mem::discriminant(o) } }
    /// El mismo paso, sin hacer nada.
    fn rest(&self) -> F { let z = Len::px(0.); match *self { F::Move(..) => F::Move(z, z), F::Grow(..) => F::Grow(1., 1.), F::Turn(_) => F::Turn(0.), F::Skew(..) => F::Skew(0., 0.), F::Flip(_, v) => F::Flip(0., v), F::Any(_) => F::Any(ONE) } }
    fn mix(&self, o: &F, t: f32) -> F { let f = |a: f32, b: f32| a + (b - a) * t; let l = |a: Len, b: Len| Len { px: f(a.px, b.px), pct: f(a.pct, b.pct), ..css::ZERO }; match (*self, *o) { (F::Move(a, b), F::Move(c, d)) => F::Move(l(a, c), l(b, d)), (F::Grow(a, b), F::Grow(c, d)) => F::Grow(f(a, c), f(b, d)), (F::Turn(a), F::Turn(b)) => F::Turn(f(a, b)), (F::Skew(a, b), F::Skew(c, d)) => F::Skew(f(a, c), f(b, d)), (F::Flip(a, v), F::Flip(b, _)) => F::Flip(f(a, b), v), _ => *o } }
}
fn angle(c: &Env, v: &[u8]) -> f32 { crate::grad::turns(c, v).unwrap_or(0.) * std::f32::consts::TAU }
/// Los pasos de uno de los cuatro primeros trozos.
fn steps(c: &Env, k: usize, v: &[u8], em: f32) -> Vec<F> {
    let v = v.trim_ascii(); if v.is_empty() || ieq(v, b"none") { return vec![]; } let l = |v: Option<&&[u8]>| v.and_then(|v| len_of(c, v, em)).unwrap_or(Len::px(0.)); let n = |v: &[u8]| parse_num(c, v, 1.);
    let w = split(v, b' '); match k { 0 => return vec![F::Move(l(w.first()), l(w.get(1)))], 1 => { let a = angle(c, w.iter().find(|x| x.at(0).is_ascii_digit() || matches!(x.at(0), b'-' | b'.' | b'c')).unwrap_or(&w[0])); return vec![if w.iter().any(|x| ieq(x, b"x")) { F::Flip(a, false) } else if w.iter().any(|x| ieq(x, b"y")) { F::Flip(a, true) } else { F::Turn(a) }]; } 2 => return vec![F::Grow(n(w[0]), n(w.get(1).unwrap_or(&w[0])))], _ => {} }
    let (mut o, mut p) = (vec![], 0); while let Some(b) = v.findc(b'(', p) {
        let e = scan_to(v, b + 1, b")"); let name = v.cut(p, b).trim_ascii(); let a = split(v.cut(b + 1, e), b','); p = (e + 1).min(v.len()); let g = |i: usize| a.get(i).map_or(0., |x| parse_num(c, x, 0.)); if a.is_empty() || o.len() > 60 { continue; }
        o.push(sw!(atom(name);
            "translate" | "translate3d" => F::Move(l(a.first()), l(a.get(1))), "translatex" => F::Move(l(a.first()), Len::px(0.)), "translatey" => F::Move(Len::px(0.), l(a.first())),
            "scale" | "scale3d" => F::Grow(n(a[0]), n(a.get(1).unwrap_or(&a[0]))), "scalex" => F::Grow(n(a[0]), 1.), "scaley" => F::Grow(1., n(a[0])), "rotate" | "rotatez" => F::Turn(angle(c, a[0])), "rotatex" => F::Flip(angle(c, a[0]), false), "rotatey" => F::Flip(angle(c, a[0]), true),
            "rotate3d" => { let r = angle(c, a.get(3).unwrap_or(&&b"0"[..])); if g(2) != 0. { F::Turn(r * g(2).signum()) } else { F::Flip(r, g(1).abs() > g(0).abs()) } }, "skew" => F::Skew(angle(c, a[0]), a.get(1).map_or(0., |x| angle(c, x))), "skewx" => F::Skew(angle(c, a[0]), 0.), "skewy" => F::Skew(0., angle(c, a[0])),
            "matrix" | "matrix3d" => match a.len() { 6 => F::Any([g(0), g(1), g(2), g(3), g(4) * c.s, g(5) * c.s]), 16 => F::Any([g(0), g(1), g(4), g(5), g(12) * c.s, g(13) * c.s]), _ => continue }, _ => continue));
    } o
}
fn origin(c: &Env, v: &[u8], em: f32) -> [Len; 2] {
    let mut o = [None; 2]; for w in split(v, b' ').iter().take(2) { match *w { b"left" => o[0] = Some(Len::pct(0.)), b"right" => o[0] = Some(Len::pct(1.)), b"top" => o[1] = Some(Len::pct(0.)), b"bottom" => o[1] = Some(Len::pct(1.)), w => { let i = o[0].is_some() as usize; o[i] = if w == b"center" { Some(Len::pct(0.5)) } else { len_of(c, w, em) }; } } } o.map(|l| l.unwrap_or(Len::pct(0.5)))
}
/// Todo lo que transforma un elemento, en un solo texto.
fn whole<'a>(strs: &'a Strs, s: &Style) -> Cow<'a, [u8]> { let (t, o) = (strs.get(s.tr), strs.get(s.orig)); if o.is_empty() { return t.into(); } [if t.is_empty() { b"\x01\x01\x01" } else { t }, b"\x01", o].concat().into() }
fn none<'a>() -> std::iter::Empty<(usize, &'a [u8])> { std::iter::empty() }
/// Una transformación leída.
struct Pose { l: [Vec<F>; 4], o: [Len; 2] }
impl Pose {
    /// `with`: trozos que se cambian por otros.
    fn new<'a>(c: &Env, tr: &'a [u8], with: impl Iterator<Item = (usize, &'a [u8])>, em: f32) -> Pose { let mut p: [&[u8]; 5] = [b""; 5]; for (o, t) in p.iter_mut().zip(tr.split(|&c| c == 1)) { *o = t; } for (i, v) in with { p[i] = v; } Pose { l: std::array::from_fn(|i| steps(c, i, p[i], em)), o: origin(c, p[4], em) } }
    fn matrix(&self, size: (f32, f32)) -> (M, [f32; 2]) { let o = [self.o[0].at(size.0), self.o[1].at(size.1)]; let mut m = [1., 0., 0., 1., o[0], o[1]]; for f in self.l.iter().flatten() { m = mul(&m, &f.m(size)); } (mul(&m, &[1., 0., 0., 1., -o[0], -o[1]]), o) }
    fn mix(&self, b: &Pose, t: f32, size: (f32, f32)) -> Pose {
        let l = std::array::from_fn(|i| { let (a, b) = (&self.l[i], &b.l[i]); if a.iter().zip(b).all(|(x, y)| x.like(y)) { let n = a.len().max(b.len()); return (0..n).map(|i| match (a.get(i), b.get(i)) { (Some(x), Some(y)) => x.mix(y, t), (Some(x), _) => x.mix(&x.rest(), t), (_, y) => y.unwrap().rest().mix(y.unwrap(), t) }).collect(); }
            let one = |l: &[F]| l.iter().fold(ONE, |m, f| mul(&m, &f.m(size))); vec![F::Any(apart(&one(a), &one(b), t))] });
        let f = |a: Len, b: Len| Len { px: a.px + (b.px - a.px) * t, pct: a.pct + (b.pct - a.pct) * t, ..css::ZERO }; Pose { l, o: [f(self.o[0], b.o[0]), f(self.o[1], b.o[1])] }
    }
}
/// A medio camino entre dos matrices: se separan en giro, tamaño e inclinación.
fn apart(a: &M, b: &M, t: f32) -> M {
    let cut = |m: &M| { let s = m[0].hypot(m[1]); if s < 1e-6 { return [0., 0., m[2], m[3]]; } [m[1].atan2(m[0]), s, (m[0] * m[2] + m[1] * m[3]) / s, (m[0] * m[3] - m[1] * m[2]) / s] }; let (x, mut y) = (cut(a), cut(b)); let pi = std::f32::consts::PI; if y[0] - x[0] > pi { y[0] -= 2. * pi; } else if x[0] - y[0] > pi { y[0] += 2. * pi; }
    let v: [f32; 4] = std::array::from_fn(|i| x[i] + (y[i] - x[i]) * t); let (s, c) = v[0].sin_cos(); [c * v[1], s * v[1], c * v[2] - s * v[3], s * v[2] + c * v[3], a[4] + (b[4] - a[4]) * t, a[5] + (b[5] - a[5]) * t]
}
/// Cómo se pinta una caja: movida, desde su esquina, y con qué opacidad. `o`: alrededor de qué punto gira.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Fx { pub m: M, pub op: f32, pub o: [f32; 2] }
impl Fx {
    /// Si solo cambia de sitio, cuánto.
    pub fn slide(&self) -> Option<(f32, f32)> { let m = &self.m; ((m[0] - 1.).abs() < 1e-5 && m[1].abs() < 1e-5 && m[2].abs() < 1e-5 && (m[3] - 1.).abs() < 1e-5).then_some((m[4], m[5])) }
    pub fn moves(&self) -> bool { self.m != ONE }
    /// Solo la opacidad: lo que va dentro de una línea no se transforma.
    pub fn flat(self) -> Fx { Fx { m: ONE, ..self } }
    /// Lo que ocupa un rectángulo una vez transformado.
    pub fn bounds(&self, r: [f32; 4]) -> [f32; 4] { if let Some((x, y)) = self.slide() { return [r[0] + x, r[1] + y, r[2] + x, r[3] + y]; } let p = [(r[0], r[1]), (r[2], r[1]), (r[2], r[3]), (r[0], r[3])].map(|p| to(&self.m, p)); let f = |g: fn(f32, f32) -> f32, k: fn(&(f32, f32)) -> f32| p.iter().map(k).reduce(g).unwrap(); [f(f32::min, |p| p.0), f(f32::min, |p| p.1), f(f32::max, |p| p.0), f(f32::max, |p| p.1)] }
    /// La matriz tal como la ven los scripts, sin el punto de giro.
    pub fn plain(&self) -> M { let (m, [x, y]) = (&self.m, self.o); [m[0], m[1], m[2], m[3], m[4] - x + m[0] * x + m[2] * y, m[5] - y + m[1] * x + m[3] * y] }
    /// Lo que dice un estilo quieto.
    pub fn of(c: &Env, strs: &Strs, s: &Style, size: (f32, f32)) -> Option<Fx> { if s.tr.is_empty() { return (s.op < 1.).then_some(Fx { m: ONE, op: s.op, o: [0.; 2] }); } let (m, o) = Pose::new(c, &whole(strs, s), none(), s.i.font_px).matrix(size); Some(Fx { m, op: s.op, o }).filter(|f| f.op < 1. || f.moves()) }
}

// ---------- ritmo ----------
#[derive(Clone)]
pub enum Ease { Curve([f32; 4]), /** cuántos saltos y dónde: 0 al acabar cada uno, 1 al empezar, 2 en ambos, 3 en ninguno */ Steps(f32, u8), /** progreso y valor, seguidos */ Line(Rc<[(f32, f32)]>) }
const SMOOTH: Ease = Ease::Curve([0.25, 0.1, 0.25, 1.]); const LINEAR: Ease = Ease::Curve([0., 0., 1., 1.]);
impl Ease {
    pub fn new(v: &[u8]) -> Option<Ease> {
        let v = v.trim_ascii(); let f = |a, b, c, d| Some(Ease::Curve([a, b, c, d])); let Some(p) = v.findc(b'(', 0) else { return sw!(atom(v); "linear" => Some(LINEAR), "ease" => Some(SMOOTH), "ease-in" => f(0.42, 0., 1., 1.), "ease-out" => f(0., 0., 0.58, 1.), "ease-in-out" => f(0.42, 0., 0.58, 1.), "step-start" => Some(Ease::Steps(1., 1)), "step-end" => Some(Ease::Steps(1., 0)), _ => None) };
        let a: Vec<&[u8]> = fn_args(v).split(|&c| c == b',').map(<[u8]>::trim_ascii).collect(); sw!(atom(&v[..p]);
            "cubic-bezier" => { let n: Vec<f32> = a.iter().filter_map(|x| num(x)).collect(); if let [a, b, c, d] = n[..] { f(a.clamp(0., 1.), b, c.clamp(0., 1.), d) } else { None } },
            "steps" => { let k = a.get(1).map_or(0, |w| sw!(atom(w); "start" | "jump-start" => 1, "jump-both" => 2, "jump-none" => 3, _ => 0)); Some(Ease::Steps(numd(a[0], 1.).max(if k == 3 { 2. } else { 1. }).floor(), k)) },
            "linear" => { let mut l: Vec<(Option<f32>, f32)> = vec![]; for x in a.iter().take(400) { let w: Vec<&[u8]> = x.split(|c| ws(*c)).filter(|w| !w.is_empty()).collect(); let v = numd(w.iter().find(|w| !w.ends_with(b"%"))?, 0.); let mut at = w.iter().filter(|w| w.ends_with(b"%")).map(|w| numd(w, 0.) / 100.); l.push((at.next(), v)); if let Some(b) = at.next() { l.push((Some(b), v)); } }
                let n = l.len(); if n < 2 { return None; } l[0].0.get_or_insert(0.); l[n - 1].0.get_or_insert(1.); let mut i = 1; while i < n { if l[i].0.is_none() { let j = (i..n).find(|&j| l[j].0.is_some())?; let (a, b) = (l[i - 1].0?, l[j].0?); for k in i..j { l[k].0 = Some(a + (b - a) * (k + 1 - i) as f32 / (j + 1 - i) as f32); } i = j; } i += 1; } Some(Ease::Line(l.into_iter().map(|x| (x.0.unwrap_or(1.), x.1)).collect())) },
            _ => None)
    }
    fn at(&self, t: f32) -> f32 { match self {
        Ease::Curve([a, b, c, d]) => { if a == b && c == d { return t; } if t <= 0. || t >= 1. { return t.clamp(0., 1.); } let f = |p: f32, q: f32, s: f32| { let r = 1. - s; 3. * r * r * s * p + 3. * r * s * s * q + s * s * s }; let (mut lo, mut hi) = (0., 1.); for _ in 0..18 { let m = (lo + hi) / 2.; if f(*a, *c, m) < t { lo = m; } else { hi = m; } } f(*b, *d, (lo + hi) / 2.) }
        Ease::Steps(n, k) => { let s = (t * n + 1e-5).floor() + matches!(k, 1 | 2) as i32 as f32; let n = match k { 2 => n + 1., 3 => n - 1., _ => *n }; (s / n).clamp(0., 1.) }
        Ease::Line(l) => { let i = l.iter().rposition(|p| p.0 <= t).unwrap_or(0).min(l.len() - 2); let (a, b) = (l[i], l[i + 1]); if b.0 <= a.0 { return if t < a.0 { a.1 } else { b.1 }; } a.1 + (b.1 - a.1) * (t - a.0) / (b.0 - a.0) }
    } }
}
/// Milisegundos.
fn ms(v: &[u8]) -> f64 {
    let c = Env { s: 1., vw: 0., vh: 0., rem: 0., paper: false, cq: [0.; 2] }; let (mut o, mut p) = (vec![], 0); while p < v.len() {   // para la calculadora, un milisegundo es un píxel
        let b = p; while v.at(p).is_ascii_digit() || v.at(p) == b'.' { p += 1; } if p == b { o.push(v[p]); p += 1; continue; } let n = &v[b..p]; let u = p; while v.at(p).is_ascii_alphabetic() { p += 1; } if ieq(&v[u..p], b"ms") { o.extend(n); o.extend(b"px"); } else if ieq(&v[u..p], b"s") { o.push(b'('); o.extend(n); o.extend(b"*1000px)"); } else { o.extend(&v[b..p]); }
    } Calc::new(&c, &o, 0.).expr().map_or(0., |v| v.px)
}
/// Escrito en segundos, como lo esperan los scripts.
pub fn seconds(v: &[u8]) -> String { if v.is_empty() { return "0s".into(); } split(v, b',').iter().map(|t| format!("{}s", ms(t) / 1000.)).collect::<Vec<_>>().join(", ") }

// ---------- qué se puede mover ----------
/// Lo que cambia poco a poco, por grupos. Los dos primeros se hacen al pintar.
pub const NAMES: [&str; 30] = ["opacity", "transform", "color", "background-color", "border-color", "width", "height", "min-width", "max-width", "min-height", "max-height", "margin", "padding", "inset", "border-radius", "border-width", "font-size", "letter-spacing", "line-height", "fill", "stroke", "stroke-width", "background-position", "visibility", "gap", "flex", "text-indent", "fill-opacity", "box-shadow", "text-shadow"];
const FAST: u64 = 3; const ALL: u64 = (1 << NAMES.len()) - 1;
/// Los grupos que toca una propiedad.
pub fn bits(p: Atom) -> u64 {
    let b = |l: &[u32]| l.iter().fold(0, |m, i| m | 1u64 << i);
    sw!(p; "opacity" => b(&[0]), "transform" | "translate" | "rotate" | "scale" | "transform-origin" => b(&[1]), "color" => b(&[2]), "background-color" => b(&[3]), "background" => b(&[3, 22]), "border-color" | "border-top-color" | "border-right-color" | "border-bottom-color" | "border-left-color" => b(&[4]), "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => b(&[4, 15]),
        "width" | "inline-size" => b(&[5]), "height" | "block-size" => b(&[6]), "min-width" => b(&[7]), "max-width" => b(&[8]), "min-height" => b(&[9]), "max-height" => b(&[10]), "margin" | "margin-top" | "margin-right" | "margin-bottom" | "margin-left" | "margin-inline" | "margin-block" | "margin-inline-start" | "margin-inline-end" | "margin-block-start" | "margin-block-end" => b(&[11]),
        "padding" | "padding-top" | "padding-right" | "padding-bottom" | "padding-left" | "padding-inline" | "padding-block" | "padding-inline-start" | "padding-inline-end" | "padding-block-start" | "padding-block-end" => b(&[12]), "inset" | "top" | "right" | "bottom" | "left" | "inset-inline" | "inset-block" | "inset-inline-start" | "inset-inline-end" | "inset-block-start" | "inset-block-end" => b(&[13]),
        "border-radius" | "border-top-left-radius" | "border-top-right-radius" | "border-bottom-right-radius" | "border-bottom-left-radius" => b(&[14]), "border-width" | "border-top-width" | "border-right-width" | "border-bottom-width" | "border-left-width" => b(&[15]), "font-size" => b(&[16]), "font" => b(&[16, 18]), "letter-spacing" => b(&[17]), "line-height" => b(&[18]), "fill" => b(&[19]), "stroke" => b(&[20]), "stroke-width" => b(&[21]),
        "background-position" | "background-size" | "background-position-x" | "background-position-y" => b(&[22]), "visibility" => b(&[23]), "gap" | "row-gap" | "column-gap" => b(&[24]), "flex" | "flex-grow" | "flex-shrink" | "flex-basis" => b(&[25]), "text-indent" => b(&[26]), "fill-opacity" | "stroke-opacity" => b(&[27]), "box-shadow" | "-webkit-box-shadow" => b(&[28]), "text-shadow" => b(&[29]), "all" => ALL, _ => 0)
}
enum Bit<'a> { N(&'a mut f32), L(&'a mut Len), C(&'a mut u32), B(&'a mut bool) }
fn parts(e: usize, s: &mut Style, f: &mut dyn FnMut(Bit)) {
    use Bit::*; match e { 0 => f(N(&mut s.op)), 2 => f(C(&mut s.i.color)), 3 => f(C(&mut s.bg)), 4 => s.bc.iter_mut().for_each(|c| f(C(c))), 5 => f(L(&mut s.w)), 6 => f(L(&mut s.h)), 7 => f(L(&mut s.min_w)), 8 => f(L(&mut s.max_w)), 9 => f(L(&mut s.min_h)), 10 => f(L(&mut s.max_h)), 11 => s.m.iter_mut().for_each(|c| f(L(c))), 12 => s.p.iter_mut().for_each(|c| f(L(c))), 13 => s.inset.iter_mut().for_each(|c| f(L(c))), 14 => s.radius.iter_mut().for_each(|c| f(L(c))), 15 => s.bw.iter_mut().for_each(|c| f(N(c))),
        16 => f(N(&mut s.i.font_px)), 17 => f(N(&mut s.i.letter)), 18 => f(N(&mut s.i.line_h)), 19 => f(C(&mut s.i.fill.c)), 20 => f(C(&mut s.i.stroke.c)), 21 => f(N(&mut s.i.stroke_w)), 22 => for b in &mut s.back { f(L(&mut b.x)); f(L(&mut b.y)); f(L(&mut b.w)); f(L(&mut b.h)); }, 23 => f(B(&mut s.i.visible)), 24 => { f(L(&mut s.gap_r)); f(L(&mut s.gap_c)); } 25 => { f(N(&mut s.grow)); f(N(&mut s.shrink)); f(L(&mut s.basis)); } 26 => f(L(&mut s.i.indent)), 27 => { f(N(&mut s.i.fill_a)); f(N(&mut s.i.stroke_a)); } 28 | 29 => for q in if e == 28 { &mut s.shade } else { &mut s.i.shade } { for v in [&mut q.x, &mut q.y, &mut q.blur, &mut q.grow] { f(N(v)); } f(C(&mut q.c)); f(B(&mut q.inset)); }, _ => {} }
}
#[derive(Clone, Copy, PartialEq)] enum Is { N(f32), L(Len), C(u32), B(bool) }
fn read(e: usize, s: &Style) -> ([Is; 24], usize) { let (mut o, mut n) = ([Is::B(false); 24], 0); parts(e, &mut { *s }, &mut |b| { o[n] = match b { Bit::N(x) => Is::N(*x), Bit::L(x) => Is::L(*x), Bit::C(x) => Is::C(*x), Bit::B(x) => Is::B(*x) }; n += 1; }); (o, n) }
/// Los grupos en que se distinguen dos estilos, y de ellos los que tienen un punto medio. Las transformaciones se comparan por su texto.
fn differ(a: &Style, b: &Style, same_tr: bool) -> u64 {
    let mut o = if same_tr { 0 } else { 2 }; for e in (0..NAMES.len()).filter(|&e| e != 1) { let ((x, n), (y, _)) = (read(e, a), read(e, b)); if x[..n] != y[..n] && x[..n].iter().zip(&y).all(|(x, y)| x == y || !matches!((x, y), (Is::L(p), Is::L(q)) if !p.set() || !q.set())) { o |= 1 << e; } } if a.i.lh_kind != b.i.lh_kind { o &= !(1 << 18); } o
}
fn color(a: u32, b: u32, t: f32) -> u32 { let k = |c: u32, i: u32| (c >> i & 255) as f32; let (p, q) = (k(a, 24), k(b, 24)); let al = p + (q - p) * t; if al <= 0. { return b & 0xFF_FFFF; } let f = |i: u32| (((k(a, i) * p * (1. - t) + k(b, i) * q * t) / al).round().clamp(0., 255.) as u32) << i; (al.round().clamp(0., 255.) as u32) << 24 | f(16) | f(8) | f(0) }
fn blend(e: usize, a: &Style, b: &Style, t: f32, o: &mut Style) {
    let ((x, _), (y, _)) = (read(e, a), read(e, b)); let mut i = 0; let f = |a: f32, b: f32| a + (b - a) * t; let half = |a, b| if t < 0.5 { a } else { b }; let floor = matches!(e, 5..=10 | 12 | 14 | 15 | 16 | 21 | 24 | 25);
    parts(e, o, &mut |z| { match (z, x[i], y[i]) { (Bit::N(z), Is::N(a), Is::N(b)) => { *z = f(a, b); if floor { *z = z.max(0.); } } (Bit::L(z), Is::L(a), Is::L(b)) => { *z = if a.set() && b.set() { Len { px: f(a.px, b.px), pct: f(a.pct, b.pct), ..css::ZERO } } else { half(a, b) }; if floor && z.pct == 0. { z.px = z.px.max(0.); } } (Bit::C(z), Is::C(a), Is::C(b)) => *z = color(a, b, t.clamp(0., 1.)), (Bit::B(z), Is::B(a), Is::B(b)) => *z = if t <= 0. { a } else if t >= 1. { b } else { a || b }, _ => {} } i += 1; });
}

// ---------- fotogramas ----------
/// Una declaración de un fotograma. `e`: los grupos que toca.
pub struct D { pub p: Atom, pub v: Box<[u8]>, pub e: u64, pub var: bool }
pub struct Frame { pub at: f32, pub ds: Vec<D>, pub ease: Option<Ease> }
#[derive(Default)]
pub struct Frames { pub v: Vec<Frame>, e: u64 }
impl Frames {
    pub fn new(mut v: Vec<Frame>) -> Frames { v.sort_by(|a, b| a.at.total_cmp(&b.at)); let e = v.iter().flat_map(|f| &f.ds).fold(0, |m, d| m | d.e); Frames { v, e } }
    /// Con las variables ya puestas, si las hay.
    fn ready(self: &Rc<Self>, sty: &Styles, memo: &Parsed, s: &Style) -> Rc<Frames> {
        if !self.v.iter().any(|f| f.ds.iter().any(|d| d.var)) { return self.clone(); }
        Rc::new(Frames::new(self.v.iter().map(|f| Frame { at: f.at, ease: f.ease.clone(), ds: f.ds.iter().filter_map(|d| Some(D { p: d.p, e: d.e, var: false, v: if d.var { sty.fill(memo, s, &d.v)?.into() } else { d.v.clone() } })).collect() }).collect()))
    }
    /// Entre qué dos fotogramas cae `p` para ese grupo, y a qué altura; sin fotograma, el estilo del elemento.
    fn around(&self, e: usize, p: f32, whole: &Ease) -> (Option<&Frame>, Option<&Frame>, f32) {
        let has = |f: &&Frame| f.ds.iter().any(|d| d.e >> e & 1 != 0); let i = self.v.iter().rev().find(|f| f.at <= p && has(f)); let j = self.v.iter().find(|f| f.at > p && has(f)); if j.is_none() { if let Some(l) = i.filter(|f| f.at >= 1.) { return (Some(l), Some(l), 0.); } }
        let (a, b) = (i.map_or(0., |f| f.at), j.map_or(1., |f| f.at)); let t = if b > a { (p - a) / (b - a) } else { 1. }; (i, j, i.and_then(|f| f.ease.as_ref()).unwrap_or(whole).at(t))
    }
}

// ---------- lo que está en marcha ----------
#[derive(Clone, Copy, PartialEq)] enum By { Css(Atom), /** una transición de ese grupo */ Glide(usize), Js }
struct Act {
    id: u32, by: By, name: Rc<str>, fr: Rc<Frames>, /** de dónde sale una transición, y su transformación */ from: Option<Box<(Style, Vec<u8>)>>, /** los grupos que mueve */ e: u64,
    start: f64, /** parada en este momento */ held: Option<f64>, rate: f64, delay: f64, dur: f64, n: f64, /** 1 del revés, 2 ida y vuelta */ dir: u8, /** 1 se queda al acabar, 2 empieza antes */ fill: u8, ease: Ease, over: Option<Ease>, /** 0 por empezar, 1 en marcha, 2 acabada */ stage: u8, lap: f64,
}
impl Act {
    fn local(&self, now: f64) -> f64 { self.held.unwrap_or((now - self.start) * self.rate) }
    fn total(&self) -> f64 { if self.dur <= 0. { 0. } else { self.dur * self.n } }
    /// Por dónde va, de 0 a 1; nada, si ahora no hace efecto.
    fn at(&self, now: f64) -> Option<f32> {
        let (t, end) = (self.local(now) - self.delay, self.total()); if t < 0. && self.fill & 2 == 0 { return None; } if t >= end && self.fill & 1 == 0 && !(self.held.is_some() && t == end) { return None; }
        let all = if t < 0. { 0. } else if t >= end { self.n } else { t / self.dur }; let (mut lap, mut p) = (all.floor(), all.fract()); if !all.is_finite() { (lap, p) = (0., 1.); } else if t >= end && p == 0. && self.n > 0. { lap -= 1.; p = 1.; }
        let back = match self.dir { 0 => false, 1 => true, k => (lap as i64 & 1 == 1) != (k == 3) }; let p = if back { 1. - p } else { p } as f32; Some(self.over.as_ref().map_or(p, |e| e.at(p)))
    }
    /// Cuánto falta para que haya que volver a mirarla: nada, si se está moviendo. `live`: se ve.
    fn left(&self, now: f64, live: bool) -> Option<f64> {
        if self.stage == 2 || self.held.is_some() || self.rate == 0. { return None; } let t = self.local(now) - self.delay; if t < 0. { return if self.rate > 0. { Some(-t / self.rate) } else { Some(0.) }; } if live && self.e != 0 { return Some(0.); }
        let r = if self.rate < 0. { t / -self.rate } else if self.n.is_finite() { (self.total() - t) / self.rate } else { f64::MAX }; Some(r.clamp(0., 250.))
    }
}
/// Algo de lo que avisar a la página: qué animación, de qué elemento (y 1 `::before`, 2 `::after`), qué le ha pasado, cómo se llama y cuánto llevaba.
pub struct News { pub id: u32, pub n: Id, pub k: usize, pub ty: &'static str, pub name: Rc<str>, pub time: f64 }
/// Un elemento con algo en marcha. `base`: su estilo sin animar, si lo animado no es solo cosa de pintar; `next`: el que acaba de salir; `shown`: el que se ve.
#[derive(Default)]
struct Rec { acts: Vec<Act>, base: Option<Box<Style>>, next: Option<Box<Style>>, shown: Option<Box<Style>>, /** está en pantalla, o cerca */ seen: bool, /** es de dentro de un dibujo: su opacidad va en el estilo y no se transforma */ inner: bool, /** hay que volver a calcularlo aunque no se mueva */ owed: bool, /** su caja lleva puesto algo de aquí */ on: bool }
impl Rec {
    /// Los grupos que hay que calcular, no solo pintar.
    fn hard(&self) -> u64 { if self.inner { !2 } else { !FAST } }
    fn slow(&self) -> bool { self.acts.iter().any(|a| a.e & self.hard() != 0) }
    fn fast(&self) -> bool { !self.inner && self.acts.iter().any(|a| a.e & FAST != 0) }
    /// El estilo con lo animado puesto, menos lo que se hace al pintar.
    fn dress(&self, c: &Env, base: &Style, now: f64) -> Style {
        let (mut o, hard) = (*base, self.hard()); for a in &self.acts { if a.e & hard == 0 { continue; } let Some(p) = a.at(now) else { continue }; for e in (0..NAMES.len()).filter(|&e| (a.e & hard) >> e & 1 != 0) { let (x, y, t) = a.ends(c, base, e, p); blend(e, &x, &y, t, &mut o); } } css::settle(&mut o); o
    }
    /// Cómo se pinta ahora la caja, de tamaño `size`.
    fn fx(&self, c: &Env, base: &Style, tr: &[u8], size: (f32, f32), now: f64) -> Option<Fx> {
        let (mut op, mut pose, em) = (base.op, None, base.i.font_px); for a in self.acts.iter().filter(|a| a.e & FAST != 0) {
            let Some(p) = a.at(now) else { continue }; if a.e & 1 != 0 { let (x, y, t) = a.ends(c, base, 0, p); op = (x.op + (y.op - x.op) * t).clamp(0., 1.); }
            if a.e & 2 != 0 { pose = Some(if let Some(f) = &a.from { Pose::new(c, &f.1, none(), em).mix(&Pose::new(c, tr, none(), em), a.ease.at(p), size) } else {
                let (i, j, t) = a.fr.around(1, p, &a.ease); let get = |f: Option<&Frame>| Pose::new(c, tr, f.iter().flat_map(|f| &f.ds).filter_map(|d| Some((slot_of(d.p)?, &d.v[..]))), em); get(i).mix(&get(j), t, size) }); }
        }
        let (m, o) = pose.unwrap_or_else(|| Pose::new(c, tr, none(), em)).matrix(size); Some(Fx { m, op, o }).filter(|f| f.op < 1. || f.moves())
    }
}
impl Act {
    /// Entre qué dos estilos está ese grupo, y a qué altura.
    fn ends(&self, c: &Env, base: &Style, e: usize, p: f32) -> (Style, Style, f32) {
        if let Some(f) = &self.from { return (f.0, *base, self.ease.at(p)); } let (i, j, t) = self.fr.around(e, p, &self.ease);
        let get = |f: Option<&Frame>| { let mut s = *base; if let Some(f) = f { for d in f.ds.iter().filter(|d| d.e >> e & 1 != 0) { css::apply(c, &mut Strs::default(), &mut s, base, d.p, &d.v); } css::settle(&mut s); } s }; (get(i), get(j), t)
    }
    fn news(&self, q: u64, ty: &'static str, t: f64) -> News { News { id: self.id, n: (q >> 2) as Id, k: (q & 3) as usize, ty, name: self.name.clone(), time: t / 1000. } }
    /// Se quita sin haber acabado.
    fn gone(&self, q: u64) -> Option<News> { (self.stage < 2).then(|| self.news(q, match self.by { By::Css(_) => "animationcancel", By::Glide(_) => "transitioncancel", By::Js => "cancel" }, 0.)) }
}
fn key(n: Id, k: usize) -> u64 { (n as u64) << 2 | k as u64 }
/// Todo lo que se mueve en una página.
#[derive(Default)]
pub struct Moves { l: Map<u64, Rec>, /** la hora de la página, en milisegundos */ pub now: f64, last: u32, /** un script ha cambiado algo: hay que dar un paso aunque nada se mueva */ pub poke: bool, pub news: Vec<News> }
/// Cómo era antes un elemento, y de dónde sale su texto.
pub type Was<'a> = &'a dyn Fn(Id, usize) -> Option<(&'a Style, &'a Strs)>;
/// Todo lo alto.
pub const FULL: [f32; 2] = [-1e9, 1e9];
/// Junta dos franjas.
pub fn join(a: Option<[f32; 2]>, b: Option<[f32; 2]>) -> Option<[f32; 2]> { match (a, b) { (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].max(b[1])]), (a, b) => a.or(b) } }
impl Moves {
    pub fn none(&self) -> bool { self.l.is_empty() }
    /// Al calcular el estilo de un elemento, pone lo que esté animado.
    pub fn dress(&mut self, c: &Env, n: Id, k: usize, s: &mut Style) { if self.l.is_empty() { return; } let now = self.now; let Some(r) = self.l.get_mut(&key(n, k)) else { return }; if !r.slow() { (r.next, r.shown) = (None, None); return; } r.next = Some(Box::new(*s)); if r.base.is_none() { r.base = r.next.clone(); } *s = r.dress(c, s, now); r.shown = Some(Box::new(*s)); }
    /// Tras calcular estilos: arranca, sigue o quita lo que toque. `was`: cómo era cada elemento antes. Devuelve los que hay que calcular otra vez, que empiezan desde donde estaban.
    pub fn sync(&mut self, c: &Env, d: &Dom, sty: &Styles, memo: &Parsed, was: Option<Was>, only: Option<&Map<Id, css::Four>>) -> Vec<Id> {
        let hot: Vec<bool> = sty.v.iter().map(|s| !s.anim.is_empty() || (!s.trans.is_empty() && was.is_some())).collect(); if self.l.is_empty() && !hot.contains(&true) { return vec![]; }
        let mut l: Vec<(Id, usize)> = vec![]; let has = &self.l; let mut see = |n: Id| for (k, &i) in sty.of[n as usize].iter().enumerate() { if (i != NONE && hot[i as usize]) || has.contains_key(&key(n, k)) { l.push((n, k)); } }; match only { Some(m) => m.keys().for_each(|&n| see(n)), None => (0..sty.of.len() as Id).for_each(see) }
        l.sort_unstable(); let (now, mut again, mut pairs) = (self.now, vec![], Map::<(u32, usize), u64>::default()); let Moves { l: recs, last, news, .. } = self;
        for (n, k) in l {
            let (q, i) = (key(n, k), sty.of[n as usize][k]); let shown = if i == NONE || d.n[n].tag == 0 { None } else { Some(&sty.v[i as usize]).filter(|s| s.display != css::Display::None) }; let Some(s) = shown else { if let Some(r) = recs.get_mut(&q) { r.acts.retain(|a| { if a.by != By::Js { news.extend(a.gone(q)); } a.by == By::Js }); (r.base, r.next, r.shown, r.on) = (None, None, None, false); if r.acts.is_empty() { recs.remove(&q); } } continue };   // lo que ha pedido un script acaba a su hora, se vea o no
            // Lo normal es que no se mueva nada: ni llevaba animación ni la lleva, y está como estaba.
            if s.anim.is_empty() && !recs.contains_key(&q) {
                let Some((old, from)) = was.and_then(|w| w(n, k)).filter(|o| o.0.display != css::Display::None) else { continue }; let id = std::ptr::from_ref(old) as usize;
                if *pairs.entry((i, id)).or_insert_with(|| differ(old, s, whole(from, old) == whole(&sty.strs, s))) == 0 { continue; }
            }
            let r = recs.entry(q).or_default(); r.inner = css::drawn(d, n); let base = r.next.take().map_or(*s, |b| *b); let before = r.slow();
            // animaciones
            let text = sty.strs.get(s.anim); let f: Vec<&[u8]> = text.split(|&c| c == 1).collect(); let g = |i: usize| f.get(i).copied().unwrap_or(b""); let names = split(g(0), b',');
            let nth = |f: usize, i: usize, or: &'static [u8]| -> Vec<u8> { let l = split(g(f), b','); if l.is_empty() { or.to_vec() } else { l[i % l.len()].to_vec() } };
            r.acts.retain(|a| { let keep = match a.by { By::Css(x) => names.iter().any(|m| atom(m.unquote()) == x), _ => true }; if !keep { news.extend(a.gone(q)); } keep });
            for (i, m) in names.iter().enumerate() {
                let m = m.unquote(); let by = By::Css(atom(m)); let a = match r.acts.iter().position(|a| a.by == by) { Some(a) => a, None => {
                    let Some(fr) = memo.frames(atom(m)) else { continue }; let fr = fr.ready(sty, memo, &base); *last += 1; r.seen = true; r.acts.push(Act { id: *last, by, name: m.text().into(), e: fr.e, fr, from: None, start: now, held: None, rate: 1., delay: 0., dur: 0., n: 1., dir: 0, fill: 0, ease: SMOOTH, over: None, stage: 0, lap: 0. }); r.acts.len() - 1 } }; let a = &mut r.acts[a];
                a.dur = ms(&nth(1, i, b"0s")).max(0.); a.delay = ms(&nth(3, i, b"0s")); a.n = { let v = nth(4, i, b"1"); if ieq(&v, b"infinite") { f64::INFINITY } else { numd(&v, 1.).max(0.) as f64 } }; a.ease = Ease::new(&nth(2, i, b"ease")).unwrap_or(SMOOTH); a.dir = sw!(atom(&nth(5, i, b"normal")); "reverse" => 1, "alternate" => 2, "alternate-reverse" => 3, _ => 0); a.fill = sw!(atom(&nth(6, i, b"none")); "forwards" => 1, "backwards" => 2, "both" => 3, _ => 0);
                match (ieq(&nth(7, i, b"running"), b"paused"), a.held) { (true, None) => a.held = Some(a.local(now)), (false, Some(t)) => { a.start = now - t; a.held = None; } _ => {} }
            }
            // transiciones
            if let Some((old, from)) = was.and_then(|w| w(n, k)).filter(|o| o.0.display != css::Display::None) {
                let f: Vec<&[u8]> = sty.strs.get(s.trans).split(|&c| c == 1).collect(); let g = |i: usize| f.get(i).copied().unwrap_or(b""); let l = split(g(0), b','); let mut may = [NONE; NAMES.len()]; let all = l.is_empty() && !s.trans.is_empty(); for i in 0..l.len().max(all as usize) { let m = if all { ALL } else { bits(atom(l[i])) }; for (e, o) in may.iter_mut().enumerate() { if m >> e & 1 != 0 { *o = i as u32; } } }
                let plain = !before || r.base.is_none(); let id = std::ptr::from_ref(old) as usize; let old = match &r.base { Some(b) if !plain => **b, _ => *old }; let (tr0, tr1) = (whole(from, &old), whole(&sty.strs, &base)); let find = || differ(&old, &base, tr0 == tr1); let d = if plain { *pairs.entry((i, id)).or_insert_with(find) } else { find() };
                for e in (0..NAMES.len()).filter(|&e| d >> e & 1 != 0 && !(r.inner && e == 1)) {
                    let at = may[e]; let t = |f: usize| { let l = split(g(f), b','); if l.is_empty() { 0. } else { ms(l[at as usize % l.len()]) } }; let (dur, delay) = if at == NONE { (0., 0.) } else { (t(1).max(0.), t(3)) }; let had = r.acts.iter().position(|a| a.by == By::Glide(e)).map(|i| r.acts.remove(i)); if let Some(a) = &had { news.extend(a.gone(q)); } if dur + delay <= 0. { continue; }
                    let mut a = old; let mut tr = tr0.to_vec(); if let Some(g) = had { let p = g.at(now).unwrap_or(0.); if let (1, Some(f)) = (e, &g.from) { let em = old.i.font_px; tr = write(c, &Pose::new(c, &f.1, none(), em).mix(&Pose::new(c, &tr0, none(), em), g.ease.at(p), (100., 100.))); } else { let (x, y, t) = g.ends(c, &old, e, p); blend(e, &x, &y, t, &mut a); } }
                    let l2 = split(g(2), b','); let ease = if l2.is_empty() { SMOOTH } else { Ease::new(l2[at as usize % l2.len()]).unwrap_or(SMOOTH) }; *last += 1; r.seen = true;
                    let a = Act { id: *last, by: By::Glide(e), name: l_name(&l, at, e), fr: Rc::default(), from: Some(Box::new((a, tr))), e: 1 << e, start: now, held: None, rate: 1., delay, dur, n: 1., dir: 0, fill: 3, ease, over: None, stage: 0, lap: 0. }; news.push(a.news(q, "transitionrun", 0.)); r.acts.push(a);
                }
            }
            let slow = r.slow(); if slow != before || (slow && r.dress(c, &base, now) != *s) { again.push(n); } r.base = slow.then(|| Box::new(base)); if r.acts.is_empty() && !r.on { recs.remove(&q); }
        } again.dedup(); again
    }
    fn boxed(lay: &Lay, sty: &Styles, n: Id, k: usize) -> Option<Id> { let b = lay.box_of(n)?; if k == 0 { return Some(b); } let st = sty.of.get(n as usize)?[k]; (b as usize + 1..lay.b.0.len()).find(|&i| { let x = &lay.b.0[i]; x.node == n && x.st == st && !x.anon && x.ty != Ty::Text }).map(|i| i as Id) }
    /// Pone en las cajas lo que se hace al pintar. Devuelve entre qué alturas de la página ha cambiado algo de lo que se ve en `view`.
    pub fn place(&mut self, c: &Env, sty: &Styles, lay: &mut Lay, view: [f32; 2]) -> Option<[f32; 2]> {
        let (now, mut rows) = (self.now, None); for (&q, r) in &mut self.l {
            let Some(b) = Self::boxed(lay, sty, (q >> 2) as Id, (q & 3) as usize) else { r.seen = r.inner; r.on = false; continue }; let near = |lay: &Lay, own: bool| Some(lay.rows(&sty.v, b, own, sty.halo)).filter(|a| a[1] >= view[0] && a[0] <= view[1]);
            let was = near(lay, true); let fast = r.fast(); if fast || r.on {
                let st = &sty.v[lay.b[b].st as usize]; let base = r.base.as_deref().unwrap_or(st); let x = &lay.b[b]; let mut f = r.fx(c, base, &whole(&sty.strs, base), (x.w, x.h), now); if x.ty == Ty::Inline { f = f.map(Fx::flat).filter(|f| f.op < 1.); } r.on = fast;
                if lay.set(b, f) { let is = near(lay, true); r.seen = was.is_some() || is.is_some() || near(lay, false).is_some(); rows = join(rows, join(was, is)); continue; }
            } r.seen = was.is_some() || near(lay, false).is_some();
        } self.l.retain(|_, r| !r.acts.is_empty() || r.owed); rows
    }
    /// Adelanta el tiempo: apunta lo que empieza y lo que acaba, y devuelve los elementos cuyo estilo hay que volver a calcular.
    pub fn step(&mut self, c: &Env) -> Vec<Id> {
        let (now, news) = (self.now, &mut self.news); self.poke = false; let mut l = vec![]; for (&q, r) in &mut self.l {
            let before = r.slow(); let mut ended = std::mem::take(&mut r.owed); for a in &mut r.acts {
                if a.stage == 2 { continue; } let (t, end) = (a.local(now) - a.delay, a.total()); let stage = if a.held.is_some() { a.stage.max((t >= 0.) as u8) } else if a.rate < 0. { if t <= 0. { 2 } else { 1 } } else if t < 0. { 0 } else if t >= end { 2 } else { 1 };
                let css = matches!(a.by, By::Css(_)); if a.stage == 0 && stage > 0 && a.by != By::Js { news.push(a.news(q, if css { "animationstart" } else { "transitionstart" }, 0.)); }
                let lap = if a.dur > 0. && stage == 1 { (t / a.dur).floor() } else { a.lap }; if lap > a.lap && css && news.len() < 5000 { news.push(a.news(q, "animationiteration", lap * a.dur)); } a.lap = lap; if stage == 2 { ended = true; news.push(a.news(q, match a.by { By::Css(_) => "animationend", By::Glide(_) => "transitionend", By::Js => "finish" }, end)); } a.stage = stage;
            }
            if ended { r.acts.retain(|a| a.stage < 2 || match a.by { By::Css(_) => true, By::Glide(_) => false, By::Js => a.fill & 1 != 0 }); }
            if ended || (before && r.seen) { let slow = r.slow(); if slow != before || r.shown.is_some() != slow || (slow && r.base.as_ref().is_some_and(|b| r.shown.as_deref() != Some(&r.dress(c, b, now)))) { l.push((q >> 2) as Id); } }
        } l.sort_unstable(); l.dedup(); l
    }
    /// Cuánto falta, en milisegundos, para el próximo paso.
    pub fn next(&self) -> Option<f64> { if self.poke { return Some(0.); } self.l.values().flat_map(|r| r.acts.iter().filter_map(|a| a.left(self.now, r.seen && !(r.inner && a.e == 2)))).min_by(f64::total_cmp) }
    /// ¿Queda algo que vaya a acabar pronto?
    pub fn busy(&self) -> bool { self.poke || self.l.values().any(|r| r.acts.iter().any(|a| a.stage < 2 && a.held.is_none() && a.delay + a.total() < 4000.)) }
    /// Una animación pedida por un script: espera, duración, vueltas, sentido y qué hace al acabar. Devuelve su número.
    pub fn play(&mut self, d: &Dom, n: Id, k: usize, fr: Frames, [delay, dur, count, dir, fill]: [f64; 5], ease: &[u8]) -> u32 {
        self.last += 1; self.poke = true; let ok = |v: f64, or: f64| if v.is_nan() { or } else { v }; let r = self.l.entry(key(n, k)).or_default(); if r.acts.len() > 200 { r.acts.remove(0); } (r.inner, r.seen, r.owed) = (css::drawn(d, n), true, true);
        r.acts.push(Act { id: self.last, by: By::Js, name: "".into(), e: fr.e, fr: Rc::new(fr), from: None, start: self.now, held: None, rate: 1., delay: ok(delay, 0.), dur: ok(dur, 0.).max(0.), n: ok(count, 1.).max(0.), dir: dir as u8, fill: fill as u8, ease: LINEAR, over: Ease::new(ease), stage: 0, lap: 0. }); self.last
    }
    /// Lo que un script puede hacerle a una animación, por su número. Contesta si está parada (1), en marcha (2) o acabada (3), su hora y su velocidad.
    pub fn control(&mut self, id: u32, what: &str, v: f64) -> Option<[f64; 3]> {
        let now = self.now; let (&q, r) = self.l.iter_mut().find(|(_, r)| r.acts.iter().any(|a| a.id == id))?; let i = r.acts.iter().position(|a| a.id == id)?; let a = &mut r.acts[i]; let t = a.local(now); let end = a.delay + a.total(); if !what.is_empty() { self.poke = true; r.owed = true; }
        match what {
            "pause" => a.held = Some(t), "play" => { let t = if a.rate >= 0. && (t >= end || t < 0.) { 0. } else if a.rate < 0. && t <= 0. { end } else { t }; if a.held.is_some() || a.stage == 2 { a.start = now - t / a.rate; a.held = None; a.stage = a.stage.min(1); } }
            "seek" if v.is_finite() => { if a.held.is_some() { a.held = Some(v); } else { a.start = now - v / a.rate; } a.stage = a.stage.min(1); } "rate" if v != 0. && v.is_finite() => { a.rate = v; if a.held.is_none() { a.start = now - t / v; } }
            "reverse" => { a.rate = -a.rate; let t = if a.rate < 0. && (t <= 0. || t > end) { end } else if a.rate > 0. && t >= end { 0. } else { t }; a.start = now - t / a.rate; a.held = None; a.stage = 1; }
            "finish" if end.is_finite() => { let t = if a.rate < 0. { 0. } else { end }; a.held = None; a.start = now - t / a.rate; a.stage = a.stage.min(1); } "cancel" => { let a = r.acts.remove(i); self.news.extend(a.gone(q)); return None; } _ => {}
        }
        let a = &r.acts[i]; let t = a.local(now); let over = a.held.is_none() && if a.rate < 0. { t <= 0. } else { t >= end }; Some([if over { 3. } else if a.held.is_some() { 1. } else { 2. }, if over { t.clamp(0., end.max(0.)) } else { t }, a.rate])
    }
    /// Los números de lo que hay en marcha en un elemento, o en todos.
    pub fn of(&self, d: &Dom, n: Option<Id>) -> Vec<u32> { let mut l: Vec<u32> = self.l.iter().filter(|(k, _)| { let m = (*k >> 2) as Id; n.map_or_else(|| d.attached(m), |n| m == n) }).flat_map(|(_, r)| r.acts.iter().filter(|a| a.stage < 2 || a.fill & 1 != 0).map(|a| a.id)).collect(); l.sort_unstable(); l }
    /// Ese número ya es de otro elemento.
    pub fn forget(&mut self, n: Id) { for k in 0..3 { if let Some(r) = self.l.remove(&key(n, k)) { self.news.extend(r.acts.iter().filter_map(|a| a.gone(key(NONE, k)))); } } }
    /// Al dormir la página: el tiempo sigue, los estilos se volverán a calcular.
    pub fn sleep(&mut self) { for r in self.l.values_mut() { (r.base, r.next, r.shown) = (None, None, None); } }
}
/// Con qué nombre se avisa de una transición: el que haya escrito la página, si es uno suelto.
fn l_name(l: &[&[u8]], at: u32, e: usize) -> Rc<str> { match l.get(at as usize) { Some(m) if !ieq(m, b"all") => m.text().to_ascii_lowercase().into(), _ => NAMES[e].into() } }
/// Vuelve a escribir una transformación: así una transición interrumpida sale de donde estaba.
fn write(c: &Env, p: &Pose) -> Vec<u8> {
    let l = |l: &Len| format!("calc({}px + {}%)", l.px / c.s, l.pct * 100.); let turn = |a: f32| format!("{}deg", a.to_degrees()); let mut o = String::from("\u{1}\u{1}\u{1}");
    for f in p.l.iter().flatten() { o += &match f { F::Move(x, y) => format!("translate({},{})", l(x), l(y)), F::Grow(x, y) => format!("scale({x},{y})"), F::Turn(a) => format!("rotate({})", turn(*a)), F::Skew(x, y) => format!("skew({},{})", turn(*x), turn(*y)), F::Flip(a, v) => format!("rotate{}({})", if *v { 'y' } else { 'x' }, turn(*a)), F::Any(m) => format!("matrix({},{},{},{},{},{})", m[0], m[1], m[2], m[3], m[4] / c.s, m[5] / c.s) }; } o += &format!("\u{1}{} {}", l(&p.o[0]), l(&p.o[1])); o.into_bytes()
}
/// Separa una abreviada (`animation` o `transition`) en sus trozos, en el orden en que se guardan.
pub fn apart_all(v: &[u8], n: usize) -> Vec<Vec<u8>> {
    let mut o = vec![vec![]; n]; for (i, one) in split(v, b',').iter().enumerate() {
        let mut r: Vec<&[u8]> = [&b"none"[..], b"0s", b"ease", b"0s", b"1", b"normal", b"none", b"running"][..n].to_vec(); if n == 4 { r[0] = b"all"; } let mut times = 0;
        for &w in split(one, b' ').iter() {
            let t = matches!(w.at(0), b'0'..=b'9' | b'.' | b'-' | b'+') && w.ends_with(b"s") && w.at(1) != b'-' || istarts(w, b"calc("); let j = if t { times += 1; if times == 1 { 1 } else { 3 } } else if Ease::new(w).is_some() { 2 } else if n == 4 { if ieq(w, b"allow-discrete") || ieq(w, b"normal") { continue; } 0 } else if ieq(w, b"infinite") || num(w).is_some() { 4 } else { sw!(atom(w); "normal" | "reverse" | "alternate" | "alternate-reverse" => 5, "none" | "forwards" | "backwards" | "both" => 6, "running" | "paused" => 7, _ => 0) }; r[j] = w;
        }
        for (o, r) in o.iter_mut().zip(r) { if i > 0 { o.push(b','); } o.extend(r); }
    } o
}
