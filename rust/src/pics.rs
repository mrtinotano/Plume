//! Fotos con código propio: PNG, JPEG, GIF y BMP (el WebP, en `webp`), y el cambio de tamaño.
//! Los archivos vienen de webs hostiles: todo se comprueba antes de leer o reservar. De uno cortado se enseña lo que haya llegado.
use crate::svg;
use crate::webp::{self, Bits, Code};
use std::borrow::Cow;
use std::num::Wrapping;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n"; const JPEG: &[u8] = b"\xFF\xD8\xFF";
/// Ancho y alto, leyendo solo la cabecera.
pub fn size(b: &[u8]) -> Option<(u32, u32)> {
    let (w, h) = if b.starts_with(PNG) && b.get(12..16)? == b"IHDR" { (be32(b, 16)?, be32(b, 20)?) } else if b.starts_with(JPEG) { jpeg_size(b)? } else if b.starts_with(b"GIF8") { let g = gif_head(b)?; (g.w, g.h) }
        else if b.starts_with(b"BM") { let m = bmp_head(b)?; (m.w, m.h) } else if let Some((_, w, h)) = ico(b) { (w, h) } else { return webp::size(b).or_else(|| svg::size(b)) };
    ((1..=65535).contains(&w) && (1..=65535).contains(&h) && w as u64 * h as u64 <= 100_000_000).then_some((w as u32, h as u32))
}
thread_local! { /** no multiplicar el color por el alfa */ pub static BARE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
/// La foto a su tamaño, con los colores tal como vienen en el archivo aunque sean transparentes.
pub fn bare(b: &[u8], w: i32, h: i32) -> Option<Vec<u32>> { if !(b.starts_with(PNG) || b.starts_with(b"RIFF") || b.starts_with(b"BM")) { return None; } BARE.set(true); let r = decode(b, w, h); BARE.set(false); r }
/// La foto a ese tamaño: 0xAARRGGBB por filas, con el color ya multiplicado por el alfa.
pub fn decode(b: &[u8], w: i32, h: i32) -> Option<Vec<u32>> {
    let (w, h) = (usize::try_from(w).ok()?, usize::try_from(h).ok()?); if w == 0 || h == 0 { return None; } size(b)?;
    if b.starts_with(PNG) { png(b, w, h) } else if b.starts_with(JPEG) { jpeg(b, w, h) } else if b.starts_with(b"GIF8") { gif(b, w, h) } else if b.starts_with(b"BM") { bmp(b, w, h) } else if let Some((m, sw, sh)) = ico(b) { if m.starts_with(PNG) { png(m, w, h) } else { fit(&ico_px(m, sw, sh)?, sw, sh, w, h) } }
    else if !b.starts_with(b"RIFF") { svg::decode(b, w as i32, h as i32) } else { let (sw, sh, px) = webp::decode(b)?; if (sw as usize, sh as usize) == (w, h) { return Some(px); } fit(&px, sw as usize, sh as usize, w, h) }
}
/// Un dibujo a otro tamaño.
pub fn fit(px: &[u32], sw: usize, sh: usize, w: usize, h: usize) -> Option<Vec<u32>> { let mut s = Scale::new(sw, sh, w, h); for r in px.chunks_exact(sw) { s.push(r); } s.done() }
fn be32(b: &[u8], i: usize) -> Option<usize> { Some(u32::from_be_bytes(b.get(i..i.checked_add(4)?)?.try_into().ok()?) as usize) }
fn be16(b: &[u8], i: usize) -> Option<usize> { Some(u16::from_be_bytes(b.get(i..i.checked_add(2)?)?.try_into().ok()?) as usize) }
pub fn le32(b: &[u8], i: usize) -> Option<usize> { be32(b, i).map(|v| (v as u32).swap_bytes() as usize) }
pub fn le16(b: &[u8], i: usize) -> Option<usize> { be16(b, i).map(|v| (v as u16).swap_bytes() as usize) }
#[inline(always)] fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 { let m = |v: u8| if a == 255 || BARE.get() { v as u32 } else { (v as u32 * a as u32 + 127) / 255 }; (a as u32) << 24 | m(r) << 16 | m(g) << 8 | m(b) }
/// Una foto lisa enorme cabe en nada: por encima de 16 millones de puntos, solo si el archivo pesa algo.
fn bomb(w: usize, h: usize, b: &[u8]) -> bool { w * h > 1 << 24 && w * h / 2000 > b.len() }

// ---------- tamaño ----------
/// Recibe la foto fila a fila, de arriba abajo, y la deja al tamaño pedido sin guardarla entera. Al encoger, cada punto es la media de los que tapa; al agrandar, pasa poco a poco de uno a otro.
pub struct Scale { same: bool, w: usize, out: Vec<u32>, /** filas que han entrado y que han salido */ y: usize, d: usize, x: Taps, v: Taps, row: Vec<[f32; 4]>, last: Vec<[f32; 4]>, sum: Vec<[f32; 4]> }
/// Para cada punto de salida: el primero de entrada que cuenta, y desde dónde hasta dónde están sus pesos.
struct Taps { at: Vec<(usize, usize, usize)>, k: Vec<f32>, grow: bool }
fn taps(s: usize, n: usize) -> Taps {
    let mut t = Taps { at: Vec::with_capacity(n), k: Vec::with_capacity(s + 2 * n), grow: n > s }; let (s6, n6) = (s as u64, n as u64);
    for d in 0..n6 {
        let o = t.k.len(); let first = if t.grow { let p = ((d as f64 + 0.5) * s as f64 / n as f64 - 0.5).clamp(0., s as f64 - 1.); let i = (p as usize).min(s.saturating_sub(2)); let f = (p - i as f64) as f32; if s == 1 { t.k.push(1.); } else { t.k.extend([1. - f, f]); } i }
            else { let (a, z) = (d * s6, (d + 1) * s6); let i = a / n6; for i in i..z.div_ceil(n6) { t.k.push((z.min((i + 1) * n6) - a.max(i * n6)) as f32 / s as f32); } i as usize }; t.at.push((first, o, t.k.len()));
    } t
}
impl Scale {
    pub fn new(sw: usize, sh: usize, w: usize, h: usize) -> Scale { let same = (sw, sh) == (w, h); let n = if same { 0 } else { w }; let e = || Taps { at: vec![], k: vec![], grow: false }; Scale { same, w, out: vec![0; w * h], y: 0, d: 0, x: if same { e() } else { taps(sw, w) }, v: if same { e() } else { taps(sh, h) }, row: vec![[0.; 4]; n], last: vec![[0.; 4]; n], sum: vec![[0.; 4]; n] } }
    pub fn push(&mut self, px: &[u32]) {
        let (y, w) = (self.y, self.w); self.y += 1; if self.same { if let Some(o) = self.out.get_mut(y * w..(y + 1) * w) { o.copy_from_slice(&px[..w]); } return; }
        std::mem::swap(&mut self.row, &mut self.last); let f = |p: u32| [(p & 255) as f32, (p >> 8 & 255) as f32, (p >> 16 & 255) as f32, (p >> 24) as f32];
        for (o, &(s, a, z)) in self.row.iter_mut().zip(&self.x.at) { let mut v = [0f32; 4]; for (&p, &k) in px[s..].iter().zip(&self.x.k[a..z]) { let p = f(p); for c in 0..4 { v[c] += p[c] * k; } } *o = v; }
        let put = |o: &mut u32, v: [f32; 4]| { let v = v.map(|v| (v + 0.5) as i32 as u32); *o = v[3] << 24 | v[2] << 16 | v[1] << 8 | v[0]; };
        while let Some(&(s, a, z)) = self.v.at.get(self.d) {
            if y < s { break; } let n = z - a; let end = y + 1 >= s + n; let k = &self.v.k[a..z]; let to = &mut self.out[self.d * w..(self.d + 1) * w];
            if self.v.grow || n == 1 { if !end { break; } if n == 1 { for (o, r) in to.iter_mut().zip(&self.row) { put(o, *r); } } else { for ((o, r), l) in to.iter_mut().zip(&self.row).zip(&self.last) { put(o, std::array::from_fn(|c| l[c] * k[0] + r[c] * k[1])); } } self.d += 1; continue; }
            let k = k[y - s]; if y == s { for (o, r) in self.sum.iter_mut().zip(&self.row) { *o = r.map(|v| v * k); } } else { for (o, r) in self.sum.iter_mut().zip(&self.row) { for c in 0..4 { o[c] += r[c] * k; } } }
            if !end { break; } for (o, v) in to.iter_mut().zip(&self.sum) { put(o, *v); } self.d += 1;
        }
    }
    pub fn done(self) -> Option<Vec<u32>> { (self.y > 0).then_some(self.out) }
}

// ---------- PNG ----------
/// Descompresor (RFC 1951) que da los bytes según se piden: solo guarda los 32 KB que se pueden volver a usar y otro tanto.
pub struct Inflate<'a> { r: Bits<'a>, buf: Vec<u8>, w: usize, at: usize, st: Block, last: bool }
enum Block { Head, Codes(Code, Code), Raw(usize), End }
const WIN: usize = 1 << 15;
impl Inflate<'_> {
    pub fn new(b: &[u8]) -> Option<Inflate<'_>> { (b.len() > 2 && b[0] & 15 == 8 && b[1] & 32 == 0).then(|| Inflate::raw(&b[2..])) }
    /// Los que se puedan sacar de seguido, detrás de los que ya había; falso si no quedan.
    pub fn more(&mut self, o: &mut Vec<u8>) -> bool { if self.at == self.w { self.fill(); } o.extend_from_slice(&self.buf[self.at..self.w]); let any = self.at < self.w; self.at = self.w; any }
    pub fn raw(b: &[u8]) -> Inflate<'_> { Inflate { r: Bits::new(b), buf: vec![0; 4 * WIN], w: 0, at: 0, st: Block::Head, last: false } }
    pub fn read(&mut self, mut o: &mut [u8]) -> bool {
        while !o.is_empty() { if self.at == self.w { self.fill(); if self.at == self.w { return false; } } let n = o.len().min(self.w - self.at); let (a, z) = o.split_at_mut(n); a.copy_from_slice(&self.buf[self.at..self.at + n]); self.at += n; o = z; } true
    }
    fn codes(r: &mut Bits) -> Option<(Code, Code)> {
        let (nl, nd, nc) = (257 + r.get(5), 1 + r.get(5), 4 + r.get(4)); let mut c = [0; 19]; for i in [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15].into_iter().take(nc) { c[i] = r.get(3) as u8; }
        let c = Code::new(&full(&mut c))?; let (mut l, mut i) = ([0u8; 320], 0); if nl > 286 || nd > 30 { return None; }
        while i < nl + nd { let (v, n) = match r.sym(&c) { 16 => (l[i.checked_sub(1)?], 3 + r.get(2)), 17 => (0, 3 + r.get(3)), 18 => (0, 11 + r.get(7)), s => (s as u8, 1) }; if i + n > nl + nd { return None; } l[i..i + n].fill(v); i += n; }
        let (mut a, mut b) = ([0; 288], [0; 32]); a[..nl].copy_from_slice(&l[..nl]); b[..nd].copy_from_slice(&l[nl..nl + nd]); Some((Code::new(&full(&mut a))?, Code::new(&full(&mut b))?))
    }
    fn fill(&mut self) {
        let Inflate { r, buf, w, at, st, last } = self; if *w > WIN { let s = *w - WIN; buf.copy_within(s..*w, 0); *w = WIN; *at = WIN; }
        loop {
            match st {
                Block::End => return,
                Block::Head => {
                    if *last || r.over() { *st = Block::End; return; } *last = r.get(1) == 1;
                    *st = match r.get(2) { 0 => { r.align(); let (n, m) = (r.get(16), r.get(16)); if n ^ m == 0xFFFF { Block::Raw(n) } else { Block::End } }
                        1 => { let mut l = [8u8; 288]; l[144..256].fill(9); l[256..280].fill(7); Code::new(&l).zip(Code::new(&[5; 32])).map_or(Block::End, |(a, b)| Block::Codes(a, b)) }
                        2 => Inflate::codes(r).map_or(Block::End, |(a, b)| Block::Codes(a, b)), _ => Block::End };
                }
                Block::Raw(n) => { while *n > 0 { if *w == buf.len() { return; } if r.over() { *st = Block::End; return; } buf[*w] = r.get(8) as u8; *w += 1; *n -= 1; } *st = Block::Head; }
                Block::Codes(lit, dist) => loop {
                    if *w + 258 > buf.len() { return; } let s = r.sym(lit); if r.over() { *st = Block::End; return; } if s < 256 { buf[*w] = s as u8; *w += 1; continue; } if s == 256 { *st = Block::Head; break; }
                    let n = match s { 257..=264 => s - 254, 265..=284 => { let e = (s - 261) / 4; ((4 + (s - 261) % 4) << e) + 3 + r.get(e as u32) } 285 => 258, _ => 0 };
                    let d = match r.sym(dist) { d @ 0..=3 => d + 1, d @ 4..=29 => { let e = d / 2 - 1; ((2 + d % 2) << e) + 1 + r.get(e as u32) } _ => usize::MAX }; if n == 0 || d > *w || r.over() { *st = Block::End; return; }
                    if d >= n { buf.copy_within(*w - d..*w - d + n, *w); } else { for i in *w..*w + n { buf[i] = buf[i - d]; } } *w += n;
                }
            }
        }
    }
}
/// Un código de una sola palabra gasta un bit, y uno vacío vale mientras no se use: se completa con palabras que no existen.
fn full<const N: usize>(l: &mut [u8; N]) -> [u8; N] { let n = l.iter().filter(|&&l| l > 0).count(); if n < 2 { l[N - 1] = 1; if n == 0 { l[N - 2] = 1; } } *l }

