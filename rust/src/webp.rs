//! Descodificador WebP propio: con pérdida (VP8, RFC 6386), sin pérdida (VP8L, RFC 9649), alfa y primer cuadro de las animaciones.
//! Los archivos vienen de webs hostiles: todo tamaño se comprueba antes de reservar y un archivo roto o cortado da `None`.

/// Ancho y alto, sin descodificar.
pub fn size(b: &[u8]) -> Option<(u32, u32)> {
    if b.get(..4)? != b"RIFF" || b.get(8..12)? != b"WEBP" { return None; }
    let (tag, d, _) = chunk(&b[12..])?; let (w, h) = dims(tag, d)?; Some((w as u32, h as u32))
}
/// Ancho, alto y píxeles 0xAARRGGBB por filas, con el color ya multiplicado por el alfa (redondeo al más cercano).
pub fn decode(b: &[u8]) -> Option<(u32, u32, Vec<u32>)> {
    let (w, h, mut px) = raw(b)?;
    if !crate::pics::BARE.get() { mul(&mut px); }
    Some((w, h, px))
}
/// Como `decode`, pero sin multiplicar por el alfa.
fn raw(b: &[u8]) -> Option<(u32, u32, Vec<u32>)> {
    let (sw, sh) = size(b)?; let (cw, ch) = (sw as usize, sh as usize);
    // Un color liso cabe en 20 bytes con cualquier tamaño: más de 16 Mpx solo si el archivo pesa algo (el VP8 más comprimido da unos 600 píxeles por byte).
    if cw * ch > 1 << 24 && cw * ch / 2000 > b.len() { return None; }
    let (mut rest, mut alpha, mut x, mut y) = (&b[12..], None, 0, 0);
    loop {
        let (tag, d, next) = chunk(rest)?; rest = next;
        match tag {
            b"ANMF" => { x = 2 * u24(d, 0)?; y = 2 * u24(d, 3)?; alpha = None; rest = d.get(16..)?; }   // los trozos del cuadro van dentro
            b"ALPH" => alpha = Some(d),
            b"VP8 " | b"VP8L" => {
                let (w, h) = dims(tag, d)?; if x + w > cw || y + h > ch { return None; }
                let px = if tag == b"VP8L" { vp8l(&mut Bits::new(&d[5..]), w, h)? } else { let mut px = vp8(d, w, h)?; if let Some(a) = alpha { alph(a, w, &mut px)?; } px };
                if (w, h) == (cw, ch) { return Some((sw, sh, px)); }
                let mut out = vec![0; cw * ch]; for (o, p) in out[y * cw..].chunks_mut(cw).zip(px.chunks(w)) { o[x..x + w].copy_from_slice(p); }
                return Some((sw, sh, out));
            }
            _ => {}
        }
    }
}
/// Los cuadros de un WebP animado y cuántas vueltas da (0: no para).
pub fn cuts(b: &[u8], many: usize) -> Option<(Vec<crate::reel::Cut>, usize)> {
    size(b)?; let (mut i, mut l, mut turns) = (12, vec![], None); while let Some((tag, d, _)) = b.get(i..).and_then(chunk) {
        match tag { b"ANIM" => turns = Some(u24(d, 3)? >> 8 | (*d.get(5)? as usize) << 8), b"ANMF" => { turns?; let f = *d.get(15)?; l.push(crate::reel::Cut { at: i + 24, end: i + 8 + d.len(), r: [2 * u24(d, 0)?, 2 * u24(d, 3)?, u24(d, 6)? + 1, u24(d, 9)? + 1], ms: u24(d, 12)? as u32, leave: if f & 1 != 0 { 2 } else { 0 }, over: f & 2 == 0 }); if l.len() > many { return None; } } _ => {} }
        i += 8 + d.len() + (d.len() & 1);
    } Some((l, turns?))
}
/// Los puntos de un cuadro, con el color multiplicado por el alfa.
pub fn cut(mut b: &[u8]) -> Option<Vec<u32>> {
    let mut alpha = None; loop { let (tag, d, next) = chunk(b)?; b = next; match tag { b"ALPH" => alpha = Some(d), b"VP8 " | b"VP8L" => { let (w, h) = dims(tag, d)?; if w * h > 1 << 24 { return None; } let mut px = if tag == b"VP8L" { vp8l(&mut Bits::new(&d[5..]), w, h)? } else { let mut px = vp8(d, w, h)?; if let Some(a) = alpha { alph(a, w, &mut px)?; } px }; mul(&mut px); return Some(px); } _ => {} } }
}
fn mul(px: &mut [u32]) { for p in px { let (v, a) = (*p, *p >> 24); if a < 255 { let m = |s: u32| ((v >> s & 255) * a + 127) / 255 << s; *p = a << 24 | m(16) | m(8) | m(0); } } }
fn u24(b: &[u8], i: usize) -> Option<usize> { let s = b.get(i..i + 3)?; Some(s[0] as usize | (s[1] as usize) << 8 | (s[2] as usize) << 16) }
/// Primer trozo RIFF: etiqueta, datos (recortados a lo que haya) y lo que sigue.
fn chunk(b: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let n = u32::from_le_bytes(b.get(4..8)?.try_into().ok()?) as usize; let d = &b[8..];
    Some((&b[..4], &d[..n.min(d.len())], d.get(n.saturating_add(n & 1)..).unwrap_or(&[])))
}
/// Medidas que declara un trozo `VP8X`, `VP8 ` o `VP8L`, ya comprobadas: de 1 a 100 millones de píxeles.
fn dims(tag: &[u8], d: &[u8]) -> Option<(usize, usize)> {
    let (w, h) = match tag {
        b"VP8X" => (u24(d, 4)? + 1, u24(d, 7)? + 1),
        b"VP8L" if d.first() == Some(&0x2f) => { let v = u32::from_le_bytes(d.get(1..5)?.try_into().ok()?) as usize; if v >> 29 != 0 { return None; } ((v & 0x3fff) + 1, (v >> 14 & 0x3fff) + 1) }
        b"VP8 " if d.get(3..6)? == [0x9d, 1, 0x2a] && d[0] & 1 == 0 => (u24(d, 6)? & 0x3fff, u24(d, 7)? >> 8 & 0x3fff),
        _ => return None };
    w.checked_mul(h).filter(|n| (1..=100_000_000).contains(n)).map(|_| (w, h))
}
/// Pone en `px` el alfa de un trozo `ALPH`.
fn alph(d: &[u8], w: usize, px: &mut [u32]) -> Option<()> {
    let (&f, d) = d.split_first()?; let n = px.len();
    let mut a: Vec<u8> = match f & 3 { 0 => d.get(..n)?.into(), 1 => vp8l(&mut Bits::new(d), w, n / w)?.iter().map(|p| (p >> 8) as u8).collect(), _ => return None };
    let m = f >> 2 & 3;
    if m > 0 { for i in 1..w { a[i] = a[i].wrapping_add(a[i - 1]); } for r in (w..n).step_by(w) {
        a[r] = a[r].wrapping_add(a[r - w]);
        for i in r + 1..r + w { let (l, t) = (a[i - 1], a[i - w]); a[i] = a[i].wrapping_add(match m { 1 => l, 2 => t, _ => (l as i32 + t as i32 - a[i - w - 1] as i32).clamp(0, 255) as u8 }); }
    } }
    for (p, a) in px.iter_mut().zip(a) { *p = *p & 0xffffff | (a as u32) << 24; } Some(())
}

