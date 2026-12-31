//! Vídeo H.264 (norma ITU-T H.264), escrito aquí: perfiles Baseline, Main y High con 8 bits y color 4:2:0, que es lo que mandan las webs.
//! Recibe los trozos («NAL») de cada imagen y devuelve la imagen; el orden en que se ven lo pone quien sabe la hora de cada una.
//! Lo que llega puede estar escrito con mala idea: se lee con comprobaciones, y ante algo imposible se da la imagen por perdida.
//! límite: sin vídeo entrelazado, sin grupos de porciones y sin 10 bits; si alguna web lo pide, `Err` y se ve el aviso.
use std::sync::Arc;

pub type R<T> = Result<T, &'static str>;
const BAD: &str = "vídeo dañado";
/// Tablas fijas de las normas H.264 y AAC (`aac.rs` usa el final).
pub const TAB: &[u8; 13864] = include_bytes!("datos/video.bin");

// ───── Bits ─────
pub struct Bits<'a> { pub d: &'a [u8], pub p: usize }
impl<'a> Bits<'a> {
    pub fn new(d: &'a [u8]) -> Bits<'a> { Bits { d, p: 0 } }
    #[inline] pub fn peek(&self) -> u32 { let i = self.p >> 3; let mut b = [0u8; 8]; if let Some(s) = self.d.get(i..i + 8) { b.copy_from_slice(s); } else if let Some(s) = self.d.get(i..) { b[..s.len()].copy_from_slice(s); } ((u64::from_be_bytes(b) << (self.p & 7)) >> 32) as u32 }
    #[inline] pub fn u(&mut self, n: u32) -> u32 { if n == 0 { return 0; } let v = self.peek() >> (32 - n); self.p += n as usize; v }
    #[inline] pub fn bit(&mut self) -> bool { let v = self.d.get(self.p >> 3).is_some_and(|b| b >> (7 - (self.p & 7)) & 1 != 0); self.p += 1; v }
    #[inline] pub fn ue(&mut self) -> u32 { let z = self.peek().leading_zeros(); self.p += z as usize; if z > 31 { return u32::MAX; } self.u(z + 1).wrapping_sub(1) }
    /// Ningún número de verdad pasa de ahí: así las cuentas con ellos nunca se desbordan.
    #[inline] pub fn se(&mut self) -> i32 { let v = self.ue().min(1 << 23); if v & 1 != 0 { (v / 2 + 1) as i32 } else { -((v / 2) as i32) } }
    pub fn over(&self) -> bool { self.p > self.d.len() * 8 }
    pub fn align(&mut self) { self.p = (self.p + 7) & !7; }
    /// ¿Queda algo antes del bit que marca el final?
    fn more(&self) -> bool { let Some(e) = self.d.iter().rposition(|b| *b != 0) else { return false }; self.p < e * 8 + 7 - self.d[e].trailing_zeros() as usize }
}
/// Quita los bytes 3 que se intercalan para que no aparezca un falso principio de trozo.
fn plain(d: &[u8]) -> Vec<u8> {
    let mut o = Vec::with_capacity(d.len() + 8); let mut z = 0; for &b in d { if z >= 2 && b == 3 { z = 0; continue; } z = if b == 0 { z + 1 } else { 0 }; o.push(b); } o
}

// ───── Tablas ─────
const ZZ4: [u8; 16] = [0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15];
const ZZ8: [u8; 64] = [0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63];
const DEF4: [[u8; 16]; 2] = [[6, 13, 13, 20, 20, 20, 28, 28, 28, 28, 32, 32, 32, 37, 37, 42], [10, 14, 14, 20, 20, 20, 24, 24, 24, 24, 27, 27, 27, 30, 30, 34]];
const DEF8: [[u8; 64]; 2] = [[6, 10, 10, 13, 11, 13, 16, 16, 16, 16, 18, 18, 18, 18, 18, 23, 23, 23, 23, 23, 23, 25, 25, 25, 25, 25, 25, 25, 27, 27, 27, 27, 27, 27, 27, 27, 29, 29, 29, 29, 29, 29, 29, 31, 31, 31, 31, 31, 31, 33, 33, 33, 33, 33, 36, 36, 36, 36, 38, 38, 38, 40, 40, 42],
    [9, 13, 13, 15, 13, 15, 17, 17, 17, 17, 19, 19, 19, 19, 19, 21, 21, 21, 21, 21, 21, 22, 22, 22, 22, 22, 22, 22, 24, 24, 24, 24, 24, 24, 24, 24, 25, 25, 25, 25, 25, 25, 25, 27, 27, 27, 27, 27, 27, 28, 28, 28, 28, 28, 30, 30, 30, 30, 32, 32, 32, 33, 33, 35]];
const N4: [[i32; 3]; 6] = [[10, 16, 13], [11, 18, 14], [13, 20, 16], [14, 23, 18], [16, 25, 20], [18, 29, 23]];
const N8: [[i32; 6]; 6] = [[20, 18, 32, 19, 25, 24], [22, 19, 35, 21, 28, 26], [26, 23, 42, 24, 33, 31], [28, 25, 45, 26, 35, 33], [32, 28, 51, 30, 40, 38], [36, 32, 58, 34, 46, 43]];
const LPS: [[u8; 4]; 64] = [[128, 176, 208, 240], [128, 167, 197, 227], [128, 158, 187, 216], [123, 150, 178, 205], [116, 142, 169, 195], [111, 135, 160, 185], [105, 128, 152, 175], [100, 122, 144, 166], [95, 116, 137, 158], [90, 110, 130, 150], [85, 104, 123, 142], [81, 99, 117, 135], [77, 94, 111, 128], [73, 89, 105, 122], [69, 85, 100, 116], [66, 80, 95, 110], [62, 76, 90, 104], [59, 72, 86, 99], [56, 69, 81, 94], [53, 65, 77, 89], [51, 62, 73, 85], [48, 59, 69, 80], [46, 56, 66, 76], [43, 53, 63, 72], [41, 50, 59, 69], [39, 48, 56, 65], [37, 45, 54, 62], [35, 43, 51, 59], [33, 41, 48, 56], [32, 39, 46, 53], [30, 37, 43, 50], [29, 35, 41, 48],
    [27, 33, 39, 45], [26, 31, 37, 43], [24, 30, 35, 41], [23, 28, 33, 39], [22, 27, 32, 37], [21, 26, 30, 35], [20, 24, 29, 33], [19, 23, 27, 31], [18, 22, 26, 30], [17, 21, 25, 28], [16, 20, 23, 27], [15, 19, 22, 25], [14, 18, 21, 24], [14, 17, 20, 23], [13, 16, 19, 22], [12, 15, 18, 21], [12, 14, 17, 20], [11, 14, 16, 19], [11, 13, 15, 18], [10, 12, 15, 17], [10, 12, 14, 16], [9, 11, 13, 15], [9, 11, 12, 14], [8, 10, 12, 14], [8, 9, 11, 13], [7, 9, 11, 12], [7, 9, 10, 12], [7, 8, 10, 11], [6, 8, 9, 11], [6, 7, 9, 10], [6, 7, 8, 9], [2, 2, 2, 2]];
const DOWN: [u8; 64] = [0, 0, 1, 2, 2, 4, 4, 5, 6, 7, 8, 9, 9, 11, 11, 12, 13, 13, 15, 15, 16, 16, 18, 18, 19, 19, 21, 21, 22, 22, 23, 24, 24, 25, 26, 26, 27, 27, 28, 29, 29, 30, 30, 30, 31, 32, 32, 33, 33, 33, 34, 34, 35, 35, 35, 36, 36, 36, 37, 37, 37, 38, 38, 63];
const SIG8: [u8; 63] = [0, 1, 2, 3, 4, 5, 5, 4, 4, 3, 3, 4, 4, 4, 5, 5, 4, 4, 4, 4, 3, 3, 6, 7, 7, 7, 8, 9, 10, 9, 8, 7, 7, 6, 11, 12, 13, 11, 6, 7, 8, 9, 14, 10, 9, 8, 6, 11, 12, 13, 11, 6, 9, 14, 10, 9, 11, 12, 13, 11, 14, 10, 12];
const LAST8: [u8; 63] = [0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 6, 6, 6, 6, 7, 7, 7, 7, 8, 8, 8];
const CBP: [[u8; 48]; 2] = [[47, 31, 15, 0, 23, 27, 29, 30, 7, 11, 13, 14, 39, 43, 45, 46, 16, 3, 5, 10, 12, 19, 21, 26, 28, 35, 37, 42, 44, 1, 2, 4, 8, 17, 18, 20, 24, 6, 9, 22, 25, 32, 33, 34, 36, 40, 38, 41],
    [0, 16, 1, 2, 4, 8, 32, 3, 5, 10, 12, 15, 47, 7, 11, 13, 14, 6, 9, 31, 35, 37, 42, 44, 33, 34, 36, 40, 39, 43, 45, 46, 17, 18, 20, 24, 19, 21, 26, 28, 23, 27, 29, 30, 22, 25, 38, 41]];
const QC: [u8; 22] = [29, 30, 31, 32, 32, 33, 34, 34, 35, 35, 36, 36, 37, 37, 37, 38, 38, 38, 39, 39, 39, 39];
const ALPHA: [u8; 36] = [4, 4, 5, 6, 7, 8, 9, 10, 12, 13, 15, 17, 20, 22, 25, 28, 32, 36, 40, 45, 50, 56, 63, 71, 80, 90, 101, 113, 127, 144, 162, 182, 203, 226, 255, 255];
const BETA: [u8; 36] = [2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13, 14, 14, 15, 15, 16, 16, 17, 17, 18, 18];
const TC: [[u8; 3]; 36] = [[0, 0, 0], [0, 0, 1], [0, 0, 1], [0, 0, 1], [0, 0, 1], [0, 1, 1], [0, 1, 1], [1, 1, 1], [1, 1, 1], [1, 1, 1], [1, 1, 1], [1, 1, 2], [1, 1, 2], [1, 1, 2], [1, 1, 2], [1, 2, 3], [1, 2, 3], [2, 2, 3], [2, 2, 4], [2, 3, 4], [2, 3, 4], [3, 3, 5], [3, 4, 6], [3, 4, 6], [4, 5, 7], [4, 5, 8], [4, 6, 9], [5, 7, 10], [6, 8, 11], [6, 8, 13], [7, 10, 14], [8, 11, 16], [9, 12, 18], [10, 13, 20], [11, 15, 23], [13, 17, 25]];
/// Lugar de cada bloque de 4×4, por orden de llegada.
const fn bx(n: usize) -> usize { n & 1 | n >> 1 & 2 }
const fn by(n: usize) -> usize { n >> 1 & 1 | n >> 2 & 2 }

/// Códigos de longitud variable, preparados una vez: por cuántos ceros lleva delante y lo que sigue.
struct Vlc { token: [[(u8, u8); 128]; 4], zeros: [[(u8, u8); 512]; 15] }
fn vlc() -> &'static Vlc {
    static V: std::sync::OnceLock<Box<Vlc>> = std::sync::OnceLock::new();
    V.get_or_init(|| {
        let mut v = Box::new(Vlc { token: [[(0, 0); 128]; 4], zeros: [[(0, 0); 512]; 15] }); let mut put = |t: usize, n: usize, len: u8, c: u8| { if len == 0 { return; } let k = 8 - c.leading_zeros() as usize; let at = (len as usize - k) * 8 + ((c as usize) << (4 - k) & 7); for e in &mut v.token[t][at..at + (1 << (4 - k))] { *e = (n as u8, len); } };
        for t in 0..3 { for n in 0..68 { put(t, n, TAB[8192 + t * 68 + n], TAB[8464 + t * 68 + n]); } } for n in 0..20 { put(3, n, TAB[8736 + n], TAB[8756 + n]); }
        for t in 0..15 { for n in 0..16 { let (l, c) = (TAB[8776 + t * 16 + n] as usize, TAB[9016 + t * 16 + n] as usize); if l > 0 { for e in &mut v.zeros[t][c << (9 - l)..(c + 1) << (9 - l)] { *e = (n as u8, l as u8); } } } } v
    })
}

