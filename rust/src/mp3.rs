//! Sonido MP3 (normas ISO/IEC 11172-3 y 13818-3, capa III), escrito aquí. De cada trozo salen 1152 muestras por canal (576 en los de baja frecuencia), a dos canales.
//! límite: solo la capa III, que es la que se usa; ni las capas I y II ni el «formato libre».
use crate::aac::Book;
use crate::h264::{Bits, R};
use std::f64::consts::PI;
use std::sync::OnceLock;
const BAD: &str = "sonido dañado";
/// Las tablas fijas de la norma: longitud de cada código, a qué par de números corresponde, y la ventana del filtro.
static TAB: &[u8] = include_bytes!("datos/mp3.bin");

/// Lo que dice la cabecera de un trozo.
#[derive(Clone, Copy, PartialEq)] pub struct Head { pub rate: u32, pub chans: usize, /** muestras que salen */ pub n: usize, /** lo que ocupa */ pub size: usize, pub kbps: u32, /** 0: MPEG-1, 1: MPEG-2, 2: MPEG-2.5 */ ver: usize, ri: usize, crc: bool, mode: u32, ext: u32 }
pub fn head(b: &[u8]) -> Option<Head> {
    let h = u32::from_be_bytes(b.get(..4)?.try_into().ok()?); if h >> 21 != 0x7FF || h >> 17 & 3 != 1 { return None; } let ver = match h >> 19 & 3 { 3 => 0, 2 => 1, 0 => 2, _ => return None }; let (bi, si) = ((h >> 12 & 15) as usize, (h >> 10 & 3) as usize); if bi == 0 || bi == 15 || si == 3 { return None; }
    let kbps = if ver == 0 { [0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320][bi] } else { [0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160][bi] }; let rate = [44100, 48000, 32000][si] >> ver; let mode = h >> 6 & 3; let n = if ver == 0 { 1152 } else { 576 };
    Some(Head { rate, chans: if mode == 3 { 1 } else { 2 }, n, size: (n / 8 * kbps as usize * 1000 / rate as usize) + (h >> 9 & 1) as usize, kbps, ver, ri: ver * 3 + si, crc: h >> 16 & 1 == 0, mode, ext: h >> 4 & 3 })
}
/// Cuánto ocupan los datos fijos que van detrás de la cabecera.
pub fn side(h: &Head) -> usize { match (h.ver, h.chans) { (0, 1) | (1.., 2) => 17, (0, _) => 32, _ => 9 } }

const LONG: [[u8; 22]; 9] = [
    [4, 4, 4, 4, 4, 4, 6, 6, 8, 8, 10, 12, 16, 20, 24, 28, 34, 42, 50, 54, 76, 158], [4, 4, 4, 4, 4, 4, 6, 6, 6, 8, 10, 12, 16, 18, 22, 28, 34, 40, 46, 54, 54, 192], [4, 4, 4, 4, 4, 4, 6, 6, 8, 10, 12, 16, 20, 24, 30, 38, 46, 56, 68, 84, 102, 26],
    [6, 6, 6, 6, 6, 6, 8, 10, 12, 14, 16, 20, 24, 28, 32, 38, 46, 52, 60, 68, 58, 54], [6, 6, 6, 6, 6, 6, 8, 10, 12, 14, 16, 18, 22, 26, 32, 38, 46, 54, 62, 70, 76, 36], [6, 6, 6, 6, 6, 6, 8, 10, 12, 14, 16, 20, 24, 28, 32, 38, 46, 52, 60, 68, 58, 54],
    [6, 6, 6, 6, 6, 6, 8, 10, 12, 14, 16, 20, 24, 28, 32, 38, 46, 52, 60, 68, 58, 54], [6, 6, 6, 6, 6, 6, 8, 10, 12, 14, 16, 20, 24, 28, 32, 38, 46, 52, 60, 68, 58, 54], [12, 12, 12, 12, 12, 12, 16, 20, 24, 28, 32, 40, 48, 56, 64, 76, 90, 2, 2, 2, 2, 2]];