// ---------- comprimir y descomprimir para los scripts ----------
pub fn crc(b: &[u8]) -> u32 {
    const T: [u32; 256] = { let mut t = [0; 256]; let mut i = 0; while i < 256 { let (mut c, mut k) = (i as u32, 0); while k < 8 { c = if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 }; k += 1; } t[i] = c; i += 1; } t };
    !b.iter().fold(!0, |c, &v| T[(c as u8 ^ v) as usize] ^ c >> 8)
}
fn adler(b: &[u8]) -> u32 { let (mut x, mut y) = (1u32, 0u32); for c in b.chunks(5552) { for &v in c { x += v as u32; y += x; } x %= 65521; y %= 65521; } y << 16 | x }
/// Descomprime `gzip`, `deflate` o `deflate-raw` entero. `None`: está mal, no cuadra la suma, sobra algo, o pasa de `max` bytes.
pub fn unzip(b: &[u8], kind: &str, max: usize) -> Option<Vec<u8>> {
    let at = match kind { "gzip" => { if b.get(..3)? != [31, 139, 8] { return None; } let f = *b.get(3)?; let mut i = 10; if f & 4 > 0 { i += 2 + le16(b, i)?; } for bit in [8, 16] { if f & bit > 0 { i += b.get(i..)?.iter().position(|&c| c == 0)? + 1; } } i + if f & 2 > 0 { 2 } else { 0 } } "deflate" => { if b.len() < 2 || b[0] & 15 != 8 || b[1] & 32 > 0 || (b[0] as u32 * 256 + b[1] as u32) % 31 > 0 { return None; } 2 } _ => 0 };
    let tail = match kind { "gzip" => 8, "deflate" => 4, _ => 0 }; let end = b.len().checked_sub(tail)?; let mut z = Inflate::raw(b.get(at..end)?); let mut o = vec![];
    loop { z.fill(); if z.at == z.w { break; } o.extend_from_slice(&z.buf[z.at..z.w]); z.at = z.w; if o.len() > max { return None; } }
    (z.last && !z.r.over() && match kind { "gzip" => le32(b, end)? as u32 == crc(&o) && le32(b, end + 4)? as u32 == o.len() as u32, "deflate" => be32(b, end)? as u32 == adler(&o), _ => true }).then_some(o)
}
/// Y al revés. límite: sin apretar nada, en trozos tal cual; lo entiende cualquiera, y comprimir de verdad solo compensa si un día se suben datos grandes.
pub fn zip(b: &[u8], kind: &str) -> Vec<u8> {
    let mut o = match kind { "gzip" => vec![31, 139, 8, 0, 0, 0, 0, 0, 0, 255], "deflate" => vec![0x78, 1], _ => vec![] }; let n = b.len().div_ceil(65535).max(1);
    for i in 0..n { let c = &b[i * 65535..(i * 65535 + 65535).min(b.len())]; o.push((i + 1 == n) as u8); o.extend((c.len() as u16).to_le_bytes()); o.extend((!(c.len() as u16)).to_le_bytes()); o.extend(c); }
    match kind { "gzip" => { o.extend(crc(b).to_le_bytes()); o.extend((b.len() as u32).to_le_bytes()); } "deflate" => o.extend(adler(b).to_be_bytes()), _ => {} } o
}
fn png(b: &[u8], w: usize, h: usize) -> Option<Vec<u32>> {
    let (sw, sh) = (be32(b, 16)?, be32(b, 20)?); let &[deep, color, _, _, lace] = b.get(24..29)? else { return None }; let bits = deep as usize; let ch = match (color, deep) { (0, 1 | 2 | 4 | 8 | 16) | (3, 1 | 2 | 4 | 8) => 1, (4, 8 | 16) => 2, (2, 8 | 16) => 3, (6, 8 | 16) => 4, _ => return None };
    let (mut pal, mut clear, mut data, mut i) = ([0xFF00_0000u32; 256], &b[..0], Cow::Borrowed(&b[..0]), 33);
    while let (Some(n), Some(tag)) = (be32(b, i), b.get(i + 4..i + 8)) {
        let at = i + 8; let d = &b[at..at.saturating_add(n).min(b.len())];
        match tag { b"PLTE" => for (p, c) in pal.iter_mut().zip(d.chunks_exact(3)) { *p = argb(255, c[0], c[1], c[2]); }, b"tRNS" => clear = d, b"IDAT" => if data.is_empty() { data = Cow::Borrowed(d); } else { data.to_mut().extend_from_slice(d); }, b"IEND" => break, _ => {} } i = at.saturating_add(n).saturating_add(4);   // la suma de comprobación no se mira: si algo ha cambiado por el camino, mejor una foto con una mancha que ninguna
    }
    // un gris de hasta 8 bits es una paleta más; `key`: el color que hace de transparente
    if color == 0 && bits <= 8 { let top = (1usize << bits) - 1; for v in 0..=top { let g = (v * 255 / top) as u8; pal[v] = argb(255, g, g, g); } if let Some(k) = be16(clear, 0) { if k <= top { pal[k] = 0; } } }
    if color == 3 { for (p, &a) in pal.iter_mut().zip(clear) { *p = argb(a, (*p >> 16) as u8, (*p >> 8) as u8, *p as u8); } } let key = match color { 0 if bits == 16 => be16(clear, 0).map(|g| [g; 3]), 2 => be16(clear, 0).zip(be16(clear, 2)).zip(be16(clear, 4)).map(|((r, g), b)| [r, g, b]), _ => None };
    let line = |s: &[u8], o: &mut [u32]| match (color, deep) {
        (0 | 3, 8) => for (o, &v) in o.iter_mut().zip(s) { *o = pal[v as usize]; }, (0 | 3, 1..8) => for (x, o) in o.iter_mut().enumerate() { let k = x * bits; *o = pal[(s[k / 8] >> (8 - bits - k % 8)) as usize & ((1 << bits) - 1)]; },
        (2, 8) if key.is_none() => for (o, s) in o.iter_mut().zip(s.chunks_exact(3)) { *o = 0xFF00_0000 | (s[0] as u32) << 16 | (s[1] as u32) << 8 | s[2] as u32; }, (6, 8) => for (o, s) in o.iter_mut().zip(s.chunks_exact(4)) { *o = argb(s[3], s[0], s[1], s[2]); },
        // de los de 16 bits cuentan los 8 primeros
        _ => { let k = bits / 8; for (o, s) in o.iter_mut().zip(s.chunks_exact(ch * k)) { let v = |c: usize| s[c * k]; let all = |c: usize| if k == 2 { be16(s, c * 2).unwrap_or(0) } else { s[c] as usize }; *o = match ch { 1 | 3 => { let g = if ch == 1 { [0; 3] } else { [0, 1, 2] }; if key.is_some_and(|q| q == g.map(all)) { 0 } else { argb(255, v(g[0]), v(g[1]), v(g[2])) } } 2 => argb(v(1), v(0), v(0), v(0)), _ => argb(v(3), v(0), v(1), v(2)) }; } }
    };
    let mut z = Inflate::new(&data)?; let mut out = Scale::new(sw, sh, w, h); let bpp = (ch * bits / 8).max(1); let mut row = vec![0u32; sw];
    let steps: &[[usize; 4]] = if lace == 1 { if bomb(sw, sh, &data) { return None; } &[[0, 0, 8, 8], [4, 0, 8, 8], [0, 4, 4, 8], [2, 0, 4, 4], [0, 2, 2, 4], [1, 0, 2, 2], [0, 1, 1, 2]] } else { &[[0, 0, 1, 1]] }; let mut whole = vec![0u32; if lace == 1 { sw * sh } else { 0 }];
    'all: for &[x0, y0, dx, dy] in steps {
        let (n, rows) = (sw.saturating_sub(x0).div_ceil(dx), sh.saturating_sub(y0).div_ceil(dy)); if n == 0 { continue; } let len = (n * ch * bits).div_ceil(8); let (mut cur, mut up) = (vec![0u8; len], vec![0u8; len]);
        for y in 0..rows {
            let mut f = [0]; if !z.read(&mut f) || !z.read(&mut cur) || f[0] > 4 { break 'all; } match bpp { 1 => plain::<1>(f[0], &mut cur, &up), 2 => plain::<2>(f[0], &mut cur, &up), 3 => plain::<3>(f[0], &mut cur, &up), 4 => plain::<4>(f[0], &mut cur, &up), 6 => plain::<6>(f[0], &mut cur, &up), _ => plain::<8>(f[0], &mut cur, &up) }
            line(&cur, &mut row[..n]); if lace == 1 { for (o, p) in whole[(y0 + y * dy) * sw + x0..].iter_mut().step_by(dx).zip(&row[..n]) { *o = *p; } out.y = 1; } else { out.push(&row); } std::mem::swap(&mut cur, &mut up);
        }
    }
    if lace == 1 && out.y > 0 { out.y = 0; for r in whole.chunks_exact(sw) { out.push(r); } } out.done()
}
/// Deshace el filtro de una fila: cada byte se guardó como diferencia con el punto de la izquierda, el de arriba o los dos.
fn plain<const N: usize>(f: u8, cur: &mut [u8], up: &[u8]) {
    let (mut a, mut c) = ([0u8; N], [0u8; N]); let rows = cur.chunks_exact_mut(N).zip(up.chunks_exact(N));
    match f {
        1 => for (x, _) in rows { for i in 0..N { a[i] = a[i].wrapping_add(x[i]); x[i] = a[i]; } }, 2 => for (x, u) in cur.iter_mut().zip(up) { *x = x.wrapping_add(*u); }, 3 => for (x, u) in rows { for i in 0..N { a[i] = x[i].wrapping_add(((a[i] as u32 + u[i] as u32) / 2) as u8); x[i] = a[i]; } },
        4 => for (x, u) in rows { for i in 0..N { let (l, t, d) = (a[i] as i32, u[i] as i32, c[i] as i32); let (pa, pb, pc) = ((t - d).abs(), (l - d).abs(), (l + t - 2 * d).abs()); let p = if pa <= pb && pa <= pc { l } else if pb <= pc { t } else { d }; a[i] = x[i].wrapping_add(p as u8); c[i] = u[i]; x[i] = a[i]; } }, _ => {}
    }
}

