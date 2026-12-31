//! Lo que se le hace a una caja ya dibujada con todo lo que lleva dentro: recortarla con una forma (`clip-path`), pasarla por un filtro (`filter`),
//! mezclarla con lo de debajo (`mix-blend-mode`) o dejarla ver a través de un degradado (`mask-image`).
use crate::board::blur;
use crate::css::{CUR, Env, Pos, Style, len_of, parse_num, scan_to, split};
use crate::paint::{Rect, inter, over, thin};
use crate::shade::{self, Shade};
use crate::svg::{P, Path};
use crate::util::*;

pub enum Act { /** cada color nuevo sale de los tres de antes y de un número fijo */ Dye([f32; 12]), Fade(f32), Blur(f32), Drop(Shade) }
/// Las medidas, en píxeles y desde la esquina de la caja.
#[derive(Default)]
pub struct Veil { /** hasta dónde se ve */ pub r: Option<[f32; 4]>, /** la forma, cuando no es un rectángulo */ pub form: Vec<Vec<P>>, pub even: bool, pub acts: Vec<Act>, /** su sitio en `board::OPS` */ pub blend: u8, pub mask: bool }

pub fn of(c: &Env, strs: &Strs, s: &Style, w: f32, h: f32) -> Option<Veil> {
    if s.snip.is_empty() && s.filt.is_empty() && s.blend == 0 && !s.mask.grad { return None; }
    let mut v = Veil { blend: s.blend, mask: s.mask.grad, acts: acts(c, strs.get(s.filt), s.i.font_px, s.i.color), ..Default::default() }; let t = strs.get(s.snip); if !t.starts_with(b"clip(") || matches!(s.pos, Pos::Absolute | Pos::Fixed) { v.snip(c, t, s.i.font_px, w, h); } (v.r.is_some() || v.blend != 0 || v.mask || !v.acts.is_empty()).then_some(v)
}
/// Lo que un `backdrop-filter` le hace a lo que hay debajo.
pub fn glass(c: &Env, v: &[u8], em: f32) -> Veil { Veil { acts: acts(c, v, em, 0), ..Default::default() } }
/// Cuánto se sale de la caja lo que diga un `filter`.
pub fn far(c: &Env, v: &[u8], em: f32) -> f32 { if v.is_empty() { 0. } else { reach(&acts(c, v, em, 0)) } }
fn reach(l: &[Act]) -> f32 { l.iter().map(|a| match a { Act::Blur(s) => s * 3. + 1., Act::Drop(s) => s.x.abs().max(s.y.abs()) + s.blur * 1.5 + 1., _ => 0. }).sum() }