// ───── Parámetros del vídeo ─────
#[derive(Clone)] struct Lists { m4: [[u8; 16]; 6], m8: [[u8; 64]; 2] }
const FLAT: Lists = Lists { m4: [[16; 16]; 6], m8: [[16; 64]; 2] };
const NORMA: Lists = Lists { m4: [DEF4[0], DEF4[0], DEF4[0], DEF4[1], DEF4[1], DEF4[1]], m8: DEF8 };
fn list<const N: usize>(b: &mut Bits, fall: [u8; N], def: [u8; N]) -> [u8; N] {
    if !b.bit() { return fall; } let mut o = [0; N]; let (mut last, mut next) = (8, 8);
    for (j, o) in o.iter_mut().enumerate() { if next != 0 { next = (last + b.se() % 256 + 256) & 255; if j == 0 && next == 0 { return def; } } if next != 0 { last = next; } *o = last as u8; } o
}
fn lists(b: &mut Bits, base: &Lists, big: bool) -> Lists { let mut o = base.clone(); for i in 0..6 { let f = if i % 3 == 0 { base.m4[i] } else { o.m4[i - 1] }; o.m4[i] = list(b, f, DEF4[i / 3]); } if big { for i in 0..2 { o.m8[i] = list(b, base.m8[i], DEF8[i]); } } o }
#[derive(Clone)] struct Sps { fnum: u32, poc_type: u32, poc_bits: u32, zero: bool, off: (i32, i32), cycle: Vec<i32>, nref: usize, gaps: bool, mw: usize, mh: usize, frames: bool, d8: bool, crop: [usize; 4], lists: Option<Lists>, full: bool, matrix: u8 }
#[derive(Clone)] struct Pps { sps: usize, cabac: bool, more_poc: bool, nref: [usize; 2], weight: bool, bi: u32, qp: i32, qc: [i32; 2], deblock: bool, only: bool, redundant: bool, t8: bool, /** cuánto vale cada coeficiente: 0..3 dentro, 3..6 entre imágenes */ s4: [[[i32; 16]; 6]; 6], s8: [[[i32; 64]; 6]; 2] }
fn sps(b: &mut Bits) -> R<(usize, Sps)> {
    let profile = b.u(8); b.u(16); let id = b.ue() as usize; let mut ls = None;
    if matches!(profile, 100 | 110 | 122 | 244 | 44 | 83 | 86 | 118 | 128 | 138 | 139 | 134 | 135) { if b.ue() != 1 { return Err("vídeo con un color que no se sabe leer"); } if b.ue() != 0 || b.ue() != 0 { return Err("vídeo de más de 8 bits"); } b.bit(); if b.bit() { ls = Some(lists(b, &NORMA, true)); } }
    let fnum = b.ue().min(99) + 4; let poc_type = b.ue(); let mut s = Sps { fnum, poc_type, poc_bits: 0, zero: false, off: (0, 0), cycle: vec![], nref: 0, gaps: false, mw: 0, mh: 0, frames: true, d8: false, crop: [0; 4], lists: ls, full: false, matrix: 2 };
    if poc_type == 0 { s.poc_bits = b.ue() + 4; } else if poc_type == 1 { s.zero = b.bit(); s.off = (b.se(), b.se()); let n = b.ue(); if n > 255 { return Err(BAD); } s.cycle = (0..n).map(|_| b.se()).collect(); }
    s.nref = b.ue() as usize; s.gaps = b.bit(); s.mw = b.ue() as usize + 1; s.mh = b.ue() as usize + 1; s.frames = b.bit(); if !s.frames { s.mh *= 2; b.bit(); } s.d8 = b.bit(); if b.bit() { for c in &mut s.crop { *c = b.ue() as usize * 2; } if !s.frames { s.crop[2] *= 2; s.crop[3] *= 2; } }
    if b.bit() { if b.bit() && b.u(8) == 255 { b.u(32); } if b.bit() { b.bit(); } if b.bit() { b.u(3); s.full = b.bit(); if b.bit() { b.u(16); s.matrix = b.u(8) as u8; } } }
    if id > 31 || s.nref > 16 || fnum > 16 || s.poc_bits > 16 || b.over() || s.mw > 512 || s.mh > 512 || s.mw * s.mh > 36864 || s.crop[0] + s.crop[1] >= s.mw * 16 || s.crop[2] + s.crop[3] >= s.mh * 16 { return Err(BAD); } Ok((id, s))
}
fn pps(b: &mut Bits, all: &[Option<Sps>]) -> R<(usize, Pps)> {
    let id = b.ue() as usize; let sps = b.ue() as usize; let s = all.get(sps).and_then(|s| s.as_ref()).ok_or(BAD)?; let cabac = b.bit(); let more_poc = b.bit(); if b.ue() != 0 { return Err("vídeo con porciones desordenadas"); }
    let nref = [b.ue() as usize + 1, b.ue() as usize + 1]; let weight = b.bit(); let bi = b.u(2); let qp = 26 + b.se(); b.se(); let qc = b.se(); let (deblock, only, redundant) = (b.bit(), b.bit(), b.bit()); let mut ls = s.lists.clone().unwrap_or(FLAT); let (mut t8, mut qr) = (false, qc);
    if b.more() { t8 = b.bit(); if b.bit() { ls = lists(b, s.lists.as_ref().unwrap_or(&NORMA), t8); } qr = b.se(); } if id > 255 || nref[0] > 32 || nref[1] > 32 || b.over() || !(0..52).contains(&qp) || !(-12..=12).contains(&qc) || !(-12..=12).contains(&qr) { return Err(BAD); }
    let mut p = Pps { sps, cabac, more_poc, nref, weight, bi, qp, qc: [qc, qr], deblock, only, redundant, t8, s4: [[[0; 16]; 6]; 6], s8: [[[0; 64]; 6]; 2] };
    for m in 0..6 { for l in 0..6 { for (k, &z) in ZZ4.iter().enumerate() { let (x, y) = (z & 3, z >> 2); p.s4[l][m][z as usize] = ls.m4[l][k] as i32 * N4[m][if x & 1 == 0 && y & 1 == 0 { 0 } else if x & y & 1 != 0 { 1 } else { 2 }]; } }
        for l in 0..2 { for (k, &z) in ZZ8.iter().enumerate() { let (x, y) = (z & 7, z >> 3); p.s8[l][m][z as usize] = ls.m8[l][k] as i32 * N8[m][match (x % 4, y % 4) { (0, 0) => 0, (2, 2) => 2, (0, 2) | (2, 0) => 4, (a, b) if a & b & 1 != 0 => 1, (0, _) | (_, 0) => 3, _ => 5 }]; } } } Ok((id, p))
}

// ───── Imágenes ─────
type Mv = [i16; 2];
/// Una imagen: brillo y dos de color a media resolución, y cómo se movía cada parte, que hace falta para adivinar otras.
#[derive(Default)] pub struct Pic { pub w: usize, pub h: usize, /** por dónde empieza lo que se ve */ pub at: (usize, usize), pub stride: usize, pub px: [Vec<u8>; 3], pub full: bool, pub matrix: u8, pub poc: i32, id: u32, mv: Vec<[[Mv; 16]; 2]>, refs: Vec<[[i8; 4]; 2]>, who: Vec<[[u32; 4]; 2]> }
#[test] fn girada() { let p = Pic { w: 4, h: 2, at: (2, 0), stride: 6, px: [vec![9, 9, 1, 2, 3, 4, 9, 9, 5, 6, 7, 8], vec![9, 1, 2], vec![9, 3, 4]], ..Pic::default() }; let f = |k| { let q = p.turned(k); (q.w, q.h, q.stride, q.px) }; assert_eq!(f(1), (2, 4, 2, [vec![5, 1, 6, 2, 7, 3, 8, 4], vec![1, 2], vec![3, 4]])); assert_eq!(f(2), (4, 2, 4, [vec![8, 7, 6, 5, 4, 3, 2, 1], vec![2, 1], vec![4, 3]])); assert_eq!(f(3), (2, 4, 2, [vec![4, 8, 3, 7, 2, 6, 1, 5], vec![2, 1], vec![4, 3]])); }
impl Pic {
    /// La misma imagen con `k` cuartos de vuelta: los móviles graban tumbado y apuntan cómo hay que enseñarlo.
    pub fn turned(&self, k: u8) -> Pic {
        let one = |c: usize| -> (Vec<u8>, usize) { let d = 1 + (c > 0) as usize; let (w, h, x, y, st) = (self.w.div_ceil(d), self.h.div_ceil(d), self.at.0 / d, self.at.1 / d, self.stride / d); let s = &self.px[c]; let at = |i: usize, j: usize| s[(y + j) * st + x + i]; let (nw, nh) = if k & 1 == 1 { (h, w) } else { (w, h) }; let wide = if c == 0 { nw.next_multiple_of(2) } else { nw }; let mut o = vec![0; wide * nh]; for j in 0..nh { for i in 0..nw { o[j * wide + i] = match k { 1 => at(j, h - 1 - i), 2 => at(w - 1 - i, h - 1 - j), _ => at(w - 1 - j, i) }; } } (o, wide) };
        let (y, stride) = one(0); let (w, h) = if k & 1 == 1 { (self.h, self.w) } else { (self.w, self.h) }; Pic { w, h, at: (0, 0), stride, px: [y, one(1).0, one(2).0], full: self.full, matrix: self.matrix, ..Pic::default() }
    }
}
struct Ref { pic: Arc<Pic>, num: i32, long: Option<u32>, wrap: i32 }
/// Lo que hay que recordar de cada cuadro de 16×16 para los de al lado y para suavizar los bordes.
#[derive(Clone, Copy)] struct Mb { slice: u16, ty: u8, qp: u8, qc: [u8; 2], cbp: u16, chroma: u8, direct: u8, flat: bool, nz: [u8; 24], ipm: [i8; 16], mvd: [[[u8; 2]; 16]; 2] }
const NOMB: Mb = Mb { slice: 0, ty: 0, qp: 0, qc: [0; 2], cbp: 0, chroma: 0, direct: 0, flat: true, nz: [0; 24], ipm: [2; 16], mvd: [[[0; 2]; 16]; 2] };
const I4: u8 = 1; const I16: u8 = 2; const PCM: u8 = 4; const INTRA: u8 = 7; const SKIP: u8 = 8; const T8: u8 = 16; const DIRECT: u8 = 32;

#[derive(Clone, Copy, Default)] struct Wt { l: (i32, i32), c: [(i32, i32); 2] }
/// Cabecera de una porción de imagen.
struct Head { kind: u32, first: usize, fnum: i32, idr: bool, refidc: u32, poc: i32, spatial: bool, qp: i32, cabac_idc: usize, off: u8, ab: (i32, i32), log: (u32, u32), wt: [Vec<Wt>; 2], weighted: bool, mark: Vec<(u32, u32, u32)>, long_idr: bool }
#[derive(Clone, Copy)] struct Soft { off: u8, a: i32, b: i32 }

pub struct Dec { sps: Vec<Option<Sps>>, pps: Vec<Option<Box<Pps>>>, refs: Vec<Ref>, cur: Option<Cur>, spare: Vec<Arc<Pic>>, pub out: Vec<Arc<Pic>>, ids: u32, prev: (i32, i32), prev_num: i32, base: i32, mbs: Vec<Mb> }
/// La imagen que se está leyendo.
struct Cur { pic: Pic, soft: Vec<Soft>, head: Head, sps: Sps, mw: usize, mh: usize }
impl Default for Dec { fn default() -> Dec { Dec { sps: vec![None; 32], pps: (0..256).map(|_| None).collect(), refs: vec![], cur: None, spare: vec![], out: vec![], ids: 0, prev: (0, 0), prev_num: 0, base: 0, mbs: vec![] } } }

impl Dec {
    /// Un trozo del vídeo. Cuando empieza otra imagen, la anterior pasa a `out`.
    pub fn nal(&mut self, n: &[u8]) -> R<()> {
        let Some((&h, d)) = n.split_first() else { return Ok(()) }; let (refidc, kind) = ((h >> 5 & 3) as u32, h & 31);
        match kind {
            7 => { let d = plain(d); let (i, s) = sps(&mut Bits::new(&d))?; self.sps[i] = Some(s); }
            8 => { let d = plain(d); let (i, p) = pps(&mut Bits::new(&d), &self.sps)?; self.pps[i] = Some(Box::new(p)); }
            1 | 5 => return self.slice(&plain(d), refidc, kind == 5), 2..=4 => return Err("vídeo partido"), _ => {}
        } Ok(())
    }
    /// Olvida todo lo visto: se va a seguir por otro sitio.
    pub fn reset(&mut self) { self.refs.clear(); self.cur = None; self.out.clear(); }

