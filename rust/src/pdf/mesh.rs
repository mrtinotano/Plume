//! Los degradados de un PDF: de lado a lado, de dentro afuera, por fórmula, y con mallas de triángulos y de parches curvos.
use super::ink::{Func, Reader, Space};
use super::{Dict, Doc, Ob};
use crate::board::Pic;
use crate::paint::Rect;
use crate::svg::{M, P, mul, times, to, undo};

/// Un vértice y su color: en rojo, verde y azul, o el punto del degradado en el primero.
type Dot = (P, [f32; 3]);
enum Kind { /** en cada punto, una cuenta */ Map(M, [f32; 4]), Line([f32; 4]), Ring([f32; 6]), Mesh(Vec<[Dot; 3]>) }
pub struct Shade { kind: Kind, sp: Space, f: Option<Func>, /** colores del principio al final */ lut: Vec<u32>, ends: [bool; 2], pub back: Option<u32>, pub bbox: Option<[f32; 4]> }
const STEPS: usize = 512;
impl Shade {
    pub fn read(doc: &Doc, o: &Ob, res: Option<&Dict>) -> Option<Shade> {
        let o = doc.val(o); let d = o.dict()?; let g = |k: &str| doc.nums(d.get(k)); let four = |v: Vec<f32>| <[f32; 4]>::try_from(v).ok(); let sp = Space::read(doc, d.get("ColorSpace"), res, 0)?; let kind = doc.at(d, "ShadingType").int()?; let f = d.get("Function"); let f = if f.nil() { None } else { Some(Func::read(doc, f, 0)?) }; let back = g("Background"); let back = (!back.is_empty()).then(|| sp.rgb(&back));
        let dom = { let v = g("Domain"); if v.len() >= 2 { (v[0], v[1]) } else { (0., 1.) } }; let e = doc.at(d, "Extend"); let end = |i: usize| matches!(e.list().get(i), Some(Ob::Bool(true)));
        let mut s = Shade { kind: Kind::Mesh(vec![]), sp, f, lut: vec![], ends: [end(0), end(1)], back, bbox: four(g("BBox")) }; let mut range = dom;
        s.kind = match kind {
            1 => { s.f.as_ref()?; Kind::Map(super::face::matrix(&g("Matrix")).unwrap_or(super::face::FLAT), four(g("Domain")).unwrap_or([0., 1., 0., 1.])) } 2 => Kind::Line(four(g("Coords"))?), 3 => Kind::Ring(<[f32; 6]>::try_from(g("Coords")).ok()?),
            4..=7 => { let Ob::Stream(st) = &o else { return None }; let dec = g("Decode"); if s.f.is_some() && dec.len() >= 6 { range = (dec[4], dec[5]); } let int = |k: &str| doc.at(d, k).int().unwrap_or(0).clamp(0, 32) as u32; Kind::Mesh(s.mesh(kind, &doc.plain(st), [int("BitsPerCoordinate"), int("BitsPerComponent"), int("BitsPerFlag")], &dec, doc.at(d, "VerticesPerRow").int().unwrap_or(0).max(0) as usize, range)?) } _ => return None
        };
        if let (Some(f), false) = (&s.f, kind == 1) { s.lut = (0..=STEPS).map(|i| s.sp.rgb(&f.run(&[range.0 + (range.1 - range.0) * i as f32 / STEPS as f32]))).collect(); } else if matches!(kind, 2 | 3) { return None; } Some(s)
    }
    /// Los triángulos de una malla. Los parches se parten en cuadritos.
    fn mesh(&self, kind: i64, b: &[u8], [bc, bk, bf]: [u32; 3], dec: &[f32], per: usize, range: (f32, f32)) -> Option<Vec<[Dot; 3]>> {
        let n = if self.f.is_some() { 1 } else { self.sp.n() }; if bc == 0 || bk == 0 || dec.len() < 4 + n * 2 || n == 0 { return None; } let mut r = Reader::new(b); let mut o: Vec<[Dot; 3]> = vec![]; const MOST: usize = 400_000;
        let num = |r: &mut Reader, bits: u32, d: &[f32]| d[0] + r.get(bits) as f32 / ((1u64 << bits) - 1) as f32 * (d[1] - d[0]); let point = |r: &mut Reader| (num(r, bc, &dec[..2]), num(r, bc, &dec[2..4]));
        let color = |r: &mut Reader| -> [f32; 3] { let c: Vec<f32> = (0..n).map(|k| num(r, bk, &dec[4 + k * 2..])).collect(); if self.f.is_some() { [(c[0] - range.0) / (range.1 - range.0).max(1e-9), 0., 0.] } else { let c = self.sp.rgb(&c); [16, 8, 0].map(|s| (c >> s & 255) as f32) } };
        match kind {
            4 => { let mut t: Vec<Dot> = vec![]; while !r.over() && o.len() < MOST { let f = r.get(bf) & 3; let v = (point(&mut r), color(&mut r)); r.align(); match (f, t.len()) { (0, _) | (_, 0..=2) => { if t.len() >= 3 { t.clear(); } t.push(v); } (1, _) => t = vec![t[1], t[2], v], _ => t = vec![t[0], t[2], v] } if t.len() == 3 { o.push([t[0], t[1], t[2]]); } } }
            5 => { if per < 2 || per > 1 << 16 { return None; } let mut up: Vec<Dot> = vec![]; while !r.over() && o.len() < MOST { let l: Vec<Dot> = (0..per).map(|_| { let v = (point(&mut r), color(&mut r)); r.align(); v }).collect(); for i in 1..per { if up.len() == per { o.push([up[i - 1], up[i], l[i - 1]]); o.push([up[i], l[i], l[i - 1]]); } } up = l; } }
            _ => {
                let all = if kind == 6 { 12 } else { 16 }; let mut p = [(0f32, 0f32); 16]; let mut c = [[0f32; 3]; 4];
                while !r.over() && o.len() < MOST {
                    let f = r.get(bf) & 3; let (q, k) = (p, c); let mut from = 0; if f > 0 { let i = f as usize * 3; p[..4].copy_from_slice(&[q[i], q[i + 1], q[i + 2], q[(i + 3) % 12]]); c[0] = k[f as usize]; c[1] = k[(f as usize + 1) & 3]; from = 4; }
                    for p in &mut p[from..all] { *p = point(&mut r); } for c in &mut c[from / 2..] { *c = color(&mut r); } r.align();
                    // los 16 puntos en cuadro: los del borde dan la vuelta, y los de dentro, si no vienen, salen de ellos
                    let mut g = [[(0f32, 0f32); 4]; 4]; for (i, (a, b)) in [(0, 0), (0, 1), (0, 2), (0, 3), (1, 3), (2, 3), (3, 3), (3, 2), (3, 1), (3, 0), (2, 0), (1, 0), (1, 1), (1, 2), (2, 2), (2, 1)].into_iter().enumerate().take(all) { g[a][b] = p[i]; }
                    if kind == 6 { let w = |t: [(P, f32); 8]| t.iter().fold((0., 0.), |s, (p, k)| (s.0 + p.0 * k / 9., s.1 + p.1 * k / 9.)); for (a, b) in [(1, 1), (1, 2), (2, 1), (2, 2)] { let (na, fa) = if a == 1 { (0, 3) } else { (3, 0) }; let (nb, fb) = if b == 1 { (0, 3) } else { (3, 0) }; g[a][b] = w([(g[na][nb], -4.), (g[na][b], 6.), (g[a][nb], 6.), (g[na][fb], -2.), (g[fa][nb], -2.), (g[fa][b], 3.), (g[a][fb], 3.), (g[fa][fb], -1.)]); } }
                    const N: usize = 10; let at = |u: f32, v: f32| -> Dot { let bz = |t: f32| { let s = 1. - t; [s * s * s, 3. * s * s * t, 3. * s * t * t, t * t * t] }; let (bu, bv) = (bz(u), bz(v)); let mut s = (0., 0.); for i in 0..4 { for j in 0..4 { let k = bu[i] * bv[j]; s.0 += g[i][j].0 * k; s.1 += g[i][j].1 * k; } } (s, std::array::from_fn(|i| (c[0][i] * (1. - v) + c[1][i] * v) * (1. - u) + (c[3][i] * (1. - v) + c[2][i] * v) * u)) };
                    let l: Vec<Dot> = (0..=N).flat_map(|i| (0..=N).map(move |j| (i, j))).map(|(i, j)| at(i as f32 / N as f32, j as f32 / N as f32)).collect(); for i in 0..N { for j in 0..N { let k = i * (N + 1) + j; o.push([l[k], l[k + 1], l[k + N + 1]]); o.push([l[k + 1], l[k + N + 2], l[k + N + 1]]); } }
                }
            }
        } Some(o)
    }
    /// Pinta el trozo `r` de la pantalla. `m`: de donde se define a la pantalla. `whole`: con el color de fondo donde no llegue.
    pub fn pic(&self, m: &M, r: Rect, whole: bool) -> Option<Pic> {
        let (w, h) = ((r[2] - r[0]).max(0) as usize, (r[3] - r[1]).max(0) as usize); let u = undo(m)?; let none = self.back.filter(|_| whole).unwrap_or(0); let mut p = Pic::new(w, h, || vec![none; w * h])?; let lut = |t: f32| self.lut[(t.clamp(0., 1.) * STEPS as f32 + 0.5) as usize];
        if let Kind::Mesh(l) = &self.kind {
            for t in l {
                let q = t.map(|d| { let p = to(m, d.0); (p.0 - r[0] as f32, p.1 - r[1] as f32) }); let (x0, x1, y0, y1) = (q[0].0.min(q[1].0).min(q[2].0), q[0].0.max(q[1].0).max(q[2].0), q[0].1.min(q[1].1).min(q[2].1), q[0].1.max(q[1].1).max(q[2].1)); let d = (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * (q[1].1 - q[0].1); if !(d.abs() > 1e-9) { continue; }
                for y in y0.floor().max(0.) as usize..(y1.ceil().max(0.) as usize).min(h) { for x in x0.floor().max(0.) as usize..(x1.ceil().max(0.) as usize).min(w) {
                    let (fx, fy) = (x as f32 + 0.5 - q[0].0, y as f32 + 0.5 - q[0].1); let b = (fx * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * fy) / d; let c = ((q[1].0 - q[0].0) * fy - fx * (q[1].1 - q[0].1)) / d; let a = 1. - b - c; const E: f32 = -0.02; if a < E || b < E || c < E { continue; }
                    let v: [f32; 3] = std::array::from_fn(|i| t[0].1[i] * a + t[1].1[i] * b + t[2].1[i] * c); p.px[y * w + x] = if self.f.is_some() { lut(v[0]) } else { let k = |v: f32| (v.clamp(0., 255.) + 0.5) as u32; 0xFF00_0000 | k(v[0]) << 16 | k(v[1]) << 8 | k(v[2]) };
                } }
            } return Some(p);
        }
        let u = if let Kind::Map(k, _) = &self.kind { undo(&mul(m, k))? } else { u }; let b = self.bbox;
        for y in 0..h { for x in 0..w {
            let q = to(&u, (r[0] as f32 + x as f32 + 0.5, r[1] as f32 + y as f32 + 0.5)); if let (Some(b), false) = (b, matches!(self.kind, Kind::Map(..))) { if q.0 < b[0] || q.0 > b[2] || q.1 < b[1] || q.1 > b[3] { continue; } }
            let t = match self.kind {
                Kind::Map(_, d) => { if q.0 >= d[0] && q.0 <= d[1] && q.1 >= d[2] && q.1 <= d[3] { p.px[y * w + x] = self.sp.rgb(&self.f.as_ref()?.run(&[q.0, q.1])); } continue; } Kind::Line([a, b, c, d]) => { let (dx, dy) = (c - a, d - b); let l = dx * dx + dy * dy; if l == 0. { continue; } ((q.0 - a) * dx + (q.1 - b) * dy) / l }
                Kind::Ring([x0, y0, r0, x1, y1, r1]) => {
                    let (cx, cy, dr) = (x1 - x0, y1 - y0, r1 - r0); let (px, py) = (q.0 - x0, q.1 - y0); let (a, b, c) = (cx * cx + cy * cy - dr * dr, px * cx + py * cy + r0 * dr, px * px + py * py - r0 * r0); let ok = |t: f32| t.is_finite() && r0 + t * dr >= 0. && (t >= 0. || self.ends[0]) && (t <= 1. || self.ends[1]);
                    let (s, z) = if a.abs() < 1e-6 { let t = c / (2. * b); (t, t) } else { let e = b * b - a * c; if e < 0. { continue; } let e = e.sqrt(); let (s, z) = ((b + e) / a, (b - e) / a); (s.max(z), s.min(z)) }; if ok(s) { s } else if ok(z) { z } else { continue }
                } Kind::Mesh(_) => continue
            }; if (t < 0. && !self.ends[0]) || (t > 1. && !self.ends[1]) || t.is_nan() { continue; } p.px[y * w + x] = lut(t);
        } } Some(p)
    }
}
/// Multiplica una imagen por lo que deja ver otra.
pub fn fade(px: &mut [u32], a: impl Iterator<Item = u8>) { for (p, a) in px.iter_mut().zip(a) { if a < 255 { *p = times(*p, a as u32); } } }