fn acts(c: &Env, v: &[u8], em: f32, color: u32) -> Vec<Act> {
    let (mut l, mut p) = (vec![], 0); while l.len() < 12 {
        let Some(o) = v.findc(b'(', p) else { break }; let e = scan_to(v, o + 1, b")"); let (name, b) = (v[p..o].trim_ascii().to_ascii_lowercase(), v.cut(o + 1, e).trim_ascii()); p = (e + 1).min(v.len());
        let k = if b.is_empty() { 1. } else { parse_num(c, b, 1.).max(0.) }; let one = k.min(1.); let m = |a: [f32; 9]| Act::Dye([a[0], a[1], a[2], 0., a[3], a[4], a[5], 0., a[6], a[7], a[8], 0.]); let line = |k: f32, o: f32| Act::Dye([k, 0., 0., o, 0., k, 0., o, 0., 0., k, o]);
        let gray = |[r, g, b]: [f32; 3], s: f32| m([r + (1. - r) * s, g - g * s, b - b * s, r - r * s, g + (1. - g) * s, b - b * s, r - r * s, g - g * s, b + (1. - b) * s]);
        l.push(match &name[..] {
            b"brightness" => line(k, 0.), b"contrast" => line(k, 0.5 - 0.5 * k), b"invert" => line(1. - 2. * one, one), b"opacity" => Act::Fade(one), b"grayscale" => gray([0.2126, 0.7152, 0.0722], 1. - one), b"saturate" => gray([0.213, 0.715, 0.072], k),
            b"sepia" => { let s = 1. - one; m([0.393 + 0.607 * s, 0.769 - 0.769 * s, 0.189 - 0.189 * s, 0.349 - 0.349 * s, 0.686 + 0.314 * s, 0.168 - 0.168 * s, 0.272 - 0.272 * s, 0.534 - 0.534 * s, 0.131 + 0.869 * s]) }
            b"hue-rotate" => { let t = b.text(); let n = t.trim_end_matches(|c: char| c.is_ascii_alphabetic()); let a = n.parse::<f32>().unwrap_or(0.) * match &t[n.len()..] { "turn" => std::f32::consts::TAU, "rad" => 1., "grad" => std::f32::consts::PI / 200., _ => std::f32::consts::PI / 180. }; let (s, c) = a.sin_cos();
                m([0.213 + c * 0.787 - s * 0.213, 0.715 - c * 0.715 - s * 0.715, 0.072 - c * 0.072 + s * 0.928, 0.213 - c * 0.213 + s * 0.143, 0.715 + c * 0.285 + s * 0.14, 0.072 - c * 0.072 - s * 0.283, 0.213 - c * 0.213 - s * 0.787, 0.715 - c * 0.715 + s * 0.715, 0.072 + c * 0.928 + s * 0.072]) }
            b"blur" => Act::Blur(len_of(c, b, em).map_or(0., |l| l.px).clamp(0., 400.)), b"drop-shadow" => match shade::list(c, b, em, true) { Some(q) => Act::Drop(Shade { c: if q[0].c == CUR { color } else { q[0].c }, blur: q[0].blur.min(400.), ..q[0] }), None => continue }, _ => continue
        });
    } l.retain(|a| !matches!(a, Act::Blur(s) if *s <= 0.)); l
}
/// `at 20% center`, `at right 10px top`…
fn spot(t: &[&[u8]], len: &dyn Fn(&[u8], f32) -> Option<f32>, w: f32, h: f32) -> P {
    let (mut x, mut y, mut i) = (None, None, 0); while let Some(k) = t.get(i) {
        i += 1; let mut side = |whole: f32, end: bool| { let o = t.get(i).and_then(|t| len(t, whole)); if t.len() > 2 && o.is_some() { i += 1; } let o = if t.len() > 2 { o.unwrap_or(0.) } else { 0. }; if end { whole - o } else { o } };
        match &k.to_ascii_lowercase()[..] { b"left" => x = Some(side(w, false)), b"right" => x = Some(side(w, true)), b"top" => y = Some(side(h, false)), b"bottom" => y = Some(side(h, true)), b"center" => if x.is_none() && i == 1 { x = Some(w / 2.) } else { y = y.or(Some(h / 2.)) }, k => if x.is_none() { x = len(k, w) } else { y = len(k, h) } }
    } (x.unwrap_or(w / 2.), y.unwrap_or(h / 2.))
}
/// Uno de los cuatro lados cuando se escriben de uno a cuatro valores.
fn pick<'a>(n: &[&'a [u8]], i: usize) -> &'a [u8] { n[match (i, n.len()) { (_, 1) | (2, 2) => 0, (3, 2 | 3) => 1, (i, l) => i.min(l - 1) }] }