// ---------- GIF ----------
/// `w` y `h` son los del lienzo; `r`, dónde va el primer cuadro en él: izquierda, arriba, ancho y alto.
struct Gif<'a> { w: usize, h: usize, r: [usize; 4], lace: bool, clear: Option<u8>, pal: &'a [u8], at: usize, ms: u32, leave: u8 }
fn gif_head(b: &[u8]) -> Option<Gif<'_>> { gif_from(b, None) }
/// El primer cuadro a partir de ahí.
fn gif_from(b: &[u8], from: Option<usize>) -> Option<Gif<'_>> {
    let colors = |f: u8, i: &mut usize| { if f & 128 == 0 { return Some(&b[..0]); } let n = 3 * (2 << (f & 7)); *i += n; b.get(*i - n..*i) }; let mut i = 13; let mut pal = colors(*b.get(10)?, &mut i)?; i = from.unwrap_or(i); let (mut clear, mut ms, mut leave) = (None, 0, 0);
    loop {
        match *b.get(i)? {
            0x21 => { if b.get(i + 1) == Some(&0xF9) && b.get(i + 2) == Some(&4) { let f = *b.get(i + 3)?; clear = if f & 1 == 1 { Some(*b.get(i + 6)?) } else { None }; ms = le16(b, i + 4)? as u32 * 10; leave = f >> 2 & 7; } i += 2; while let n @ 1.. = *b.get(i)? as usize { i += 1 + n; } i += 1; }
            0x2C => { let r = [le16(b, i + 1)?, le16(b, i + 3)?, le16(b, i + 5)?, le16(b, i + 7)?]; let f = *b.get(i + 9)?; i += 10; let own = colors(f, &mut i)?; if !own.is_empty() { pal = own; } return Some(Gif { w: le16(b, 6)?.max(r[0] + r[2]), h: le16(b, 8)?.max(r[1] + r[3]), r, lace: f & 64 != 0, clear, pal, at: i, ms, leave }); }
            0 => i += 1, _ => return None
        }
    }
}
/// Los cuadros de un GIF animado y cuántas vueltas da (0: no para).
pub fn gif_cuts(b: &[u8], many: usize) -> Option<(Vec<crate::reel::Cut>, usize)> {
    let turns = b.windows(16).take(1 << 11).find(|w| w.starts_with(b"NETSCAPE2.0\x03\x01")).map_or(1, |w| match u16::from_le_bytes([w[13], w[14]]) { 0 => 0, n => n as usize + 1 });
    let (mut l, mut i) = (vec![], None); while let Some(g) = gif_from(b, i) { let from = i.unwrap_or(13 + if b[10] & 128 != 0 { 3 * (2 << (b[10] & 7)) } else { 0 }); let mut e = g.at + 1; while let Some(&k @ 1..) = b.get(e) { e += 1 + k as usize; } l.push(crate::reel::Cut { at: from, end: e, r: g.r, ms: g.ms, leave: g.leave, over: true }); if l.len() > many { return None; } i = Some(e + 1); } Some((l, turns))
}
/// Los puntos del cuadro que empieza ahí, sin nada alrededor.
pub fn gif_cut(b: &[u8], at: usize) -> Option<Vec<u32>> { let g = gif_from(b, Some(at))?; let (px, pal, order) = gif_px(b, &g)?; let w = g.r[2]; let mut o = Vec::with_capacity(px.len()); for y in order { o.extend(px[y * w..][..w].iter().map(|&c| pal[c as usize])); } Some(o) }
fn gif(b: &[u8], w: usize, h: usize) -> Option<Vec<u32>> {
    let g = gif_head(b)?; let (px, pal, order) = gif_px(b, &g)?; let [x, y, fw, fh] = g.r;
    let mut out = Scale::new(g.w, g.h, w, h); let mut row = vec![0u32; g.w]; for j in 0..g.h { row.fill(0); if j >= y && j < y + fh { for (o, &c) in row[x..].iter_mut().zip(&px[order[j - y] * fw..][..fw]) { *o = pal[c as usize]; } } out.push(&row); } out.done()
}
/// El número de color de cada punto, los colores, y en qué fila de lo leído está cada una de las del dibujo.
fn gif_px(b: &[u8], g: &Gif) -> Option<(Vec<u8>, [u32; 256], Vec<usize>)> {
    let [_, _, fw, fh] = g.r; let n = fw * fh; let root = *b.get(g.at)? as u32; if !(1..=11).contains(&root) || bomb(g.w, g.h, b) { return None; } let (mut data, mut i) = (vec![], g.at + 1);
    while let Some(&k @ 1..) = b.get(i) { let k = k as usize; data.extend_from_slice(&b[i + 1..(i + 1 + k).min(b.len())]); i += 1 + k; }
    // cada palabra del diccionario es un trozo de lo que ya ha salido: dónde empieza y cuánto mide
    let (mut r, mut px, mut words) = (Bits::new(&data), Vec::<u8>::with_capacity(n), vec![(0usize, 0usize); 4096]); let (stop, first) = ((1usize << root) + 1, (1usize << root) + 2); let (mut k, mut next, mut old) = (root + 1, first, None::<(usize, usize)>);
    while px.len() < n {
        let c = r.get(k); if r.over() || c == stop { break; } if c == stop - 1 { k = root + 1; next = first; old = None; continue; }
        if let Some((s, l)) = old { if next < 4096 { words[next] = (s, l + 1); next += 1; if next == 1 << k && k < 12 { k += 1; } } } else if c >= stop { break; }
        let at = px.len(); if c < stop { px.push(c as u8); } else if c < next { let (s, l) = words[c]; for j in s..s + l { px.push(px[j]); } } else { break; } old = Some((at, px.len() - at));
    }
    if px.is_empty() { return None; } px.resize(n, g.clear.unwrap_or(0)); let pal: [u32; 256] = std::array::from_fn(|c| if g.clear == Some(c as u8) { 0 } else { g.pal.get(c * 3..c * 3 + 3).map_or(0xFF00_0000, |p| argb(255, p[0], p[1], p[2])) });
    let mut order: Vec<usize> = (0..fh).collect(); if g.lace { for (i, y) in [(0, 8), (4, 8), (2, 4), (1, 2)].into_iter().flat_map(|(a, s)| (a..fh).step_by(s)).enumerate() { order[y] = i; } } Some((px, pal, order))
}