    fn slice(&mut self, d: &[u8], refidc: u32, idr: bool) -> R<()> {
        let mut b = Bits::new(d); let first = b.ue() as usize; let kind = b.ue() % 5; if first == 0 { self.finish(); } let pid = b.ue() as usize; let p = self.pps.get_mut(pid).and_then(|p| p.take()).ok_or(BAD)?;
        let r = self.slice_of(&mut b, d, refidc, idr, first, kind, &p); self.pps[pid] = Some(p); r
    }
    #[allow(clippy::too_many_arguments)]
    fn slice_of(&mut self, b: &mut Bits, d: &[u8], refidc: u32, idr: bool, first: usize, kind: u32, p: &Pps) -> R<()> {
        if kind > 2 { return Err("vídeo con porciones raras"); } let s = self.sps[p.sps].clone().ok_or(BAD)?; let fnum = b.u(s.fnum) as i32; if !s.frames && b.bit() { return Err("vídeo entrelazado"); } let max = 1i32 << s.fnum;
        if idr { b.ue(); } let (mut lsb, mut db, mut dp) = (0, 0, [0; 2]); if s.poc_type == 0 { lsb = b.u(s.poc_bits) as i32; if p.more_poc { db = b.se(); } } else if s.poc_type == 1 && !s.zero { dp[0] = b.se(); if p.more_poc { dp[1] = b.se(); } } if p.redundant && b.ue() > 0 { return Ok(()); }
        if first == 0 {
            if idr { self.refs.clear(); self.prev = (0, 0); self.prev_num = 0; self.base = 0; }
            if !idr && fnum != self.prev_num && fnum != (self.prev_num + 1) % max && s.gaps && !self.refs.is_empty() { let mut n = (self.prev_num + 1) % max; let last = self.refs.last().unwrap().pic.clone(); let mut k = 0; while n != fnum && k < 32 { self.slide(n, s.nref, max); self.refs.push(Ref { pic: last.clone(), num: n, long: None, wrap: 0 }); n = (n + 1) % max; k += 1; } }
        } else if self.cur.is_none() { return Err(BAD); }
        let poc = if first > 0 { self.cur.as_ref().unwrap().head.poc } else { self.order(&s, fnum, lsb, (db, dp), idr, refidc, max) };
        let spatial = kind == 1 && b.bit(); let mut nref = p.nref; if kind < 2 && b.bit() { nref[0] = b.ue() as usize + 1; if kind == 1 { nref[1] = b.ue() as usize + 1; } } if nref[0] > 32 || nref[1] > 32 { return Err(BAD); } if kind == 2 { nref = [0, 0]; } else if kind == 0 { nref[1] = 0; }
        // Imágenes en las que se apoya
        for r in &mut self.refs { r.wrap = if r.num > fnum { r.num - max } else { r.num }; } let mut l: [Vec<usize>; 2] = [vec![], vec![]]; let rs = &self.refs; let mut long: Vec<usize> = (0..rs.len()).filter(|&i| rs[i].long.is_some()).collect(); long.sort_by_key(|&i| rs[i].long); let short: Vec<usize> = (0..rs.len()).filter(|&i| rs[i].long.is_none()).collect();
        if kind == 0 { l[0] = short.clone(); l[0].sort_by_key(|&i| -rs[i].wrap); l[0].extend(&long); }
        if kind == 1 { let mut a: Vec<usize> = short.iter().copied().filter(|&i| rs[i].pic.poc < poc).collect(); a.sort_by_key(|&i| -rs[i].pic.poc); let mut z: Vec<usize> = short.iter().copied().filter(|&i| rs[i].pic.poc >= poc).collect(); z.sort_by_key(|&i| rs[i].pic.poc); l[0] = [&a[..], &z, &long].concat(); l[1] = [&z[..], &a, &long].concat(); if l[1].len() > 1 && l[0] == l[1] { l[1].swap(0, 1); } }
        for k in 0..2 { if nref[k] == 0 { continue; } l[k].truncate(nref[k]); let mut have: Vec<Option<usize>> = l[k].iter().map(|&i| Some(i)).collect(); have.resize(nref[k], None); if b.bit() {
            let mut num = fnum; let mut at = 0; loop { let op = b.ue(); if op == 3 { break; } if op > 3 || at >= nref[k] || b.over() { return Err(BAD); } let v = b.ue(); let hit = if op < 2 { let v = v as i64 % max as i64 + 1; num = ((num as i64 + if op == 0 { -v } else { v }).rem_euclid(max as i64)) as i32; let want = if num > fnum { num - max } else { num }; rs.iter().position(|r| r.long.is_none() && r.wrap == want) } else { rs.iter().position(|r| r.long == Some(v)) };
                if let Some(i) = hit { have.insert(at, Some(i)); let mut j = at + 1; while j < have.len() { if have[j] == Some(i) { have.remove(j); break; } j += 1; } have.truncate(nref[k]); } at += 1; } }
            // si falta alguna (se ha empezado a ver por la mitad), vale la más parecida
            let any = have.iter().flatten().next().copied().or_else(|| rs.len().checked_sub(1)); l[k] = have.iter().map(|h| h.or(any).ok_or("falta la imagen anterior")).collect::<R<_>>()?; }
        let mut h = Head { kind, first, fnum, idr, refidc, poc, spatial, qp: 0, cabac_idc: 0, off: 0, ab: (0, 0), log: (0, 0), wt: [vec![], vec![]], weighted: false, mark: vec![], long_idr: false };
        if (p.weight && kind == 0) || (p.bi == 1 && kind == 1) { h.weighted = true; h.log = (b.ue(), b.ue()); if h.log.0 > 7 || h.log.1 > 7 { return Err(BAD); } for k in 0..2 { for _ in 0..nref[k] { let one = (1 << h.log.0, 0); let onc = (1 << h.log.1, 0); let mut w = Wt { l: one, c: [onc; 2] }; if b.bit() { w.l = (b.se(), b.se()); } if b.bit() { w.c = [(b.se(), b.se()), (b.se(), b.se())]; } h.wt[k].push(w); } } }
        if refidc > 0 { if idr { b.bit(); h.long_idr = b.bit(); } else if b.bit() { loop { let op = b.ue(); if op == 0 { break; } if op > 6 || b.over() || h.mark.len() > 64 { return Err(BAD); } let a = if op != 5 { b.ue() } else { 0 }; let c = if op == 3 { b.ue() } else { 0 }; h.mark.push((op, a, c)); } } }
        if p.cabac && kind < 2 { h.cabac_idc = b.ue() as usize + 1; if h.cabac_idc > 3 { return Err(BAD); } } h.qp = p.qp + b.se(); if !(0..52).contains(&h.qp) { return Err(BAD); } if p.deblock { h.off = b.ue() as u8; if h.off != 1 { h.ab = (b.se() * 2, b.se() * 2); if h.ab.0.abs() > 12 || h.ab.1.abs() > 12 { return Err(BAD); } } } if b.over() || first >= s.mw * s.mh { return Err(BAD); }
        if first == 0 {
            self.ids += 1; let n = s.mw * s.mh; let mut pic = match self.spare.iter().position(|a| Arc::strong_count(a) == 1 && a.px[0].len() == n * 256) { Some(i) => Arc::into_inner(self.spare.swap_remove(i)).unwrap_or_default(), None => Pic::default() }; if pic.px[0].len() != n * 256 { pic = Pic { px: [vec![0; n * 256], vec![128; n * 64], vec![128; n * 64]], mv: vec![[[[0; 2]; 16]; 2]; n], refs: vec![[[-1; 4]; 2]; n], who: vec![[[0; 4]; 2]; n], ..Pic::default() }; }
            (pic.stride, pic.at, pic.full, pic.matrix, pic.poc, pic.id) = (s.mw * 16, (s.crop[0], s.crop[2]), s.full, s.matrix, poc, self.ids); (pic.w, pic.h) = (s.mw * 16 - s.crop[0] - s.crop[1], s.mh * 16 - s.crop[2] - s.crop[3]); self.mbs.clear(); self.mbs.resize(n, NOMB); self.cur = Some(Cur { pic, soft: vec![Soft { off: 1, a: 0, b: 0 }], head: h, sps: s.clone(), mw: s.mw, mh: s.mh });
        } else { let c = self.cur.as_mut().unwrap(); if c.mw != s.mw || c.mh != s.mh { return Err(BAD); } c.head = h; }
        let c = self.cur.as_mut().unwrap(); let h = &c.head; c.soft.push(Soft { off: h.off, a: h.ab.0, b: h.ab.1 }); if c.soft.len() > 60000 { return Err(BAD); } let pics: [Vec<&Pic>; 2] = [0, 1].map(|k| l[k].iter().map(|&i| &*self.refs[i].pic).collect()); if pics.iter().flatten().any(|q| q.px[0].len() != c.pic.px[0].len() || q.stride != c.pic.stride) { return Err(BAD); } let longs = [0, 1].map(|k| l[k].iter().map(|&i| self.refs[i].long.is_some()).collect::<Vec<_>>());
        // Cuánto pesa cada una cuando se mezclan dos, según lo cerca que estén, y cómo se reparte el movimiento
        let near = |a: usize, z: usize| -> (i32, bool) { let (p0, p1) = (pics[0][a].poc, pics[1][z].poc); let (tb, td) = ((poc.wrapping_sub(p0)).clamp(-128, 127), (p1.wrapping_sub(p0)).clamp(-128, 127)); if td == 0 || longs[0][a] { return (256, true); } let tx = (16384 + (td / 2).abs()) / td; (((tb * tx + 32) >> 6).clamp(-1024, 1023), false) };
        let scale: Vec<(i32, bool)> = if kind == 1 { (0..nref[0]).map(|a| near(a, 0)).collect() } else { vec![] }; let implicit: Vec<Vec<i32>> = if kind == 1 && p.bi == 2 { (0..nref[0]).map(|a| (0..nref[1]).map(|z| { let (d, st) = near(a, z); if st || longs[1][z] || !(-64..=128).contains(&(d >> 2)) { 32 } else { d >> 2 } }).collect()).collect() } else { vec![] };
        let id = c.soft.len() as u16 - 1; let cab = if p.cabac { b.align(); Some(Cabac::new(d.get(b.p >> 3..).ok_or(BAD)?, h.cabac_idc, h.qp)) } else { None };
        let mut z = Slice { s: &c.sps, p, h, pic: &mut c.pic, mbs: &mut self.mbs, mw: c.mw, mh: c.mh, id, refs: pics, longs, scale, implicit, nref, b: Bits { d, p: b.p }, c: cab.unwrap_or(Cabac::none()), qp: h.qp, dqp: false, co: [0; 384], tmp: [[[0; 256]; 3]; 2], mv: [[[0; 2]; 40]; 2], rf: [[-2; 40]; 2], md: [[[0; 2]; 40]; 2], gt: [[false; 40]; 2], nz: [0; 40], nc: [[0; 9]; 2], mx: 0, my: 0, at: 0, l: None, t: None, tl: None, tr: None, v: vlc() };
        z.run(first)
    }
    /// En qué puesto se ve esta imagen.
    #[allow(clippy::too_many_arguments)]
    fn order(&mut self, s: &Sps, fnum: i32, lsb: i32, (db, dp): (i32, [i32; 2]), idr: bool, refidc: u32, max: i32) -> i32 {
        if s.poc_type == 0 { let m = 1i32 << s.poc_bits; let (pm, pl) = self.prev; let msb = if lsb < pl && pl - lsb >= m / 2 { pm.wrapping_add(m) } else if lsb > pl && lsb - pl > m / 2 { pm.wrapping_sub(m) } else { pm }; if refidc > 0 { self.prev = (msb, lsb); } let t = msb.wrapping_add(lsb); return t.min(t.wrapping_add(db)); }
        if !idr && self.prev_num > fnum { self.base = self.base.wrapping_add(max); } let abs = self.base.wrapping_add(fnum);
        if s.poc_type == 2 { return if idr { 0 } else { abs.wrapping_mul(2) - (refidc == 0) as i32 }; }
        let n = s.cycle.len() as i32; let mut abs = if n > 0 { abs } else { 0 }; if refidc == 0 && abs > 0 { abs -= 1; } let sum: i32 = s.cycle.iter().fold(0, |a, b| a.wrapping_add(*b)); let mut e = 0i32; if abs > 0 { let (c, k) = ((abs - 1) / n, (abs - 1) % n); e = c.wrapping_mul(sum); for i in 0..=k { e = e.wrapping_add(s.cycle[i as usize]); } } if refidc == 0 { e = e.wrapping_add(s.off.0); } let t = e.wrapping_add(dp[0]); t.min(t.wrapping_add(s.off.1).wrapping_add(dp[1]))
    }
    /// Hace sitio: se olvida la más antigua.
    fn slide(&mut self, fnum: i32, nref: usize, max: i32) { while self.refs.len() >= nref.max(1) { let old = (0..self.refs.len()).filter(|&i| self.refs[i].long.is_none()).min_by_key(|&i| { let n = self.refs[i].num; if n > fnum { n - max } else { n } }); let r = self.refs.remove(old.unwrap_or(0)); self.keep(r.pic); } }
    fn keep(&mut self, p: Arc<Pic>) { self.spare.retain(|a| a.px[0].len() == p.px[0].len()); if self.spare.len() < 6 && !self.spare.iter().any(|a| Arc::ptr_eq(a, &p)) { self.spare.push(p); } }
    /// Ha llegado entera la imagen: se suavizan los bordes, se guarda si otras se apoyan en ella, y sale.
    pub fn finish(&mut self) {
        let Some(mut c) = self.cur.take() else { return }; soften(&mut c, &self.mbs); let h = &c.head; let max = 1i32 << c.sps.fnum; let mut num = h.fnum; let mut poc = c.pic.poc; let mut long = None;
        if h.refidc > 0 {
            if h.idr { self.refs.clear(); if h.long_idr { long = Some(0); } } else if h.mark.is_empty() { self.slide(h.fnum, c.sps.nref, max); } else {
                for &(op, a, b) in &h.mark { let want = (h.fnum as i64 - a as i64 - 1).rem_euclid(max as i64) as i32; match op {
                    1 => self.refs.retain(|r| r.long.is_some() || r.num != want), 2 => self.refs.retain(|r| r.long != Some(a)),
                    3 => { self.refs.retain(|r| r.long != Some(b) || r.num == want); for r in &mut self.refs { if r.long.is_none() && r.num == want { r.long = Some(b); } } }
                    4 => self.refs.retain(|r| r.long.is_none_or(|l| l < a)), 5 => { self.refs.clear(); num = 0; poc = 0; self.prev = (0, 0); self.base = 0; } _ => { self.refs.retain(|r| r.long != Some(a)); long = Some(a); }
                } } while self.refs.len() >= c.sps.nref.max(1) { self.slide(h.fnum, c.sps.nref, max); }
            }
        }
        self.prev_num = num; c.pic.poc = poc; let pic = Arc::new(c.pic); if h.refidc > 0 { self.refs.push(Ref { pic: pic.clone(), num, long, wrap: 0 }); } else { self.keep(pic.clone()); } self.out.push(pic);
    }
}

// ───── CABAC ─────
/// Lector aritmético: cada bit se adivina con lo visto antes en su mismo contexto.
struct Cabac<'a> { d: &'a [u8], p: usize, r: u32, v: u64, n: i32, st: [u8; 1024] }
impl<'a> Cabac<'a> {
    fn none() -> Cabac<'static> { Cabac { d: &[], p: 0, r: 510, v: 0, n: 0, st: [0; 1024] } }
    fn new(d: &'a [u8], idc: usize, qp: i32) -> Cabac<'a> {
        let mut c = Cabac { d, p: 0, r: 510, v: 0, n: -9, st: [0; 1024] }; c.start(0);
        for (i, s) in c.st.iter_mut().enumerate() { let (m, n) = (TAB[idc * 2048 + i * 2] as i8 as i32, TAB[idc * 2048 + i * 2 + 1] as i8 as i32); let k = (((m * qp) >> 4) + n).clamp(1, 126); *s = if k < 64 { (63 - k) << 1 } else { (k - 64) << 1 | 1 } as u8; } c
    }
    fn start(&mut self, p: usize) { (self.p, self.r, self.v, self.n) = (p, 510, 0, -9); self.fill(); }
    #[inline] fn fill(&mut self) { let mut b = [0u8; 4]; if let Some(s) = self.d.get(self.p..self.p + 4) { b.copy_from_slice(s); } else if let Some(s) = self.d.get(self.p..) { b[..s.len()].copy_from_slice(s); } self.p += 4; self.v = self.v << 32 | u32::from_be_bytes(b) as u64; self.n += 32; }
    #[inline] fn dec(&mut self, ctx: usize) -> bool {
        let s = &mut self.st[ctx & 1023]; let k = (*s >> 1) as usize & 63; let mut bit = *s & 1; let lps = LPS[k][(self.r >> 6 & 3) as usize] as u32; self.r -= lps; let at = (self.r as u64) << self.n;
        if self.v < at { if k < 62 { *s += 2; } if self.r < 256 { self.r <<= 1; self.n -= 1; } }
        else { self.v -= at; if k == 0 { *s ^= 1; } *s = DOWN[k] << 1 | *s & 1; bit ^= 1; let z = lps.leading_zeros() - 23; self.r = lps << z; self.n -= z as i32; }
        if self.n < 0 { self.fix(); } bit != 0
    }
    /// Los bits que han faltado al desplazar.
    #[cold] fn fix(&mut self) { self.fill(); }
    #[inline] fn raw(&mut self) -> bool { self.n -= 1; if self.n < 0 { self.fill(); } let at = (self.r as u64) << self.n; if self.v >= at { self.v -= at; true } else { false } }
    fn end(&mut self) -> bool { self.r -= 2; let at = (self.r as u64) << self.n; if self.v >= at { true } else { if self.r < 256 { self.r <<= 1; self.n -= 1; if self.n < 0 { self.fill(); } } false } }
    /// Dónde sigue lo que no va comprimido.
    fn byte(&self) -> usize { ((self.p * 8) as i64 - self.n as i64 + 7 + 7) as usize >> 3 }
    fn over(&self) -> bool { self.p > self.d.len() + 16 }
}