// ---------- VP8L: sin pérdida ----------
/// Lector de bits, primero los de menos peso. Pasado el final da ceros y `over` lo delata.
pub struct Bits<'a> { b: &'a [u8], pos: usize, v: u64, n: u32 }
impl Bits<'_> {
    pub fn new(b: &[u8]) -> Bits<'_> { Bits { b, pos: 0, v: 0, n: 0 } }
    /// Salta al byte siguiente.
    pub fn align(&mut self) { let k = self.n % 8; self.v >>= k; self.n -= k; }
    fn fill(&mut self) {
        if let Some(s) = self.b.get(self.pos..self.pos + 8) { self.v |= u64::from_le_bytes(s.try_into().unwrap()) << self.n; self.pos += (63 - self.n as usize) / 8; self.n |= 56; }
        else { while self.n < 56 { self.v |= (self.b.get(self.pos).map_or(0, |&x| x) as u64) << self.n; self.pos += 1; self.n += 8; } }
    }
    pub fn get(&mut self, k: u32) -> usize { if self.n < k { self.fill(); } let r = self.v & ((1 << k) - 1); self.v >>= k; self.n -= k; r as usize }
    pub fn over(&self) -> bool { self.pos > self.b.len() + self.n as usize / 8 }
    #[inline(always)] pub fn sym(&mut self, c: &Code) -> usize {
        if self.n < 15 { self.fill(); } let mut e = c.t[self.v as usize & (c.t.len() - 1)]; if e == u16::MAX { e = c.long(self.v); }
        self.v >>= e & 15; self.n -= e as u32 & 15; e as usize >> 4
    }
    /// Longitud o distancia: código de prefijo más bits sueltos.
    fn ext(&mut self, s: usize) -> usize { if s < 4 { return s + 1; } let e = (s - 2) >> 1; ((2 + (s & 1)) << e) + self.get(e as u32) + 1 }
}
/// Código de Huffman canónico. `t`: tabla directa de hasta 9 bits con símbolo << 4 | longitud; los códigos más largos se buscan por longitud en `syms`.
pub struct Code { t: Vec<u16>, syms: Vec<u16>, lim: [u32; 16], base: [u32; 16] }
impl Code {
    pub fn new(lens: &[u8]) -> Option<Code> {
        let mut count = [0; 16]; for &l in lens { count[l as usize] += 1; }
        if lens.len() - count[0] == 1 { return Some(Code { t: vec![(lens.iter().position(|&l| l > 0)? as u16) << 4], syms: vec![], lim: [0; 16], base: [0; 16] }); }   // un solo símbolo no gasta bits
        let top = (1..16).rfind(|&l| count[l] > 0)?; let root = top.min(9); let mut at = [0; 16]; for l in 1..15 { at[l + 1] = at[l] + count[l]; }
        let mut c = Code { t: vec![u16::MAX; 1 << root], syms: vec![0; lens.len() - count[0]], lim: [0; 16], base: [0; 16] };
        for (s, &l) in lens.iter().enumerate() { if l > 0 { c.syms[at[l as usize]] = s as u16; at[l as usize] += 1; } }
        let (mut code, mut k) = (0u32, 0);
        for l in 1..16 {
            code <<= 1; c.base[l] = (k as u32).wrapping_sub(code);
            for _ in 0..count[l] { if l <= root { for i in ((code.reverse_bits() >> (32 - l)) as usize..1 << root).step_by(1 << l) { c.t[i] = c.syms[k] << 4 | l as u16; } } code += 1; k += 1; }
            c.lim[l] = code << (15 - l);
        }
        (code == 1 << 15).then_some(c)   // ni huecos ni códigos de más: así `long` siempre acaba
    }
    fn long(&self, v: u64) -> u16 { let w = (v as u32).reverse_bits() >> 17; let mut l = 10; while w >= self.lim[l] { l += 1; } self.syms[(w >> (15 - l)).wrapping_add(self.base[l]) as usize] << 4 | l as u16 }
    fn read(r: &mut Bits, lens: &mut [u8]) -> Option<Code> {
        lens.fill(0);
        if r.get(1) == 1 {
            let two = r.get(1); let wide = r.get(1) as u32; let a = r.get(1 + 7 * wide); let b = if two == 1 { r.get(8) } else { a };
            for s in [a, b] { if let Some(l) = lens.get_mut(s) { *l = 1; } }
        } else {
            let mut cl = [0; 19]; let k = 4 + r.get(4); for i in [17, 18, 0, 1, 2, 3, 4, 5, 16, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15].into_iter().take(k) { cl[i] = r.get(3) as u8; }
            let c = Code::new(&cl)?; let left = if r.get(1) == 1 { let k = 2 + 2 * r.get(3); 2 + r.get(k as u32) } else { lens.len() }; if left > lens.len() { return None; }
            let (mut i, mut prev) = (0, 8);
            for _ in 0..left {
                if i == lens.len() { break; }
                let (v, n) = match r.sym(&c) { 16 => (prev, 3 + r.get(2)), 17 => (0, 3 + r.get(3)), 18 => (0, 11 + r.get(7)), s => { if s > 0 { prev = s as u8; } (s as u8, 1) } };
                lens.get_mut(i..i + n)?.fill(v); i += n;
            }
        }
        Code::new(lens)
    }
}
/// Una imagen codificada. Solo la principal (`main`) puede traer varios grupos de códigos, así que se anida una vez como mucho.
fn image(r: &mut Bits, w: usize, h: usize, main: bool) -> Option<Vec<u32>> {
    let cb = if r.get(1) == 1 { Some(r.get(4)).filter(|c| (1..12).contains(c))? as u32 } else { 0 }; let mut cache = vec![0u32; if cb > 0 { 1 << cb } else { 0 }];
    let (mut mb, mut meta, mut groups) = (0, vec![], 1);
    if main && r.get(1) == 1 { mb = r.get(3) + 2; meta = image(r, w.div_ceil(1 << mb), h.div_ceil(1 << mb), false)?; for m in &mut meta { *m = *m >> 8 & 0xffff; groups = groups.max(*m as usize + 1); } }
    let (mut codes, mut lens) = (vec![], vec![0; 280 + cache.len()]);
    for _ in 0..groups { if r.over() { return None; } let mut g = |n: usize| Code::read(r, &mut lens[..n]); codes.push([g(280 + cache.len())?, g(256)?, g(256)?, g(256)?, g(40)?]); }
    let n = w * h; let mut px = vec![0u32; n]; let hash = |c: u32| (0x1e35a7bdu32.wrapping_mul(c) >> (32 - cb)) as usize;
    let (mut i, mut g, mut turn) = (0, &codes[0], 0);   // `turn`: dónde toca volver a mirar el grupo
    while i < n {
        if i >= turn {
            if r.over() { return None; } if meta.is_empty() { turn = i + w; }
            else { let (x, y) = (i % w, i / w); g = &codes[meta[(y >> mb) * w.div_ceil(1 << mb) + (x >> mb)] as usize]; turn = i + ((1 << mb) - (x & ((1 << mb) - 1))).min(w - x); }
        }
        let s = r.sym(&g[0]);
        if s < 256 {
            let red = r.sym(&g[1]); let blue = r.sym(&g[2]); let c = (r.sym(&g[3]) << 24 | red << 16 | s << 8 | blue) as u32; px[i] = c; i += 1; if cb > 0 { cache[hash(c)] = c; }
        } else if s < 280 {
            let len = r.ext(s - 256); let d = r.sym(&g[4]); let d = r.ext(d);
            let d = if d > 120 { d - 120 } else { let c = CERCA[d - 1] as usize; ((c >> 4) * w + 8).saturating_sub(c & 15).max(1) };
            if d > i || len > n - i || r.over() { return None; }
            if d >= len { px.copy_within(i - d..i - d + len, i); } else { for k in i..i + len { px[k] = px[k - d]; } }
            if cb > 0 { for &c in &px[i..i + len] { cache[hash(c)] = c; } } i += len;
        } else { px[i] = cache[s - 280]; i += 1; }
    }
    if r.over() { None } else { Some(px) }
}
/// Suma cada canal por separado, módulo 256.
fn add(a: u32, b: u32) -> u32 { (a & 0xff00ff00).wrapping_add(b & 0xff00ff00) & 0xff00ff00 | (a & 0xff00ff) + (b & 0xff00ff) & 0xff00ff }
fn avg(a: u32, b: u32) -> u32 { ((a ^ b) & 0xfefefefe) / 2 + (a & b) }
/// Aplica `f` a los cuatro canales de tres píxeles.
#[inline(always)] fn chan(a: u32, b: u32, c: u32, f: impl Fn(i32, i32, i32) -> i32) -> u32 { let (a, b, c) = (a.to_le_bytes(), b.to_le_bytes(), c.to_le_bytes()); u32::from_le_bytes(std::array::from_fn(|k| f(a[k] as i32, b[k] as i32, c[k] as i32).clamp(0, 255) as u8)) }
/// Deshace el predictor `mode` en los píxeles `i..e` de una fila que no es la primera ni empieza en su primer píxel.
fn predict(px: &mut [u32], i: usize, e: usize, w: usize, mode: u32) {
    let (done, cur) = px.split_at_mut(i); let mut l = done[i - 1]; let up = &done[i - w - 1..e - w + 1];
    macro_rules! go { (|$tl:ident, $t:ident, $tr:ident| $v:expr) => { for (p, u) in cur.iter_mut().zip(up.windows(3)) { let ($tl, $t, $tr) = (u[0], u[1], u[2]); l = add(*p, $v); *p = l; } } }
    match mode {
        1 => go!(|_a, _t, _b| l), 2 => go!(|_a, t, _b| t), 3 => go!(|_a, _t, tr| tr), 4 => go!(|tl, _t, _b| tl), 5 => go!(|_a, t, tr| avg(avg(l, tr), t)), 6 => go!(|tl, _t, _b| avg(l, tl)),
        7 => go!(|_a, t, _b| avg(l, t)), 8 => go!(|tl, t, _b| avg(tl, t)), 9 => go!(|_a, t, tr| avg(t, tr)), 10 => go!(|tl, t, tr| avg(avg(l, tl), avg(t, tr))),
        11 => go!(|tl, t, _b| { let far = |a: u32| { let (a, b) = (a.to_le_bytes(), tl.to_le_bytes()); (0..4).map(|k| a[k].abs_diff(b[k]) as u32).sum::<u32>() }; if far(t) < far(l) { l } else { t } }),
        12 => go!(|tl, t, _b| chan(l, t, tl, |l, t, tl| l + t - tl)), 13 => go!(|tl, t, _b| chan(avg(l, t), tl, 0, |a, tl, _| a + (a - tl) / 2)),
        _ => go!(|_a, _t, _b| 0xff000000) }
}
/// Flujo sin pérdida completo (sin cabecera): transformaciones, imagen y transformaciones deshechas en orden inverso.
fn vp8l(r: &mut Bits, w: usize, h: usize) -> Option<Vec<u32>> {
    let (mut cur, mut todo, mut seen) = (w, vec![], 0);
    while r.get(1) == 1 {
        let t = r.get(2); if seen >> t & 1 == 1 { return None; } seen |= 1 << t;   // cada una, una sola vez
        match t {
            0 | 1 => { let b = r.get(3) + 2; todo.push((t, b, cur, image(r, cur.div_ceil(1 << b), h.div_ceil(1 << b), false)?)); }
            2 => todo.push((t, 0, cur, vec![])),
            _ => { let n = r.get(8) + 1; let mut pal = image(r, n, 1, false)?; for i in 1..n { pal[i] = add(pal[i], pal[i - 1]); } pal.resize(256, 0);
                let b = match n { 0..=2 => 3, 3..=4 => 2, 5..=16 => 1, _ => 0 }; todo.push((t, b, cur, pal)); cur = cur.div_ceil(1 << b); }
        }
    }
    let mut px = image(r, cur, h, true)?;
    for (t, b, w, data) in todo.into_iter().rev() {
        let (side, across) = (1 << b, w.div_ceil(1 << b));
        match t {
            0 => {
                px[0] = add(px[0], 0xff000000); for i in 1..w { px[i] = add(px[i], px[i - 1]); }
                for y in 1..h { let o = y * w; px[o] = add(px[o], px[o - w]); for (k, m) in data[(y >> b) * across..][..across].iter().enumerate() { let (i, e) = ((k * side).max(1), ((k + 1) * side).min(w)); if i < e { predict(&mut px[..o + e], o + i, o + e, w, m >> 8 & 15); } } }
            }
            1 => for (y, row) in px.chunks_mut(w).enumerate() { for (cell, m) in row.chunks_mut(side).zip(&data[(y >> b) * across..]) {
                let d = |t: u32, c: u32| (t as i8 as i32 * c as i8 as i32 >> 5) as u32;
                for p in cell { let g = *p >> 8; let red = (*p >> 16).wrapping_add(d(*m, g)) & 255; *p = *p & 0xff00ff00 | red << 16 | p.wrapping_add(d(m >> 8, g)).wrapping_add(d(m >> 16, red)) & 255; }
            } },
            2 => for p in &mut px { *p = add(*p, (*p >> 8 & 255) * 0x10001); },
            _ if b == 0 => for p in &mut px { *p = data[(*p >> 8 & 255) as usize]; },
            _ => { let bits = 8 >> b; let mut out = Vec::with_capacity(w * h);   // varios píxeles por índice
                for row in px.chunks(across) { out.extend((0..w).map(|x| data[(row[x >> b] >> 8 & 255) as usize >> ((x & (side - 1)) * bits) & ((1 << bits) - 1)])); } px = out; }
        }
    }
    Some(px)
}