// ---------- iconos de Windows ----------
/// De los dibujos que trae, el que mejor va para 32 puntos: sus bytes, ancho y alto.
fn ico(b: &[u8]) -> Option<(&[u8], usize, usize)> {
    if !b.starts_with(&[0, 0, 1, 0]) { return None; } let n = le16(b, 4)?.min(64); let l = (0..n).filter_map(|i| { let at = 6 + 16 * i; let (len, off) = (le32(b, at + 8)?, le32(b, at + 12)?); let m = b.get(off..off.checked_add(len)?)?; let (w, h) = if m.starts_with(PNG) { (be32(m, 16)?, be32(m, 20)?) } else { (le32(m, 4)?, le32(m, 8)? / 2) }; ((1..=1024).contains(&w) && (1..=1024).contains(&h)).then_some((m, w, h, le16(m, 14).unwrap_or(0))) });
    l.max_by_key(|m| if m.1 >= 32 { (5000 - m.1, m.3) } else { (m.1, m.3) }).map(|m| (m.0, m.1, m.2))
}
/// Los que no son PNG: un BMP sin cabecera y, detrás, qué puntos se ven.
fn ico_px(b: &[u8], w: usize, h: usize) -> Option<Vec<u32>> {
    let (head, bits) = (le32(b, 0)?, le16(b, 14)?); if !matches!(bits, 1 | 4 | 8 | 24 | 32) || head > 1024 { return None; } let n = if bits > 8 { 0 } else { match le32(b, 32)? { 0 => 1 << bits, n => n.min(256) } }; let (at, len, hole) = (head + 4 * n, (w * bits).div_ceil(32) * 4, w.div_ceil(32) * 4); let px = b.get(at..at + len * h)?; let mask = b.get(at + len * h..at + (len + hole) * h); let clear = bits == 32 && px.chunks_exact(4).all(|p| p[3] == 0);
    Some((0..h).rev().flat_map(|y| (0..w).map(move |x| (x, y))).map(|(x, y)| {
        let r = &px[y * len..]; if (bits < 32 || clear) && mask.is_some_and(|m| m[y * hole + x / 8] >> (7 - x % 8) & 1 == 1) { return 0; } match bits { 32 => argb(if clear { 255 } else { r[x * 4 + 3] }, r[x * 4 + 2], r[x * 4 + 1], r[x * 4]), 24 => argb(255, r[x * 3 + 2], r[x * 3 + 1], r[x * 3]), _ => { let c = r[x * bits / 8] >> (8 - bits - x * bits % 8) & ((1u32 << bits) - 1) as u8; let p = head + 4 * c as usize; b.get(p..p + 3).map_or(0xFF00_0000, |p| argb(255, p[2], p[1], p[0])) } }
    }).collect())
}

// ---------- BMP ----------
// límite: sin los comprimidos (RLE), que nadie pone en una web
struct Bmp { w: usize, h: usize, up: bool, bits: usize, comp: usize, head: usize }
fn bmp_head(b: &[u8]) -> Option<Bmp> {
    let head = le32(b, 14)?; let old = head == 12; if !old && head < 40 { return None; } let (w, h) = if old { (le16(b, 18)?, le16(b, 20)? as i32) } else { (le32(b, 18)?, le32(b, 22)? as u32 as i32) }; let (bits, comp) = if old { (le16(b, 24)?, 0) } else { (le16(b, 28)?, le32(b, 30)?) };
    (w <= 100_000_000 && matches!((bits, comp), (1 | 4 | 8 | 16 | 24 | 32, 0) | (16 | 32, 3 | 6))).then_some(Bmp { w, h: h.unsigned_abs() as usize, up: h > 0, bits, comp, head })
}
fn bmp(b: &[u8], w: usize, h: usize) -> Option<Vec<u32>> {
    let m = bmp_head(b)?; let at = le32(b, 10)?; let len = (m.w * m.bits).div_ceil(32) * 4; let (from, k) = (14 + m.head + if m.head == 40 { match m.comp { 3 => 12, 6 => 16, _ => 0 } } else { 0 }, if m.head == 12 { 3 } else { 4 });
    let pal: [u32; 256] = std::array::from_fn(|c| b.get(from + c * k..from + c * k + 3).filter(|_| from + c * k < at).map_or(0xFF00_0000, |p| argb(255, p[2], p[1], p[0])));
    let mask: [u32; 4] = if m.comp == 0 { if m.bits == 16 { [0x7C00, 0x3E0, 0x1F, 0] } else { [0xFF_0000, 0xFF00, 0xFF, 0] } } else { std::array::from_fn(|i| if i < 3 || m.comp == 6 || m.head >= 56 { le32(b, 54 + 4 * i).unwrap_or(0) as u32 } else { 0 }) };
    let part = |v: u32, m: u32, none: u8| if m == 0 { none } else { let s = m.trailing_zeros(); (((v & m) >> s) as u64 * 255 / (m >> s) as u64) as u8 }; let mut out = Scale::new(m.w, m.h, w, h); let mut row = vec![0u32; m.w];
    for y in 0..m.h {
        let o = at + if m.up { m.h - 1 - y } else { y } * len; let Some(s) = b.get(o..o + len) else { if m.up { row.fill(0); out.push(&row); continue; } break };   // los que van de abajo arriba pierden lo de arriba
        match m.bits { 24 => for (o, s) in row.iter_mut().zip(s.chunks_exact(3)) { *o = argb(255, s[2], s[1], s[0]); }, 16 | 32 => for (o, s) in row.iter_mut().zip(s.chunks_exact(m.bits / 8)) { let v = if m.bits == 16 { le16(s, 0) } else { le32(s, 0) }.unwrap_or(0) as u32; *o = argb(part(v, mask[3], 255), part(v, mask[0], 0), part(v, mask[1], 0), part(v, mask[2], 0)); },
            n => for (x, o) in row.iter_mut().enumerate() { let k = x * n; *o = pal[(s[k / 8] >> (8 - n - k % 8)) as usize & ((1 << n) - 1)]; } } out.push(&row);
    } out.done()
}

