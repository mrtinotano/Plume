//! Los emojis con degradados (`COLR` versión 1), como los de los Android de ahora: un árbol de siluetas, colores, giros y mezclas.
//! El archivo puede venir de una web: hay tope de profundidad y de trabajo, y nada de lo que diga se sale del lienzo.
// límite: un degradado que se repite o rebota se queda con el color de su borde; se añade si alguna letra lo usa
use super::*;
use crate::board::{Fill, Grad, Way, blend};
use crate::svg::{M, UNIT, cover, mul, times};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Los modos de mezclar del archivo, en el orden de `board::OPS`. 99: no se ve nada; 98: se queda lo de debajo.
const MODES: [u8; 28] = [99, 9, 98, 0, 4, 1, 5, 2, 6, 3, 7, 10, 8, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 11, 22, 23, 24, 25];
fn f14(b: &[u8], o: usize) -> f32 { s2(b, o) as f32 / 16384. }
fn b3(b: &[u8], o: usize) -> usize { b4(b, o) >> 8 }

struct Sheet<'a> { f: &'a Face, w: usize, h: usize, /** lo que queda por gastar, en puntos */ left: Cell<usize> }
type Veil = Option<Rc<Vec<u8>>>;
impl Sheet<'_> {
    fn tint(&self, i: usize, a: f32) -> u32 { let (b, c) = (&*self.f.b, self.f.cpal); let e = c + b4(b, c + 8) + (b2(b, c + 12) + i) * 4; let (rgb, k) = if i == 0xFFFF || c == 0 || i >= b2(b, c + 2) { (0, 255) } else { ((b.at(e + 2) as u32) << 16 | (b.at(e + 1) as u32) << 8 | b.at(e) as u32, b.at(e + 3)) }; ((k as f32 * a.clamp(0., 1.) + 0.5) as u32) << 24 | rgb }
    /// Los colores de un degradado. `q`: dónde cae cada parada.
    fn grad(&self, o: usize, var: bool, way: Way, q: impl Fn(f32) -> f32) -> Fill { let b = &*self.f.b; let mut g = Grad::new(way); let by = if var { 10 } else { 6 }; for i in 0..b2(b, o + 1).min(256) { let s = o + 3 + i * by; g.stop(q(f14(b, s)), self.tint(b2(b, s + 2), f14(b, s + 4))); } Fill::Grad(Rc::new(RefCell::new(g))) }
    /// Extiende un color por todo lo que deja ver el velo.
    fn flood(&self, fill: &Fill, m: &M, veil: &Veil, out: &mut [u32]) {
        let mut row = vec![0; self.w]; for (y, o) in out.chunks_exact_mut(self.w).enumerate() { let v = veil.as_ref().map(|v| &v[y * self.w..][..self.w]); if v.is_some_and(|v| v.iter().all(|&c| c == 0)) { continue; } fill.row(m, y, &mut row); for (x, (o, &s)) in o.iter_mut().zip(&row).enumerate() { *o = blend(0, *o, v.map_or(s, |v| times(s, v[x] as u32))); } }
    }
    /// Pinta lo que hay en `p`. `m`: de las medidas de la letra a los puntos del lienzo.
    fn paint(&self, p: usize, m: M, veil: &Veil, deep: u8, out: &mut [u32]) -> Option<()> {
        let b = &*self.f.b; self.left.set(self.left.get().checked_sub(self.w * self.h + 64)?); if deep > 24 || p >= b.len() { return None; } let (n, to) = (|i: usize| s2(b, p + i) as f32, p + b3(b, p + 1)); let kind = b[p];
        // alrededor de un punto: se lleva allí, se hace y se vuelve
        let turn = |k: M, at: usize, out: &mut [u32]| { let (x, y) = if at > 0 { (n(at), n(at + 2)) } else { (0., 0.) }; self.paint(to, mul(&mul(&mul(&m, &[1., 0., 0., 1., x, y]), &k), &[1., 0., 0., 1., -x, -y]), veil, deep + 1, out) }; let half = std::f32::consts::PI;
        match kind {
            1 => { let list = self.f.colr + b4(b, self.f.colr + 18); let (from, all) = (b4(b, p + 2), b4(b, list)); for i in from..from + b[p + 1..].first().map_or(0, |&n| n as usize) { if i < all { self.paint(list + b4(b, list + 4 + i * 4), m, veil, deep + 1, out); } } }
            2 | 3 => self.flood(&Fill::Flat(self.tint(b2(b, p + 1), f14(b, p + 3))), &UNIT, veil, out),
            4 | 5 => {
                let (x, y) = (n(4), n(6)); let (dx, dy) = (n(8) - x, n(10) - y); let (px, py) = (n(14) - y, x - n(12)); let l = px * px + py * py; if l == 0. { return None; } let k = (dx * px + dy * py) / l; let (dx, dy) = (px * k, py * k);
                self.stretch(to, kind == 5, m, veil, out, |a, z| Way::Line([x + dx * a, y + dy * a, x + dx * z, y + dy * z]));
            }
            6 | 7 => { let (x, y, r) = (n(4), n(6), b2(b, p + 8) as f32); let (dx, dy, dr) = (n(10) - x, n(12) - y, b2(b, p + 14) as f32 - r); self.stretch(to, kind == 7, m, veil, out, |a, z| Way::Ring([x + dx * a, y + dy * a, r + dr * a, x + dx * z, y + dy * z, r + dr * z])); }
            8 | 9 => { let (a, z) = ((f14(b, p + 8) + 1.) / 2., (f14(b, p + 10) + 1.) / 2.); self.flood(&self.grad(to, kind == 9, Way::Cone([0., n(4), n(6)]), |t| a + (z - a) * t), &m, veil, out); }
            10 => {
                let mut l = vec![]; self.f.outline(b2(b, p + 4) as u16, self.f.em, 0., 0., &mut l); let mut a = vec![0u8; self.w * self.h];
                cover(l.iter().filter(|l| l.len() > 2).map(|l| &l[..]), Some(&mul(&m, &[1., 0., 0., -1., 0., 0.])), false, self.w, self.h, |y, x, c| for (i, &c) in c.iter().enumerate() { let k = y * self.w + x + i; a[k] = veil.as_ref().map_or(c, |v| (c as u32 * v[k] as u32 / 255) as u8); });
                self.paint(to, m, &Some(Rc::new(a)), deep + 1, out);
            }
            11 => { self.paint(self.f.tree(b2(b, p + 1))?, m, veil, deep + 1, out); }
            12 | 13 => { let t = p + b3(b, p + 4); let k: M = std::array::from_fn(|i| b4(b, t + i * 4) as i32 as f32 / 65536.); self.paint(to, mul(&m, &k), veil, deep + 1, out); }
            14 | 15 => { turn([1., 0., 0., 1., n(4), n(6)], 0, out); }
            16..=19 => { turn([f14(b, p + 4), 0., 0., f14(b, p + 6), 0., 0.], if kind > 17 { 8 } else { 0 }, out); }
            20..=23 => { let s = f14(b, p + 4); turn([s, 0., 0., s, 0., 0.], if kind > 21 { 6 } else { 0 }, out); }
            24..=27 => { let (s, c) = (f14(b, p + 4) * half).sin_cos(); turn([c, s, -s, c, 0., 0.], if kind > 25 { 6 } else { 0 }, out); }
            28..=31 => { turn([1., (f14(b, p + 6) * half).tan(), -(f14(b, p + 4) * half).tan(), 1., 0., 0.], if kind > 29 { 8 } else { 0 }, out); }
            32 => {
                let op = *MODES.get(b.at(p + 4) as usize)?; if op == 99 { return None; } let (mut under, mut over) = (vec![0; out.len()], vec![0; out.len()]); self.paint(p + b3(b, p + 5), m, &None, deep + 1, &mut under); if op != 98 { self.paint(to, m, &None, deep + 1, &mut over); for (d, s) in under.iter_mut().zip(over) { *d = blend(op, *d, s); } }
                for (i, (o, s)) in out.iter_mut().zip(under).enumerate() { *o = blend(0, *o, veil.as_ref().map_or(s, |v| times(s, v[i] as u32))); }
            }
            _ => return None,
        }
        Some(())
    }
    /// Un degradado cuyas paradas pueden empezar antes de 0 o acabar después de 1: se estira para que no se pierda ninguna.
    fn stretch(&self, line: usize, var: bool, m: M, veil: &Veil, out: &mut [u32], way: impl Fn(f32, f32) -> Way) {
        let b = &*self.f.b; let by = if var { 10 } else { 6 }; let (a, z) = (0..b2(b, line + 1).min(256)).map(|i| f14(b, line + 3 + i * by)).fold((0f32, 1f32), |(a, z), t| (a.min(t), z.max(t))); self.flood(&self.grad(line, var, way(a, z), |t| (t - a) / (z - a)), &m, veil, out);
    }
}
impl Face {
    /// Dónde está el árbol de una letra.
    fn tree(&self, g: usize) -> Option<usize> { let (b, o) = (&*self.b, self.colr); if o == 0 || b2(b, o) == 0 { return None; } let l = o + b4(b, o + 14); let r = |i: usize| l + 4 + i * 6; let i = seek(b4(b, l).min(70_000), g, |i| b2(b, r(i)))?; (b2(b, r(i)) == g).then(|| l + b4(b, r(i) + 2)) }
    pub(super) fn shaded(&self, g: u16, c: &Cut) -> Option<Bits> {
        let (b, o) = (&*self.b, self.colr); let p = self.tree(g as usize)?; let k = c.px / self.em; let list = b4(b, o + 22);
        // hasta dónde llega el dibujo: lo dice el archivo o, si no, un poco más que la letra
        let n = o + list; let r = |i: usize| n + 5 + i * 7; let clip = (list > 0).then(|| seek(b4(b, n + 1).min(70_000), g as usize, |i| b2(b, r(i) + 2)).filter(|&i| b2(b, r(i)) <= g as usize)).flatten().map(|i| { let t = n + b3(b, r(i) + 4); [1, 3, 5, 7].map(|i| s2(b, t + i) as f32) }).unwrap_or([-0.25, -0.4, 1.5, 1.2].map(|v| v * self.em));
        let (x0, y0, x1, y1) = ((clip[0] * k + c.sub).floor(), (-clip[3] * k).floor(), (clip[2] * k + c.sub).ceil(), (-clip[1] * k).ceil()); let (w, h) = (x1 - x0, y1 - y0); if !(w >= 1. && h >= 1. && w * h <= 4e6) { return None; } let (w, h) = (w as usize, h as usize);
        let s = Sheet { f: self, w, h, left: Cell::new(300_000_000) }; let mut out = vec![0; w * h]; s.paint(p, [k, 0., 0., -k, c.sub - x0, -y0], &None, 0, &mut out);
        Some(Bits { x: x0 as i32, y: y0 as i32, w: w as i32, h: h as i32, color: true, a: out.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, (p >> 24) as u8]).collect() })
    }
}
/// Un cuadrado con un degradado de rojo a azul, girado media vuelta. Y el archivo, roto byte a byte, no tumba nada ni se eterniza.
#[cfg(test)] #[test] fn emojis_con_degradado() {
    let w4 = |n: u32| n.to_be_bytes().to_vec(); let w2 = |n: i32| (n as u16).to_be_bytes().to_vec(); let w3 = |n: u32| n.to_be_bytes()[1..].to_vec(); let (mut head, mut hhea, mut maxp) = (vec![0; 54], vec![0; 36], vec![0; 6]); (head[18], head[51]) = (4, 1); (hhea[4], hhea[35]) = (4, 1); maxp[5] = 2;
    let cmap = [w2(0), w2(1), w2(3), w2(10), w4(12), w2(12), w2(0), w4(28), w4(0), w4(1), w4(0x1F600), w4(0x1F600), w4(1)].concat(); let hmtx = [w2(1024), w2(0)].concat(); let square = [w2(1), w2(0), w2(0), w2(1024), w2(1024), w2(3), w2(0), vec![1; 4], w2(0), w2(0), w2(1024), w2(0), w2(0), w2(1024), w2(0), w2(-1024)].concat(); let loca = [w4(0), w4(0), w4(square.len() as u32)].concat();
    let line = [vec![0], w2(2), w2(0), w2(0), w2(16384), w2(16384), w2(1), w2(16384)].concat(); let lin = [vec![4], w3(16), w2(0), w2(0), w2(1024), w2(0), w2(0), w2(1024), line].concat(); let turn = [vec![26], w3(10), w2(16384), w2(512), w2(512), lin].concat(); let glyph = [vec![10], w3(6), w2(1), turn].concat();
    let tree = [w4(1), w2(1), w4(10), glyph].concat(); let clip = [vec![1], w4(1), w2(1), w2(1), w3(12), vec![1], w2(0), w2(0), w2(1024), w2(1024)].concat(); let colr = [w2(1), w2(0), w4(0), w4(0), w2(0), w4(34), w4(0), w4(34 + tree.len() as u32), w4(0), w4(0), tree, clip].concat(); let cpal = [w2(0), w2(2), w2(1), w2(2), w4(14), w2(0), vec![0, 0, 255, 255, 255, 0, 0, 255]].concat();
    let l = [(b"COLR", colr), (b"CPAL", cpal), (b"cmap", cmap), (b"glyf", square), (b"head", head), (b"hhea", hhea), (b"hmtx", hmtx), (b"loca", loca), (b"maxp", maxp)]; let mut b = [w4(0x10000), w2(l.len() as i32), vec![0; 6]].concat(); let mut at = 12 + l.len() * 16; for (n, d) in &l { b.extend([n.to_vec(), w4(0), w4(at as u32), w4(d.len() as u32)].concat()); at += d.len(); } for (_, d) in l { b.extend(d); }
    let cut = Cut { px: 8., sub: 0., bold: false, slant: false, lcd: false }; let open = |b: &[u8]| Face::new(Blob::Web(b.to_vec().into()), 0, 0); let f = open(&b).unwrap(); let p = f.draw(f.gid('😀'), &cut).unwrap(); assert_eq!(([p.x, p.y, p.w, p.h], p.color), ([0, -8, 8, 8], true));
    let (a, z) = (&p.a[..4], &p.a[28..32]); assert!(a[2] > 220 && a[0] < 30 && a[3] == 255 && z[0] > 220 && z[2] < 30, "{a:?} {z:?}"); for i in 0..b.len() { for v in [0, 1, 32, 255] { let mut x = b.clone(); x[i] = v; if let Some(f) = open(&x) { f.draw(f.gid('😀'), &cut); } } if let Some(f) = open(&b[..i]) { f.draw(1, &cut); } }
}