// ---------- VP8: con pérdida ----------
/// Descodificador aritmético: `v` guarda `n` bits por debajo de la ventana de 8 que se compara.
struct Bool<'a> { b: &'a [u8], pos: usize, v: u64, n: i32, r: u32 }
impl<'a> Bool<'a> {
    fn new(b: &'a [u8]) -> Self { Bool { b, pos: 0, v: 0, n: -8, r: 255 } }
    fn fill(&mut self) {
        if let Some(s) = self.b.get(self.pos..self.pos + 8) { self.v = self.v << 56 | u64::from_be_bytes(s.try_into().unwrap()) >> 8; self.pos += 7; self.n += 56; }
        else { self.v = self.v << 8 | self.b.get(self.pos).map_or(0, |&x| x) as u64; self.pos += 1; self.n += 8; }
    }
    #[inline(always)] fn bit(&mut self, p: u8) -> bool { if self.n < 0 { self.fill(); } let split = 1 + ((self.r - 1) * p as u32 >> 8); self.take(split, (self.v >> self.n) as u32 >= split) }
    /// Como `bit(128)`. Las dos comparaciones, en 32 bits y esta con signo, solo difieren en flujos imposibles (empezados por 0xFF): así salen igual que en libwebp.
    #[inline(always)] fn sign(&mut self) -> bool { if self.n < 0 { self.fill(); } let split = 1 + (self.r - 1 >> 1); self.take(split, ((self.v >> self.n) as u32).wrapping_sub(split) as i32 >= 0) }
    #[inline(always)] fn take(&mut self, split: u32, one: bool) -> bool {
        if one { self.v -= (split as u64) << self.n; self.r -= split; } else { self.r = split; }
        let s = self.r.leading_zeros() - 24; self.r <<= s; self.n -= s as i32; one
    }
    fn flag(&mut self) -> bool { self.bit(128) }
    fn lit(&mut self, k: u32) -> i32 { (0..k).fold(0, |v, _| v << 1 | self.flag() as i32) }
    /// Valor optativo con signo; 0 si no viene.
    fn opt(&mut self, k: u32) -> i32 { if !self.flag() { return 0; } let v = self.lit(k); if self.flag() { -v } else { v } }
    fn over(&self) -> bool { self.pos > self.b.len() }
}
/// Lee los coeficientes de un bloque ya multiplicados por el cuantizador; devuelve la posición siguiente al último.
fn coefs(d: &mut Bool, p: &[[[u8; 11]; 3]; 17], ctx: usize, first: usize, q: [i32; 2], out: &mut [i16]) -> usize {
    let mut n = first; let mut t = &p[n][ctx];
    while n < 16 {
        if !d.bit(t[0]) { return n; }
        while !d.bit(t[1]) { n += 1; if n == 16 { return 16; } t = &p[n][0]; }
        let (v, c) = if !d.bit(t[2]) { (1, 1) } else { (if !d.bit(t[3]) { if !d.bit(t[4]) { 2 } else { 3 + d.bit(t[5]) as i32 } }
            else if !d.bit(t[6]) { if !d.bit(t[7]) { 5 + d.bit(159) as i32 } else { 7 + 2 * d.bit(165) as i32 + d.bit(145) as i32 } }
            else { let hi = d.bit(t[8]) as usize; let k = 2 * hi + d.bit(t[9 + hi]) as usize;
                let cat: &[u8] = [&[173, 148, 140][..], &[176, 155, 140, 135], &[180, 157, 141, 134, 130], &[254, 254, 243, 230, 196, 177, 153, 140, 133, 130, 129]][k]; cat.iter().fold(0, |v, &p| v << 1 | d.bit(p) as i32) + 3 + (8 << k) }, 2) };
        out[[0, 1, 4, 8, 5, 2, 3, 6, 9, 12, 13, 10, 7, 11, 14, 15][n]] = (if d.sign() { -v } else { v } * q[(n > 0) as usize]) as i16; n += 1; t = &p[n][c];
    }
    16
}
/// Hadamard inversa: reparte las medias de los 16 bloques de luma.
fn wht(c: &[i16; 16], out: &mut [i16]) {
    let mut t = [0i32; 16];
    for i in 0..4 { let v = |k: usize| c[i + k] as i32; let (a, b, e, d) = (v(0) + v(12), v(4) + v(8), v(4) - v(8), v(0) - v(12)); t[i] = a + b; t[4 + i] = e + d; t[8 + i] = a - b; t[12 + i] = d - e; }
    for i in (0..16).step_by(4) { let (a, b, e, d) = (t[i] + t[i + 3], t[i + 1] + t[i + 2], t[i + 1] - t[i + 2], t[i] - t[i + 3]); for (k, v) in [a + b, e + d, a - b, d - e].into_iter().enumerate() { out[(i + k) * 16] = (v + 3 >> 3) as i16; } }
}
/// Coseno inversa de 4x4, sumada a lo predicho. `wrapping`: los coeficientes absurdos de un archivo hostil desbordan.
fn idct(c: &[i16], p: &mut [u8], i: usize, s: usize) {
    let turn = |a: i32, b: i32, c: i32, d: i32| { let (m, k) = (|x: i32| x + (x.wrapping_mul(20091) >> 16), |x: i32| x.wrapping_mul(35468) >> 16); let (e, f, g, h) = (a + c, a - c, k(b) - m(d), m(b) + k(d)); [e + h, f + g, f - g, e - h] };
    let mut t = [0; 16]; for k in 0..4 { let v = turn(c[k] as i32, c[4 + k] as i32, c[8 + k] as i32, c[12 + k] as i32); for j in 0..4 { t[4 * j + k] = v[j]; } }
    for (j, r) in t.chunks_exact(4).enumerate() { let v = turn(r[0], r[1], r[2], r[3]); let o = i + j * s; for (p, v) in p[o..o + 4].iter_mut().zip(v) { *p = (*p as i32 + (v + 4 >> 3)).clamp(0, 255) as u8; } }
}
/// Predicción de un bloque entero de `n`x`n`: 0 media, 1 TrueMotion, 2 vertical, 3 horizontal.
fn block(p: &mut [u8], i: usize, s: usize, n: usize, mode: u8, left: bool, top: bool) {
    match mode {
        0 => {
            let (mut sum, mut k) = (0, n.ilog2()); if top { sum += p[i - s..][..n].iter().map(|&v| v as u32).sum::<u32>(); } if left { sum += (0..n).map(|y| p[i + y * s - 1] as u32).sum::<u32>(); } if left && top { k += 1; }
            let v = if left || top { (sum + (1 << k >> 1) >> k) as u8 } else { 128 }; for y in 0..n { p[i + y * s..][..n].fill(v); }
        }
        2 => for y in 0..n { p.copy_within(i - s..i - s + n, i + y * s); },
        3 => for y in 0..n { let o = i + y * s; let v = p[o - 1]; p[o..o + n].fill(v); },
        _ => { let (up, cur) = p.split_at_mut(i - 1); let up = &up[i - 1 - s..][..n + 1]; for r in cur.chunks_mut(s).take(n) { let d = r[0] as i16 - up[0] as i16; for (o, &a) in r[1..].iter_mut().zip(&up[1..]) { *o = (a as i16 + d).clamp(0, 255) as u8; } } }
    }
}
/// Predicción de un bloque de 4x4. `right`: los cuatro píxeles de arriba a la derecha.
fn block4(p: &mut [u8], i: usize, s: usize, mode: u8, right: [u8; 4]) {
    if mode < 2 { if mode == 1 { return block(p, i, s, 4, 1, true, true); } return block(p, i, s, 4, 0, true, true); }
    let l = |y: usize| p[i + y * s - 1]; let u = &p[i - s - 1..][..5]; let [a, b, c, d] = right;
    let e = [l(3), l(3), l(2), l(1), l(0), u[0], u[1], u[2], u[3], u[4], a, b, c, d, d].map(|v| v as u16);   // borde seguido, de abajo a la izquierda hasta arriba a la derecha
    let mut t = [0; 32]; for k in 1..14 { t[k] = (e[k - 1] + 2 * e[k] + e[k + 1] + 2 >> 2) as u8; } for k in 0..14 { t[16 + k] = (e[k] + e[k + 1] + 1 >> 1) as u8; }
    for (y, r) in DIAG[mode as usize - 2].chunks_exact(4).enumerate() { for (o, &k) in p[i + y * s..][..4].iter_mut().zip(r) { *o = t[k as usize]; } }
}
/// De qué media del borde sale cada píxel en los modos 2 a 9: k = tres píxeles centrados en k, 16 + k = los píxeles k y k + 1.
const DIAG: [[u8; 16]; 8] = [
    [6, 7, 8, 9, 6, 7, 8, 9, 6, 7, 8, 9, 6, 7, 8, 9], [4, 4, 4, 4, 3, 3, 3, 3, 2, 2, 2, 2, 1, 1, 1, 1], [7, 8, 9, 10, 8, 9, 10, 11, 9, 10, 11, 12, 10, 11, 12, 13], [5, 6, 7, 8, 4, 5, 6, 7, 3, 4, 5, 6, 2, 3, 4, 5],
    [21, 22, 23, 24, 5, 6, 7, 8, 4, 21, 22, 23, 3, 5, 6, 7], [22, 23, 24, 25, 7, 8, 9, 10, 23, 24, 25, 11, 8, 9, 10, 12], [20, 5, 6, 7, 19, 4, 20, 5, 18, 3, 19, 4, 17, 2, 18, 3], [19, 3, 18, 2, 18, 2, 17, 1, 17, 1, 16, 16, 16, 16, 16, 16]];