// ───── Porciones ─────
struct Slice<'a> {
    s: &'a Sps, p: &'a Pps, h: &'a Head, pic: &'a mut Pic, mbs: &'a mut Vec<Mb>, mw: usize, mh: usize, id: u16, refs: [Vec<&'a Pic>; 2], longs: [Vec<bool>; 2], scale: Vec<(i32, bool)>, implicit: Vec<Vec<i32>>, nref: [usize; 2], b: Bits<'a>, c: Cabac<'a>, qp: i32, dqp: bool,
    co: [i32; 384], tmp: [[[u8; 256]; 3]; 2], /** movimiento, imagen de la que sale (-1: ninguna, -2: no hay vecino), diferencias leídas, si no es la primera, y cuántos coeficientes: este cuadro y el borde de sus vecinos, 8 por fila */ mv: [[Mv; 40]; 2], rf: [[i8; 40]; 2], md: [[[u8; 2]; 40]; 2], gt: [[bool; 40]; 2], nz: [u8; 40], nc: [[u8; 9]; 2],
    mx: usize, my: usize, at: usize, l: Option<usize>, t: Option<usize>, tl: Option<usize>, tr: Option<usize>, v: &'static Vlc,
}
/// Lugar en las cachés del bloque de 4×4 en (x, y).
const fn ix(x: usize, y: usize) -> usize { 12 + x + y * 8 }
const NONE: u8 = 0x40;
fn mid(a: i16, b: i16, c: i16) -> i16 { a.max(b).min(a.min(b).max(c)) }

