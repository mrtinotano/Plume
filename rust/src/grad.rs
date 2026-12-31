//! Degradados de CSS: `linear-gradient`, `radial-gradient` y `conic-gradient`, también repetidos. Se leen al pintar, que es cuando se sabe el tamaño.
use crate::css::{CUR, Calc, Env, fn_args, len_of, parse_color, split};
use crate::util::*;
use crate::{is, sw};

#[derive(Clone, Copy)]
enum Way { /** t = x·a + y·b + c */ Line(f32, f32, f32), /** centro y lo que mide cada lado, al revés */ Ring(f32, f32, f32, f32), /** centro y desde qué vuelta */ Turn(f32, f32, f32) }
/// Un degradado ya preparado: los colores, multiplicados por su alfa, y qué punto le toca a cada uno.
pub struct Blend { /** la primera y la última son lo de antes y lo de después */ lut: Vec<u32>, way: Way, over: bool, /** dónde está el primer color y cuánto hay hasta el último, al revés */ a: f32, k: f32 }

/// Un ángulo en vueltas.
pub(crate) fn turns(c: &Env, t: &[u8]) -> Option<f32> {
    let (n, k): (&[u8], f32) = if let Some(n) = t.strip_suffix(b"grad") { (n, 400.) } else if let Some(n) = t.strip_suffix(b"deg") { (n, 360.) } else if let Some(n) = t.strip_suffix(b"turn") { (n, 1.) } else if let Some(n) = t.strip_suffix(b"rad") { (n, std::f32::consts::TAU) } else if t == b"0" { (t, 1.) } else { return None }; Some(Calc::new(c, n, 16.).expr().filter(|v| v.num)?.px as f32 / k)
}
/// Un sitio: `center`, `left 20%`, `10px 30px`…
fn spot(c: &Env, em: f32, t: &[&[u8]], w: f32, h: f32) -> (f32, f32) {
    let (mut x, mut y, mut n) = (None, None, 0); for &t in t { sw!(atom(t); "left" => x = Some(0.), "right" => x = Some(w), "top" => y = Some(0.), "bottom" => y = Some(h), "center" => n += 1, _ => if let Some(l) = len_of(c, t, em) { if x.is_none() && n == 0 { x = Some(l.at(w)); } else { y = Some(l.at(h)); } n += 1; }); } (x.unwrap_or(w / 2.), y.unwrap_or(h / 2.))
}
fn soak(c: u32, a: f32) -> [f32; 4] { let al = (c >> 24) as f32 * a; [(c >> 16 & 255) as f32 * al / 255., (c >> 8 & 255) as f32 * al / 255., (c & 255) as f32 * al / 255., al] }
fn dot(v: [f32; 4]) -> u32 { let [r, g, b, a] = v.map(|v| (v + 0.5) as u32); a << 24 | r << 16 | g << 8 | b }