#[derive(Clone, Copy, PartialEq)] enum Edge { Simple, Outer, Inner }
/// Filtra los `N` cortes de un borde. `i`: primer píxel detrás del borde; `d`: paso para cruzarlo; `s`: paso para recorrerlo. Sin saltos por píxel, para que el compilador lo haga de 8 en 8.
fn edge<const N: usize>(p: &mut [u8], i: usize, d: usize, s: usize, kind: Edge, lim: i16, inner: i16, hev: i16) {
    let mut v = [[0i16; N]; 8]; let o = i - 4 * d;
    if s == 1 { for (k, v) in v.iter_mut().enumerate() { for (v, &p) in v.iter_mut().zip(&p[o + k * d..][..N]) { *v = p as i16; } } } else { for j in 0..N { for (v, &p) in v.iter_mut().zip(&p[o + j * s..][..8]) { v[j] = p as i16; } } }
    let c = |x: i16| x.clamp(-128, 127); let px = |x: i16| x.clamp(0, 255);
    for j in 0..N {
        let [p3, p2, p1, p0, q0, q1, q2, q3] = [v[0][j], v[1][j], v[2][j], v[3][j], v[4][j], v[5][j], v[6][j], v[7][j]]; let big = |a: i16, b: i16, t: i16| (a - b).abs() > t;
        let mut on = 2 * (p0 - q0).abs() + (p1 - q1).abs() / 2 <= lim; if kind != Edge::Simple { on &= !(big(p3, p2, inner) | big(p2, p1, inner) | big(p1, p0, inner) | big(q3, q2, inner) | big(q2, q1, inner) | big(q1, q0, inner)); }
        let rough = kind == Edge::Simple || big(p1, p0, hev) | big(q1, q0, hev); let taps = if rough || kind == Edge::Outer { c(p1 - q1) } else { 0 };
        let w = c(taps + 3 * (q0 - p0)); let (a, b) = (c(w + 4) >> 3, c(w + 3) >> 3);
        let (a0, b0, a1, a2) = if rough { (a, b, 0, 0) } else if kind == Edge::Outer { (27 * w + 63 >> 7, 27 * w + 63 >> 7, 18 * w + 63 >> 7, 9 * w + 63 >> 7) } else { (a, b, a + 1 >> 1, 0) };
        let m = if on { -1 } else { 0 }; v[1][j] = px(p2 + (a2 & m)); v[2][j] = px(p1 + (a1 & m)); v[3][j] = px(p0 + (b0 & m)); v[4][j] = px(q0 - (a0 & m)); v[5][j] = px(q1 - (a1 & m)); v[6][j] = px(q2 - (a2 & m));
    }
    if s == 1 { for (k, v) in v.iter().enumerate().take(7).skip(1) { for (&v, p) in v.iter().zip(&mut p[o + k * d..][..N]) { *p = v as u8; } } } else { for j in 0..N { for (v, p) in v.iter().zip(&mut p[o + j * s..][..8]) { *p = v[j] as u8; } } }
}
fn vp8(d: &[u8], w: usize, h: usize) -> Option<Vec<u32>> {
    let tag = u24(d, 0)?; let d = d.get(10..)?; if tag >> 1 & 7 > 3 || tag & 16 == 0 || tag >> 5 > d.len() { return None; }   // versión, visible y tamaño de la primera partición
    let (first, rest) = d.split_at(tag >> 5); let (mw, mh) = (w.div_ceil(16), h.div_ceil(16)); if first.len() * 8 < 3 * mw * mh { return None; }   // los modos de un macrobloque ocupan más de 3 bits
    let mut b = Bool::new(first); b.lit(2);
    let seg = b.flag(); let (mut map, mut fixed, mut sq, mut sf, mut sp) = (false, true, [0; 4], [0; 4], [255; 3]);
    if seg { map = b.flag(); if b.flag() { fixed = b.flag(); sq = sq.map(|_| b.opt(7)); sf = sf.map(|_| b.opt(6)); } if map { sp = sp.map(|_| if b.flag() { b.lit(8) as u8 } else { 255 }); } }
    let (simple, level, sharp) = (b.flag(), b.lit(6), b.lit(3)); let adjust = if b.flag() && b.flag() { [0; 8].map(|_| b.opt(6)) } else { [0; 8] };
    let last = (1usize << b.lit(2)) - 1; let mut data = rest.get(3 * last..)?;
    let mut parts: Vec<Bool> = (0..last).map(|k| { let n = u24(rest, 3 * k).unwrap_or(0).min(data.len()); let (a, z) = data.split_at(n); data = z; Bool::new(a) }).collect(); parts.push(Bool::new(data));
    let base = b.lit(7); let dq = [0; 5].map(|_| b.opt(4)); b.flag();
    // Por segmento: cuantizadores (y1, y2, croma; continua y resto) y fuerza del filtro sin y con bloques de 4x4 (límite, límite interior, umbral)
    let quant: [[[i32; 2]; 3]; 4] = std::array::from_fn(|s| { let q = if !seg { base } else if fixed { sq[s] } else { base + sq[s] }; let dc = |x: i32| DC[(q + x).clamp(0, 127) as usize] as i32; let ac = |x: i32| AC[(q + x).clamp(0, 127) as usize] as i32;
        [[dc(dq[0]), ac(0)], [dc(dq[1]) * 2, (ac(dq[2]) * 155 / 100).max(8)], [dc(dq[3]).min(132), ac(dq[4])]] });
    let power: [[i16; 3]; 8] = std::array::from_fn(|k| { let l = if !seg { level } else if fixed { sf[k / 2] } else { level + sf[k / 2] }; let l = (l + adjust[0] + if k & 1 == 1 { adjust[4] } else { 0 }).clamp(0, 63) as i16; if l == 0 || level == 0 { return [0; 3]; }
        let s = sharp as i16; let i = if s > 0 { (l >> if s > 4 { 2 } else { 1 }).min(9 - s) } else { l }.max(1); [2 * l + i, i, if l >= 40 { 2 } else if l >= 15 { 1 } else { 0 }] });
    let mut probs = [[[[0; 11]; 3]; 17]; 4]; let mut tab = [[[[0; 11]; 3]; 8]; 4];
    for (i, (&u, &c)) in ACTUALIZA.iter().zip(&COEF).enumerate() { tab[i / 264][i / 33 % 8][i / 11 % 3][i % 11] = if b.bit(u) { b.lit(8) as u8 } else { c }; }
    for (p, t) in probs.iter_mut().zip(&tab) { for (n, k) in [0, 1, 2, 3, 6, 4, 5, 6, 6, 6, 6, 6, 6, 6, 6, 7, 0].into_iter().enumerate() { p[n] = t[k]; } }
    let skips = b.flag().then(|| b.lit(8) as u8);
    // Planos con un borde arriba (127) y otro a la izquierda (129); a la derecha de la luma, cuatro píxeles más para los bloques de 4x4
    let (ys, cs) = (16 * mw + 5, 8 * mw + 1); let plane = |s: usize, h: usize| { let mut p = vec![0u8; s * (h + 1)]; p[..s].fill(127); for r in p[s..].chunks_mut(s) { r[0] = 129; } p };
    let (mut yp, mut uv) = (plane(ys, 16 * mh), [plane(cs, 8 * mh), plane(cs, 8 * mh)]);
    let (mut above, mut modes, mut filt) = (vec![[0u8; 9]; mw], vec![0u8; 4 * mw], vec![(0u8, false); mw * mh]);   // `above` y `left`: qué bloques vecinos tenían coeficientes (4 de Y, 2 de U, 2 de V y el de medias)
    for my in 0..mh {
        let t = &mut parts[my & last]; let (mut left, mut lmode) = ([0u8; 9], [0u8; 4]);
        for mx in 0..mw {
            let s = if !map { 0 } else if b.bit(sp[0]) { 2 + b.bit(sp[2]) as usize } else { b.bit(sp[1]) as usize }; let skip = skips.is_some_and(|p| b.bit(p));
            let small = !b.bit(145); let mut mode = [0u8; 16]; let up = &mut above[mx];
            if small { for (j, m) in mode.iter_mut().enumerate() {
                let (a, l) = (&mut modes[4 * mx + (j & 3)], &mut lmode[j >> 2]); let p = &MODOS4[(*a as usize * 10 + *l as usize) * 9..][..9];
                *m = if !b.bit(p[0]) { 0 } else if !b.bit(p[1]) { 1 } else if !b.bit(p[2]) { 2 } else if !b.bit(p[3]) { if !b.bit(p[4]) { 3 } else { 5 + b.bit(p[5]) as u8 } } else if !b.bit(p[6]) { 4 } else if !b.bit(p[7]) { 7 } else { 8 + b.bit(p[8]) as u8 }; *a = *m; *l = *m;
            } } else { let m = if b.bit(156) { if b.flag() { 1 } else { 3 } } else if b.bit(163) { 2 } else { 0 }; mode[0] = m; modes[4 * mx..][..4].fill(m); lmode = [m; 4]; }
            let cmode = if !b.bit(142) { 0 } else if !b.bit(114) { 2 } else if b.bit(183) { 1 } else { 3 };
            // Coeficientes; `kind`: 0 bloque vacío, 1 solo la media, 2 completo
            let (mut c, mut kind) = ([0i16; 384], [0u8; 24]);
            if skip { left[..8].fill(0); up[..8].fill(0); if !small { left[8] = 0; up[8] = 0; } } else {
                let q = &quant[s]; if !small { let mut dc = [0; 16]; let n = coefs(t, &probs[1], (left[8] + up[8]) as usize, 0, q[1], &mut dc); left[8] = (n > 0) as u8; up[8] = left[8]; if n > 0 { wht(&dc, &mut c); } }
                for (j, c) in c.chunks_exact_mut(16).enumerate() {
                    let (a, l, ty, q, from) = if j < 16 { (j & 3, j >> 2, if small { 3 } else { 0 }, q[0], !small as usize) } else { let o = 4 + (j >> 1 & 2); (o + (j & 1), o + (j >> 1 & 1), 2, q[2], 0) };
                    let n = coefs(t, &probs[ty], (up[a] + left[l]) as usize, from, q, c); up[a] = (n > from) as u8; left[l] = up[a]; kind[j] = if n > 1 { 2 } else { (c[0] != 0) as u8 };
                }
            }
            if b.over() || t.over() { return None; }
            filt[my * mw + mx] = ((2 * s + small as usize) as u8, small || kind != [0; 24]);
            let resid = |p: &mut [u8], i: usize, st: usize, j: usize| { let c = &c[16 * j..][..16]; match kind[j] { 0 => {} 1 => { let v = c[0] as i32 + 4 >> 3; for y in 0..4 { for p in &mut p[i + y * st..][..4] { *p = (*p as i32 + v).clamp(0, 255) as u8; } } } _ => idct(c, p, i, st) } };
            let i = (16 * my + 1) * ys + 16 * mx + 1;
            if !small { block(&mut yp, i, ys, 16, mode[0], mx > 0, my > 0); } else if my > 0 && mx + 1 == mw { let v = yp[i - ys + 15]; yp[i - ys + 16..][..4].fill(v); }
            let corner: [u8; 4] = yp[i - ys + 16..][..4].try_into().unwrap();
            for j in 0..16 { let o = i + (j >> 2) * 4 * ys + (j & 3) * 4; if small { let r = if j & 3 == 3 { corner } else { yp[o - ys + 4..][..4].try_into().unwrap() }; block4(&mut yp, o, ys, mode[j], r); } resid(&mut yp, o, ys, j); }
            let i = (8 * my + 1) * cs + 8 * mx + 1;
            for (k, p) in uv.iter_mut().enumerate() { block(p, i, cs, 8, cmode, mx > 0, my > 0); for j in 0..4 { resid(p, i + (j >> 1) * 4 * cs + (j & 1) * 4, cs, 16 + 4 * k + j); } }
        }
        // El filtro va una fila por detrás: la predicción de la fila siguiente usa los píxeles sin filtrar
        for my in if level == 0 { 0..0 } else if my + 1 == mh { my.saturating_sub(1)..mh } else { my.saturating_sub(1)..my } { for mx in 0..mw {
            let (k, inner) = filt[my * mw + mx]; let [lim, int, hev] = power[k as usize]; if lim == 0 { continue; }
            let i = (16 * my + 1) * ys + 16 * mx + 1; let (o, n) = if simple { (Edge::Simple, Edge::Simple) } else { (Edge::Outer, Edge::Inner) }; let ci = (8 * my + 1) * cs + 8 * mx + 1; let [u, v] = &mut uv;
            for (at, d, s, cd, c_s) in [(mx, 1, ys, 1, cs), (my, ys, 1, cs, 1)] {
                if at > 0 { edge::<16>(&mut yp, i, d, s, o, lim + 4, int, hev); if !simple { edge::<8>(u, ci, cd, c_s, o, lim + 4, int, hev); edge::<8>(v, ci, cd, c_s, o, lim + 4, int, hev); } }
                if inner { for e in 1..4 { edge::<16>(&mut yp, i + 4 * e * d, d, s, n, lim, int, hev); } if !simple { edge::<8>(u, ci + 4 * cd, cd, c_s, n, lim, int, hev); edge::<8>(v, ci + 4 * cd, cd, c_s, n, lim, int, hev); } }
            }
        } }
    }
    Some(rgb(&yp, ys, &uv, cs, w, h))
}
/// A RGB, con el croma ampliado al doble mezclando los cuatro vecinos en proporción 9:3:3:1.
fn rgb(yp: &[u8], ys: usize, uv: &[Vec<u8>; 2], cs: usize, w: usize, h: usize) -> Vec<u32> {
    let (cw, ch) = (w.div_ceil(2), h.div_ceil(2)); let mut out = vec![0; w * h]; let mut mix = vec![0u16; cw + 2]; let mut wide = [vec![0u8; 2 * cw], vec![0u8; 2 * cw]];
    for (y, out) in out.chunks_exact_mut(w).enumerate() {
        let near = y / 2; let far = if y & 1 == 1 { (near + 1).min(ch - 1) } else { near.saturating_sub(1) };
        for (p, wide) in uv.iter().zip(&mut wide) {
            let row = |y: usize| &p[(y + 1) * cs + 1..][..cw]; for ((m, &a), &b) in mix[1..].iter_mut().zip(row(near)).zip(row(far)) { *m = 3 * a as u16 + b as u16; } mix[0] = mix[1]; mix[cw + 1] = mix[cw];
            for (o, m) in wide.chunks_exact_mut(2).zip(mix.windows(3)) { o[0] = (3 * m[1] + m[0] + 8 >> 4) as u8; o[1] = (3 * m[1] + m[2] + 8 >> 4) as u8; }
        }
        for (((o, &y), &u), &v) in out.iter_mut().zip(&yp[(y + 1) * ys + 1..]).zip(&wide[0]).zip(&wide[1]) {
            let mul = |x: u8, k: u32| (x as u32 * k >> 8) as i32; let c = |v: i32| (v >> 6).clamp(0, 255) as u32; let y = mul(y, 19077);
            *o = 0xff000000 | c(y + mul(v, 26149) - 14234) << 16 | c(y - mul(u, 6419) - mul(v, 13320) + 8708) << 8 | c(y + mul(u, 33050) - 17685);
        }
    }
    out
}