impl Slice<'_> {
    fn run(&mut self, first: usize) -> R<()> {
        self.at = first; let all = self.mw * self.mh; let inter = self.h.kind < 2;
        while self.at < all {
            if !self.p.cabac && inter { let mut n = self.b.ue() as usize; if n > all - self.at { return Err(BAD); } while n > 0 { self.place(); self.skip()?; self.at += 1; n -= 1; } if self.at >= all || !self.b.more() { return Ok(()); } }
            self.place();
            if self.p.cabac { let sk = inter && { let k = [self.l, self.t].iter().flatten().filter(|&&n| self.mbs[n].ty & SKIP == 0).count(); self.c.dec(if self.h.kind == 0 { 11 } else { 24 } + k) }; if sk { self.dqp = false; self.skip()?; } else { self.mb()?; } if self.c.over() { return Err(BAD); } if self.c.end() { return Ok(()); } }
            else { self.mb()?; if self.b.over() { return Err(BAD); } if !self.b.more() { return Ok(()); } }
            self.at += 1;
        } Ok(())
    }
    fn place(&mut self) {
        let (w, a) = (self.mw, self.at); self.mx = a % w; self.my = a / w; let ok = |c: bool, d: usize| if c && a >= d && self.mbs[a - d].slice == self.id { Some(a - d) } else { None };
        self.l = ok(self.mx > 0, 1); self.t = ok(true, w); self.tl = ok(self.mx > 0, w + 1); self.tr = if w > 1 { ok(self.mx + 1 < w, w - 1) } else { None };
    }
    fn qcs(&self, qp: i32) -> [u8; 2] { [0, 1].map(|i| { let q = (qp + self.p.qc[i]).clamp(0, 51); if q < 30 { q as u8 } else { QC[q as usize - 30] } }) }
    fn blank(&self) -> Mb { Mb { slice: self.id, qp: self.qp as u8, qc: self.qcs(self.qp), ..NOMB } }

    // Lo que ha venido comprimido de una de las dos formas
    fn itype(&mut self, base: usize, own: bool) -> u32 {
        let c = &mut self.c; let mut s = base; if own { let k = [self.l, self.t].iter().flatten().filter(|&&n| self.mbs[n].ty & I4 == 0).count(); if !c.dec(base + k) { return 0; } s += 2; } else if !c.dec(base) { return 0; } if c.end() { return 25; }
        let o = own as usize; let mut t = 1 + 12 * c.dec(s + 1) as u32; if c.dec(s + 2) { t += 4 + 4 * c.dec(s + 2 + o) as u32; } t += 2 * c.dec(s + 3 + o) as u32; t + c.dec(s + 3 + 2 * o) as u32
    }
    /// Tipo de cuadro: entre imágenes, o 100 y lo que sea si sale de la propia imagen.
    fn kind(&mut self) -> u32 {
        if !self.p.cabac { let t = self.b.ue(); return match self.h.kind { 0 if t < 5 => t, 1 if t < 23 => t, 0 => t.saturating_add(95), 1 => t.saturating_add(77), _ => t.saturating_add(100) }; }
        match self.h.kind {
            0 => { let c = &mut self.c; if c.dec(14) { return 100 + self.itype(17, false); } if !c.dec(15) { 3 * c.dec(16) as u32 } else { 2 - c.dec(17) as u32 } }
            1 => { let k = [self.l, self.t].iter().flatten().filter(|&&n| self.mbs[n].ty & DIRECT == 0).count(); let c = &mut self.c; if !c.dec(27 + k) { return 0; } if !c.dec(30) { return 1 + c.dec(32) as u32; }
                let mut v = (c.dec(31) as u32) << 3; v |= (c.dec(32) as u32) << 2; v |= (c.dec(32) as u32) << 1; v |= c.dec(32) as u32; match v { 0..=7 => v + 3, 13 => 100 + self.itype(32, false), 14 => 11, 15 => 22, _ => (v << 1 | c.dec(32) as u32) - 4 } }
            _ => 100 + self.itype(3, true),
        }
    }
    fn sub(&mut self) -> u32 {
        if !self.p.cabac { return self.b.ue(); } let c = &mut self.c; if self.h.kind == 0 { return if c.dec(21) { 0 } else if !c.dec(22) { 1 } else if c.dec(23) { 2 } else { 3 }; }
        if !c.dec(36) { return 0; } if !c.dec(37) { return 1 + c.dec(39) as u32; } let mut t = 3; if c.dec(38) { if c.dec(39) { return 11 + c.dec(39) as u32; } t += 4; } t += 2 * c.dec(39) as u32; t + c.dec(39) as u32
    }
    fn refidx(&mut self, k: usize, x: usize, y: usize) -> R<i8> {
        let n = self.nref[k]; if n == 1 { return Ok(0); } let r = if self.p.cabac { let i = ix(x, y); let mut c = self.gt[k][i - 1] as usize + 2 * self.gt[k][i - 8] as usize; let mut r = 0; while self.c.dec(54 + c) { r += 1; c = (c >> 2) + 4; if r > 32 { return Err(BAD); } } r } else if n == 2 { !self.b.bit() as usize } else { self.b.ue() as usize }; if r >= n { Err(BAD) } else { Ok(r as i8) }
    }
    fn mvd(&mut self, base: usize, sum: u32) -> R<i32> {
        let c = &mut self.c; if !c.dec(base + if sum < 3 { 0 } else if sum > 32 { 2 } else { 1 }) { return Ok(0); } let (mut v, mut x) = (1i32, base + 3); while v < 9 && c.dec(x) { if v < 4 { x += 1; } v += 1; }
        if v >= 9 { let mut k = 3; while c.raw() { v += 1 << k; k += 1; if k > 24 { return Err(BAD); } } while k > 0 { k -= 1; v += (c.raw() as i32) << k; } } Ok(if c.raw() { -v } else { v })
    }
    /// Una serie de coeficientes. `cat`: clase; `ctx`: lo que dicen los vecinos; `f`: dónde va cada uno y cuánto vale. Devuelve cuántos.
    fn series(&mut self, cat: usize, ctx: u8, max: usize, mut f: impl FnMut(&mut [i32; 384], usize, i32)) -> R<u8> {
        if !self.p.cabac {
            let b = &mut self.b; let w = b.peek(); let z = w.leading_zeros().min(15) as usize; let after = |z: usize| (w << z << 1 >> 29) as usize; let (n, len) = if cat == 3 { let z = z.min(7); self.v.token[3][z * 8 + if z < 7 { after(z) } else { 0 }] } else if ctx > 7 { let v = (w >> 26) as u8; (if v == 3 { 0 } else { v + 4 }, 6) } else { self.v.token[[0, 0, 1, 1, 2, 2, 2, 2][ctx as usize]][z * 8 + after(z)] };
            if len == 0 { return Err(BAD); } b.p += len as usize; let (n, ones) = ((n >> 2) as usize, (n & 3) as usize); if n == 0 { return Ok(0); } if n > max { return Err(BAD); }
            let mut lv = [0i32; 16]; let mut sl = (n > 10 && ones < 3) as u32;
            for (i, l) in lv[..n].iter_mut().enumerate() { if i < ones { *l = 1 - 2 * b.bit() as i32; continue; }
                let p = b.peek().leading_zeros(); if p > 24 { return Err(BAD); } b.p += p as usize + 1; let size = if p == 14 && sl == 0 { 4 } else if p >= 15 { p - 3 } else { sl }; let mut c = (p.min(15) << sl) as i32 + b.u(size) as i32; if p >= 15 && sl == 0 { c += 15; } if p >= 16 { c += (1 << (p - 3)) - 4096; } if i == ones && ones < 3 { c += 2; }
                *l = if c & 1 == 0 { (c + 2) >> 1 } else { (-c - 1) >> 1 }; if sl == 0 { sl = 1; } if l.abs() > 3 << (sl - 1) && sl < 6 { sl += 1; } }
            let mut zl = if n == max { 0 } else if cat == 3 { let v = b.peek() >> 29; let (z, l) = match (n, v) { (1, 4..) | (2, 4..) | (3, 4..) => (0, 1), (1, 2..) => (1, 2), (1, 1) => (2, 3), (1, _) => (3, 3), (2, 2..) => (1, 2), (2, _) => (2, 2), _ => (1, 1) }; b.p += l; z } else { let (z, l) = self.v.zeros[n - 1][(b.peek() >> 23) as usize]; if l == 0 { return Err(BAD); } b.p += l as usize; z as usize };
            let mut at = n - 1 + zl; if at >= max { return Err(BAD); }
            for (i, l) in lv[..n].iter().enumerate() { f(&mut self.co, at, *l); if i + 1 == n { break; } let run = if zl == 0 { 0 } else { let v = b.peek() >> 29; let (r, l) = match zl { 1 => if v > 3 { (0, 1) } else { (1, 1) }, 2 => if v > 3 { (0, 1) } else if v > 1 { (1, 2) } else { (2, 2) }, 3 => (3 - (v >> 1), 2), 4 => if v > 1 { (3 - (v >> 1), 2) } else { (4 - v, 3) }, 5 => if v > 3 { (3 - (v >> 1), 2) } else { (5 - v, 3) }, 6 => if v > 5 { (0, 2) } else { ([1, 2, 4, 3, 6, 5][v as usize], 3) }, _ => if v > 0 { (7 - v, 3) } else { let z = b.peek().leading_zeros(); (z + 4, z + 1) } }; b.p += l as usize; r as usize }; if run > zl { return Err(BAD); } zl -= run; at = at.checked_sub(run + 1).ok_or(BAD)?; }
            return Ok(n as u8);
        }
        const C: [[usize; 4]; 6] = [[85, 105, 166, 227], [89, 120, 181, 237], [93, 134, 195, 247], [97, 149, 210, 257], [101, 152, 213, 266], [0, 402, 417, 426]];
        let c = &mut self.c; let [cb, sig, last, ab] = C[cat]; if cat < 5 && !c.dec(cb + ctx as usize) { return Ok(0); } let mut at = [0u8; 64]; let mut n = 0; let mut i = 0;
        while i < max - 1 { let (s, l) = if cat == 5 { (SIG8[i] as usize, LAST8[i] as usize) } else { (i, i) }; if c.dec(sig + s) { at[n] = i as u8; n += 1; if c.dec(last + l) { break; } } i += 1; } if i == max - 1 { at[n] = i as u8; n += 1; }
        let (mut one, mut big) = (1usize, 0usize); for &k in at[..n].iter().rev() { let mut v = 1i32; if c.dec(ab + if big > 0 { 0 } else { one.min(4) }) { v = 2; let x = ab + 5 + big.min(4 - (cat == 3) as usize); while v < 15 && c.dec(x) { v += 1; } if v == 15 { let mut j = 0; while c.raw() { v = v.wrapping_add(1 << j); j += 1; if j > 24 { return Err(BAD); } } while j > 0 { j -= 1; v = v.wrapping_add((c.raw() as i32) << j); } } big += 1; } else { one += 1; } if c.raw() { v = -v; } f(&mut self.co, k as usize, v); }
        Ok(n as u8)
    }

    // Un cuadro de 16×16
    fn mb(&mut self) -> R<()> {
        let t = self.kind(); let a = self.at; let cab = self.p.cabac; let mut m = self.blank(); let intra = t >= 100;
        if t == 125 {
            let mut at = if cab { self.c.byte() } else { self.b.align(); self.b.p >> 3 }; let d = if cab { self.c.d } else { self.b.d }; let src = d.get(at..at + 384).ok_or(BAD)?; let s = self.pic.stride; for y in 0..16 { let o = (self.my * 16 + y) * s + self.mx * 16; self.pic.px[0][o..o + 16].copy_from_slice(&src[y * 16..y * 16 + 16]); } for k in 0..2 { for y in 0..8 { let o = (self.my * 8 + y) * s / 2 + self.mx * 8; self.pic.px[1 + k][o..o + 8].copy_from_slice(&src[256 + k * 64 + y * 8..][..8]); } }
            at += 384; if cab { self.c.start(at); } else { self.b.p = at * 8; } self.dqp = false; m.ty = PCM; m.qp = 0; m.qc = self.qcs(0); m.cbp = 0x72F; m.nz = [16; 24]; self.still(); self.mbs[a] = m; return Ok(());
        }
        if t > 125 || (!intra && t > if self.h.kind == 0 { 4 } else { 22 }) { return Err(BAD); } let mut cbp; let mut i16 = 0;
        if intra {
            self.still(); let it = t - 100; if it == 0 {
                m.ty = I4; if self.p.t8 && self.t8() { m.ty |= T8; } let only = self.p.only; let side = |n: Option<usize>, k: usize| match n { None => -1, Some(n) => { let q = &self.mbs[n]; if q.ty & INTRA == 0 && only { -1 } else if q.ty & I4 != 0 { q.ipm[k] } else { 2 } } }; let l = [3, 7, 11, 15].map(|k| side(self.l, k)); let t = [12, 13, 14, 15].map(|k| side(self.t, k)); let big = m.ty & T8 != 0;
                let mut n = 0; while n < 16 { let (x, y) = (bx(n), by(n)); let p = if x > 0 { m.ipm[y * 4 + x - 1] } else { l[y] }.min(if y > 0 { m.ipm[y * 4 + x - 4] } else { t[x] }); let p = if p < 0 { 2 } else { p }; let (same, rem) = if cab { let s = self.c.dec(68); (s, if s { 0 } else { self.c.dec(69) as i8 | (self.c.dec(69) as i8) << 1 | (self.c.dec(69) as i8) << 2 }) } else { let s = self.b.bit(); (s, if s { 0 } else { self.b.u(3) as i8 }) }; let v = if same { p } else { rem + (rem >= p) as i8 };
                    if big { for k in [0, 1, 4, 5] { m.ipm[y * 4 + x + k] = v; } n += 4; } else { m.ipm[y * 4 + x] = v; n += 1; } }
            } else { m.ty = I16; i16 = (it as usize - 1) & 3; }
            m.chroma = if cab { let k = [self.l, self.t].iter().flatten().filter(|&&n| self.mbs[n].chroma != 0).count(); if !self.c.dec(64 + k) { 0 } else if !self.c.dec(67) { 1 } else { 2 + self.c.dec(67) as u8 } } else { self.b.ue().min(4) as u8 }; if m.chroma > 3 { return Err(BAD); }
            cbp = if it > 0 { let k = (it - 1) as u16; ((k >> 2) % 3) << 4 | if k >= 12 { 15 } else { 0 } } else { self.cbp(true)? };
        } else { let small = self.inter(t, &mut m)?; cbp = self.cbp(false)?; if cbp & 15 != 0 && self.p.t8 && small && self.t8() { m.ty |= T8; } }
        if cbp != 0 || m.ty & I16 != 0 {
            let d = if cab { let mut x = self.dqp as usize; let mut v = 0; while self.c.dec(60 + x) { x = 2 + (x >> 1); v += 1; if v > 104 { return Err(BAD); } } if v & 1 != 0 { (v + 1) >> 1 } else { -(v >> 1) } } else { self.b.se() }; if d.abs() > 52 { return Err(BAD); } self.dqp = d != 0; self.qp = (self.qp + d + 52) % 52; m.qp = self.qp as u8; m.qc = self.qcs(self.qp); self.coefs(&mut m, &mut cbp, intra)?;
        } else { self.dqp = false; }
        m.cbp = cbp; if !intra { self.predict(&mut m); } self.mbs[a] = m; self.draw(&m, i16)
    }
    fn t8(&mut self) -> bool { if self.p.cabac { let k = [self.l, self.t].iter().flatten().filter(|&&n| self.mbs[n].ty & T8 != 0).count(); self.c.dec(399 + k) } else { self.b.bit() } }
    fn cbp(&mut self, intra: bool) -> R<u16> {
        if !self.p.cabac { return CBP[!intra as usize].get(self.b.ue() as usize).map(|v| *v as u16).ok_or(BAD); }
        let [l, t] = [self.l, self.t].map(|n| n.map_or(0x0F, |n| self.mbs[n].cbp)); let no = |v: u16, b: u16| (v & b == 0) as usize; let c = &mut self.c; let mut v = c.dec(73 + no(l, 2) + 2 * no(t, 4)) as u16; v |= (c.dec(73 + no(v, 1) + 2 * no(t, 8)) as u16) << 1; v |= (c.dec(73 + no(l, 8) + 2 * no(v, 1)) as u16) << 2; v |= (c.dec(73 + no(v, 4) + 2 * no(v, 2)) as u16) << 3;
        let (l, t) = (l >> 4 & 3, t >> 4 & 3); if c.dec(77 + (l > 0) as usize + 2 * (t > 0) as usize) { v |= 16 << c.dec(81 + (l == 2) as usize + 2 * (t == 2) as usize) as u16; } Ok(v)
    }
    /// Los coeficientes de todo el cuadro, ya con su valor.
    fn coefs(&mut self, m: &mut Mb, cbp: &mut u16, intra: bool) -> R<()> {
        let cab = self.p.cabac; let none = if cab && !intra { 0 } else { NONE }; self.nz = [0; 40]; self.nc = [[0; 9]; 2];
        for i in 0..4 { self.nz[ix(0, i) - 1] = self.l.map_or(none, |n| self.mbs[n].nz[i * 4 + 3]); self.nz[ix(i, 0) - 8] = self.t.map_or(none, |n| self.mbs[n].nz[12 + i]); }
        for k in 0..2 { for i in 0..2 { self.nc[k][3 + i * 3] = self.l.map_or(none, |n| self.mbs[n].nz[16 + k * 4 + i * 2 + 1]); self.nc[k][1 + i] = self.t.map_or(none, |n| self.mbs[n].nz[16 + k * 4 + 2 + i]); } }
        let ctx = |l: u8, t: u8| if cab { (l > 0) as u8 + 2 * (t > 0) as u8 } else { let s = l + t; (if s < NONE { (s + 1) >> 1 } else { s }) & 31 }; let p = self.p; let (qm, qd) = (self.qp as usize % 6, self.qp / 6); let old = [self.l, self.t].map(|n| n.map_or(if intra { 0x700 } else { 0 }, |n| self.mbs[n].cbp));
        let dq = move |c: i32, s: i32, q: i32| if q >= 4 { c.wrapping_mul(s) << (q - 4) } else { (c.wrapping_mul(s) + (1 << (3 - q))) >> (4 - q) }; let ls = &p.s4[if intra { 0 } else { 3 }][qm]; let i16 = m.ty & I16 != 0;
        if i16 { let c = if cab { ((old[0] >> 8 & 1) + 2 * (old[1] >> 8 & 1)) as u8 } else { ctx(self.nz[ix(0, 0) - 1], self.nz[ix(0, 0) - 8]) }; let mut dc = [0i32; 16]; if self.series(0, c, 16, |_, k, v| dc[ZZ4[k] as usize] = v)? > 0 { *cbp |= 0x100; hadamard(&mut dc); for n in 0..16 { let v = dc[by(n) * 4 + bx(n)].wrapping_mul(ls[0]); self.co[n * 16] = if qd >= 6 { v << (qd - 6) } else { (v + (1 << (5 - qd))) >> (6 - qd) }; } } }
        for n8 in 0..4 { if *cbp >> n8 & 1 == 0 { continue; }
            if m.ty & T8 != 0 { let l8 = &p.s8[!intra as usize][qm]; let dq8 = move |c: i32, s: i32| if qd >= 6 { c.wrapping_mul(s) << (qd - 6) } else { (c.wrapping_mul(s) + (1 << (5 - qd))) >> (6 - qd) }; let o = n8 * 64;
                if cab { let n = self.series(5, 0, 64, |co, k, v| { let z = ZZ8[k & 63] as usize; co[o + z] = dq8(v, l8[z]); })?; for k in 0..4 { self.nz[ix(bx(n8 * 4 + k), by(n8 * 4 + k))] = n; } }
                else { for i in 0..4 { let at = ix(bx(n8 * 4 + i), by(n8 * 4 + i)); let c = ctx(self.nz[at - 1], self.nz[at - 8]); self.nz[at] = self.series(2, c, 16, |co, k, v| { let z = ZZ8[(k * 4 + i) & 63] as usize; co[o + z] = dq8(v, l8[z]); })?; } } continue; }
            for n in n8 * 4..n8 * 4 + 4 { let at = ix(bx(n), by(n)); let c = ctx(self.nz[at - 1], self.nz[at - 8]); self.nz[at] = if i16 { self.series(1, c, 15, |co, k, v| { let z = ZZ4[(k + 1) & 15] as usize; co[n * 16 + z] = dq(v, ls[z], qd); })? } else { self.series(2, c, 16, |co, k, v| { let z = ZZ4[k & 15] as usize; co[n * 16 + z] = dq(v, ls[z], qd); })? }; } }
        if *cbp & 0x30 != 0 {
            for k in 0..2 { let q = m.qc[k] as usize; let l = &p.s4[if intra { 1 + k } else { 4 + k }][q % 6]; let mut d = [0i32; 4]; let b = 9 + k as u16; if self.series(3, if cab { ((old[0] >> b & 1) + 2 * (old[1] >> b & 1)) as u8 } else { 0 }, 4, |_, i, v| d[i & 3] = v)? > 0 { *cbp |= 1 << b; let (a, b, c, e) = (d[0].wrapping_add(d[1]), d[0].wrapping_sub(d[1]), d[2].wrapping_add(d[3]), d[2].wrapping_sub(d[3])); for (i, v) in [a.wrapping_add(c), b.wrapping_add(e), a.wrapping_sub(c), b.wrapping_sub(e)].into_iter().enumerate() { self.co[256 + k * 64 + i * 16] = (v.wrapping_mul(l[0]) << (q / 6)) >> 5; } } }
            if *cbp & 0x20 != 0 { for k in 0..2 { let q = m.qc[k] as usize; let l = &p.s4[if intra { 1 + k } else { 4 + k }][q % 6]; for i in 0..4 { let at = 4 + (i & 1) + (i >> 1) * 3; let c = ctx(self.nc[k][at - 1], self.nc[k][at - 3]); self.nc[k][at] = self.series(4, c, 15, |co, j, v| { let z = ZZ4[(j + 1) & 15] as usize; co[256 + k * 64 + i * 16 + z] = dq(v, l[z], q as i32 / 6); })?; } } }
        }
        for y in 0..4 { for x in 0..4 { m.nz[y * 4 + x] = self.nz[ix(x, y)]; } } for k in 0..2 { for i in 0..4 { m.nz[16 + k * 4 + i] = self.nc[k][4 + (i & 1) + (i >> 1) * 3]; } } Ok(())
    }

    // ───── Movimiento ─────
    /// Este cuadro no sale de otra imagen.
    fn still(&mut self) { let a = self.at; self.pic.refs[a] = [[-1; 4]; 2]; self.pic.who[a] = [[0; 4]; 2]; self.pic.mv[a] = [[[0; 2]; 16]; 2]; }
    fn around(&mut self) {
        let cab = self.p.cabac; let n = 1 + (self.h.kind == 1) as usize; for k in 0..n {
            self.mv[k] = [[0; 2]; 40]; self.rf[k] = [-2; 40]; self.md[k] = [[0; 2]; 40]; self.gt[k] = [false; 40]; let mut put = |n: Option<usize>, at: usize, b: usize| if let Some(n) = n { let q = (b >> 3) * 2 + (b >> 1 & 1); self.rf[k][at] = self.pic.refs[n][k][q]; self.mv[k][at] = self.pic.mv[n][k][b]; if cab { let m = &self.mbs[n]; self.md[k][at] = m.mvd[k][b]; self.gt[k][at] = self.rf[k][at] > 0 && m.direct >> q & 1 == 0; } };
            for i in 0..4 { put(self.l, ix(0, i) - 1, i * 4 + 3); put(self.t, ix(i, 0) - 8, 12 + i); } put(self.tl, ix(0, 0) - 9, 15); put(self.tr, ix(4, 0) - 8, 12);
        }
    }
    /// De los tres vecinos: el de arriba a la derecha o, si no hay, el de arriba a la izquierda.
    fn corner(&self, k: usize, i: usize, w: usize) -> (i8, Mv) { let r = self.rf[k][i - 8 + w]; if r != -2 { (r, self.mv[k][i - 8 + w]) } else { (self.rf[k][i - 9], self.mv[k][i - 9]) } }
    fn guess(&self, k: usize, i: usize, w: usize, r: i8) -> Mv {
        let (l, t, (cr, c)) = (self.rf[k][i - 1], self.rf[k][i - 8], self.corner(k, i, w)); let (a, b) = (self.mv[k][i - 1], self.mv[k][i - 8]);
        match ((l == r), (t == r), (cr == r)) { (true, false, false) => a, (false, true, false) => b, (false, false, true) => c, (false, false, false) if t == -2 && cr == -2 && l != -2 => a, _ => [mid(a[0], b[0], c[0]), mid(a[1], b[1], c[1])] }
    }
    fn set(&mut self, k: usize, x: usize, y: usize, w: usize, h: usize, r: i8, v: Mv) { for j in y..y + h { let i = ix(x, j); self.rf[k][i..i + w].fill(r); self.mv[k][i..i + w].fill(v); } }
    fn skip(&mut self) -> R<()> {
        self.around(); let mut m = self.blank(); m.ty = SKIP; if self.h.kind == 1 { m.ty |= DIRECT; m.direct = 15; self.direct(15); } else { if self.nref[0] == 0 { return Err(BAD); } let i = ix(0, 0); let (l, t) = (self.rf[0][i - 1], self.rf[0][i - 8]); let v = if l == -2 || t == -2 || (l == 0 && self.mv[0][i - 1] == [0, 0]) || (t == 0 && self.mv[0][i - 8] == [0, 0]) { [0, 0] } else { self.guess(0, i, 4, 0) }; self.set(0, 0, 0, 4, 4, 0, v); }
        self.predict(&mut m); self.mbs[self.at] = m; Ok(())
    }
    /// Lee cómo se parte el cuadro y de dónde sale cada parte. Devuelve si le vale la transformada de 8×8.
    fn inter(&mut self, t: u32, m: &mut Mb) -> R<bool> {
        self.around(); let b = self.h.kind == 1; let lists = 1 + b as usize; if self.nref[0] == 0 { return Err(BAD); }
        if b && t == 0 { m.ty |= DIRECT; m.direct = 15; self.direct(15); return Ok(self.s.d8); }
        // forma: 0 entero, 1 dos filas, 2 dos columnas, 3 cuatro cuartos; y de qué listas sale cada parte
        const BB: [[u8; 2]; 9] = [[1, 1], [2, 2], [1, 2], [2, 1], [1, 3], [2, 3], [3, 1], [3, 2], [3, 3]]; let (shape, from) = if !b { ([0, 1, 2, 3, 3][t as usize], [1, 1]) } else if t < 4 { (0, [t as u8; 2]) } else if t < 22 { (1 + (t as usize & 1), BB[(t as usize - 4) / 2]) } else { (3, [0, 0]) };
        if shape < 3 {
            let (n, w, h) = [(1, 4, 4), (2, 4, 2), (2, 2, 4)][shape]; let mut rf = [[-1i8; 2]; 2];
            for k in 0..lists { for i in 0..n { let (x, y) = if shape == 1 { (0, i * 2) } else { (i * 2, 0) }; if from[i] >> k & 1 != 0 { rf[k][i] = self.refidx(k, x, y)?; } for j in y..y + h { let a = ix(x, j); self.rf[k][a..a + w].fill(rf[k][i]); self.gt[k][a..a + w].fill(rf[k][i] > 0); } } }
            for k in 0..lists { for i in 0..4 { self.rf[k][ix(0, i)..ix(4, i)].fill(-2); } for i in 0..n { let (x, y) = if shape == 1 { (0, i * 2) } else { (i * 2, 0) }; let r = rf[k][i]; let v = if r < 0 { [0, 0] } else { let a = ix(x, y); let p = match (shape, i) { (1, 0) if self.rf[k][a - 8] == r => self.mv[k][a - 8], (1, 1) | (2, 0) if self.rf[k][a - 1] == r => self.mv[k][a - 1], (2, 1) if self.corner(k, a, w).0 == r => self.corner(k, a, w).1, _ => self.guess(k, a, w, r) }; self.delta(k, x, y, w, h, p)? }; self.set(k, x, y, w, h, r, v); } }
            self.save(m, lists); return Ok(true);
        }
        let mut su = [(0usize, 0u8); 4]; let mut small = true;
        for (i, s) in su.iter_mut().enumerate() { let t = self.sub(); *s = if !b { if t > 3 { return Err(BAD); } (t as usize, 1) } else { match t { 0 => { m.direct |= 1 << i; (4, 0) } 1..=3 => (0, t as u8), 4..=9 => (1 + (t as usize & 1), [1, 1, 2, 2, 3, 3][t as usize - 4]), 10..=12 => (3, t as u8 - 9), _ => return Err(BAD) } }; small &= if s.0 == 4 { self.s.d8 } else { s.0 == 0 }; }
        if m.direct != 0 { self.direct(m.direct); } let mut rf = [[-1i8; 4]; 2]; let keep = [self.rf[0], self.rf[1]];
        for k in 0..lists { for i in 0..4 { let (x, y) = ((i & 1) * 2, (i >> 1) * 2); if m.direct >> i & 1 != 0 { continue; } if su[i].1 >> k & 1 != 0 { rf[k][i] = if !b && t == 4 { 0 } else { self.refidx(k, x, y)? }; } for j in y..y + 2 { let a = ix(x, j); self.gt[k][a..a + 2].fill(rf[k][i] > 0); } } }
        for k in 0..lists { for i in 0..4 { let a = ix(0, i); for x in 0..4 { let q = (i >> 1) * 2 + (x >> 1); self.rf[k][a + x] = if q == 1 || q == 3 { -2 } else if m.direct >> q & 1 != 0 { keep[k][a + x] } else { rf[k][q] }; } }
            for i in 0..4 { let (x, y) = ((i & 1) * 2, (i >> 1) * 2); if m.direct >> i & 1 != 0 { for j in y..y + 2 { let a = ix(x, j); self.rf[k][a..a + 2].copy_from_slice(&keep[k][a..a + 2]); } continue; } let r = rf[k][i]; for j in y..y + 2 { let a = ix(x, j); self.rf[k][a..a + 2].fill(r); } if r < 0 { self.set(k, x, y, 2, 2, r, [0, 0]); continue; }
                let (w, h) = [(2, 2), (2, 1), (1, 2), (1, 1)][su[i].0]; let mut y1 = y; while y1 < y + 2 { let mut x1 = x; while x1 < x + 2 { let p = self.guess(k, ix(x1, y1), w, r); let v = self.delta(k, x1, y1, w, h, p)?; self.set(k, x1, y1, w, h, r, v); x1 += w; } y1 += h; } } }
        self.save(m, lists); Ok(small)
    }
    fn delta(&mut self, k: usize, x: usize, y: usize, w: usize, h: usize, p: Mv) -> R<Mv> {
        let i = ix(x, y); let d = if self.p.cabac { let (a, b) = (self.md[k][i - 1], self.md[k][i - 8]); let d = [self.mvd(40, a[0] as u32 + b[0] as u32)?, self.mvd(47, a[1] as u32 + b[1] as u32)?]; let s = d.map(|v| v.unsigned_abs().min(70) as u8); for j in y..y + h { let a = ix(x, j); self.md[k][a..a + w].fill(s); } d } else { [self.b.se(), self.b.se()] };
        Ok([p[0].wrapping_add(d[0] as i16), p[1].wrapping_add(d[1] as i16)])
    }
    fn save(&self, m: &mut Mb, lists: usize) { if self.p.cabac { for k in 0..lists { for y in 0..4 { let a = ix(0, y); m.mvd[k][y * 4..y * 4 + 4].copy_from_slice(&self.md[k][a..a + 4]); } } } }
    /// Movimiento sin escribir: se deduce de los vecinos o de la imagen siguiente. `which`: qué cuartos.
    fn direct(&mut self, which: u8) {
        let (Some(col), Some(_)) = (self.refs[1].first().copied(), self.refs[0].first()) else { self.set(0, 0, 0, 4, 4, 0, [0, 0]); return }; let a = self.at; let d8 = self.s.d8; let from = |b: usize| { let q = (b >> 3) * 2 + (b >> 1 & 1); let k = (col.refs[a][0][q] < 0) as usize; (col.refs[a][k][q], col.who[a][k][q], col.mv[a][k][b]) };
        if self.h.spatial {
            let i = ix(0, 0); let mut r = [0i8; 2]; let mut v = [[0i16; 2]; 2]; for k in 0..2 { let c = self.corner(k, i, 4).0; let m = |a: i8, b: i8| if a >= 0 && b >= 0 { a.min(b) } else { a.max(b) }; r[k] = m(m(self.rf[k][i - 1], self.rf[k][i - 8]), c); if r[k] >= 0 { v[k] = self.guess(k, i, 4, r[k]); } else { r[k] = -1; } } let zero = r == [-1, -1]; if zero { r = [0, 0]; } let near = !self.longs[1][0];
            for q in 0..4 { if which >> q & 1 == 0 { continue; } let (x, y) = ((q & 1) * 2, (q >> 1) * 2); for s in 0..if d8 { 1 } else { 4 } { let (x, y, w) = if d8 { (x, y, 2) } else { (x + (s & 1), y + (s >> 1), 1) }; let b = if d8 { (q >> 1) * 12 + (q & 1) * 3 } else { y * 4 + x }; let (cr, _, cv) = from(b); let still = !zero && near && cr == 0 && cv[0].abs() <= 1 && cv[1].abs() <= 1; for k in 0..2 { let o = if zero || r[k] < 0 || (r[k] == 0 && still) { [0, 0] } else { v[k] }; self.set(k, x, y, w, w, r[k], o); } } }
        } else {
            for q in 0..4 { if which >> q & 1 == 0 { continue; } let (x, y) = ((q & 1) * 2, (q >> 1) * 2); for s in 0..if d8 { 1 } else { 4 } { let (x, y, w) = if d8 { (x, y, 2) } else { (x + (s & 1), y + (s >> 1), 1) }; let b = if d8 { (q >> 1) * 12 + (q & 1) * 3 } else { y * 4 + x }; let (cr, who, cv) = from(b); let r = if cr < 0 { 0 } else { self.refs[0].iter().position(|p| p.id == who).unwrap_or(0) }; let f = self.scale.get(r).map_or(256, |s| s.0); let one = cv.map(|c| ((f * c as i32 + 128) >> 8) as i16); self.set(0, x, y, w, w, r as i8, one); self.set(1, x, y, w, w, 0, [one[0].wrapping_sub(cv[0]), one[1].wrapping_sub(cv[1])]); } }
        }
    }
    /// Guarda el movimiento y trae los trozos de las otras imágenes.
    fn predict(&mut self, m: &mut Mb) {
        let a = self.at; let lists = 1 + (self.h.kind == 1) as usize; let mut same = true; self.pic.refs[a][1] = [-1; 4]; self.pic.who[a][1] = [0; 4];
        for k in 0..lists { let i0 = ix(0, 0); let (r0, v0) = (self.rf[k][i0], self.mv[k][i0]); for y in 0..4 { let i = ix(0, y); let row: [Mv; 4] = self.mv[k][i..i + 4].try_into().unwrap(); same &= row == [v0; 4] && self.rf[k][i..i + 4] == [r0; 4]; self.pic.mv[a][k][y * 4..y * 4 + 4].copy_from_slice(&row); } for q in 0..4 { let r = self.rf[k][ix((q & 1) * 2, (q >> 1) * 2)]; self.pic.refs[a][k][q] = r; self.pic.who[a][k][q] = if r < 0 { 0 } else { self.refs[k][r as usize].id }; } }
        m.flat = same; if same { self.bring(0, 0, 4); return; }
        for q in 0..4 { let (x, y) = ((q & 1) * 2, (q >> 1) * 2); let i = ix(x, y); if (0..lists).all(|k| { let v = self.mv[k][i]; self.mv[k][i + 1] == v && self.mv[k][i + 8] == v && self.mv[k][i + 9] == v }) { self.bring(x, y, 2); } else { for s in 0..4 { self.bring(x + (s & 1), y + (s >> 1), 1); } } }
    }
    /// Un trozo cuadrado de `n` bloques, de una imagen o de la mezcla de dos.
    fn bring(&mut self, x: usize, y: usize, n: usize) { match n { 4 => self.fetch::<16, 8>(x, y), 2 => self.fetch::<8, 4>(x, y), _ => self.fetch::<4, 2>(x, y) } }
    fn fetch<const W: usize, const C: usize>(&mut self, x: usize, y: usize) {
        let i = ix(x, y); let r = [self.rf[0][i], if self.h.kind == 1 { self.rf[1][i] } else { -1 }]; let st = self.pic.stride; let (px, py) = (self.mx * 16 + x * 4, self.my * 16 + y * 4); let hh = self.mh * 16;
        for k in 0..2 { if r[k] < 0 { continue; } let q = self.refs[k][r[k] as usize]; let v = self.mv[k][i]; let (vx, vy) = (px as i32 * 4 + v[0] as i32, py as i32 * 4 + v[1] as i32); let [a, b, c] = &mut self.tmp[k]; luma::<W>(&q.px[0], st, hh, vx, vy, a); tint::<C>(&q.px[1], st / 2, hh / 2, vx, vy, b); tint::<C>(&q.px[2], st / 2, hh / 2, vx, vy, c); }
        self.blend::<W>(0, r, st, py * st + px); for c in 1..3 { self.blend::<C>(c, r, st / 2, py / 2 * (st / 2) + px / 2); }
    }
    fn blend<const W: usize>(&mut self, c: usize, r: [i8; 2], s: usize, o: usize) {
        let (one, two) = (r[0].max(0) as usize, r[1].max(0) as usize); let both = r[0] >= 0 && r[1] >= 0; let solo = (r[0] < 0) as usize; let d = &mut self.pic.px[c][o..]; let (a, b) = (&self.tmp[0][c], &self.tmp[1][c]); let h = self.h;
        let get = |k: usize, i: usize| { let q = &h.wt[k][i]; if c == 0 { q.l } else { q.c[c - 1] } }; let log = if c == 0 { h.log.0 } else { h.log.1 }; let part = if both && !h.weighted && !self.implicit.is_empty() { self.implicit[one][two] } else { 32 };
        if both && !h.weighted && part == 32 { for y in 0..W { let (o, p, q) = (row_mut::<W>(d, y * s), row::<W>(a, y * 16), row::<W>(b, y * 16)); for i in 0..W { o[i] = ((p[i] as u16 + q[i] as u16 + 1) >> 1) as u8; } } }
        else if both { let ((w0, o0), (w1, o1), log) = if h.weighted { (get(0, one), get(1, two), log) } else { ((64 - part, 0), (part, 0), 5) }; let add = (o0 + o1 + 1) >> 1; for y in 0..W { let (o, p, q) = (row_mut::<W>(d, y * s), row::<W>(a, y * 16), row::<W>(b, y * 16)); for i in 0..W { o[i] = (((p[i] as i32 * w0 + q[i] as i32 * w1 + (1 << log)) >> (log + 1)) + add).clamp(0, 255) as u8; } } }
        else { let a = if solo == 0 { a } else { b }; let (w0, o0) = if h.weighted { get(solo, if solo == 0 { one } else { two }) } else { (1 << log, 0) }; if w0 == 1 << log && o0 == 0 { for y in 0..W { *row_mut::<W>(d, y * s) = *row(a, y * 16); } } else { let half = if log > 0 { 1 << (log - 1) } else { 0 }; for y in 0..W { let (o, p) = (row_mut::<W>(d, y * s), row::<W>(a, y * 16)); for i in 0..W { o[i] = (((p[i] as i32 * w0 + half) >> log) + o0).clamp(0, 255) as u8; } } } }
    }

    // ───── Dibujo ─────
    /// ¿Se puede apoyar en ese vecino para continuar la imagen?
    fn lean(&self, n: Option<usize>) -> bool { n.is_some_and(|n| !self.p.only || self.mbs[n].ty & INTRA != 0) }
    fn draw(&mut self, m: &Mb, i16: usize) -> R<()> {
        let st = self.pic.stride; let o = self.my * 16 * st + self.mx * 16; let intra = m.ty & INTRA != 0; let (l, t, tl, tr) = (intra && self.lean(self.l), intra && self.lean(self.t), intra && self.lean(self.tl), intra && self.lean(self.tr)); let cbp = m.cbp; let [py, pu, pv] = &mut self.pic.px;
        if m.ty & I4 != 0 {
            if m.ty & T8 != 0 { for q in 0..4 { let (x, y) = (q & 1, q >> 1); let at = o + y * 8 * st + x * 8; let right = match q { 0 => t, 1 => tr, 2 => true, _ => false }; pred8(py, at, st, m.ipm[y * 8 + x * 2], x > 0 || l, y > 0 || t, if q == 0 { tl } else if q == 1 { t } else if q == 2 { l } else { true }, right)?; if cbp >> q & 1 != 0 { idct8(&mut self.co[q * 64..q * 64 + 64], &mut py[at..], st); } } }
            else { for n in 0..16 { let (x, y) = (bx(n), by(n)); let at = o + y * 4 * st + x * 4; let right = if y == 0 { if x < 3 { t } else { tr } } else { x != 3 && (x & 1 == 0 || (y == 2 && x == 1)) }; pred4(py, at, st, m.ipm[y * 4 + x], x > 0 || l, y > 0 || t, if x == 0 && y == 0 { tl } else if y == 0 { t } else if x == 0 { l } else { true }, right)?; if m.nz[y * 4 + x] > 0 { idct4(&mut self.co[n * 16..n * 16 + 16], &mut py[at..], st); } } }
        } else {
            if m.ty & I16 != 0 { whole::<16>(py, o, st, i16, l, t, tl)?; }
            if m.ty & T8 != 0 { for q in 0..4 { if cbp >> q & 1 != 0 { idct8(&mut self.co[q * 64..q * 64 + 64], &mut py[o + (q >> 1) * 8 * st + (q & 1) * 8..], st); } } }
            else if cbp & 0x10F != 0 { for n in 0..16 { let (x, y) = (bx(n), by(n)); if m.nz[y * 4 + x] > 0 || self.co[n * 16] != 0 { idct4(&mut self.co[n * 16..n * 16 + 16], &mut py[o + y * 4 * st + x * 4..], st); } } }
        }
        let (cs, co) = (st / 2, self.my * 8 * st / 2 + self.mx * 8); for (k, p) in [pu, pv].into_iter().enumerate() { if intra { whole::<8>(p, co, cs, [2, 1, 0, 3][m.chroma as usize], l, t, tl)?; } if cbp & 0x30 != 0 { for i in 0..4 { let c = 256 + k * 64 + i * 16; if m.nz[16 + k * 4 + i] > 0 || self.co[c] != 0 { idct4(&mut self.co[c..c + 16], &mut p[co + (i >> 1) * 4 * cs + (i & 1) * 4..], cs); } } } } Ok(())
    }
}