const SHORT: [[u8; 13]; 9] = [
    [4, 4, 4, 4, 6, 8, 10, 12, 14, 18, 22, 30, 56], [4, 4, 4, 4, 6, 6, 10, 12, 14, 16, 20, 26, 66], [4, 4, 4, 4, 6, 8, 12, 16, 20, 26, 34, 42, 12], [4, 4, 4, 6, 6, 8, 10, 14, 18, 26, 32, 42, 18], [4, 4, 4, 6, 8, 10, 12, 14, 18, 24, 32, 44, 12], [4, 4, 4, 6, 8, 10, 12, 14, 18, 24, 30, 40, 18],
    [4, 4, 4, 6, 8, 10, 12, 14, 18, 24, 30, 40, 18], [4, 4, 4, 6, 8, 10, 12, 14, 18, 24, 30, 40, 18], [8, 8, 8, 12, 16, 20, 24, 28, 36, 2, 2, 2, 26]];
const PRE: [u8; 22] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 3, 2, 0];
/// En los de baja frecuencia: cuántas bandas van con cada tamaño, según cómo se guarden y la clase de bloque.
const FEW: [[[u8; 4]; 3]; 6] = [[[6, 5, 5, 5], [9, 9, 9, 9], [6, 9, 9, 9]], [[6, 5, 7, 3], [9, 9, 12, 6], [6, 9, 12, 6]], [[11, 10, 0, 0], [18, 18, 0, 0], [15, 18, 0, 0]], [[7, 7, 7, 0], [12, 12, 12, 0], [6, 15, 12, 0]], [[6, 6, 6, 3], [12, 9, 9, 6], [6, 12, 9, 6]], [[8, 8, 5, 0], [15, 12, 9, 0], [6, 18, 9, 0]]];