// ---------- JPEG ----------
const ZIG: [usize; 64] = [0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63];
/// El siguiente trozo del archivo desde `i`: su marca y lo que trae. Salta lo que no entienda.
fn mark<'a>(b: &'a [u8], i: &mut usize) -> Option<(u8, &'a [u8])> {
    loop { if *b.get(*i)? != 0xFF { *i += 1; continue; } match *b.get(*i + 1)? { 0xFF => *i += 1, 0 | 1 | 0xD0..=0xD8 => *i += 2, 0xD9 => return None, m => { let n = be16(b, *i + 2)?; let a = *i + 4; *i += 2 + n.max(2); return Some((m, &b[a.min(b.len())..(*i).min(b.len()).max(a.min(b.len()))])); } } }
}
/// Cómo hay que girarla para verla derecha (1 a 8): las cámaras la guardan como cae y lo apuntan aparte.
fn turned(d: &[u8]) -> Option<u8> {
    let t = d.strip_prefix(b"Exif\0\0")?; let big = t.starts_with(b"MM"); let n = |i: usize| if big { be16(t, i) } else { le16(t, i) }; let o = if big { be32(t, 4) } else { le32(t, 4) }?;
    (0..n(o)?.min(200)).map(|k| o + 2 + k * 12).find(|&e| n(e) == Some(0x112)).and_then(|e| n(e + 8)).filter(|v| (1..=8).contains(v)).map(|v| v as u8)
}
fn jpeg_size(b: &[u8]) -> Option<(usize, usize)> {
    let (mut i, mut t) = (2, 1); while let Some((m, d)) = mark(b, &mut i) { match m { 0xE1 => t = turned(d).unwrap_or(t), 0xC0..=0xC2 => { let (h, w) = (be16(d, 1)?, be16(d, 3)?); return Some(if t > 4 { (h, w) } else { (w, h) }); } 0xDA | 0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return None, _ => {} } } None
}
/// Tabla de palabras: las de hasta 9 bits, de golpe; las demás, por longitudes.
struct Huff { fast: [u16; 512], top: [u32; 17], gap: [usize; 17], v: [u8; 256] }
impl Huff {
    const NONE: Huff = Huff { fast: [0; 512], top: [0; 17], gap: [0; 17], v: [0; 256] };
    fn new(count: &[u8], v: &[u8]) -> Option<Huff> {
        let mut h = Huff::NONE; h.v[..v.len()].copy_from_slice(v); let (mut code, mut k) = (0usize, 0usize);
        for l in 1..=16 { let n = count[l - 1] as usize; if code + n > 1 << l { return None; } h.gap[l] = k.wrapping_sub(code); for _ in 0..n { if l <= 9 { let s = code << (9 - l); h.fast[s..s + (1 << (9 - l))].fill((l as u16) << 8 | v[k] as u16); } code += 1; k += 1; } h.top[l] = (code << (16 - l)) as u32; code <<= 1; } Some(h)
    }
}
/// Lector de bits, primero los de más peso. Al llegar a una marca o al final da ceros, y `dry` lo delata.
struct Read<'a> { b: &'a [u8], i: usize, v: u64, n: u32, fake: u32 }
impl Read<'_> {
    fn fill(&mut self) {
        if let Some(s) = self.b.get(self.i..self.i + 8) { let x = u64::from_be_bytes(s.try_into().unwrap()); if (!x).wrapping_sub(0x0101_0101_0101_0101) & x & 0x8080_8080_8080_8080 == 0 { let k = (63 - self.n) / 8 * 8; if k > 0 { self.v = self.v << k | x >> (64 - k); self.i += k as usize / 8; self.n += k; } return; } }   // sin ningún 0xFF, ocho de golpe
        while self.n <= 56 { let c = match (self.b.get(self.i), self.b.get(self.i + 1)) { (Some(0xFF), Some(0)) => { self.i += 2; 0xFF } (Some(0xFF), Some(0xFF)) => { self.i += 1; continue; } (Some(0xFF), _) | (None, _) => { self.fake += 8; 0 } (Some(&c), _) => { self.i += 1; c } }; self.v = self.v << 8 | c as u64; self.n += 8; }
    }
    fn dry(&self) -> bool { self.fake > self.n }
    #[inline(always)] fn get(&mut self, k: u32) -> i32 { if self.n < k { self.fill(); } self.n -= k; (self.v >> self.n) as i32 & ((1 << k) - 1) }
    /// Un número de `k` bits con signo: los que empiezan por 0 son negativos.
    #[inline(always)] fn num(&mut self, k: u32) -> i32 { if k == 0 { return 0; } let v = self.get(k); if v < 1 << (k - 1) { v - (1 << k) + 1 } else { v } }
    #[inline(always)] fn sym(&mut self, h: &Huff) -> u8 {
        if self.n < 16 { self.fill(); } let e = h.fast[(self.v >> (self.n - 9)) as usize & 511]; if e != 0 { self.n -= e as u32 >> 8; return e as u8; }
        let x = (self.v >> (self.n - 16)) as u32 & 0xFFFF; for l in 10..=16 { if x < h.top[l] { self.n -= l as u32; return h.v[(x as usize >> (16 - l)).wrapping_add(h.gap[l]) & 255]; } } self.n -= 16; 0
    }
}
/// Un color de la foto. `bw`, los cuadros de 8x8 a lo ancho con el relleno; `nw` y `nh`, los de verdad; `n`, los puntos por lado que se sacan de cada cuadro; `cw` y `ch`, los puntos que valen.
struct Comp { id: u8, h: usize, v: usize, tq: usize, q: Option<[i32; 64]>, bw: usize, nw: usize, nh: usize, n: usize, cw: usize, ch: usize, dc: i32, px: Vec<u8>, co: Vec<i16> }
struct Frame { w: usize, h: usize, n: usize, slow: bool, hm: usize, vm: usize, mx: usize, my: usize, c: Vec<Comp> }
/// `w` y `h`: cómo se va a ver. Si es la mitad, un cuarto o un octavo (o menos), se saca ya encogida, que es mucho más rápido.
fn frame(slow: bool, d: &[u8], w: usize, h: usize) -> Option<Frame> {
    let (sh, sw, k) = (be16(d, 1)?, be16(d, 3)?, *d.get(5)? as usize); if d[0] != 8 || sw == 0 || sh == 0 || !matches!(k, 1 | 3 | 4) { return None; } let l = d.get(6..6 + 3 * k)?; let l: Vec<_> = l.chunks_exact(3).map(|c| (c[0], (c[1] >> 4) as usize, (c[1] & 15) as usize, (c[2] & 3) as usize)).collect(); if l.iter().any(|c| !(1..=4).contains(&c.1) || !(1..=4).contains(&c.2)) { return None; }
    let (hm, vm) = (l.iter().map(|c| c.1).max()?, l.iter().map(|c| c.2).max()?); let (mx, my) = (sw.div_ceil(8 * hm), sh.div_ceil(8 * vm)); let n = [1, 2, 4].into_iter().find(|n| (sw * n).div_ceil(8) >= w && (sh * n).div_ceil(8) >= h).unwrap_or(8); if slow && l.iter().map(|c| mx * my * c.1 * c.2 * 128).sum::<usize>() > 400 << 20 { return None; }
    Some(Frame { w: sw, h: sh, n, slow, hm, vm, mx, my, c: l.into_iter().map(|(id, h, v, tq)| {
        // un color guardado a la mitad se saca al doble y ya no hay que agrandarlo
        let mut m = n; while m < 8 && hm * n % (h * m * 2) == 0 && vm * n % (v * m * 2) == 0 { m *= 2; } let (bw, bh) = (mx * h, my * v); let real = |s: usize, k: usize, max: usize, m: usize| (s * k * m).div_ceil(max * 8);
        Comp { id, h, v, tq, q: None, bw, nw: real(sw, h, hm, 8).div_ceil(8), nh: real(sh, v, vm, 8).div_ceil(8), n: m, cw: real(sw, h, hm, m), ch: real(sh, v, vm, m), dc: 0, px: vec![128; bw * bh * m * m], co: if slow { vec![0; bw * bh * 64] } else { vec![] } }
    }).collect() })
}
/// Lee una tanda. Devuelve por dónde seguir, o nada si no se entiende.
fn scan(b: &[u8], i: usize, d: &[u8], f: &mut Frame, q: &[[i32; 64]; 4], (dc, ac): (&[Huff; 4], &[Huff; 4]), every: usize) -> Option<usize> {
    let k = *d.first()? as usize; let l = d.get(1..1 + 2 * k)?; let &[ss, se, a] = d.get(1 + 2 * k..4 + 2 * k)? else { return None }; let mut l: Vec<_> = l.chunks_exact(2).map(|c| Some((f.c.iter().position(|x| x.id == c[0])?, (c[1] >> 4 & 3) as usize, (c[1] & 3) as usize))).collect::<Option<_>>()?; l.dedup_by_key(|c| c.0); if l.is_empty() || l.len() != k || k > 4 { return None; }
    let (ss, se, ah, al) = (ss as usize, se as usize, a >> 4, a & 15); if f.slow && (ss > se || se > 63 || (ss == 0 && se > 0) || (ss > 0 && k > 1) || al > 13) { return None; } for c in &l { let c = &mut f.c[c.0]; c.dc = 0; if c.q.is_none() { c.q = Some(q[c.tq]); } }
    let mut r = Read { b, i, v: 0, n: 0, fake: 0 }; let (nx, ny) = if k == 1 { let c = &f.c[l[0].0]; (c.nw, c.nh) } else { (f.mx, f.my) }; let (mut run, mut left) = (0i32, every);
    for y in 0..ny { for x in 0..nx {
        if every > 0 { if left == 0 { left = every; run = 0; for c in &l { f.c[c.0].dc = 0; } while !matches!((r.b.get(r.i)?, r.b.get(r.i + 1)?), (0xFF, 0xD0..=0xD7)) { if r.b[r.i] == 0xFF && !matches!(r.b[r.i + 1], 0 | 0xFF) { return Some(r.i); } r.i += 1; } r = Read { b, i: r.i + 2, v: 0, n: 0, fake: 0 }; } left -= 1; }   // cada tantos cuadros se empieza de cero
        for &(ci, td, ta) in &l {
            let c = &mut f.c[ci]; let (hd, ha) = (&dc[td], &ac[ta]); let (nv, nh) = if k == 1 { (1, 1) } else { (c.v, c.h) };
            for v in 0..nv { for h in 0..nh {
                let (bx, by) = if k == 1 { (x, y) } else { (x * c.h + h, y * c.v + v) };
                if !f.slow { let mut co = [0i16; 64]; let last = block(&mut r, &mut co, hd, ha, &mut c.dc); if last < 0 { return Some(r.i); } let (w, n) = (c.bw * c.n, c.n); back(&co, c.q.as_ref()?, n, last == 0, &mut c.px[(by * w + bx) * n..], w); continue; }
                let o = (by * c.bw + bx) * 64; let co: &mut [i16; 64] = (&mut c.co[o..o + 64]).try_into().ok()?;
                match (ss, ah) { (0, 0) => { let t = r.sym(hd).min(15) as u32; c.dc = c.dc.wrapping_add(r.num(t)); co[0] = (c.dc << al) as i16; } (0, _) => if r.get(1) == 1 { co[0] |= 1 << al; }, (_, 0) => first(&mut r, co, ha, ss, se, al, &mut run), _ => again(&mut r, co, ha, ss, se, al, &mut run) }
            } }
        } if r.dry() { return Some(r.i); }
    } } Some(r.i)
}
/// Un cuadro entero de una foto normal. Devuelve el último número que no es cero, o -1 si el archivo se ha acabado.
#[inline(always)] fn block(r: &mut Read, co: &mut [i16; 64], hd: &Huff, ha: &Huff, dc: &mut i32) -> i32 {
    let t = r.sym(hd).min(15) as u32; *dc = dc.wrapping_add(r.num(t)); co[0] = *dc as i16; let (mut k, mut last) = (1, 0);
    while k < 64 { let rs = r.sym(ha); let (z, s) = ((rs >> 4) as usize, (rs & 15) as u32); if s == 0 { if z < 15 { break; } k += 16; continue; } k += z; if k > 63 { break; } co[ZIG[k]] = r.num(s) as i16; last = k as i32; k += 1; } if r.dry() { -1 } else { last }
}
/// Progresivas: los números de `ss` a `se`, por primera vez. `run`: cuántos cuadros seguidos quedan vacíos.
fn first(r: &mut Read, co: &mut [i16; 64], h: &Huff, ss: usize, se: usize, al: u8, run: &mut i32) {
    if *run > 0 { *run -= 1; return; } let mut k = ss;
    while k <= se { let rs = r.sym(h); let (z, s) = ((rs >> 4) as u32, (rs & 15) as u32); if s == 0 { if z < 15 { *run = (1 << z) - 1 + r.get(z); break; } k += 16; continue; } k += z as usize; if k > 63 { break; } co[ZIG[k]] = (r.num(s) << al) as i16; k += 1; }
}
/// Progresivas: un bit más de precisión para los que ya se conocen, y los que aparecen ahora.
fn again(r: &mut Read, co: &mut [i16; 64], h: &Huff, ss: usize, se: usize, al: u8, run: &mut i32) {
    let p = 1i16 << al; let mut k = ss; let more = |r: &mut Read, c: &mut i16| if r.get(1) == 1 && *c & p == 0 { *c = c.wrapping_add(if *c >= 0 { p } else { -p }); };
    if *run == 0 { while k <= se {
        let rs = r.sym(h); let (mut z, s) = ((rs >> 4) as u32, rs & 15); if s == 0 && z < 15 { *run = (1 << z) + r.get(z); break; } let new = if s == 0 { 0 } else if r.get(1) == 1 { p } else { -p };
        while k <= se { let c = &mut co[ZIG[k]]; k += 1; if *c != 0 { more(r, c); } else if z == 0 { *c = new; break; } else { z -= 1; } }
    } }
    if *run > 0 { while k <= se { let c = &mut co[ZIG[k]]; if *c != 0 { more(r, c); } k += 1; } *run -= 1; }
}
/// De frecuencias a puntos: `n` por lado. A tamaño completo, las mismas cuentas enteras que usa todo el mundo (Loeffler, Ligtenberg y Moschytz).
fn back(co: &[i16; 64], q: &[i32; 64], n: usize, flat: bool, o: &mut [u8], w: usize) {
    let at = |i: usize| Wrapping(co[i] as i32) * Wrapping(q[i]); if flat || n == 1 { let v = ((at(0) + Wrapping(4)).0 >> 3).wrapping_add(128).clamp(0, 255) as u8; for r in o.chunks_mut(w).take(n) { r[..n].fill(v); } return; }
    if n < 8 {
        const C4: [[f32; 4]; 4] = [[0.35355338, 0.46193975, 0.35355338, 0.19134171], [0.35355338, 0.19134171, -0.35355338, -0.46193975], [0.35355338, -0.19134171, -0.35355338, 0.46193975], [0.35355338, -0.46193975, 0.35355338, -0.19134171]]; const C2: [[f32; 4]; 4] = [[0.35355338, 0.35355338, 0., 0.], [0.35355338, -0.35355338, 0., 0.], [0.; 4], [0.; 4]]; let c = if n == 4 { &C4 } else { &C2 };
        let mut t = [[0f32; 4]; 4]; for y in 0..n { for u in 0..n { t[y][u] = (0..n).map(|v| c[y][v] * at(v * 8 + u).0 as f32).sum(); } } for (y, r) in o.chunks_mut(w).take(n).enumerate() { for x in 0..n { let v: f32 = (0..n).map(|u| c[x][u] * t[y][u]).sum(); r[x] = (v + 128.5).clamp(0., 255.) as u8; } } return;
    }
    type I = Wrapping<i32>; const fn f(v: i32) -> I { Wrapping(v) }
    #[inline(always)] fn eight(s: [I; 8]) -> ([I; 4], [I; 4]) {
        let z = (s[2] + s[6]) * f(4433); let (t2, t3) = (z - s[6] * f(15137), z + s[2] * f(6270)); let (t0, t1) = ((s[0] + s[4]) << 13, (s[0] - s[4]) << 13); let e = [t0 + t3, t1 + t2, t1 - t2, t0 - t3];
        let (a, b, c, d) = (s[7], s[5], s[3], s[1]); let z5 = (a + c + b + d) * f(9633); let (z1, z2, z3, z4) = ((a + d) * f(-7373), (b + c) * f(-20995), (a + c) * f(-16069) + z5, (b + d) * f(-3196) + z5);
        (e, [d * f(12299) + z1 + z4, c * f(25172) + z2 + z3, b * f(16819) + z2 + z4, a * f(2446) + z1 + z3])
    }
    let mut t = [f(0); 64];
    for x in 0..8 { let s = std::array::from_fn(|y| at(y * 8 + x)); if s[1..] == [f(0); 7] { for y in 0..8 { t[y * 8 + x] = s[0] << 2; } continue; } let (e, d) = eight(s); for y in 0..4 { t[y * 8 + x] = (e[y] + d[y] + f(1 << 10)) >> 11; t[(7 - y) * 8 + x] = (e[y] - d[y] + f(1 << 10)) >> 11; } }
    for (t, r) in t.chunks_exact(8).zip(o.chunks_mut(w)) { let (e, d) = eight(t.try_into().unwrap()); let r = &mut r[..8]; let p = |v: I| (((v + f(1 << 17)) >> 18).0 + 128).clamp(0, 255) as u8; for x in 0..4 { r[x] = p(e[x] + d[x]); r[7 - x] = p(e[x] - d[x]); } }
}
/// La fila `y` de un color, al ancho de la foto. Si estaba guardado a la mitad, tres partes del punto más cercano y una del siguiente.
fn widen(f: &Frame, c: &Comp, y: usize, o: &mut [u8]) {
    let w = c.bw * c.n; let row = |y: usize| &c.px[y * w..][..c.cw]; let (a, b, d, e) = (f.hm * f.n, c.h * c.n, f.vm * f.n, c.v * c.n);
    let near = |y: usize| { let s = y / 2; (row(s), row(if y & 1 == 0 { s.saturating_sub(1) } else { (s + 1).min(c.ch - 1) })) }; let put = |o: &mut [u8], n: usize, v: &dyn Fn(usize) -> u32, (one, two): (u32, u32), (r0, r1): (u32, u32), sh: u32| { for i in 0..n { let t = v(i) * 3; let (p, s) = (if i == 0 { v(0) * one } else { t + v(i - 1) }, if i + 1 == n { v(i) * two } else { t + v(i + 1) }); if let Some(o) = o.get_mut(2 * i..2 * i + 1) { o[0] = ((p + r0) >> sh) as u8; } if let Some(o) = o.get_mut(2 * i + 1..2 * i + 2) { o[0] = ((s + r1) >> sh) as u8; } } };
    match (a == b, a == 2 * b && c.cw > 2, d == e, d == 2 * e) {
        (true, _, true, _) => o.copy_from_slice(&row(y)[..o.len()]),
        (_, true, true, _) => { let r = row(y); put(o, c.cw, &|i| r[i] as u32, (4, 4), (1, 2), 2); }
        (_, true, _, true) => { let (r, s) = near(y); put(o, c.cw, &|i| r[i] as u32 * 3 + s[i] as u32, (4, 4), (8, 7), 4); }
        (true, _, _, true) => { let (r, s) = near(y); let k = 1 + (y as u16 & 1); for ((o, &r), &s) in o.iter_mut().zip(r).zip(s) { *o = ((r as u16 * 3 + s as u16 + k) >> 2) as u8; } }
        _ => { let r = row((y * e / d).min(c.ch - 1)); for (x, o) in o.iter_mut().enumerate() { *o = r[(x * b / a).min(c.cw - 1)]; } }
    }
}
/// Lo que hay en el archivo, si está girada, y si los colores van en brillo y tono.
fn load(b: &[u8], w: usize, h: usize) -> Option<(Frame, u8, bool)> {
    let (mut i, mut q, mut dc, mut ac) = (2, [[1i32; 64]; 4], [Huff::NONE; 4], [Huff::NONE; 4]); let (mut every, mut f, mut turn, mut adobe, mut jfif, mut scans) = (0, None::<Frame>, 1, None, false, 0);
    while let Some((m, mut d)) = mark(b, &mut i) { match m {
        0xDB => while let Some((&t, r)) = d.split_first() { let wide = t >> 4 != 0; let n = if wide { 128 } else { 64 }; if r.len() < n { break; } for z in 0..64 { q[t as usize & 3][ZIG[z]] = if wide { be16(r, z * 2)? } else { r[z] as usize } as i32; } d = &r[n..]; },
        0xC4 => while d.len() > 16 { let n = d[1..17].iter().map(|&n| n as usize).sum::<usize>(); if n > 256 || d.len() < 17 + n { break; } let t = Huff::new(&d[1..17], &d[17..17 + n])?; *if d[0] >> 4 == 0 { &mut dc[d[0] as usize & 3] } else { &mut ac[d[0] as usize & 3] } = t; d = &d[17 + n..]; },
        0xDD => every = be16(d, 0)?, 0xE0 => jfif |= d.starts_with(b"JFIF"), 0xE1 => turn = turned(d).unwrap_or(turn), 0xEE => if d.starts_with(b"Adobe") { adobe = d.get(11).copied(); },
        0xC0..=0xC2 => { if f.is_some() { break; } let (sh, sw) = (be16(d, 1)?, be16(d, 3)?); if bomb(sw, sh, b) { return None; } let (w, h) = if turn > 4 { (h, w) } else { (w, h) }; f = Some(frame(m == 0xC2, d, w, h)?); }
        0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return None, 0xDA => { scans += 1; let Some(at) = f.as_mut().filter(|_| scans <= 200).and_then(|f| scan(b, i, d, f, &q, (&dc, &ac), every)) else { break }; i = at; } _ => {} } }
    let mut f = f.filter(|f| f.c.iter().any(|c| c.q.is_some()))?;
    if f.slow { for c in &mut f.c { let Some(q) = &c.q else { continue }; let (w, n) = (c.bw * c.n, c.n); for (k, co) in std::mem::take(&mut c.co).chunks_exact(64).enumerate() { let co: &[i16; 64] = co.try_into().ok()?; back(co, q, n, co[1..] == [0; 63], &mut c.px[(k / c.bw * w + k % c.bw) * n..], w); } } }
    let yuv = match (f.c.len(), adobe) { (1, _) => false, (4, a) => a == Some(2), (_, Some(a)) => a != 0, _ => jfif || !f.c.iter().map(|c| c.id).eq(*b"RGB") }; Some((f, turn, yuv))
}
/// Los números tal cual, para los PDF: ancho, alto y cuántos por punto. Sin girar, y en rojo, verde y azul, o en tintas.
pub fn grains(b: &[u8], w: usize, h: usize) -> Option<(usize, usize, usize, Vec<u8>)> {
    let i = b.windows(3).take(1024).position(|w| w == JPEG)?; let (f, _, yuv) = load(&b[i..], w, h)?; let (ow, oh, n) = ((f.w * f.n).div_ceil(8), (f.h * f.n).div_ceil(8), f.c.len()); let mut l = vec![vec![0u8; ow]; n]; let mut o = vec![0u8; ow * oh * n];
    for (y, r) in o.chunks_exact_mut(ow * n).enumerate() {
        for (c, l) in f.c.iter().zip(&mut l) { widen(&f, c, y, l); } for (k, l) in l.iter().enumerate() { for (o, &v) in r[k..].iter_mut().step_by(n).zip(l) { *o = v; } }
        if yuv { for p in r.chunks_exact_mut(n) { let c = tint(p[0], p[1], p[2]); for (p, s) in p.iter_mut().zip([16, 8, 0]) { let v = (c >> s) as u8; *p = if n == 4 { 255 - v } else { v }; } } }
    } Some((ow, oh, n, o))
}
#[inline(always)] fn tint(y: u8, u: u8, v: u8) -> u32 { let (y, u, v) = (y as i32, u as i32 - 128, v as i32 - 128); let k = |v: i32| v.clamp(0, 255) as u32; k(y + ((91881 * v + 32768) >> 16)) << 16 | k(y + ((-22554 * u - 46802 * v + 32768) >> 16)) << 8 | k(y + ((116130 * u + 32768) >> 16)) }
fn jpeg(b: &[u8], w: usize, h: usize) -> Option<Vec<u32>> {
    let (f, turn, yuv) = load(b, w, h)?; let (ow, oh) = ((f.w * f.n).div_ceil(8), (f.h * f.n).div_ceil(8)); let (tw, th) = if turn > 4 { (h, w) } else { (w, h) }; let mut out = Scale::new(ow, oh, tw, th); let mut l = vec![vec![0u8; ow]; f.c.len()]; let mut row = vec![0u32; ow];
    for y in 0..oh {
        for (c, l) in f.c.iter().zip(&mut l) { widen(&f, c, y, l); }
        if l.len() == 1 { for (o, &g) in row.iter_mut().zip(&l[0]) { *o = 0xFF00_0000 | g as u32 * 0x01_0101; } } else {
            for (((o, &y), &u), &v) in row.iter_mut().zip(&l[0]).zip(&l[1]).zip(&l[2]) { *o = 0xFF00_0000 | if yuv { tint(y, u, v) } else { (y as u32) << 16 | (u as u32) << 8 | v as u32 }; }
            if let Some(k) = l.get(3) { for (o, &k) in row.iter_mut().zip(k) { let m = |s: u32| { let v = *o >> s & 255; ((if yuv { 255 - v } else { v }) * k as u32 + 127) / 255 << s }; *o = 0xFF00_0000 | m(16) | m(8) | m(0); } }   // de imprenta: tinta al revés, como la guardan los programas de Adobe
        } out.push(&row);
    }
    let px = out.done()?; if turn == 1 { return Some(px); } Some((0..w * h).map(|i| { let (x, y) = (i % w, i / w); let (x, y) = match turn { 2 => (tw - 1 - x, y), 3 => (tw - 1 - x, th - 1 - y), 4 => (x, th - 1 - y), 5 => (y, x), 6 => (y, th - 1 - x), 7 => (tw - 1 - y, th - 1 - x), _ => (tw - 1 - y, x) }; px[y * tw + x] }).collect())
}