// ───── Transformadas ─────
fn hadamard(d: &mut [i32; 16]) { for (step, next) in [(1, 4), (4, 1)] { for i in 0..4 { let k = i * next; let [a, b, c, e] = [0, 1, 2, 3].map(|j| d[k + j * step]); let (p, q, r, s) = (a.wrapping_add(b), a.wrapping_sub(b), c.wrapping_sub(e), c.wrapping_add(e)); d[k] = p.wrapping_add(s); d[k + step] = p.wrapping_sub(s); d[k + 2 * step] = q.wrapping_sub(r); d[k + 3 * step] = q.wrapping_add(r); } } }
#[inline] fn add(p: &mut u8, v: i32) { *p = (*p as i32).wrapping_add(v).clamp(0, 255) as u8; }
fn idct4(c: &mut [i32], o: &mut [u8], st: usize) {
    let c: &mut [i32; 16] = c.try_into().unwrap(); if c[1..].iter().all(|v| *v == 0) { let v = c[0].wrapping_add(32) >> 6; c[0] = 0; for y in 0..4 { for p in &mut o[y * st..y * st + 4] { add(p, v); } } return; }
    let one = |a: i32, b: i32, c: i32, d: i32| { let (e, f, g, h) = (a.wrapping_add(c), a.wrapping_sub(c), (b >> 1).wrapping_sub(d), b.wrapping_add(d >> 1)); [e.wrapping_add(h), f.wrapping_add(g), f.wrapping_sub(g), e.wrapping_sub(h)] };
    for y in 0..4 { let r = one(c[y * 4], c[y * 4 + 1], c[y * 4 + 2], c[y * 4 + 3]); c[y * 4..y * 4 + 4].copy_from_slice(&r); } for x in 0..4 { let r = one(c[x], c[x + 4], c[x + 8], c[x + 12]); for (y, v) in r.into_iter().enumerate() { add(&mut o[y * st + x], v.wrapping_add(32) >> 6); } } *c = [0; 16];
}
fn idct8(c: &mut [i32], o: &mut [u8], st: usize) {
    let c: &mut [i32; 64] = c.try_into().unwrap(); if c[1..].iter().all(|v| *v == 0) { let v = c[0].wrapping_add(32) >> 6; c[0] = 0; for y in 0..8 { for p in &mut o[y * st..y * st + 8] { add(p, v); } } return; }
    #[inline(always)] fn one(d: [i32; 8]) -> [i32; 8] {
        let w = |a: i32, b: i32| a.wrapping_add(b); let m = |a: i32, b: i32| a.wrapping_sub(b); let (a0, a4, a2, a6) = (w(d[0], d[4]), m(d[0], d[4]), m(d[2] >> 1, d[6]), w(d[2], d[6] >> 1)); let (b0, b2, b4, b6) = (w(a0, a6), w(a4, a2), m(a4, a2), m(a0, a6));
        let a1 = m(m(d[5], d[3]), w(d[7], d[7] >> 1)); let a3 = m(w(d[1], d[7]), w(d[3], d[3] >> 1)); let a5 = w(m(d[7], d[1]), w(d[5], d[5] >> 1)); let a7 = w(w(d[3], d[5]), w(d[1], d[1] >> 1)); let (b1, b7, b3, b5) = (w(a1, a7 >> 2), m(a7, a1 >> 2), w(a3, a5 >> 2), m(a3 >> 2, a5));
        [w(b0, b7), w(b2, b5), w(b4, b3), w(b6, b1), m(b6, b1), m(b4, b3), m(b2, b5), m(b0, b7)]
    }
    for r in c.chunks_exact_mut(8) { let v = one(std::array::from_fn(|i| r[i])); r.copy_from_slice(&v); } for x in 0..8 { let r = one(std::array::from_fn(|y| c[y * 8 + x])); for y in 0..8 { c[y * 8 + x] = r[y]; } } for y in 0..8 { for (p, v) in o[y * st..y * st + 8].iter_mut().zip(&c[y * 8..]) { add(p, v.wrapping_add(32) >> 6); } } *c = [0; 64];
}