// ---------- tablas de los RFC 6386 y 9649 ----------
const DC: [u8; 128] = [
    4,5,6,7,8,9,10,10,11,12,13,14,15,16,17,17,18,19,20,20,21,21,22,22,23,23,24,25,25,26,27,28,29,30,31,32,33,34,35,36,37,37,38,39,40,41,42,43,44,45,
    46,46,47,48,49,50,51,52,53,54,55,56,57,58,59,60,61,62,63,64,65,66,67,68,69,70,71,72,73,74,75,76,76,77,78,79,80,81,82,83,84,85,86,87,88,89,91,93,
    95,96,98,100,101,102,104,106,108,110,112,114,116,118,122,124,126,128,130,132,134,136,138,140,143,145,148,151,154,157,
];
const AC: [u16; 128] = [
    4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,21,22,23,24,25,26,27,28,29,30,31,32,33,34,35,36,37,38,39,40,41,42,43,44,45,46,47,48,49,50,51,52,53,
    54,55,56,57,58,60,62,64,66,68,70,72,74,76,78,80,82,84,86,88,90,92,94,96,98,100,102,104,106,108,110,112,114,116,119,122,125,128,131,134,137,140,
    143,146,149,152,155,158,161,164,167,170,173,177,181,185,189,193,197,201,205,209,213,217,221,225,229,234,239,245,249,254,259,264,269,274,279,284,
];
const MODOS4: [u8; 900] = [
    231,120,48,89,115,113,120,152,112,152,179,64,126,170,118,46,70,95,175,69,143,80,85,82,72,155,103,56,58,10,171,218,189,17,13,152,144,71,10,38,171,
    213,144,34,26,114,26,17,163,44,195,21,10,173,121,24,80,195,26,62,44,64,85,170,46,55,19,136,160,33,206,71,63,20,8,114,114,208,12,9,226,81,40,11,96,
    182,84,29,16,36,134,183,89,137,98,101,106,165,148,72,187,100,130,157,111,32,75,80,66,102,167,99,74,62,40,234,128,41,53,9,178,241,141,26,8,107,104,
    79,12,27,217,255,87,17,7,74,43,26,146,73,166,49,23,157,65,38,105,160,51,52,31,115,128,87,68,71,44,114,51,15,186,23,47,41,14,110,182,183,21,17,194,
    66,45,25,102,197,189,23,18,22,88,88,147,150,42,46,45,196,205,43,97,183,117,85,38,35,179,61,39,53,200,87,26,21,43,232,171,56,34,51,104,114,102,29,
    93,77,107,54,32,26,51,1,81,43,31,39,28,85,171,58,165,90,98,64,34,22,116,206,23,34,43,166,73,68,25,106,22,64,171,36,225,114,34,19,21,102,132,188,
    16,76,124,62,18,78,95,85,57,50,48,51,193,101,35,159,215,111,89,46,111,60,148,31,172,219,228,21,18,111,112,113,77,85,179,255,38,120,114,40,42,1,
    196,245,209,10,25,109,100,80,8,43,154,1,51,26,71,88,43,29,140,166,213,37,43,154,61,63,30,155,67,45,68,1,209,142,78,78,16,255,128,34,197,171,41,40,
    5,102,211,183,4,1,221,51,50,17,168,209,192,23,25,82,125,98,42,88,104,85,117,175,82,95,84,53,89,128,100,113,101,45,75,79,123,47,51,128,81,171,1,57,
    17,5,71,102,57,53,41,49,115,21,2,10,102,255,166,23,6,38,33,13,121,57,73,26,1,85,41,10,67,138,77,110,90,47,114,101,29,16,10,85,128,101,196,26,57,
    18,10,102,102,213,34,20,43,117,20,15,36,163,128,68,1,26,138,31,36,171,27,166,38,44,229,67,87,58,169,82,115,26,59,179,63,59,90,180,59,166,93,73,
    154,40,40,21,116,143,209,34,39,175,57,46,22,24,128,1,54,17,37,47,15,16,183,34,223,49,45,183,46,17,33,183,6,98,15,32,183,65,32,73,115,28,128,23,
    128,205,40,3,9,115,51,192,18,6,223,87,37,9,115,59,77,64,21,47,104,55,44,218,9,54,53,130,226,64,90,70,205,40,41,23,26,57,54,57,112,184,5,41,38,166,
    213,30,34,26,133,152,116,10,32,134,75,32,12,51,192,255,160,43,51,39,19,53,221,26,114,32,73,255,31,9,65,234,2,15,1,118,73,88,31,35,67,102,85,55,
    186,85,56,21,23,111,59,205,45,37,192,55,38,70,124,73,102,1,34,98,102,61,71,37,34,53,31,243,192,69,60,71,38,73,119,28,222,37,68,45,128,34,1,47,11,
    245,171,62,17,19,70,146,85,55,62,70,75,15,9,9,64,255,184,119,16,37,43,37,154,100,163,85,160,1,63,9,92,136,28,64,32,201,85,86,6,28,5,64,255,25,248,
    1,56,8,17,132,137,255,55,116,128,58,15,20,82,135,57,26,121,40,164,50,31,137,154,133,25,35,218,51,103,44,131,131,123,31,6,158,86,40,64,135,148,224,
    45,183,128,22,26,17,131,240,154,14,1,209,83,12,13,54,192,255,68,47,28,45,16,21,91,64,222,7,1,197,56,21,39,155,60,138,23,102,213,85,26,85,85,128,
    128,32,146,171,18,11,7,63,144,171,4,4,246,35,27,10,146,174,171,12,26,128,190,80,35,99,180,80,126,54,45,85,126,47,87,176,51,41,20,32,101,75,128,
    139,118,146,116,128,85,56,41,15,176,236,85,37,9,62,146,36,19,30,171,255,97,27,20,71,30,17,119,118,255,17,18,138,101,38,60,138,55,70,43,26,142,138,
    45,61,62,219,1,81,188,64,32,41,20,117,151,142,20,21,163,112,19,12,61,195,128,48,4,24,
];
const ACTUALIZA: [u8; 1056] = [
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,176,246,255,
    255,255,255,255,255,255,255,255,223,241,252,255,255,255,255,255,255,255,255,249,253,253,255,255,255,255,255,255,255,255,255,244,252,255,255,255,
    255,255,255,255,255,234,254,254,255,255,255,255,255,255,255,255,253,255,255,255,255,255,255,255,255,255,255,255,246,254,255,255,255,255,255,255,
    255,255,239,253,254,255,255,255,255,255,255,255,255,254,255,254,255,255,255,255,255,255,255,255,255,248,254,255,255,255,255,255,255,255,255,251,
    255,254,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,253,254,255,255,255,255,255,255,255,255,251,254,254,255,
    255,255,255,255,255,255,255,254,255,254,255,255,255,255,255,255,255,255,255,254,253,255,254,255,255,255,255,255,255,250,255,254,255,254,255,255,
    255,255,255,255,254,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,217,255,255,255,255,255,255,255,255,255,255,225,252,241,253,255,255,254,255,255,255,255,234,250,
    241,250,253,255,253,254,255,255,255,255,254,255,255,255,255,255,255,255,255,255,223,254,254,255,255,255,255,255,255,255,255,238,253,254,254,255,
    255,255,255,255,255,255,255,248,254,255,255,255,255,255,255,255,255,249,254,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,253,255,255,255,255,255,255,255,255,255,247,254,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,253,254,255,255,255,255,255,255,255,255,252,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,254,254,
    255,255,255,255,255,255,255,255,253,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,254,253,255,255,255,
    255,255,255,255,255,250,255,255,255,255,255,255,255,255,255,255,254,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,186,251,250,255,255,255,255,255,255,255,255,234,
    251,244,254,255,255,255,255,255,255,255,251,251,243,253,254,255,254,255,255,255,255,255,253,254,255,255,255,255,255,255,255,255,236,253,254,255,
    255,255,255,255,255,255,255,251,253,253,254,254,255,255,255,255,255,255,255,254,254,255,255,255,255,255,255,255,255,254,254,254,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,254,255,255,255,255,255,255,255,255,255,254,254,255,255,255,255,255,255,255,255,
    255,254,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,254,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,
    248,255,255,255,255,255,255,255,255,255,255,250,254,252,254,255,255,255,255,255,255,255,248,254,249,253,255,255,255,255,255,255,255,255,253,253,
    255,255,255,255,255,255,255,255,246,253,253,255,255,255,255,255,255,255,255,252,254,251,254,254,255,255,255,255,255,255,255,254,252,255,255,255,
    255,255,255,255,255,248,254,253,255,255,255,255,255,255,255,255,253,255,254,254,255,255,255,255,255,255,255,255,251,254,255,255,255,255,255,255,
    255,255,245,251,254,255,255,255,255,255,255,255,255,253,253,254,255,255,255,255,255,255,255,255,255,251,253,255,255,255,255,255,255,255,255,252,
    253,254,255,255,255,255,255,255,255,255,255,254,255,255,255,255,255,255,255,255,255,255,252,255,255,255,255,255,255,255,255,255,249,255,254,255,
    255,255,255,255,255,255,255,255,255,254,255,255,255,255,255,255,255,255,255,255,253,255,255,255,255,255,255,255,255,250,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,255,254,255,255,255,255,255,255,255,255,255,
    255,255,255,255,255,255,255,255,255,255,255,255,
];
const COEF: [u8; 1056] = [
    128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,253,136,254,
    255,228,219,128,128,128,128,128,189,129,242,255,227,213,255,219,128,128,128,106,126,227,252,214,209,255,255,128,128,128,1,98,248,255,236,226,255,
    255,128,128,128,181,133,238,254,221,234,255,154,128,128,128,78,134,202,247,198,180,255,219,128,128,128,1,185,249,255,243,255,128,128,128,128,128,
    184,150,247,255,236,224,128,128,128,128,128,77,110,216,255,236,230,128,128,128,128,128,1,101,251,255,241,255,128,128,128,128,128,170,139,241,252,
    236,209,255,255,128,128,128,37,116,196,243,228,255,255,255,128,128,128,1,204,254,255,245,255,128,128,128,128,128,207,160,250,255,238,128,128,128,
    128,128,128,102,103,231,255,211,171,128,128,128,128,128,1,152,252,255,240,255,128,128,128,128,128,177,135,243,255,234,225,128,128,128,128,128,80,
    129,211,255,194,224,128,128,128,128,128,1,1,255,128,128,128,128,128,128,128,128,246,1,255,128,128,128,128,128,128,128,128,255,128,128,128,128,128,
    128,128,128,128,128,198,35,237,223,193,187,162,160,145,155,62,131,45,198,221,172,176,220,157,252,221,1,68,47,146,208,149,167,221,162,255,223,128,
    1,149,241,255,221,224,255,255,128,128,128,184,141,234,253,222,220,255,199,128,128,128,81,99,181,242,176,190,249,202,255,255,128,1,129,232,253,214,
    197,242,196,255,255,128,99,121,210,250,201,198,255,202,128,128,128,23,91,163,242,170,187,247,210,255,255,128,1,200,246,255,234,255,128,128,128,
    128,128,109,178,241,255,231,245,255,255,128,128,128,44,130,201,253,205,192,255,255,128,128,128,1,132,239,251,219,209,255,165,128,128,128,94,136,
    225,251,218,190,255,255,128,128,128,22,100,174,245,186,161,255,199,128,128,128,1,182,249,255,232,235,128,128,128,128,128,124,143,241,255,227,234,
    128,128,128,128,128,35,77,181,251,193,211,255,205,128,128,128,1,157,247,255,236,231,255,255,128,128,128,121,141,235,255,225,227,255,255,128,128,
    128,45,99,188,251,195,217,255,224,128,128,128,1,1,251,255,213,255,128,128,128,128,128,203,1,248,255,255,128,128,128,128,128,128,137,1,177,255,224,
    255,128,128,128,128,128,253,9,248,251,207,208,255,192,128,128,128,175,13,224,243,193,185,249,198,255,255,128,73,17,171,221,161,179,236,167,255,
    234,128,1,95,247,253,212,183,255,255,128,128,128,239,90,244,250,211,209,255,255,128,128,128,155,77,195,248,188,195,255,255,128,128,128,1,24,239,
    251,218,219,255,205,128,128,128,201,51,219,255,196,186,128,128,128,128,128,69,46,190,239,201,218,255,228,128,128,128,1,191,251,255,255,128,128,
    128,128,128,128,223,165,249,255,213,255,128,128,128,128,128,141,124,248,255,255,128,128,128,128,128,128,1,16,248,255,255,128,128,128,128,128,128,
    190,36,230,255,236,255,128,128,128,128,128,149,1,255,128,128,128,128,128,128,128,128,1,226,255,128,128,128,128,128,128,128,128,247,192,255,128,
    128,128,128,128,128,128,128,240,128,255,128,128,128,128,128,128,128,128,1,134,252,255,255,128,128,128,128,128,128,213,62,250,255,255,128,128,128,
    128,128,128,55,93,255,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,128,
    128,128,128,128,128,128,128,128,128,128,202,24,213,235,186,191,220,160,240,175,255,126,38,182,232,169,184,228,174,255,187,128,61,46,138,219,151,
    178,240,170,255,216,128,1,112,230,250,199,191,247,159,255,255,128,166,109,228,252,211,215,255,174,128,128,128,39,77,162,232,172,180,245,178,255,
    255,128,1,52,220,246,198,199,249,220,255,255,128,124,74,191,243,183,193,250,221,255,255,128,24,71,130,219,154,170,243,182,255,255,128,1,182,225,
    249,219,240,255,224,128,128,128,149,150,226,252,216,205,255,171,128,128,128,28,108,170,242,183,194,254,223,255,255,128,1,81,230,252,204,203,255,
    192,128,128,128,123,102,209,247,188,196,255,233,128,128,128,20,95,153,243,164,173,255,203,128,128,128,1,222,248,255,216,213,128,128,128,128,128,
    168,175,246,252,235,205,255,255,128,128,128,47,116,215,255,211,212,255,255,128,128,128,1,121,236,253,212,214,255,255,128,128,128,141,84,213,252,
    201,202,255,219,128,128,128,42,80,160,240,162,185,255,205,128,128,128,1,1,255,128,128,128,128,128,128,128,128,244,1,255,128,128,128,128,128,128,
    128,128,238,1,255,128,128,128,128,128,128,128,128,
];
const CERCA: [u8; 120] = [
    24,7,23,25,40,6,39,41,22,26,38,42,56,5,55,57,21,27,54,58,37,43,72,4,71,73,20,28,53,59,70,74,36,44,88,69,75,52,60,3,87,89,19,29,86,90,35,45,68,76,
    85,91,51,61,104,2,103,105,18,30,102,106,34,46,84,92,67,77,101,107,50,62,120,1,119,121,83,93,17,31,100,108,66,78,118,122,33,47,117,123,49,63,99,
    109,82,94,0,116,124,65,79,16,32,98,110,48,115,125,81,95,64,114,126,97,111,80,113,127,96,112,
];