#[cfg(test)]
mod tests {
    // de 4x3, con lo que saca de ellas Pillow (libjpeg-turbo 3.1)
    const CASOS: [(&[u8], [u32; 12]); 6] = [
        (b"\x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00\x04\x00\x00\x00\x03\x08\x06\x00\x00\x00\xb4\xf4\xae\xc6\x00\x00\x008IDATx\x9cc\x14\x91\xd3\xf8\xef\xc6\xf0\xa6\xd1\x8dA\xa4\xc1\x8dA\xe4?\x0bC\x14\x03\x13\x03C\xc0q\x06\x867g\x19\x18D\x18X\x18\xa24\xfe1\x80A\xc0E\x06\x867\x8c\x00J\xce\x0c\x17\x17\xaa9h\x00\x00\x00\x00IEND\xaeB`\x82",   // PNG con alfa
         [0xff141e28, 0x802d0f0a, 0x00000000, 0xffe61e3c, 0x01000000, 0xc8475e4e, 0x4d302418, 0xffe67864, 0xff14d250, 0xff5ad264, 0x1e131913, 0x00000000]),
        (b"\x89PNG\x0d\x0a\x1a\x0a\x00\x00\x00\x0dIHDR\x00\x00\x00\x04\x00\x00\x00\x03\x02\x03\x00\x00\x01\xbe\x9dv\xc3\x00\x00\x00\x0cPLTE\xfa\x00\x00\x00\xfa\x00\x00\x00\xfaZZZ\xb6\xe2i\xf0\x00\x00\x00\x03tRNS\xff\x80\x00\x7fmhx\x00\x00\x00\x14IDATx\x9cc``h`p`(`H`x\x02\x00\x0a\x80\x02u\x1a\x18\x22\x17\x00\x00\x00\x00IEND\xaeB`\x82",   // PNG de 4 colores, entrelazado
         [0xfffa0000, 0x80007d00, 0x00000000, 0xff5a5a5a, 0xff5a5a5a, 0x00000000, 0x80007d00, 0xfffa0000, 0x80007d00, 0x80007d00, 0xfffa0000, 0x00000000]),
        (b"\xff\xd8\xff\xe0\x00\x10JFIF\x00\x01\x01\x00\x00\x01\x00\x01\x00\x00\xff\xdb\x00C\x00\x0d\x09\x0a\x0b\x0a\x08\x0d\x0b\x0a\x0b\x0e\x0e\x0d\x0f\x13 \x15\x13\x12\x12\x13'\x1c\x1e\x17 .)10.)-,3:J>36F7,-@WAFLNRSR2>ZaZP`JQRO\xff\xdb\x00C\x01\x0e\x0e\x0e\x13\x11\x13&\x15\x15&O5-5OOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOOO\xff\xc0\x00\x11\x08\x00\x03\x00\x04\x03\x01\x22\x00\x02\x11\x01\x03\x11\x01\xff\xc4\x00\x15\x00\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x05\xff\xc4\x00\x1a\x10\x00\x02\x02\x03\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x05\x02\x03\x14$\x91\xff\xc4\x00\x15\x01\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x03\x05\xff\xc4\x00\x1d\x11\x00\x01\x02\x07\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x01\x00\x03\x02\x04\x11\x13\x221A\xff\xda\x00\x0c\x03\x01\x00\x02\x11\x03\x11\x00?\x00\xb4\xb5B\xfc(jW\xc0\x01,\x93T\xd2\xaf9f\x1c\x8e\x87W\xff\xd9",   // JPEG con el color a la mitad
         [0xff112400, 0xff263902, 0xffa3241b, 0xffb4352c, 0xff51642d, 0xff667942, 0xffe3645b, 0xfff4756c, 0xff26c35a, 0xff3bd86f, 0xffb9c387, 0xffcad498]),
        (b"\xff\xd8\xff\xe0\x00\x10JFIF\x00\x01\x01\x00\x00\x01\x00\x01\x00\x00\xff\xe1\x00\x22Exif\x00\x00MM\x00*\x00\x00\x00\x08\x00\x01\x01\x12\x00\x03\x00\x00\x00\x01\x00\x06\x00\x00\x00\x00\x00\x00\xff\xdb\x00C\x00\x0a\x07\x07\x08\x07\x06\x0a\x08\x08\x08\x0b\x0a\x0a\x0b\x0e\x18\x10\x0e\x0d\x0d\x0e\x1d\x15\x16\x11\x18#\x1f%$\x22\x1f\x22!&+7/&)4)!\x220A149;>>>%.DIC<H7=>;\xff\xdb\x00C\x01\x0a\x0b\x0b\x0e\x0d\x0e\x1c\x10\x10\x1c;(\x22(;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;;\xff\xc2\x00\x11\x08\x00\x04\x00\x03\x03\x01\x11\x00\x02\x11\x01\x03\x11\x01\xff\xc4\x00\x14\x00\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\xff\xc4\x00\x15\x01\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x04\x05\xff\xda\x00\x0c\x03\x01\x00\x02\x10\x03\x10\x00\x00\x01d\x9b\xff\xc4\x00\x17\x10\x00\x03\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02\x03\x04\x13\xff\xda\x00\x08\x01\x01\x00\x01\x05\x02\x9d\xc7\x87\xff\xc4\x00\x19\x11\x00\x01\x05\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x03\x00\x01\x04\x13!\xff\xda\x00\x08\x01\x03\x01\x01?\x01<\xb2\xd8\xfa\xbf\xff\xc4\x00\x16\x11\x00\x03\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x021\xff\xda\x00\x08\x01\x02\x01\x01?\x01j\x7f\xff\xc4\x00\x17\x10\x00\x03\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x02!A\xff\xda\x00\x08\x01\x01\x00\x06?\x02K\x87\xff\xc4\x00\x14\x10\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\xff\xda\x00\x08\x01\x01\x00\x01?!\x08\xff\xda\x00\x0c\x03\x01\x00\x02\x00\x03\x00\x00\x00\x10\x1f\xff\xc4\x00\x15\x11\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00q\xff\xda\x00\x08\x01\x03\x01\x01?\x10\xa7?\xff\xc4\x00\x16\x11\x01\x01\x01\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x01\x00!\xff\xda\x00\x08\x01\x02\x01\x01?\x10\xcb\x0b\xff\xc4\x00\x16\x10\x00\x03\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00\x01\xb1\xff\xda\x00\x08\x01\x01\x00\x01?\x10N\x01\xff\xd9",   // JPEG progresivo y girado
         [0xff1a1c11, 0xff521f1e, 0xffa82132, 0xffe41d3e, 0xff157b3a, 0xff4d7e47, 0xffa27f5f, 0xffdf7b6b, 0xff15ce57, 0xff4dd06a, 0xffa5d184, 0xffe0cb92]),
        (b"GIF89a\x04\x00\x03\x00\x82\x00\x00\xa0\xd2\x85\xc3xZZxd\x14\xa5<\xa0\x1e(\x14\x1e(\x00\x00\x00\x00\x00\x00!\xf9\x04\x01\x00\x00\x02\x00,\x00\x00\x00\x00\x04\x00\x03\x00\x00\x08\x0e\x00\x0b\x10\x188@@\x80\x00\x03\x00(\x0c\x08\x00;",   // GIF entrelazado con transparente
         [0xff141e28, 0xffa01e28, 0xffa01e28, 0xffa01e28, 0xff14a53c, 0x00000000, 0xffc3785a, 0xffc3785a, 0xff14a53c, 0xffa0d285, 0xffa0d285, 0xffa0d285]),
        (b"BMZ\x00\x00\x00\x00\x00\x00\x006\x00\x00\x00(\x00\x00\x00\x04\x00\x00\x00\x03\x00\x00\x00\x01\x00\x18\x00\x00\x00\x00\x00$\x00\x00\x00\xc4\x0e\x00\x00\xc4\x0e\x00\x00\x00\x00\x00\x00\x00\x00\x00\x00P\xd2\x14d\xd2Z\xa0\xd2\xa0\x8c\xd2\xe6(x\x14dxZPx\xa0dx\xe6(\x1e\x14\x14\x1eZ(\x1e\xa0<\x1e\xe6",   // BMP
         [0xff141e28, 0xff5a1e14, 0xffa01e28, 0xffe61e3c, 0xff147828, 0xff5a7864, 0xffa07850, 0xffe67864, 0xff14d250, 0xff5ad264, 0xffa0d2a0, 0xffe6d28c]),
    ];
    #[test] fn fotos() {
        for (b, px) in CASOS {
            assert_eq!(super::size(b), Some((4, 3))); assert_eq!(super::decode(b, 4, 3), Some(px.to_vec()));
            for i in 0..b.len() { super::decode(&b[..i], 4, 3); for v in [1, 0x7f, 0xff] { let mut r = b.to_vec(); r[i] ^= v; super::decode(&r, 5, 2); } }   // rotas: nunca pánico
        }
    }
    #[test] fn tamaños() {
        let run = |sw: usize, sh, w, h, px: &dyn Fn(usize, usize) -> u32| { let mut s = super::Scale::new(sw, sh, w, h); for y in 0..sh { s.push(&(0..sw).map(|x| px(x, y)).collect::<Vec<_>>()); } s.done().unwrap() };
        for sw in 1..12 { for w in 1..12 { for (sh, h) in [(sw, w), (w, sw), (1, 7), (7, 1)] { assert!(run(sw, sh, w, h, &|_, _| 0xFF80_40C0).iter().all(|&p| p == 0xFF80_40C0), "una lisa sigue lisa: {sw}x{sh} a {w}x{h}"); } } }
        assert_eq!(run(4, 2, 2, 1, &|x, y| (x * 10 + y * 100) as u32), [55, 75]);   // la media de cada cuatro
        assert_eq!(run(3, 1, 2, 1, &|x, _| x as u32 * 30), [10, 50]);   // 0 entero y medio 30; medio 30 y 60 entero
        assert_eq!(run(2, 1, 4, 1, &|x, _| x as u32 * 100), [0, 25, 75, 100]);
        let mut s = super::Scale::new(2, 4, 2, 2); s.push(&[9, 9]); s.push(&[9, 9]); assert_eq!(s.done().unwrap(), [9, 9, 0, 0]);   // cortada a la mitad
    }
    #[test] fn enormes() { let mut b = CASOS[0].0.to_vec(); for (w, h) in [(65_536u32, 1u32), (20_000, 20_000), (0, 5), (u32::MAX, u32::MAX)] { b[16..20].copy_from_slice(&w.to_be_bytes()); b[20..24].copy_from_slice(&h.to_be_bytes()); assert_eq!(super::size(&b), None); assert_eq!(super::decode(&b, 4, 3), None); } }
}