// ───── Continuar la imagen con lo de alrededor ─────
/// Cuadro entero (16) o de color (8). Modos: 0 de arriba, 1 de la izquierda, 2 media, 3 plano inclinado.
fn whole<const N: usize>(p: &mut [u8], o: usize, st: usize, mode: usize, l: bool, t: bool, tl: bool) -> R<()> {
    match mode {
        0 if t => { let r: [u8; N] = p[o - st..o - st + N].try_into().unwrap(); for y in 0..N { p[o + y * st..][..N].copy_from_slice(&r); } }
        1 if l => for y in 0..N { let v = p[o + y * st - 1]; p[o + y * st..][..N].fill(v); },
        2 if N == 16 => { let mut s = 0; if t { s += p[o - st..o - st + 16].iter().map(|v| *v as u32).sum::<u32>(); } if l { s += (0..16).map(|y| p[o + y * st - 1] as u32).sum::<u32>(); } let v = match (l, t) { (true, true) => (s + 16) >> 5, (false, false) => 128, _ => (s + 8) >> 4 } as u8; for y in 0..16 { p[o + y * st..][..16].fill(v); } }
        2 => for q in 0..4 { let (x, y) = ((q & 1) * 4, (q >> 1) * 4); let a = t.then(|| p[o - st + x..][..4].iter().map(|v| *v as u32).sum::<u32>()); let b = l.then(|| (0..4).map(|j| p[o + (y + j) * st - 1] as u32).sum::<u32>()); let (a, b) = match q { 1 => (a, if a.is_some() { None } else { b }), 2 => (if b.is_some() { None } else { a }, b), _ => (a, b) }; let v = match (a, b) { (Some(a), Some(b)) => (a + b + 4) >> 3, (Some(a), None) | (None, Some(a)) => (a + 2) >> 2, _ => 128 } as u8; for j in 0..4 { p[o + (y + j) * st + x..][..4].fill(v); } },
        3 if l && t && tl => { let h = N / 2; let up = |i: usize| p[o - st - 1 + i] as i32; let left = |i: usize| p[o + i * st - 1 - st] as i32; let (mut a, mut b) = (0, 0); for i in 1..=h { a += i as i32 * (up(h + i) - up(h - i)); b += i as i32 * (left(h + i) - left(h - i)); } let (b, c) = if N == 16 { ((5 * a + 32) >> 6, (5 * b + 32) >> 6) } else { ((17 * a + 16) >> 5, (17 * b + 16) >> 5) }; let k = 16 * (up(N) + left(N)) + 16 - (h as i32 - 1) * (b + c); for y in 0..N { for (x, d) in p[o + y * st..][..N].iter_mut().enumerate() { *d = ((k + b * x as i32 + c * y as i32) >> 5).clamp(0, 255) as u8; } } }
        _ => return Err(BAD),
    } Ok(())
}
/// Los modos en diagonal, iguales para 4×4 y 8×8. `e`: izquierda de abajo arriba, esquina y arriba de izquierda a derecha.
fn slant<const N: usize>(p: &mut [u8], o: usize, st: usize, mode: i8, l: &[i32; 8], c: i32, t: &[i32; 16]) {
    let e = |i: i32| if i < 0 { l[(-i - 1) as usize] } else if i == 0 { c } else { t[i as usize - 1] }; let f2 = |i: i32| (e(i) + e(i + 1) + 1) >> 1; let f3 = |i: i32| (e(i - 1) + 2 * e(i) + e(i + 1) + 2) >> 2; let n = N as i32; let top = |i: i32| t[i.min(2 * n - 1) as usize]; let lf = |i: i32| l[i.min(n - 1) as usize];
    for y in 0..n { for x in 0..n { let v = match mode {
        3 => (top(x + y) + 2 * top(x + y + 1) + top(x + y + 2) + 2) >> 2, 4 => f3(x - y),
        5 => { let z = 2 * x - y; if z >= 0 { if z & 1 == 0 { f2(x - (y >> 1)) } else { f3(x - (y >> 1)) } } else if z == -1 { f3(0) } else { f3(-(y - 2 * x - 1)) } }
        6 => { let z = 2 * y - x; if z >= 0 { if z & 1 == 0 { f2(-(y - (x >> 1)) - 1) } else { f3(-(y - (x >> 1))) } } else if z == -1 { f3(0) } else { f3(x - 2 * y - 1) } }
        7 => { let i = x + (y >> 1); if y & 1 == 0 { (top(i) + top(i + 1) + 1) >> 1 } else { (top(i) + 2 * top(i + 1) + top(i + 2) + 2) >> 2 } }
        _ => { let z = x + 2 * y; let i = y + (x >> 1); if z > 2 * n - 3 { lf(n - 1) } else if z & 1 == 0 { (lf(i) + lf(i + 1) + 1) >> 1 } else { (lf(i) + 2 * lf(i + 1) + lf(i + 2) + 2) >> 2 } }
    }; p[o + y as usize * st + x as usize] = v as u8; } }
}
fn flat<const N: usize>(p: &mut [u8], o: usize, st: usize, mode: i8, l: Option<&[i32; 8]>, t: Option<&[i32; 16]>) -> R<()> {
    let row = match (mode, l, t) { (0, _, Some(t)) => std::array::from_fn(|i| t[i] as u8), (1, Some(l), _) => { for y in 0..N { p[o + y * st..][..N].fill(l[y] as u8); } return Ok(()); } (2, l, t) => { let n = N as i32; let s = |v: &[i32]| v[..N].iter().sum::<i32>(); [match (l, t) { (Some(l), Some(t)) => (s(l) + s(t) + n) / (2 * n), (Some(v), None) => (s(v) + n / 2) / n, (None, Some(v)) => (s(v) + n / 2) / n, _ => 128 } as u8; N] } _ => return Err(BAD) }; for y in 0..N { p[o + y * st..][..N].copy_from_slice(&row); } Ok(())
}
/// Qué hace falta para cada modo en diagonal: izquierda, arriba y esquina.
fn needs(mode: i8, l: bool, t: bool, c: bool) -> R<()> { if match mode { 3 | 7 => t, 4..=6 => l && t && c, 8 => l, _ => false } { Ok(()) } else { Err(BAD) } }
#[allow(clippy::too_many_arguments)]
fn pred4(p: &mut [u8], o: usize, st: usize, mode: i8, l: bool, t: bool, c: bool, r: bool) -> R<()> {
    let mut a = [0i32; 8]; let mut b = [0i32; 16]; if l { for y in 0..4 { a[y] = p[o + y * st - 1] as i32; } } if t { for x in 0..if r { 8 } else { 4 } { b[x] = p[o - st + x] as i32; } if !r { let v = b[3]; b[4..8].fill(v); } }
    if mode < 3 { return flat::<4>(p, o, st, mode, l.then_some(&a), t.then_some(&b)); } needs(mode, l, t, c)?; let k = if c { p[o - st - 1] as i32 } else { 0 }; slant::<4>(p, o, st, mode, &a, k, &b); Ok(())
}
/// Como el de 4×4, pero lo de alrededor se suaviza antes.
#[allow(clippy::too_many_arguments)]
fn pred8(p: &mut [u8], o: usize, st: usize, mode: i8, l: bool, t: bool, c: bool, r: bool) -> R<()> {
    let mut a = [0i32; 8]; let mut b = [0i32; 16]; let k = if c { p[o - st - 1] as i32 } else { 0 }; let mut k2 = k;
    if t { let mut q = [0i32; 16]; for x in 0..if r { 16 } else { 8 } { q[x] = p[o - st + x] as i32; } if !r { let v = q[7]; q[8..].fill(v); } b[0] = if c { k + 2 * q[0] + q[1] + 2 } else { 3 * q[0] + q[1] + 2 } >> 2; for x in 1..15 { b[x] = (q[x - 1] + 2 * q[x] + q[x + 1] + 2) >> 2; } b[15] = (q[14] + 3 * q[15] + 2) >> 2; }
    if l { let q: [i32; 8] = std::array::from_fn(|y| p[o + y * st - 1] as i32); a[0] = if c { k + 2 * q[0] + q[1] + 2 } else { 3 * q[0] + q[1] + 2 } >> 2; for y in 1..7 { a[y] = (q[y - 1] + 2 * q[y] + q[y + 1] + 2) >> 2; } a[7] = (q[6] + 3 * q[7] + 2) >> 2; }
    if c { let (u, w) = (if t { p[o - st] as i32 } else { k }, if l { p[o - 1] as i32 } else { k }); k2 = match (t, l) { (true, true) => (u + 2 * k + w + 2) >> 2, (true, false) => (3 * k + u + 2) >> 2, (false, true) => (3 * k + w + 2) >> 2, _ => k }; }
    if mode < 3 { return flat::<8>(p, o, st, mode, l.then_some(&a), t.then_some(&b)); } needs(mode, l, t, c)?; slant::<8>(p, o, st, mode, &a, k2, &b); Ok(())
}