#[cfg(test)]
mod tests {
    // 4x3 hechas con Pillow (libwebp 1.6): con pérdida, sin pérdida, con pérdida y alfa, y animada con alfa; detrás, los píxeles que saca Pillow
    const CASOS: [(&[u8], [u32; 12]); 4] = [
        (b"RIFFL\x00\x00\x00WEBPVP8 \x40\x00\x00\x00\xd0\x01\x00\x9d\x01\x2a\x04\x00\x03\x00\x02\x80B\x25\x98\x02t\x01\x0e\xfe\x03\x8e\x00\x00\xe2\x7e\xd586\xcb\x7e\x1e\xaekq\xb9\x3a\xda\x1d\x04\x5f\xe7\xc9\xff\xc4\x07\xcf\xfa\x9e4\x7e3\xfc\x1cn\xb7l\xaf\xbe\x7fs\x00\x00\x00",
         [0xff162706, 0xff402e22, 0xff8a334e, 0xffb43b68, 0xff386a37, 0xff627352, 0xffac767d, 0xffd77e9a, 0xff4bc066, 0xff73c882, 0xffbdccab, 0xffe9d4c8]),
        (b"RIFFD\x00\x00\x00WEBPVP8L8\x00\x00\x00\x2f\x03\x80\x00\x00\x5f \x10Hq\x24\x83M\x90ms\x883\x15zt\x02\x81d\x9c\xfci\xc6\x99\xff\xe8\x05\x80\x87\xa6i\x0f\x00\x00A\x00\x89B\x2c9\xcc\xb2\xd2\x2c\x93F\xf4\x3f\xb0\xd9\x01",
         [0xff141e00, 0xff5a1e28, 0xffa01e50, 0xffe61e78, 0xff147828, 0xff5a7850, 0xffa07878, 0xffe678a0, 0xff14d250, 0xff5ad278, 0xffa0d2a0, 0xffe6d2c8]),
        (b"RIFFv\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x10\x00\x00\x00\x03\x00\x00\x02\x00\x00ALPH\x0d\x00\x00\x00\x00\xff\x80\x00\xff\x01\xc8M\xff\xff\xff\x1e\x00\x00VP8 B\x00\x00\x00\xd0\x01\x00\x9d\x01\x2a\x04\x00\x03\x00\x02\x80B\x25\xb0\x02t\x01\x0e\xf7g\xfc\x00\x00\xf6\xa8\x3b\xa92\xbe\xb0\xd58\xb14cc\x27\x9an\x9e2Rr\xe3\x9e\xff\xa4\x07\xb9\x9c\x2d\x5c\xf3\xef\xe8rb\xa3\xf6x\x8a\xfbMP\x00",
         [0xff2c270d, 0x8022120e, 0x00000000, 0xffb03b69, 0x01000000, 0xc8596149, 0x4d302224, 0xffcc8299, 0xff3ab75b, 0xff76d78b, 0x1e141814, 0x00000000]),
        (b"RIFF\x04\x01\x00\x00WEBPVP8X\x0a\x00\x00\x00\x12\x00\x00\x00\x03\x00\x00\x02\x00\x00ANIM\x06\x00\x00\x00\x00\x00\x00\x00\x00\x00ANMFh\x00\x00\x00\x00\x00\x00\x00\x00\x00\x03\x00\x00\x02\x00\x002\x00\x00\x02VP8LP\x00\x00\x00\x2f\x03\x80\x00\x10W\x40\x10\x402\xe0\x04\x91L\x14\xc1\xb0\x04\x81 A\xcc4\xddD\xd3\x11\x04\x90\x84\x13\xce8c\x8d3\x8eBF\x92\xd8\xdc\x3e\xc83\xf4\xa2\xf0\x11\xb0\x28\xac\xaa\x9b\x5f\xc1\xf7\xbb\x0b\xa9t\x00\x01\x99\xb4\x0dT\x5c\xff\xa9\xda\x3b\x0f3\x1d\xd1\xffpy\x01ANMFh\x00\x00\x00\x00\x00\x00\x00\x00\x00\x03\x00\x00\x02\x00\x002\x00\x00\x02VP8LO\x00\x00\x00\x2f\x03\x80\x00\x10\x3f\x40\x90m3\xce\x09\xddd\x04\x87\x25\x08 \x89\x28\x8c\xe9\xd6Xb\x3a\x02\x01\x0as\xcc2\xa3W\xcc1G\x21\x1bIpr\x17d\x19\xee\xbfS\xb8\x00a\xeb\x89\xbf\xaf\xe2fQ\x86\x0f\x80\xa26R\xe0\xe4\x5e\x80\x02\xfe\x88\x23\xa2\xffq\xb3\xc6\x03\x00",
         [0xff141e00, 0x802d0f14, 0x00000000, 0xffe61e78, 0x01000000, 0xc8475e3f, 0x4d302424, 0xffe678a0, 0xff14d250, 0xff5ad278, 0x1e131913, 0x00000000]),
    ];
    #[test] fn webp() {
        for (b, px) in CASOS {
            assert_eq!(super::size(b), Some((4, 3))); assert_eq!(super::decode(b), Some((4, 3, px.to_vec())));
            assert_eq!(super::decode(&b[..b.len() / 2]), None);
            for i in 0..b.len() { super::decode(&b[..i]); for v in [1, 0x7f, 0xff] { let mut r = b.to_vec(); r[i] ^= v; super::decode(&r); } }   // rotas: nunca pánico
        }
    }
}