impl Blend {
    /// `cur`: el color del texto, para `currentcolor`. `alpha`: la opacidad de la caja.
    pub fn new(c: &Env, t: &[u8], em: f32, cur: u32, alpha: f32, (w, h): (f32, f32)) -> Option<Blend> {
        if !(w > 0. && h > 0.) { return None; } let t = t.trim_ascii(); let name = &t[..t.findc(b'(', 0)?]; let old = istarts(name, b"-"); let name = name.strip_prefix(b"-webkit-").or(name.strip_prefix(b"-moz-")).unwrap_or(name); let over = istarts(name, b"repeating-"); let kind = atom(if over { &name[10..] } else { name }); let args = split(fn_args(t), b',');
        // lo primero puede decir la dirección, la forma o el centro; si empieza por un color, no
        let head = *args.first()?; let words = split(head, b' '); let said = parse_color(c, words.first()?, 0).is_none(); let words: Vec<&[u8]> = if said { let l = words.to_vec(); let e = l.iter().position(|w| ieq(w, b"in")).unwrap_or(l.len()); let mut o = l[..e].to_vec(); o.extend(l[e..].iter().skip(2).filter(|w| !is!(atom(w), "shorter" | "longer" | "increasing" | "decreasing" | "hue"))); o } else { vec![] };   // límite: `in oklch` se mezcla en RGB
        let at = words.iter().position(|w| ieq(w, b"at")); let (cx, cy) = at.map_or((w / 2., h / 2.), |i| spot(c, em, &words[i + 1..], w, h)); let (way, len) = sw!(kind;
            "linear-gradient" => {
                let has = |s: &[u8]| words.iter().any(|w| ieq(w, s)); let (l, r, u, d) = (has(b"left"), has(b"right"), has(b"top"), has(b"bottom")); let side = l || r || u || d; let turned = |a: f32| { let a = a * std::f32::consts::TAU; (a.sin(), -a.cos()) };
                let (dx, dy) = if side { let (x, y) = (r as i32 as f32 - l as i32 as f32, d as i32 as f32 - u as i32 as f32); let v = if x != 0. && y != 0. { let k = h.hypot(w); (x * h / k, y * w / k) } else { (x, y) }; if old { (-v.0, -v.1) } else { v } } else { turned(words.first().and_then(|t| turns(c, t)).map_or(0.5, |a| if old { 0.25 - a } else { a })) };   // hacia una esquina, la mitad del camino pasa por las otras dos
                let len = ((w * dx).abs() + (h * dy).abs()).max(1e-3); (Way::Line(dx / len, dy / len, 0.5 - (w / 2. * dx + h / 2. * dy) / len), len)
            },
            "radial-gradient" => {
                let (l, r, u, d) = (cx.abs(), (w - cx).abs(), cy.abs(), (h - cy).abs()); let own = &words[..at.unwrap_or(words.len())]; let has = |s: &[u8]| own.iter().any(|w| ieq(w, s)); let sizes: Vec<_> = own.iter().filter_map(|t| len_of(c, t, em)).collect(); let near = has(b"closest-side") || has(b"closest-corner") || has(b"contain");
                let (mut rx, mut ry) = if near { (l.min(r), u.min(d)) } else { (l.max(r), u.max(d)) }; if let [a, ..] = sizes[..] { rx = a.at(w); ry = sizes.get(1).map_or(rx, |b| b.at(h)); }
                else { let side = has(b"closest-side") || has(b"farthest-side") || has(b"contain"); if has(b"circle") { rx = if side { if near { rx.min(ry) } else { rx.max(ry) } } else { rx.hypot(ry) }; ry = rx; } else if !side { rx *= std::f32::consts::SQRT_2; ry *= std::f32::consts::SQRT_2; } } let (rx, ry) = (rx.max(1e-3), ry.max(1e-3)); (Way::Ring(cx, cy, 1. / rx, 1. / ry), rx)
            },
            "conic-gradient" => (Way::Turn(cx, cy, words.iter().position(|w| ieq(w, b"from")).and_then(|i| turns(c, words.get(i + 1)?)).unwrap_or(0.)), 0.),
            _ => return None);
        // los colores, cada uno con su sitio; los que no lo dicen se reparten entre los de al lado
        let conic = is!(kind, "conic-gradient"); let mut l: Vec<(Option<f32>, Option<[f32; 4]>)> = vec![]; let place = |t: &[u8]| if let Some(a) = turns(c, t).filter(|_| conic) { Some(a) } else { len_of(c, t, em).map(|x| x.pct + if len > 0. { x.px / len } else { 0. }) };
        for g in &args[said as usize..] { let p = split(g, b' '); let (mut col, mut pos) = (None, vec![]); for t in p.iter() { if let Some(x) = place(t) { pos.push(x); } else if let Some(k) = parse_color(c, t, 0) { col = Some(soak(if k == CUR { cur } else { k }, alpha)); } } match (col, &pos[..]) { (Some(_), []) => l.push((None, col)), (_, p) => for &x in p { l.push((Some(x), col)); } } }
        while l.first().is_some_and(|s| s.1.is_none()) { l.remove(0); } while l.last().is_some_and(|s| s.1.is_none()) { l.pop(); } let n = l.len(); if n == 0 { return None; } if l[0].0.is_none() { l[0].0 = Some(0.); } if l[n - 1].0.is_none() { l[n - 1].0 = Some(1.); }
        let mut top = f32::MIN; for s in &mut l { if let Some(x) = &mut s.0 { *x = x.max(top); top = *x; } } let mut i = 1; while i < n { if l[i].0.is_some() { i += 1; continue; } let e = (i..n).find(|&k| l[k].0.is_some())?; let (a, z) = (l[i - 1].0?, l[e].0?); for k in i..e { l[k].0 = Some(a + (z - a) * (k - i + 1) as f32 / (e - i + 1) as f32); } i = e; }
        for i in 1..n { if l[i].1.is_none() { let (a, z) = (l[i - 1].1?, l[i + 1..].iter().find_map(|s| s.1)?); l[i].1 = Some(std::array::from_fn(|k| (a[k] + z[k]) / 2.)); } }   // una marca suelta dice dónde cae el color de en medio
        let (a, z) = (l[0].0?, l[n - 1].0?); let span = z - a; let flat = span < 1e-5; let (a, span) = if flat { if over { let c = l[n - 1].1?; l = vec![(Some(0.), Some(c)); 2]; (0., 1.) } else { (a - 1e-3, 2e-3) } } else { (a, span) };
        let size = if len > 0. { (len * span.min(4.) * 2.).clamp(64., 2048.) as usize } else { 1024 }; let ends = [l[0].1?, l[l.len() - 1].1?].map(dot); let mut k = 0; let body = (0..size).map(|i| { let t = a + span * (i as f32 + 0.5) / size as f32; while k + 1 < l.len() && l[k + 1].0.unwrap() <= t { k += 1; } let (p, c) = (l[k].0.unwrap(), l[k].1.unwrap()); let v = match l.get(k + 1) { Some(q) if t > p => { let f = ((t - p) / (q.0.unwrap() - p).max(1e-6)).min(1.); let q = q.1.unwrap(); std::array::from_fn(|i| c[i] + (q[i] - c[i]) * f) } _ => c }; dot(v) }); let lut = [ends[0]].into_iter().chain(body).chain([ends[1]]).collect();
        Some(Blend { lut, way, over, a, k: 1. / span })
    }
    /// Un solo color para todo.
    pub fn flat(c: u32, alpha: f32) -> Blend { Blend { lut: vec![dot(soak(c, alpha)); 3], way: Way::Line(0., 0., 0.), over: false, a: 0., k: 1. } }
    /// El color de un punto, contado desde la esquina de la caja.
    pub fn at(&self, x: f32, y: f32) -> u32 {
        let t = match self.way { Way::Line(a, b, c) => x * a + y * b + c, Way::Ring(cx, cy, a, b) => ((x - cx) * a).hypot((y - cy) * b), Way::Turn(cx, cy, from) => ((x - cx).atan2(cy - y) / std::f32::consts::TAU - from).rem_euclid(1.) };
        let t = (t - self.a) * self.k; let n = self.lut.len() - 2; self.lut[if self.over { 1 + ((t.rem_euclid(1.) * n as f32) as usize).min(n - 1) } else if t < 0. { 0 } else { 1 + ((t * n as f32) as usize).min(n) }]
    }
    /// Si toda la fila es del mismo color.
    pub fn level(&self) -> bool { matches!(self.way, Way::Line(a, ..) if a.abs() < 1e-7) }
}