// ───── Traer de otra imagen ─────
/// Un trozo cuadrado que se sale: donde no hay imagen se repite el borde.
#[cold] #[inline(never)] fn beyond(s: &[u8], st: usize, h: usize, x: i32, y: i32, n: usize) -> [u8; 21 * 24] { let mut t = [0u8; 21 * 24]; for j in 0..n { let r = &s[y.saturating_add(j as i32).clamp(0, h as i32 - 1) as usize * st..][..st]; for i in 0..n { t[j * 24 + i] = r[x.saturating_add(i as i32).clamp(0, st as i32 - 1) as usize]; } } t }
#[inline(always)] fn row<const W: usize>(s: &[u8], o: usize) -> &[u8; W] { s[o..o + W].try_into().unwrap() }
#[inline(always)] fn row_mut<const W: usize>(s: &mut [u8], o: usize) -> &mut [u8; W] { (&mut s[o..o + W]).try_into().unwrap() }
#[inline(always)] fn mix<const W: usize>(a: &mut [u8; W], b: &[u8; W]) { for i in 0..W { a[i] = ((a[i] as u16 + b[i] as u16 + 1) >> 1) as u8; } }
/// El filtro de seis puntos, sin dividir: a lo ancho (`step` 1) o a lo alto.
#[inline(always)] fn six<const W: usize>(s: &[u8], o: usize, step: usize) -> [i16; W] { let [a, b, c, d, e, f]: [&[u8; W]; 6] = std::array::from_fn(|k| row(s, o + k * step)); std::array::from_fn(|i| a[i] as i16 + f[i] as i16 - 5 * (b[i] as i16 + e[i] as i16) + 20 * (c[i] as i16 + d[i] as i16)) }
#[inline(always)] fn put<const W: usize>(o: &mut [u8; W], v: [i16; W]) { for i in 0..W { o[i] = ((v[i] + 16) >> 5).clamp(0, 255) as u8; } }
/// Un trozo de brillo desde un punto en cuartos de píxel.
fn luma<const W: usize>(s: &[u8], st: usize, h: usize, x: i32, y: i32, o: &mut [u8; 256]) {
    let (fx, fy) = (x & 3, y & 3); let (x, y) = ((x >> 2).saturating_sub(2), (y >> 2).saturating_sub(2)); let n = W + 5; let t; let (s, ss) = if x >= 0 && y >= 0 && x as usize + n <= st && y as usize + n <= h { (&s[y as usize * st + x as usize..], st) } else { t = beyond(s, st, h, x, y, n); (&t[..], 24) };
    let (rx, ry) = ((fx == 3) as usize, (fy == 3) as usize); let rows = o.chunks_exact_mut(16).take(W).enumerate().map(|(j, r)| (j, row_mut::<W>(r, 0)));
    if fx == 2 && fy > 0 || fy == 2 && fx > 0 {
        let mut m = [[0i16; W]; 21]; for (j, m) in m[..W + 5].iter_mut().enumerate() { *m = six(s, j * ss, 1); }
        for (j, o) in rows { let [a, b, c, d, e, f]: [&[i16; W]; 6] = std::array::from_fn(|k| &m[j + k]); for i in 0..W { let v = a[i] as i32 + f[i] as i32 - 5 * (b[i] as i32 + e[i] as i32) + 20 * (c[i] as i32 + d[i] as i32); o[i] = ((v + 512) >> 10).clamp(0, 255) as u8; }
            if fy & 1 != 0 { let mut q = [0; W]; put(&mut q, m[j + 2 + ry]); mix(o, &q); } else if fx & 1 != 0 { let mut q = [0; W]; put(&mut q, six(s, j * ss + 2 + rx, ss)); mix(o, &q); } } return;
    }
    match (fx, fy) {
        (0, 0) => for (j, o) in rows { *o = *row(s, (j + 2) * ss + 2); },
        (_, 0) => for (j, o) in rows { put(o, six(s, (j + 2) * ss, 1)); if fx != 2 { mix(o, row(s, (j + 2) * ss + 2 + rx)); } },
        (0, _) => for (j, o) in rows { put(o, six(s, j * ss + 2, ss)); if fy != 2 { mix(o, row(s, (j + 2 + ry) * ss + 2)); } },
        _ => for (j, o) in rows { put(o, six(s, (j + 2 + ry) * ss, 1)); let mut q = [0; W]; put(&mut q, six(s, j * ss + 2 + rx, ss)); mix(o, &q); },
    }
}
/// Lo mismo para el color, en octavos.
fn tint<const W: usize>(s: &[u8], st: usize, h: usize, x: i32, y: i32, o: &mut [u8; 256]) {
    let (fx, fy) = ((x & 7) as u16, (y & 7) as u16); let (x, y) = (x >> 3, y >> 3); let n = W + 1; let t; let (s, ss) = if x >= 0 && y >= 0 && x as usize + n <= st && y as usize + n <= h { (&s[y as usize * st + x as usize..], st) } else { t = beyond(s, st, h, x, y, n); (&t[..], 24) };
    let rows = o.chunks_exact_mut(16).take(W).enumerate().map(|(j, r)| (j, row_mut::<W>(r, 0))); if fx | fy == 0 { for (j, o) in rows { *o = *row(s, j * ss); } return; }
    let (a, b, c, d) = ((8 - fx) * (8 - fy), fx * (8 - fy), (8 - fx) * fy, fx * fy); for (j, o) in rows { let (p, q, r, u): (&[u8; W], &[u8; W], &[u8; W], &[u8; W]) = (row(s, j * ss), row(s, j * ss + 1), row(s, (j + 1) * ss), row(s, (j + 1) * ss + 1)); for i in 0..W { o[i] = ((a * p[i] as u16 + b * q[i] as u16 + c * r[i] as u16 + d * u[i] as u16 + 32) >> 6) as u8; } }
}

// ───── Suavizar los bordes de los cuadros ─────
fn soften(c: &mut Cur, mbs: &[Mb]) {
    let (w, st) = (c.mw, c.pic.stride); if c.soft.iter().all(|s| s.off == 1) { return; }
    for a in 0..w * c.mh {
        let m = &mbs[a]; if m.slice == 0 { continue; } let s = c.soft[m.slice as usize]; if s.off == 1 { continue; } let (mx, my) = (a % w, a / w); let intra = m.ty & INTRA != 0; let t8 = m.ty & T8 != 0; let calm = m.flat && m.nz[..16] == [0; 16]; let (mv, who) = (&c.pic.mv, &c.pic.who);
        let full = |m: &Mb, b: usize| if m.ty & T8 != 0 { let q = (b >> 3) * 8 + (b >> 1 & 1) * 2; m.nz[q] | m.nz[q + 1] | m.nz[q + 4] | m.nz[q + 5] != 0 } else { m.nz[b] != 0 };
        for dir in 0..2 { for e in 0..4 {
            if e > 0 && !intra && calm { break; } let half = e & 1 == 1; if half && t8 { continue; } let n = if e > 0 { a } else { let ok = if dir == 0 { mx > 0 } else { my > 0 }; if !ok { continue; } let n = if dir == 0 { a - 1 } else { a - w }; if mbs[n].slice == 0 || (s.off == 2 && mbs[n].slice != m.slice) { continue; } n }; let q = &mbs[n];
            let mut bs = [0u8; 4]; if intra || q.ty & INTRA != 0 { bs = [if e == 0 { 4 } else { 3 }; 4]; } else { let one = e > 0 && m.flat; for (i, s) in bs.iter_mut().enumerate() { let (b, p) = if dir == 0 { (i * 4 + e, i * 4 + (e + 3) % 4) } else { (e * 4 + i, (e + 3) % 4 * 4 + i) }; *s = if full(m, b) || full(q, p) { 2 } else { (!one && apart(&mv[a], &who[a], b, &mv[n], &who[n], p)) as u8 }; } if bs == [0; 4] { continue; } }
            let o = my * 16 * st + mx * 16 + if dir == 0 { e * 4 } else { e * 4 * st }; edge::<16>(&mut c.pic.px[0], o, st, dir == 0, &bs, (m.qp as i32 + q.qp as i32 + 1) >> 1, s);
            if !half { let cs = st / 2; let o = my * 8 * cs + mx * 8 + if dir == 0 { e * 2 } else { e * 2 * cs }; for k in 0..2 { edge::<8>(&mut c.pic.px[1 + k], o, cs, dir == 0, &bs, (m.qc[k] as i32 + q.qc[k] as i32 + 1) >> 1, s); } }
        } }
    }
}
/// ¿Vienen dos bloques vecinos de sitios distintos?
fn apart(ma: &[[Mv; 16]; 2], wa: &[[u32; 4]; 2], a: usize, mb: &[[Mv; 16]; 2], wb: &[[u32; 4]; 2], b: usize) -> bool {
    let q = |i: usize| (i >> 3) * 2 + (i >> 1 & 1); let (a0, a1, b0, b1) = (wa[0][q(a)], wa[1][q(a)], wb[0][q(b)], wb[1][q(b)]); let far = |x: Mv, y: Mv| (x[0] as i32 - y[0] as i32).abs() >= 4 || (x[1] as i32 - y[1] as i32).abs() >= 4; let v = |i: usize, j: usize| (ma[i][a], mb[j][b]);
    let same = |i: usize, j: usize, w: u32| w != 0 && { let (x, y) = v(i, j); far(x, y) }; if a0 == b0 && a1 == b1 { let d = same(0, 0, a0) || same(1, 1, a1); if a0 == a1 { d && (same(0, 1, a0) || same(1, 0, a1)) } else { d } } else if a0 == b1 && a1 == b0 { same(0, 1, a0) || same(1, 0, a1) } else { true }
}
/// Un borde entero de `N` píxeles (16: brillo; 8: color), todos a la vez. `up`: el borde es vertical, y las filas se tumban para tratarlo igual.
fn edge<const N: usize>(p: &mut [u8], o: usize, st: usize, up: bool, bs: &[u8; 4], qp: i32, s: Soft) {
    let i = (qp + s.a).clamp(0, 51) as usize; let j = (qp + s.b).clamp(0, 51) as usize; if i < 16 || j < 16 { return; } let (al, be) = (ALPHA[i - 16] as i16, BETA[j - 16] as i16); let far = if N == 16 { 4 } else { 2 };
    let mut v = [[0i16; N]; 8]; if up { for y in 0..N { let r = &p[o + y * st - far..][..2 * far]; for (k, x) in r.iter().enumerate() { v[4 - far + k][y] = *x as i16; } } } else { for k in 4 - far..4 + far { let r: &[u8; N] = row(p, o + k * st - 4 * st); for x in 0..N { v[k][x] = r[x] as i16; } } }
    let [p3, p2, p1, p0, q0, q1, q2, q3] = &v; let mut on = [0i16; N]; let mut any = 0; for x in 0..N { on[x] = ((p0[x] - q0[x]).abs() < al) as i16 & ((p1[x] - p0[x]).abs() < be) as i16 & ((q1[x] - q0[x]).abs() < be) as i16 & (bs[x * 4 / N] != 0) as i16; any |= on[x]; } if any == 0 { return; }
    #[inline(always)] fn sel(c: i16, a: i16, b: i16) -> i16 { (a & -c) | (b & (c - 1)) } let mut w = v;
    if bs[0] == 4 {
        for x in 0..N { let f = on[x]; let (a, b) = if N == 8 { (0, 0) } else { let near = f & ((p0[x] - q0[x]).abs() < (al >> 2) + 2) as i16; (near & ((p2[x] - p0[x]).abs() < be) as i16, near & ((q2[x] - q0[x]).abs() < be) as i16) }; let sum = p0[x] + q0[x];
            w[3][x] = sel(a, (p2[x] + 2 * p1[x] + 2 * sum + q1[x] + 4) >> 3, sel(f, (2 * p1[x] + p0[x] + q1[x] + 2) >> 2, p0[x])); w[4][x] = sel(b, (p1[x] + 2 * sum + 2 * q1[x] + q2[x] + 4) >> 3, sel(f, (2 * q1[x] + q0[x] + p1[x] + 2) >> 2, q0[x]));
            w[2][x] = sel(a, (p2[x] + p1[x] + sum + 2) >> 2, p1[x]); w[5][x] = sel(b, (sum + q1[x] + q2[x] + 2) >> 2, q1[x]); w[1][x] = sel(a, (2 * p3[x] + 3 * p2[x] + p1[x] + sum + 4) >> 3, p2[x]); w[6][x] = sel(b, (2 * q3[x] + 3 * q2[x] + q1[x] + sum + 4) >> 3, q2[x]); }
    } else {
        let tc: [i16; 4] = std::array::from_fn(|k| if bs[k] == 0 { 0 } else { TC[i - 16][bs[k] as usize - 1] as i16 }); let mut t0 = [0i16; N]; for x in 0..N { t0[x] = tc[x * 4 / N]; }
        for x in 0..N { let f = on[x]; let t = t0[x]; let (a, b) = if N == 8 { (0, 0) } else { (((p2[x] - p0[x]).abs() < be) as i16, ((q2[x] - q0[x]).abs() < be) as i16) }; let t1 = if N == 8 { t + 1 } else { t + a + b }; let d = (((q0[x] - p0[x]) * 4 + (p1[x] - q1[x]) + 4) >> 3).max(-t1).min(t1) & -f; w[3][x] = (p0[x] + d).clamp(0, 255); w[4][x] = (q0[x] - d).clamp(0, 255);
            if N == 16 { let h = (p0[x] + q0[x] + 1) >> 1; w[2][x] = p1[x] + (((p2[x] + h - 2 * p1[x]) >> 1).max(-t).min(t) & -(a & f)); w[5][x] = q1[x] + (((q2[x] + h - 2 * q1[x]) >> 1).max(-t).min(t) & -(b & f)); } }
    }
    let far = far - 1; if up { for y in 0..N { for (k, x) in p[o + y * st - far..][..2 * far].iter_mut().enumerate() { *x = w[4 - far + k][y] as u8; } } } else { for k in 4 - far..4 + far { let r: &mut [u8; N] = row_mut(p, o + k * st - 4 * st); for x in 0..N { r[x] = w[k][x] as u8; } } }
}