impl Veil {
    fn snip(&mut self, c: &Env, v: &[u8], em: f32, w: f32, h: f32) {
        let Some(o) = v.findc(b'(', 0) else { return }; let name = v[..o].to_ascii_lowercase(); let body = v.cut(o + 1, scan_to(v, o + 1, b")")); let len = |t: &[u8], whole: f32| len_of(c, t, em).map(|l| l.at(whole)); let l = |t: &[u8], whole: f32| len(t, whole).unwrap_or(0.); let t = split(body, b' '); let mut p = Path::new(0.1);
        match name.rsplit(|b| ws(*b)).next().unwrap_or_default() {
            k @ (b"inset" | b"rect" | b"clip" /* el `clip` de antes */ | b"xywh") => {
                let cut = t.iter().position(|x| ieq(x, b"round")).unwrap_or(t.len()); let n = &t[..cut]; if n.is_empty() { return; } let edge = |i: usize, whole: f32, auto: f32| if ieq(pick(n, i), b"auto") { auto } else { l(pick(n, i), whole) };
                let [x0, y0, x1, y1] = match k { b"inset" => [l(pick(n, 3), w), l(pick(n, 0), h), w - l(pick(n, 1), w), h - l(pick(n, 2), h)], b"rect" | b"clip" => [edge(3, w, 0.), edge(0, h, 0.), edge(1, w, w), edge(2, h, h)], _ => { let (x, y) = (l(pick(n, 0), w), l(pick(n, 1), h)); [x, y, x + l(pick(n, 2), w), y + l(pick(n, 3), h)] } };
                let r = [x0, y0, x1.max(x0), y1.max(y0)]; self.r = Some(r); let round = t.get(cut + 1..).unwrap_or_default(); let k = round.iter().position(|x| *x == b"/").unwrap_or(round.len()); if k == 0 { return; } let (a, b) = (&round[..k], round.get(k + 1..).filter(|b| !b.is_empty()).unwrap_or(&round[..k])); let (bw, bh) = (r[2] - r[0], r[3] - r[1]);
                let mut q: [P; 4] = std::array::from_fn(|i| (l(pick(a, i), w).max(0.), l(pick(b, i), h).max(0.))); let f = [bw / (q[0].0 + q[1].0), bw / (q[2].0 + q[3].0), bh / (q[0].1 + q[3].1), bh / (q[1].1 + q[2].1)].into_iter().filter(|f| !f.is_nan()).fold(1f32, f32::min); for q in &mut q { *q = (q.0 * f, q.1 * f); } if q.iter().all(|q| q.0 < 0.5 || q.1 < 0.5) { return; }
                p.start((r[0] + q[0].0, r[1])); for (a, z, i) in [((r[2] - q[1].0, r[1]), (r[2], r[1] + q[1].1), 1), ((r[2], r[3] - q[2].1), (r[2] - q[2].0, r[3]), 2), ((r[0] + q[3].0, r[3]), (r[0], r[3] - q[3].1), 3), ((r[0], r[1] + q[0].1), (r[0] + q[0].0, r[1]), 0)] { p.line(a); if q[i].0 > 0. && q[i].1 > 0. { p.arc(q[i].0, q[i].1, 0., false, true, z); } } p.close();
            }
            k @ (b"circle" | b"ellipse") => {
                let at = t.iter().position(|x| ieq(x, b"at")).unwrap_or(t.len()); let (cx, cy) = spot(t.get(at + 1..).unwrap_or_default(), &len, w, h); let (sx, sy) = ([cx.abs(), (w - cx).abs()], [cy.abs(), (h - cy).abs()]); let least = |v: &[f32]| v.iter().copied().fold(f32::MAX, f32::min); let most = |v: &[f32]| v.iter().copied().fold(0., f32::max);
                let side = |t: Option<&&[u8]>, v: &[f32], whole: f32| match t { Some(t) if ieq(t, b"farthest-side") => most(v), Some(t) if !ieq(t, b"closest-side") => l(t, whole).max(0.), _ => least(v) };
                if k == b"circle" { let r = side(t[..at].first(), &[sx, sy].concat(), ((w * w + h * h) / 2.).sqrt()); p.oval(cx, cy, r, r); } else { p.oval(cx, cy, side(t[..at].first(), &sx, w), side(t[..at].get(1), &sy, h)); }
            }
            b"polygon" => { let (mut q, mut n) = (0, 0); while q < body.len() && n < 5000 { let e = scan_to(body, q, b","); let t = split(body.cut(q, e), b' '); q = e + 1; if t.len() < 2 { self.even |= t.first().is_some_and(|t| ieq(t, b"evenodd")); continue; } let z = (l(t[0], w), l(t[1], h)); if n == 0 { p.start(z); } else { p.line(z); } n += 1; } }
            b"path" => { let s = body.trim_ascii(); self.even = s.starts_with(b"evenodd"); let Some(a) = s.iter().position(|b| matches!(b, b'"' | b'\'')) else { return }; p.read(s.cut(a + 1, s.len() - 1)); for p in p.v.iter_mut().flat_map(|v| &mut v.0) { *p = (p.0 * c.s, p.1 * c.s); } }
            _ => return
        }
        if p.v.is_empty() && self.r.is_some() { return; }
        self.form = p.v.into_iter().map(|v| v.0).filter(|v| v.len() > 2).collect(); let b = self.form.iter().flatten().fold([f32::MAX, f32::MAX, f32::MIN, f32::MIN], |a, p| [a[0].min(p.0), a[1].min(p.1), a[2].max(p.0), a[3].max(p.1)]); self.r = Some(if self.form.is_empty() { [0.; 4] } else { [b[0].floor(), b[1].floor(), b[2].ceil(), b[3].ceil()] });
    }
    /// Lo que se ve de una caja que está en (x, y).
    pub fn clip(&self, clip: Rect, x: f32, y: f32) -> Rect { self.r.map_or(clip, |r| inter(clip, x + r[0], y + r[1], r[2] - r[0], r[3] - r[1])) }
    /// ¿Solo recorta?
    pub fn plain(&self) -> bool { self.acts.is_empty() && self.blend == 0 && !self.mask }
    pub fn holds(&self, p: P) -> bool { self.form.is_empty() || crate::board::inside(self.form.iter().map(|v| &v[..]), p, self.even) }
    pub fn far(&self) -> f32 { reach(&self.acts) }
    /// Cuánto se ve de cada punto de un recuadro de `w` por `h` en el que la caja está en `at`.
    pub fn cover(&self, at: P, w: usize, h: usize) -> Vec<u8> { let mut a = vec![0; w * h]; crate::svg::cover(self.form.iter().map(|v| &v[..]), Some(&[1., 0., 0., 1., at.0, at.1]), self.even, w, h, |y, x, r| a[y * w + x..][..r.len()].copy_from_slice(r)); a }
    /// Pasa los filtros. Los colores van ya multiplicados por lo opacos que son.
    pub fn run(&self, px: &mut [u32], w: usize, h: usize) {
        for a in &self.acts { match a {
            Act::Fade(k) => { let k = (k * 256.) as u32; for p in px.iter_mut() { *p = thin(*p, k); } }
            Act::Dye(m) => { let (mut was, mut now) = (0, 0); for p in px.iter_mut().filter(|p| **p != 0) { if *p != was { was = *p; let a = (was >> 24) as f32; let [r, g, b] = [16, 8, 0].map(|k| (was >> k & 255) as f32); now = (0..3).fold(was & 0xFF00_0000, |o, i| o | (((m[i * 4] * r + m[i * 4 + 1] * g + m[i * 4 + 2] * b + m[i * 4 + 3] * a).clamp(0., a) + 0.5) as u32) << (16 - i * 8)); } *p = now; } }
            Act::Blur(s) => { let l = [24, 16, 8, 0].map(|k| { let mut v: Vec<u8> = px.iter().map(|p| (p >> k) as u8).collect(); haze(&mut v, w, h, *s); v }); for (i, p) in px.iter_mut().enumerate() { let a = l[0][i]; *p = (0..4).fold(0, |o, k| o << 8 | l[k][i].min(a) as u32); } }
            Act::Drop(q) => { let (dx, dy) = (q.x.round() as i64, q.y.round() as i64); let mut v = vec![0u8; w * h]; for y in 0..h as i64 { let j = y - dy; if j < 0 || j >= h as i64 { continue; } for x in 0..w as i64 { let i = x - dx; if i >= 0 && i < w as i64 { v[(y * w as i64 + x) as usize] = (px[(j * w as i64 + i) as usize] >> 24) as u8; } } } haze(&mut v, w, h, q.blur / 2.);
                let c = q.c; let full = 0xFF00_0000 | c & 0xFF_FFFF; let ca = c >> 24; for (p, a) in px.iter_mut().zip(v) { if a == 0 || *p >> 24 == 255 { continue; } let a = a as u32 * ca / 255; let s = thin(full, a + (a >> 7)); *p = over(s, *p) & 0xFF_FFFF | (*p >> 24) + (s >> 24) * (255 - (*p >> 24)) / 255 << 24; } }
        } }
    }
}
/// Emborrona. Cuando es mucho se hace en pequeño y se vuelve a estirar, que no se nota y cuesta una fracción.
fn haze(a: &mut Vec<u8>, w: usize, h: usize, s: f32) {
    let f = (s / 3.) as usize; if f < 2 || w < f * 2 || h < f * 2 { blur(a, w, h, s); return; } let (nw, nh) = (w.div_ceil(f), h.div_ceil(f)); let mut t = vec![0u32; nw * nh]; for y in 0..h { for x in 0..w { t[y / f * nw + x / f] += a[y * w + x] as u32; } }
    let mut t: Vec<u8> = t.iter().map(|v| (v / (f * f) as u32).min(255) as u8).collect(); blur(&mut t, nw, nh, s / f as f32); let at = |v: usize, n: usize| { let p = ((v * 2 + 1) as f32 / (2 * f) as f32 - 0.5).max(0.); let i = (p as usize).min(n - 1); (i, (i + 1).min(n - 1), ((p - i as f32) * 256.) as u32) };
    let xs: Vec<_> = (0..w).map(|x| at(x, nw)).collect(); for y in 0..h { let (j, k, v) = at(y, nh); for (x, &(i, l, u)) in xs.iter().enumerate() { let g = |r: usize| t[r * nw + i] as u32 * (256 - u) + t[r * nw + l] as u32 * u; a[y * w + x] = ((g(j) * (256 - v) + g(k) * v) >> 16) as u8; } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn recortes_y_filtros() {
        let c = Env { s: 1., vw: 800., vh: 600., rem: 16., paper: false, cq: [0.; 2] }; let f = |s: &str| { let mut v = Veil::default(); v.snip(&c, s.as_bytes(), 16., 200., 100.); v };
        assert_eq!(f("inset(0 -100vmax)").r, Some([-800., 0., 1000., 100.])); assert_eq!(f("inset(10% 20px 30px)").r, Some([20., 10., 180., 70.])); assert!(f("inset(0 round 10px)").form[0].len() > 8); assert!(f("inset(0 round 0)").form.is_empty()); assert_eq!(f("rect(auto 50px auto 10px)").r, Some([10., 0., 50., 100.]));
        let q = f("circle(50% at 50% 50%)"); assert!(q.holds((100., 50.)) && q.holds((100. + 78., 50.)) && !q.holds((100. + 80., 50.))); let q = f("circle()"); assert!(q.holds((149., 50.)) && !q.holds((151., 50.))); let q = f("circle(30px at right 10px top)"); assert!(q.holds((165., 5.)) && !q.holds((155., 5.)));
        let q = f("polygon(0 0, 100% 0, 0 100%)"); assert!(q.holds((10., 10.)) && !q.holds((190., 90.))); assert_eq!(f("circle(0)").r, Some([0.; 4])); assert!(f("url(#a)").r.is_none()); assert!(f("path('M0 0H50V50H0Z')").holds((25., 25.)));
        let g = |s: &str, p: u32| { let v = Veil { acts: acts(&c, s.as_bytes(), 16., 0xFF00_0000), ..Default::default() }; let mut p = [p]; v.run(&mut p, 1, 1); p[0] }; assert_eq!((g("invert(1)", 0xFFFF_0000), g("grayscale(100%)", 0xFFFF_FFFF), g("brightness(0) invert(1)", 0xFF12_3456), g("brightness(50%)", 0x8080_8080)), (0xFF00_FFFF, 0xFFFF_FFFF, 0xFFFF_FFFF, 0x8040_4040));
        for s in ["blur(1e30px)", "blur(-5px)", "blur(NaNpx)", "drop-shadow(1e30px -1e30px 1e30px red)", "drop-shadow(", "brightness(1e39) contrast(1e39) hue-rotate(1e39deg)", "saturate(-9)", "opacity(1e9)", "blur(9px", "((((", ")", "blur(1px) blur(1px) blur(1px) blur(1px) blur(1px) blur(1px) blur(1px) blur(1px) blur(1px) blur(1px) blur(1px) blur(1px) blur(1px) blur(1px)"] { let v = Veil { acts: acts(&c, s.as_bytes(), 16., 0), ..Default::default() }; assert!(v.acts.len() <= 12 && !v.far().is_nan()); for (w, h) in [(1, 1), (7, 3), (1, 50)] { let mut p = vec![0x80FF_1234; w * h]; v.run(&mut p, w, h); } }
        let v = Veil { acts: acts(&c, b"drop-shadow(2px 0 0 red)", 16., 0), ..Default::default() }; let mut p = [0xFF00_00FF, 0, 0, 0]; v.run(&mut p, 4, 1); assert_eq!(p[0], 0xFF00_00FF); assert!(p[2] >> 16 >= 0xFEFD && p[1] == 0 && p[3] == 0, "{p:x?}"); let mut a = vec![0u8; 10_000]; for y in 40..60 { a[y * 100 + 40..][..20].fill(255); } haze(&mut a, 100, 100, 9.); assert!(a[5050] > 60 && a[5050] < 200 && a[5070] > 0 && a[0] == 0, "{} {}", a[5050], a[5070]);
    }
}