struct Tabs { books: Vec<Book>, quads: [Book; 2], pow: Vec<f32>, /** por clase de bloque: 36 salidas de 18 entradas, ya con su ventana; el 2, 12 de 6 */ turn: [Vec<f32>; 4], cos: Vec<[f32; 33]>, win: Vec<f32>, alias: [(f32, f32); 8] }
fn tabs() -> &'static Tabs {
    static T: OnceLock<Tabs> = OnceLock::new();
    T.get_or_init(|| {
        const N: [usize; 15] = [4, 9, 9, 16, 16, 36, 36, 36, 64, 64, 64, 256, 256, 256, 256]; let all: usize = N.iter().sum(); let mut at = 0;
        let books = N.iter().map(|&n| { let mut c = 0u32; let l = (at..at + n).map(|i| { let len = TAB[i]; let r = (c, TAB[all + i] as u16, len); c = c.wrapping_add(1 << (32 - len)); r }).collect(); at += n; Book::new(l) }).collect();
        let quad = |code: [u32; 16], len: [u8; 16]| Book::new((0..16).map(|i| (code[i] << (32 - len[i]), i as u16, len[i])).collect());
        let wave = |i: usize, n: usize| (PI / n as f64 * (i as f64 + 0.5)).sin();
        let win = |t: usize, i: usize| match (t, i) { (0, _) | (1, 0..18) | (3, 18..) => wave(i, 36), (1, 18..24) | (3, 12..18) => 1., (1, 24..30) => wave(i - 18, 12), (3, 6..12) => wave(i - 6, 12), _ => 0. };
        let turn = [0, 1, 2, 3].map(|t| { let n = if t == 2 { 12 } else { 36 }; (0..n / 2).flat_map(|k| (0..n).map(move |i| (k, i))).map(|(k, i)| ((PI / (2 * n) as f64 * ((2 * i + 1 + n / 2) * (2 * k + 1)) as f64).cos() * if t == 2 { wave(i, 12) } else { win(t, i) }) as f32).collect() });
        let cos = (0..32).map(|k| std::array::from_fn(|i| { let i = if i < 16 { i } else { i + 16 }; (((16 + i) * (2 * k + 1)) as f64 * PI / 64.).cos() as f32 })).collect();
        let w = |i: usize| i32::from_le_bytes(TAB[2 * all + i * 4..][..4].try_into().unwrap()) as f32 / 65536.; let win = (0..512).map(|i| if i <= 256 { w(i) } else if i & 63 != 0 { -w(512 - i) } else { w(512 - i) }).collect();
        Tabs { books, quads: [quad([1, 5, 4, 5, 6, 5, 4, 4, 7, 3, 6, 0, 7, 2, 3, 1], [1, 4, 4, 5, 4, 6, 5, 6, 4, 5, 5, 6, 5, 6, 6, 6]), quad(std::array::from_fn(|i| 15 - i as u32), [4; 16])], pow: (0..8207).map(|i| (i as f64).powf(4. / 3.) as f32).collect(), turn, cos, win, alias: [-0.6, -0.535, -0.33, -0.185, -0.095, -0.041, -0.0142, -0.0037].map(|c: f64| { let r = (1. + c * c).sqrt(); ((1. / r) as f32, (c / r) as f32) }) }
    })
}
#[derive(Clone, Default)] struct Gran { len: usize, big: usize, gain: i32, comp: usize, kind: usize, mixed: bool, sel: [usize; 3], sub: [i32; 3], /** dónde acaban las dos primeras zonas */ ends: [usize; 2], pre: bool, half: bool, quad: usize, sf: Vec<u8>, /** los que no valen como posición */ bad: Vec<bool> }
struct Chan { keep: Vec<f32>, v: Vec<f32>, off: usize }
pub struct Dec { pub rate: u32, /** lo que sobró de los trozos de antes, que los siguientes aún pueden usar */ pool: Vec<u8>, chans: [Chan; 2] }
impl Dec {
    pub fn new(rate: u32) -> Dec { let c = || Chan { keep: vec![0.; 576], v: vec![0.; 1024], off: 0 }; Dec { rate, pool: vec![], chans: [c(), c()] } }
    pub fn frame(&mut self, d: &[u8]) -> R<Vec<[f32; 2]>> {
        let h = head(d).ok_or(BAD)?; let from = if h.crc { 6 } else { 4 }; let body = from + side(&h); let mut b = Bits::new(d.get(from..body).ok_or(BAD)?); let old = h.ver == 0; let back = b.u(if old { 9 } else { 8 }) as usize; b.u(match (old, h.chans) { (true, 1) => 5, (true, _) => 3, (_, n) => n as u32 });
        let mut same = [[false; 4]; 2]; if old { for s in same.iter_mut().take(h.chans) { for v in s { *v = b.bit(); } } } let grans = if old { 2 } else { 1 }; let mut g: Vec<Gran> = vec![]; let (long, short) = (&LONG[h.ri], &SHORT[h.ri]); let upto = |n: usize| long.iter().take(n).map(|v| *v as usize).sum::<usize>();
        for _ in 0..grans * h.chans {
            let mut x = Gran { len: b.u(12) as usize, big: b.u(9) as usize * 2, gain: b.u(8) as i32, comp: b.u(if old { 4 } else { 9 }) as usize, ..Default::default() }; if x.big > 576 { return Err(BAD); }
            if b.bit() { x.kind = b.u(2) as usize; x.mixed = b.bit(); if x.kind == 0 { return Err(BAD); } for s in &mut x.sel[..2] { *s = b.u(5) as usize; } for s in &mut x.sub { *s = b.u(3) as i32; } x.ends = [if x.kind == 2 { short[..3].iter().map(|v| *v as usize * 3).sum() } else { upto(8) }, 576]; }
            else { for s in &mut x.sel { *s = b.u(5) as usize; } let (a, z) = (b.u(4) as usize + 1, b.u(3) as usize + 1); x.ends = [upto(a), upto(a + z)]; } if old { x.pre = b.bit(); } x.half = b.bit(); x.quad = b.bit() as usize; if x.kind != 2 { x.mixed = false; } g.push(x);
        }
        let have = self.pool.len(); let mut main = if back <= have { self.pool[have - back..].to_vec() } else { vec![] }; let fresh = d.get(body..h.size.min(d.len())).unwrap_or(&[]); main.extend_from_slice(fresh); self.pool.extend_from_slice(fresh); let n = self.pool.len().saturating_sub(512); self.pool.drain(..n);
        let mut out = vec![[0f32; 2]; h.n]; if back > have { return Ok(out); }   // empieza a mitad: le falta lo de antes, y suena a partir del siguiente
        let mut at = 0; for gr in 0..grans {
            let mut x = [vec![0f32; 576], vec![0f32; 576]]; let mut top = [0; 2]; for c in 0..h.chans { let i = gr * h.chans + c; let prev = if gr == 1 { g[c].sf.clone() } else { vec![] }; let end = at + g[i].len; let mut b = Bits { d: &main, p: at }; scale(&mut b, &h, &mut g[i], c, &prev, if gr == 1 { same[c] } else { [false; 4] })?; top[c] = coefs(&mut b, &h, &g[i], end, &mut x[c])?; at = end; }
            if h.chans == 2 && h.mode == 1 && h.ext > 0 { let [l, r] = &mut x; stereo(&h, &g[gr * 2 + 1], l, r); top = [top[0].max(top[1]); 2]; }
            for c in 0..h.chans { let s = &g[gr * h.chans + c]; mix(s, &mut x[c], short); let t = if s.kind == 2 { 576 } else { top[c] }; self.chans[c].sound(s, &mut x[c], t, &mut out[gr * 576..], c); }
        }
        if h.chans == 1 { for v in &mut out { v[1] = v[0]; } } Ok(out)
    }
}
/// Cuánto hay que subir o bajar cada banda.
fn scale(b: &mut Bits, h: &Head, g: &mut Gran, c: usize, prev: &[u8], same: [bool; 4]) -> R<()> {
    let mut l = vec![]; if h.ver == 0 {
        let (a, z) = ([0, 0, 0, 0, 3, 1, 1, 1, 2, 2, 2, 3, 3, 3, 4, 4][g.comp], [0, 1, 2, 3, 0, 1, 2, 3, 1, 2, 3, 1, 2, 3, 2, 3][g.comp]);
        if g.kind == 2 { let n = if g.mixed { 17 } else { 18 }; for _ in 0..n { l.push(b.u(a) as u8); } for _ in 0..18 { l.push(b.u(z) as u8); } } else { for (k, r) in [0..6, 6..11, 11..16, 16..21].into_iter().enumerate() { for i in r { l.push(if same[k] { *prev.get(i).ok_or(BAD)? } else { b.u(if k < 2 { a } else { z }) as u8 }); } } }
    } else {
        let tilt = h.mode == 1 && h.ext & 1 != 0 && c == 1; let s = if tilt { g.comp / 2 } else { g.comp }; let (n, k) = if tilt { match s { 0..180 => ([s / 36, s % 36 / 6, s % 36 % 6, 0], 3), 180..244 => ([(s - 180) >> 4, (s - 180) % 16 >> 2, (s - 180) % 4, 0], 4), _ => ([(s - 244) / 3, (s - 244) % 3, 0, 0], 5) } } else { match s { 0..400 => ([(s >> 4) / 5, (s >> 4) % 5, s % 16 >> 2, s % 4], 0), 400..500 => ([((s - 400) >> 2) / 5, ((s - 400) >> 2) % 5, s % 4, 0], 1), _ => { g.pre = true; ([(s - 500) / 3, (s - 500) % 3, 0, 0], 2) } } };
        let few = FEW[k][if g.kind != 2 { 0 } else if g.mixed { 2 } else { 1 }]; for (n, m) in n.into_iter().zip(few) { for _ in 0..m { let v = b.u(n as u32) as u8; l.push(v); g.bad.push(tilt && v as u32 == (1 << n) - 1); } }
    } l.resize(40, 0); g.bad.resize(40, false); g.sf = l; if b.over() { Err(BAD) } else { Ok(()) }
}
/// Las bandas de un bloque: cuánto miden y, en los cortos, de cuál de los tres son (3: de los largos).
fn bands(h: &Head, g: &Gran) -> Vec<(usize, usize)> {
    let short = &SHORT[h.ri]; if g.kind != 2 { return LONG[h.ri].iter().map(|n| (*n as usize, 3)).collect(); } let mut l = vec![]; let mut from = 0; if g.mixed { let n = if h.ver == 0 { 8 } else { 6 }; l.extend(LONG[h.ri][..n].iter().map(|n| (*n as usize, 3))); from = 3; } for s in &short[from..] { for w in 0..3 { l.push((*s as usize, w)); } } l
}
/// Los números que describen el sonido por frecuencias. Dice hasta dónde hay algo.
fn coefs(b: &mut Bits, h: &Head, g: &Gran, end: usize, x: &mut [f32]) -> R<usize> {
    let t = tabs(); if end > b.d.len() * 8 || b.p > end { return Err(BAD); } let mut i = 0;
    for z in 0..3 { let stop = g.big.min(if z < 2 { g.ends[z] } else { 576 }); let s = g.sel[z]; let (k, lin) = match s { 0 | 4 | 14 => (0, 0), 1..4 => (s, 0), 5..14 => (s - 1, 0), 15 => (13, 0), 16..24 => (14, [1, 2, 3, 4, 6, 8, 10, 13][s - 16]), _ => (15, [4, 5, 6, 7, 8, 9, 11, 13][s - 24]) }; if k == 0 { i = i.max(stop); continue; } let book = &t.books[k - 1];
        while i < stop { let v = book.read(b)?; for q in [v >> 4, v & 15] { let mut q = q; if q == 15 && lin > 0 { q += b.u(lin) as usize; } if q > 0 { let v = t.pow[q]; x[i] = if b.bit() { -v } else { v }; } i += 1; } if b.p > end { return Err(BAD); } } }
    while i + 4 <= 576 && b.p < end { let q = t.quads[g.quad].read(b)?; let from = i; for k in 0..4 { if q & 8 >> k != 0 { x[i] = if b.bit() { -1. } else { 1. }; } i += 1; } if b.p > end { x[from..i].fill(0.); break; } }
    // Cada banda, a su volumen.
    let mut p = 0; for (k, (n, w)) in bands(h, g).into_iter().enumerate() { let sf = g.sf.get(k).copied().unwrap_or(0) as i32 + if g.pre && w == 3 { PRE[k.min(21)] as i32 } else { 0 }; let e = (g.gain - 210 - if w < 3 { 8 * g.sub[w] } else { 0 }) as f32 / 4. - sf as f32 * if g.half { 1. } else { 0.5 }; let m = e.exp2(); for v in &mut x[p..p + n] { *v *= m; } p += n; }
    Ok(x.iter().rposition(|v| *v != 0.).map_or(0, |i| i + 1))
}
/// Los que guardan los dos canales a medias: la suma y la diferencia, o uno solo y hacia qué lado cae.
fn stereo(h: &Head, g: &Gran, l: &mut [f32], r: &mut [f32]) {
    let (ms, tilt) = (h.ext & 2 != 0, h.ext & 1 != 0); let both = |l: &mut [f32], r: &mut [f32]| for (a, b) in l.iter_mut().zip(r) { let (m, s) = (*a * std::f32::consts::FRAC_1_SQRT_2, *b * std::f32::consts::FRAC_1_SQRT_2); *a = m + s; *b = m - s; }; if !tilt { both(l, r); return; }
    let b = bands(h, g); let mut p = 576; let mut some = [false; 4]; for k in (0..b.len()).rev() { let (n, w) = b[k]; p -= n; let (l, r) = (&mut l[p..p + n], &mut r[p..p + n]); if w == 3 && some[..3].contains(&true) { some[3] = true; } some[w] |= r.iter().any(|v| *v != 0.);
        let j = if k + if w == 3 { 1 } else { 3 } >= b.len() { k.saturating_sub(if w == 3 { 1 } else { 3 }) } else { k }; let q = g.sf[j] as i32; if some[w] || (if h.ver == 0 { q >= 7 } else { g.bad[j] }) { if ms { both(l, r); } continue; }
        let (a, z) = if h.ver == 0 { let t = (q as f32 * std::f32::consts::PI / 12.).tan(); if q == 6 { (1., 0.) } else { (t / (1. + t), 1. / (1. + t)) } } else { let m = if g.comp & 1 != 0 { 0.5f32 } else { 0.25 }; if q & 1 != 0 { ((-m * ((q + 1) / 2) as f32).exp2(), 1.) } else { (1., (-m * (q / 2) as f32).exp2()) } }; for (l, r) in l.iter_mut().zip(r) { *r = *l * z; *l *= a; } }
}
/// En los bloques cortos, alterna los tres; en los largos, deshace lo que se cuela de cada franja en la de al lado.
fn mix(g: &Gran, x: &mut [f32], short: &[u8; 13]) {
    if g.kind == 2 { let mut p = if g.mixed { 36 } else { 0 }; for &n in &short[if g.mixed { 3 } else { 0 }..] { let n = n as usize; let v = x[p..p + 3 * n].to_vec(); for i in 0..n { for w in 0..3 { x[p + 3 * i + w] = v[w * n + i]; } } p += 3 * n; } }
    let t = tabs(); for s in 1..if g.kind != 2 { 32 } else if g.mixed { 2 } else { 1 } { for (i, (cs, ca)) in t.alias.iter().enumerate() { let (a, b) = (x[18 * s - 1 - i], x[18 * s + i]); x[18 * s - 1 - i] = a * cs - b * ca; x[18 * s + i] = b * cs + a * ca; } }
}
impl Chan {
    /// De frecuencias a sonido, en dos pasos: 32 franjas de 18 muestras, y el filtro que las junta.
    fn sound(&mut self, g: &Gran, x: &mut [f32], top: usize, out: &mut [[f32; 2]], c: usize) {
        let t = tabs(); let mut s = [[0f32; 32]; 18]; let last = (top + 8).div_ceil(18).min(32); for b in 0..32 { let mut y = [0f32; 36]; if b < last { let x = &x[b * 18..b * 18 + 18]; let kind = if g.mixed && b < 2 { 0 } else { g.kind };
            if kind == 2 { for w in 0..3 { for k in 0..6 { let v = x[w + 3 * k]; for (y, m) in y[6 + 6 * w..18 + 6 * w].iter_mut().zip(&t.turn[2][k * 12..k * 12 + 12]) { *y += v * m; } } } } else { for k in 0..18 { let v = x[k]; for (y, m) in y.iter_mut().zip(&t.turn[kind][k * 36..k * 36 + 36]) { *y += v * m; } } } }
            let keep = &mut self.keep[b * 18..b * 18 + 18]; for i in 0..18 { let v = y[i] + keep[i]; s[i][b] = if b & i & 1 != 0 { -v } else { v }; } keep.copy_from_slice(&y[18..]); }
        for (s, out) in s.iter().zip(out.chunks_exact_mut(32)) {
            let mut v = [0f32; 33]; for (s, m) in s.iter().zip(&t.cos) { for (v, m) in v.iter_mut().zip(m) { *v += s * m; } } self.off = (self.off + 960) & 1023; let o = &mut self.v[self.off..self.off + 64];
            o[16] = 0.; for i in 0..16 { o[i] = v[i]; o[32 - i] = -v[i]; } o[32..49].copy_from_slice(&v[16..]); for i in 1..16 { o[64 - i] = v[16 + i]; }
            let mut r = [0f32; 32]; for i in 0..8 { for (at, w) in [(i * 128, i * 64), (i * 128 + 96, i * 64 + 32)] { let at = (self.off + at) & 1023; for ((r, v), w) in r.iter_mut().zip(&self.v[at..at + 32]).zip(&t.win[w..w + 32]) { *r += v * w; } } } for (o, r) in out.iter_mut().zip(r) { o[c] = r; }
        }
    }
}
