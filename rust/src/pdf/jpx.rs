//! Fotos JPEG 2000, que casi solo se ven ya en los PDF escaneados. Se sacan ya encogidas si no hace falta más detalle.
use crate::ttf::{b2, b4};

// ---------- el descompresor aritmético, que también usa JBIG2 ----------
/// Lo probable que es cada estado, a cuál se pasa si acierta y si falla, y si al fallar cambia de bando.
const QE: [(u16, u8, u8, u8); 47] = [(0x5601, 1, 1, 1), (0x3401, 2, 6, 0), (0x1801, 3, 9, 0), (0x0AC1, 4, 12, 0), (0x0521, 5, 29, 0), (0x0221, 38, 33, 0), (0x5601, 7, 6, 1), (0x5401, 8, 14, 0), (0x4801, 9, 14, 0), (0x3801, 10, 14, 0), (0x3001, 11, 17, 0), (0x2401, 12, 18, 0), (0x1C01, 13, 20, 0), (0x1601, 29, 21, 0), (0x5601, 15, 14, 1), (0x5401, 16, 14, 0), (0x5101, 17, 15, 0), (0x4801, 18, 16, 0), (0x3801, 19, 17, 0), (0x3401, 20, 18, 0), (0x3001, 21, 19, 0), (0x2801, 22, 19, 0), (0x2401, 23, 20, 0),
    (0x2201, 24, 21, 0), (0x1C01, 25, 22, 0), (0x1801, 26, 23, 0), (0x1601, 27, 24, 0), (0x1401, 28, 25, 0), (0x1201, 29, 26, 0), (0x1101, 30, 27, 0), (0x0AC1, 31, 28, 0), (0x09C1, 32, 29, 0), (0x08A1, 33, 30, 0), (0x0521, 34, 31, 0), (0x0441, 35, 32, 0), (0x02A1, 36, 33, 0), (0x0221, 37, 34, 0), (0x0141, 38, 35, 0), (0x0111, 39, 36, 0), (0x0085, 40, 37, 0), (0x0049, 41, 38, 0), (0x0025, 42, 39, 0), (0x0015, 43, 40, 0), (0x0009, 44, 41, 0), (0x0005, 45, 42, 0), (0x0001, 45, 43, 0), (0x5601, 46, 46, 0)];
pub struct Mq<'a> { b: &'a [u8], i: usize, c: u32, a: u32, n: u32, /** cuántas veces ha pedido más sin que quede */ past: u32 }
impl<'a> Mq<'a> {
    pub fn new(b: &'a [u8]) -> Mq<'a> { let mut m = Mq { b, i: 0, c: (b.first().copied().unwrap_or(0xFF) as u32) << 16, a: 0x8000, n: 0, past: 0 }; m.more(); m.c <<= 7; m.n -= 7; m }
    fn more(&mut self) { let g = |i: usize| self.b.get(i).copied().unwrap_or(0xFF) as u32; if g(self.i) == 0xFF { let v = g(self.i + 1); if v > 0x8F { self.c = self.c.wrapping_add(0xFF00); self.n = 8; self.past += 1; } else { self.i += 1; self.c = self.c.wrapping_add(v << 9); self.n = 7; } } else { self.i += 1; self.c = self.c.wrapping_add(g(self.i) << 8); self.n = 8; } }
    /// Un bit. `cx`: el estado, por dos, y el valor que se espera.
    #[inline] pub fn bit(&mut self, cx: &mut u8) -> u8 {
        let (q, up, down, flip) = QE[(*cx >> 1) as usize]; let q = q as u32; let was = *cx & 1; self.a -= q;
        let hit = if self.c >> 16 < q { let hit = self.a < q; self.a = q; hit } else { self.c -= q << 16; if self.a & 0x8000 != 0 { return was; } self.a >= q };
        let d = if hit { *cx = up << 1 | was; was } else { *cx = down << 1 | (was ^ flip); was ^ 1 };
        loop { if self.n == 0 { self.more(); } self.a <<= 1; self.c <<= 1; self.n -= 1; if self.a & 0x8000 != 0 { return d; } }
    }
    /// ¿Se han acabado hace rato los datos?
    pub fn dry(&self) -> bool { self.past > 64 }
}

// ---------- los trozos ----------
#[derive(Clone, Default)] struct Coding { sop: bool, eph: bool, levels: usize, cw: u32, ch: u32, style: u8, exact: bool, prec: Vec<(u32, u32)> }
#[derive(Clone, Default)] struct Quant { kind: u8, guard: i32, v: Vec<(i32, i32)> }
#[derive(Clone, Copy)] struct Part { depth: u32, signed: bool, dx: usize, dy: usize }
#[derive(Clone, Copy, Default)] struct Order { r0: usize, c0: usize, l1: usize, r1: usize, c1: usize, how: u8 }
#[derive(Clone, Default)] struct Plan { order: Order, layers: usize, mix: bool, cod: Vec<Coding>, own: Vec<bool>, q: Vec<Quant>, qown: Vec<bool>, poc: Vec<Order> }
struct Seg { most: usize, n: usize, data: Vec<(usize, usize)> }
struct Block { r: [usize; 4], seen: bool, zero: u32, len: u32, segs: Vec<Seg>, n: usize }
/// Un árbol en el que cada nodo es el menor de sus cuatro hijos.
struct Tree { w: Vec<(usize, usize)>, v: Vec<(u32, bool)> }
impl Tree {
    fn new(w: usize, h: usize) -> Tree { let (mut l, mut n, mut a, mut b) = (vec![], 0, w, h); loop { l.push((a, n)); n += a * b; if a * b <= 1 { break; } a = a.div_ceil(2); b = b.div_ceil(2); } Tree { w: l, v: vec![(0, false); n.max(1)] } }
    /// ¿Vale menos de `top`? Si ya se sabe, no gasta bits.
    fn under(&mut self, r: &mut Bits, x: usize, y: usize, top: u32) -> bool { let mut low = 0; for k in (0..self.w.len()).rev() { let (w, o) = self.w[k]; let v = &mut self.v[o + (y >> k) * w + (x >> k)]; v.0 = v.0.max(low); while !v.1 && v.0 < top { if r.get(1) == 1 { v.1 = true; } else { v.0 += 1; } } low = v.0; if !v.1 { return false; } } low < top }
}
/// Bits de las cabeceras: detrás de un 0xFF, el siguiente byte solo trae siete.
struct Bits<'a> { b: &'a [u8], i: usize, v: u8, n: u32, full: bool }
impl Bits<'_> {
    fn get(&mut self, n: u32) -> u32 { let mut o = 0; for _ in 0..n { if self.n == 0 { self.v = self.b.get(self.i).copied().unwrap_or(0); self.i += 1; self.n = if self.full { 7 } else { 8 }; self.full = self.v == 0xFF; } self.n -= 1; o = o << 1 | (self.v >> self.n & 1) as u32; } o }
    fn end(&mut self) { if self.full { self.i += 1; } self.n = 0; self.full = false; }
}
struct Band { r: [usize; 4], kind: u8, step: f32, planes: i32 }
struct Zone { cw: usize, blocks: Vec<Block>, seen: Tree, zero: Tree }
struct Level { r: [usize; 4], pw: usize, ph: usize, pp: (u32, u32), bands: Vec<Band>, /** por recinto y banda */ zones: Vec<Zone>, /** la capa que toca en cada recinto */ next: Vec<usize> }

pub struct Jpx { pub w: usize, pub h: usize, pub n: usize, /** de ocho bits, los de cada punto seguidos */ pub b: Vec<u8> }
fn coding(b: &[u8], s: u8) -> Option<Coding> { let g = |i: usize| b.get(i).copied(); let levels = g(0)? as usize; if levels > 32 { return None; } let c = Coding { sop: s & 2 != 0, eph: s & 4 != 0, levels, cw: (g(1)? & 15) as u32 + 2, ch: (g(2)? & 15) as u32 + 2, style: g(3)?, exact: g(4)? == 1, prec: (0..=levels).map(|i| if s & 1 != 0 { g(5 + i).map(|v| ((v & 15) as u32, (v >> 4) as u32)) } else { Some((15, 15)) }).collect::<Option<_>>()? }; (c.cw <= 10 && c.ch <= 10 && c.cw + c.ch <= 12).then_some(c) }
fn quant(b: &[u8]) -> Option<Quant> { let s = *b.first()?; let kind = s & 31; let v = if kind == 0 { b[1..].iter().map(|v| ((v >> 3) as i32, 0)).collect() } else { b[1..].chunks_exact(2).map(|c| { let v = (c[0] as i32) << 8 | c[1] as i32; (v >> 11, v & 2047) }).collect() }; Some(Quant { kind, guard: (s >> 5) as i32, v }) }
impl Plan {
    fn read(&mut self, m: u8, d: &[u8], n: usize) -> Option<()> {
        let wide = if n > 256 { 2 } else { 1 }; let which = || if wide == 2 { b2(d, 0) } else { d.first().map_or(usize::MAX, |&c| c as usize) };
        match m {
            0x52 => { self.order = Order { l1: b2(d, 2), r1: 33, c1: n, how: *d.get(1)?, ..Default::default() }; self.layers = b2(d, 2); self.mix = *d.get(4)? != 0; let c = coding(d.get(5..)?, d[0])?; for i in 0..n { if !self.own[i] { self.cod[i] = c.clone(); } } }
            0x53 => { let i = which(); let (sop, eph) = (self.cod.first()?.sop, self.cod[0].eph); let c = coding(d.get(wide + 1..)?, d[wide] & 1)?; *self.cod.get_mut(i)? = Coding { sop, eph, ..c }; self.own[i] = true; } 0x5C => { let q = quant(d)?; for i in 0..n { if !self.qown[i] { self.q[i] = q.clone(); } } } 0x5D => { let i = which(); *self.q.get_mut(i)? = quant(d.get(wide..)?)?; self.qown[i] = true; }
            0x5F => for c in d.chunks_exact(5 + wide * 2) { let g = |i: usize| c[i] as usize; let (c0, e) = if wide == 2 { (b2(c, 1), 3) } else { (g(1), 2) }; let c1 = if wide == 2 { b2(c, e + 3) } else { g(e + 3) }; self.poc.push(Order { r0: g(0), c0, l1: b2(c, e), r1: g(e + 2), c1: if c1 == 0 { 256 } else { c1 }, how: c[c.len() - 1] }); }, _ => {}
        } Some(())
    }
}
/// `tw` y `th`: a qué tamaño se va a ver.
pub fn decode(b: &[u8], tw: usize, th: usize) -> Option<Jpx> {
    // el envoltorio, si lo tiene: paleta y para qué es cada canal
    let (mut code, mut pal, mut map, mut sycc, mut veil) = (0..b.len(), vec![], vec![], false, vec![]);
    if b.get(4..8) == Some(b"jP  ") { let mut l = vec![(0, b.len())]; while let Some((mut i, end)) = l.pop() { while i + 8 <= end { let (mut n, mut h) = (b4(b, i), 8); if n == 1 { n = b4(b, i + 12); h = 16; } let e = if n < h { end } else { i.saturating_add(n).min(end) }; let d = b.get(i + h..e)?; match &b[i + 4..i + 8] {
        b"jp2h" => l.push((i + h, e)), b"jp2c" => code = i + h..e, b"colr" => if d.first() == Some(&1) && b4(d, 3) == 18 { sycc = true; }, b"cdef" => for c in d.get(2..)?.chunks_exact(6) { if b2(c, 2) != 0 { veil.push(b2(c, 0)); } }, b"cmap" => map = d.chunks_exact(4).map(|c| (b2(c, 0), c[2], c[3] as usize)).collect(),
        b"pclr" => { let k = *d.get(2)? as usize; let mut p = 3 + k; for _ in 0..b2(d, 0) { let mut c = vec![]; for j in 0..k { let bits = (d.get(3 + j)? & 127) as u32 + 1; if bits > 8 { c.push((b2(d, p) >> (bits - 8)) as u8); p += 2; } else { c.push((*d.get(p)? as u32 * 255 / ((1 << bits) - 1)) as u8); p += 1; } } pal.push(c); } } _ => {} } i = e; } } }
    let b = b.get(code)?; if b2(b, 0) != 0xFF4F { return None; } let (mut i, mut siz, mut parts, mut plan, mut tiles) = (2, [0usize; 8], vec![], Plan::default(), crate::util::Map::<u32, (Plan, Vec<(usize, usize)>)>::default());
    while i + 4 <= b.len() {
        let (m, n) = (b2(b, i), b2(b, i + 2)); if m == 0xFFD9 || m >> 8 != 0xFF { break; } let d = b.get(i + 4..i + 2 + n)?;
        match m & 255 {
            0x51 => { siz = std::array::from_fn(|k| b4(d, 2 + k * 4)); let k = b2(d, 34); if k == 0 || k > 64 { return None; } for c in d.get(36..36 + k * 3)?.chunks_exact(3) { parts.push(Part { depth: (c[0] & 127) as u32 + 1, signed: c[0] & 128 != 0, dx: c[1].max(1) as usize, dy: c[2].max(1) as usize }); } plan = Plan { cod: vec![Coding::default(); k], own: vec![false; k], q: vec![Quant::default(); k], qown: vec![false; k], ..Default::default() }; }
            0x90 => {
                let (t, len) = (b2(d, 0) as u32, b4(d, 2)); let end = if len == 0 { b.len() } else { (i + len).min(b.len()) }; if tiles.len() > 20_000 { return None; } let e = tiles.entry(t).or_insert_with(|| { let mut p = plan.clone(); p.own.fill(false); p.qown.fill(false); (p, vec![]) }); let mut j = i + 2 + n;
                while j + 4 <= end && b2(b, j) != 0xFF93 { let n = b2(b, j + 2); e.0.read(b[j + 1], b.get(j + 4..j + 2 + n)?, parts.len())?; j += 2 + n.max(2); } e.1.push(((j + 2).min(end), end)); i = end; continue;
            } k => plan.read(k as u8, d, parts.len())?
        } i += 2 + n;
    }
    let [x1, y1, x0, y0, sw, sh, ox, oy] = siz; if parts.is_empty() || x1 <= x0 || y1 <= y0 || sw == 0 || sh == 0 || ox > x0 || oy > y0 || plan.cod[0].cw == 0 { return None; } let (w, h) = (x1 - x0, y1 - y0); if w > 65535 || h > 65535 || w * h > 100_000_000 || (w * h > 1 << 24 && w * h / 4000 > b.len()) { return None; }
    let least = plan.cod.iter().map(|c| c.levels).min()?; let red = (0..=least.min(5)).rev().find(|r| (w >> r) >= tw && (h >> r) >= th).unwrap_or(0); let down = |v: usize, by: usize| v.div_ceil(by << red); let (ow, oh) = (down(x1, 1) - down(x0, 1), down(y1, 1) - down(y0, 1));
    let used = parts.len().min(4); let mut planes: Vec<Vec<f32>> = parts[..used].iter().map(|p| vec![0.; (down(x1, p.dx) - down(x0, p.dx)) * (down(y1, p.dy) - down(y0, p.dy))]).collect(); let across = (x1 - ox).div_ceil(sw); let mut spare = 400_000usize;
    for (t, (p, data)) in &tiles {
        let (tx, ty) = (*t as usize % across, *t as usize / across); let r = [(ox + tx * sw).max(x0), (oy + ty * sh).max(y0), (ox + (tx + 1) * sw).min(x1), (oy + (ty + 1) * sh).min(y1)]; if r[2] <= r[0] || r[3] <= r[1] { continue; }
        let src: Vec<u8> = data.iter().flat_map(|d| &b[d.0..d.1]).copied().collect(); let mut comps: Vec<Vec<Level>> = parts.iter().enumerate().map(|(c, k)| levels(p, c, k, r, &mut spare)).collect::<Option<_>>()?; packets(&src, p, &parts, r, &mut comps);
        let mut out: Vec<Vec<f32>> = comps.iter().take(used).enumerate().map(|(c, l)| build(&src, l, &p.cod[c], red)).collect();
        if p.mix && used >= 3 && out[0].len() == out[1].len() && out[1].len() == out[2].len() { let [a, b, c] = &mut out[..3] else { unreachable!() }; for ((a, b), c) in a.iter_mut().zip(b.iter_mut()).zip(c) { let (y, u, v) = (*a, *b, *c); if p.cod[0].exact { let g = y - ((u + v) / 4.).floor(); (*a, *b, *c) = (v + g, g, u + g); } else { (*a, *b, *c) = (y + 1.402 * v, y - 0.344136 * u - 0.714136 * v, y + 1.772 * u); } } }
        for (c, v) in out.iter().enumerate() { let k = parts[c]; let (l, t) = (down(x0, k.dx), down(y0, k.dy)); let wide = down(x1, k.dx) - l; let (a, y, z) = (down(r[0], k.dx), down(r[1], k.dy), down(r[2], k.dx)); if z <= a { continue; } for (j, row) in v.chunks_exact(z - a).enumerate() { planes[c][(y - t + j) * wide + a - l..][..z - a].copy_from_slice(row); } }
    }
    let mut chans: Vec<Vec<u8>> = planes.iter().zip(&parts).map(|(v, p)| { let max = ((1u64 << p.depth) - 1) as f32; let mid = if p.signed { 0. } else { (1u64 << (p.depth - 1)) as f32 }; let k = if pal.is_empty() { 255. / max } else { 1. }; let mut o = vec![0u8; ow * oh]; let wide = down(x1, p.dx) - down(x0, p.dx); let tall = v.len() / wide.max(1); if tall == 0 { return o; } for y in 0..oh { let s = &v[(y / p.dy).min(tall - 1) * wide..][..wide]; for x in 0..ow { o[y * ow + x] = ((s[(x / p.dx).min(wide - 1)] + mid) * k + 0.5).clamp(0., 255.) as u8; } } o }).collect();
    if !pal.is_empty() { if map.is_empty() { map = (0..pal[0].len()).map(|i| (0, 1, i)).collect(); } let of = |i: u8, k: usize| pal.get(i as usize).and_then(|p| p.get(k)).copied().unwrap_or(0); chans = map.iter().take(4).map(|&(c, how, k)| { let s = chans.get(c)?; Some(if how == 1 { s.iter().map(|&i| of(i, k)).collect() } else { s.clone() }) }).collect::<Option<_>>()?; }
    let mut k = 0; chans.retain(|_| { k += 1; !veil.contains(&(k - 1)) }); let n = chans.len(); if n == 0 { return None; } let mut o = vec![0u8; ow * oh * n]; for (c, v) in chans.iter().enumerate() { for (o, &v) in o[c..].iter_mut().step_by(n).zip(v) { *o = v; } }
    if sycc && n == 3 { for p in o.chunks_exact_mut(3) { let (y, u, v) = (p[0] as f32, p[1] as f32 - 128., p[2] as f32 - 128.); p.copy_from_slice(&[y + 1.402 * v, y - 0.344136 * u - 0.714136 * v, y + 1.772 * u].map(|v| (v + 0.5).clamp(0., 255.) as u8)); } } Some(Jpx { w: ow, h: oh, n, b: o })
}
/// Reparte un componente de una baldosa en niveles, bandas, recintos y bloques.
fn levels(p: &Plan, c: usize, k: &Part, r: [usize; 4], spare: &mut usize) -> Option<Vec<Level>> {
    let cod = &p.cod[c]; let q = &p.q[c]; let t = [r[0].div_ceil(k.dx), r[1].div_ceil(k.dy), r[2].div_ceil(k.dx), r[3].div_ceil(k.dy)]; let up = |v: usize, n: usize| if n >= 40 { (v > 0) as usize } else { v.div_ceil(1 << n) };
    (0..=cod.levels).map(|lv| {
        let nb = cod.levels - lv; let a = t.map(|v| up(v, nb)); let pp = cod.prec[lv]; let some = a[2] > a[0] && a[3] > a[1]; let (px, py) = (a[0] >> pp.0, a[1] >> pp.1); let (pw, ph) = if some { (up(a[2], pp.0 as usize) - px, up(a[3], pp.1 as usize) - py) } else { (0, 0) }; if lv > 0 && (pp.0 == 0 || pp.1 == 0) { return None; }
        let kinds: &[u8] = if lv == 0 { &[0] } else { &[1, 2, 3] };
        let bands: Vec<Band> = kinds.iter().map(|&kind| {
            let nb = if lv == 0 { nb } else { nb + 1 }; let sub = |v: usize, on: bool| if on { let half = 1usize << (nb - 1).min(40); up(v.saturating_sub(half), nb) } else { up(v, nb) }; let (hx, hy) = (kind & 1 != 0, kind & 2 != 0); let i = if lv == 0 { 0 } else { (lv - 1) * 3 + kind as usize };
            let (e, m) = if q.kind == 1 { let v = q.v.first().copied().unwrap_or((0, 0)); (v.0 - (cod.levels as i32 - nb as i32), v.1) } else { q.v.get(i).copied().unwrap_or((0, 0)) }; let gain = [0, 1, 1, 2][kind as usize]; let step = if cod.exact { 1. } else { 2f32.powi(k.depth as i32 + gain - e) * (1. + m as f32 / 2048.) }; Band { r: [sub(t[0], hx), sub(t[1], hy), sub(t[2], hx), sub(t[3], hy)], kind, step, planes: q.guard + e - 1 }
        }).collect();
        let half = (lv > 0) as u32; let (cw, ch) = (cod.cw.min(pp.0 - half.min(pp.0)), cod.ch.min(pp.1 - half.min(pp.1))); let mut zones = vec![]; *spare = spare.checked_sub(pw.checked_mul(ph)?)?;
        for j in 0..ph { for i in 0..pw { for b in &bands {
            let e = |v: usize, p: u32| (v << p) >> half; let z = [e(px + i, pp.0).max(b.r[0]), e(py + j, pp.1).max(b.r[1]), e(px + i + 1, pp.0).min(b.r[2]), e(py + j + 1, pp.1).min(b.r[3])]; let mut blocks = vec![]; let mut wide = 0; let mut tall = 0;
            if z[2] > z[0] && z[3] > z[1] { let (bx, by) = (z[0] >> cw, z[1] >> ch); wide = up(z[2], cw as usize) - bx; tall = up(z[3], ch as usize) - by; *spare = spare.checked_sub(wide * tall)?; for y in 0..tall { for x in 0..wide { blocks.push(Block { r: [((bx + x) << cw).max(z[0]), ((by + y) << ch).max(z[1]), ((bx + x + 1) << cw).min(z[2]), ((by + y + 1) << ch).min(z[3])], seen: false, zero: 0, len: 3, segs: vec![], n: 0 }); } } }
            zones.push(Zone { cw: wide, blocks, seen: Tree::new(wide, tall), zero: Tree::new(wide, tall) });
        } } } Some(Level { r: a, pw, ph, pp, bands, zones, next: vec![0; pw * ph] })
    }).collect()
}
/// Lee los paquetes en el orden que diga el archivo.
fn packets(b: &[u8], p: &Plan, parts: &[Part], r: [usize; 4], comps: &mut [Vec<Level>]) {
    let mut at = 0; let one = [p.order]; let most = comps.iter().map(|c| c.len()).max().unwrap_or(0); let n = comps.len();
    for o in if p.poc.is_empty() { &one[..] } else { &p.poc } {
        let (l1, r1, c1) = (o.l1.min(p.layers), o.r1.min(most), o.c1.min(n)); macro_rules! go { ($l:expr, $r:expr, $c:expr, $k:expr) => { if let Some(v) = comps[$c].get_mut($r) { if $k < v.next.len() && v.next[$k] == $l { v.next[$k] += 1; if packet(b, &mut at, v, $k, $l, &p.cod[$c]).is_none() { return; } } } } }
        let count = |c: usize, r: usize| comps[c].get(r).map_or(0, |v| v.next.len());
        match o.how {
            0 => for l in 0..l1 { for r in o.r0..r1 { for c in o.c0..c1 { for k in 0..comps[c].get(r).map_or(0, |v| v.next.len()) { go!(l, r, c, k); } } } }, 1 => for r in o.r0..r1 { for l in 0..l1 { for c in o.c0..c1 { for k in 0..comps[c].get(r).map_or(0, |v| v.next.len()) { go!(l, r, c, k); } } } },
            _ => {
                // por sitios: cada recinto, donde cae su esquina en la foto entera
                let mut l: Vec<([usize; 5], usize, usize, usize)> = vec![]; for c in o.c0..c1 { for lv in o.r0..r1 { if count(c, lv) == 0 { continue; } let v = &comps[c][lv]; let s = comps[c].len() - 1 - lv; let (dx, dy) = (parts[c].dx << s.min(32), parts[c].dy << s.min(32)); for k in 0..v.next.len() { let y = (((v.r[1] >> v.pp.1) + k / v.pw) << v.pp.1).saturating_mul(dy).max(r[1]); let x = (((v.r[0] >> v.pp.0) + k % v.pw) << v.pp.0).saturating_mul(dx).max(r[0]); l.push((match o.how { 2 => [lv, y, x, c, k], 3 => [y, x, c, lv, k], _ => [c, y, x, lv, k] }, lv, c, k)); } } }
                l.sort_unstable(); for (_, lv, c, k) in l { for y in 0..l1 { go!(y, lv, c, k); } }
            }
        }
    }
}
fn packet(b: &[u8], at: &mut usize, v: &mut Level, k: usize, layer: usize, c: &Coding) -> Option<()> {
    if *at >= b.len() { return None; } if c.sop && b2(b, *at) == 0xFF91 { *at += 6; } let nb = v.bands.len(); let mut r = Bits { b, i: *at, v: 0, n: 0, full: false }; let mut got: Vec<(usize, usize, usize, usize)> = vec![];
    if r.get(1) == 1 {
        for (zi, z) in v.zones[k * nb..(k + 1) * nb].iter_mut().enumerate() { for (i, q) in z.blocks.iter_mut().enumerate() {
            let (x, y) = (i % z.cw, i / z.cw); let yes = if q.seen { r.get(1) == 1 } else { z.seen.under(&mut r, x, y, layer as u32 + 1) }; if !yes { continue; } if !q.seen { q.seen = true; let mut t = 1; while !z.zero.under(&mut r, x, y, t) { t += 1; if t > 64 { return None; } } q.zero = t - 1; }
            let mut n = if r.get(1) == 0 { 1 } else if r.get(1) == 0 { 2 } else { let a = r.get(2); if a < 3 { 3 + a } else { let a = r.get(5); if a < 31 { 6 + a } else { 37 + r.get(7) } } } as usize; while r.get(1) == 1 { q.len += 1; if q.len > 32 { return None; } }
            while n > 0 {
                if q.segs.last().is_none_or(|s| s.n >= s.most) { let most = if c.style & 4 != 0 { 1 } else if c.style & 1 != 0 { match q.segs.last().map(|s| s.most) { None => 10, Some(1 | 10) => 2, _ => 1 } } else { 1000 }; q.segs.push(Seg { most, n: 0, data: vec![] }); }
                let j = q.segs.len() - 1; let s = &mut q.segs[j]; let t = n.min(s.most - s.n); let len = r.get((q.len + t.ilog2()).min(32)) as usize; s.n += t; q.n += t; n -= t; got.push((zi, i, j, len));
            }
        } }
    } r.end(); *at = r.i; if c.eph && b2(b, *at) == 0xFF92 { *at += 2; }
    for (z, i, j, n) in got { let e = at.saturating_add(n).min(b.len()); if n > 0 { v.zones[k * nb + z].blocks[i].segs[j].data.push((*at, e)); } *at = e; } Some(())
}

// ---------- los bloques ----------
const SIG: u8 = 1; const NEG: u8 = 2; const SEEN: u8 = 4; const DONE: u8 = 8;
/// Bits sin comprimir de los bloques que se saltan el aritmético.
enum Feed<'a> { Mq(Mq<'a>), Raw(Bits<'a>) }
/// Un bloque: los coeficientes, por filas.
fn block(b: &[u8], q: &Block, band: &Band, style: u8, exact: bool, o: &mut [f32], stride: usize) {
    let (w, h) = (q.r[2] - q.r[0], q.r[3] - q.r[1]); let sw = w + 2; let mut fl = vec![0u8; sw * (h + 2)]; let mut mag = vec![0u32; w * h]; let top = band.planes - 1 - q.zero as i32; if !(0..31).contains(&top) { return; } let mut bp = top;
    let fresh = || { let mut c = [0u8; 19]; c[0] = 8; c[17] = 6; c[18] = 92; c }; let mut cx = fresh(); let mut pass = 2; let causal = style & 8 != 0; let kind = band.kind;
    let zc = |fl: &[u8], p: usize, last: bool| -> usize {
        let s = |i: usize| (fl[i] & SIG) as usize; let cut = causal && last; let (hh, vv, d) = (s(p - 1) + s(p + 1), s(p - sw) + if cut { 0 } else { s(p + sw) }, s(p - sw - 1) + s(p - sw + 1) + if cut { 0 } else { s(p + sw - 1) + s(p + sw + 1) });
        if kind == 3 { let n = hh + vv; return match d { 0 => n.min(2), 1 => 3 + n.min(2), 2 => 6 + n.min(1), _ => 8 }; } let (a, v) = if kind == 1 { (vv, hh) } else { (hh, vv) }; match (a, v) { (2, _) => 8, (1, 1..) => 7, (1, 0) => if d > 0 { 6 } else { 5 }, (_, 2) => 4, (_, 1) => 3, _ => d.min(2) }
    };
    fn sign(f: &mut Feed, cx: &mut [u8; 19], fl: &[u8], p: usize, sw: usize, cut: bool) -> u8 {
        let g = |i: usize| match fl[i] & 3 { 1 => 1i32, 3 => -1, _ => 0 }; let (h, v) = ((g(p - 1) + g(p + 1)).clamp(-1, 1), (g(p - sw) + if cut { 0 } else { g(p + sw) }).clamp(-1, 1)); match f { Feed::Raw(r) => r.get(1) as u8, Feed::Mq(m) => { let (c, x) = match (h, v) { (1, 1) => (13, 0), (1, 0) => (12, 0), (1, _) => (11, 0), (0, 1) => (10, 0), (0, 0) => (9, 0), (0, _) => (10, 1), (_, 1) => (11, 1), (_, 0) => (12, 1), _ => (13, 1) }; m.bit(&mut cx[c]) ^ x } }
    }
    for s in &q.segs {
        let data: Vec<u8>; let d: &[u8] = if let [(a, z)] = s.data[..] { &b[a..z] } else { data = s.data.iter().flat_map(|&(a, z)| &b[a..z]).copied().collect(); &data }; let raw = style & 1 != 0 && pass != 2 && bp < top - 3; let mut f = if raw { Feed::Raw(Bits { b: d, i: 0, v: 0, n: 0, full: false }) } else { Feed::Mq(Mq::new(d)) };
        for _ in 0..s.n {
            if bp < 0 { return; } let one = 1u32 << bp;
            for y0 in (0..h).step_by(4) { let ye = (y0 + 4).min(h); for x in 0..w { let mut y = y0; let at = |y: usize| (y + 1) * sw + x + 1; match pass {
                0 => while y < ye { let p = at(y); let last = y == y0 + 3; if fl[p] & SIG == 0 { let c = zc(&fl, p, last); if c > 0 { let v = match &mut f { Feed::Mq(m) => m.bit(&mut cx[c]), Feed::Raw(r) => r.get(1) as u8 }; if v == 1 { let s = sign(&mut f, &mut cx, &fl, p, sw, causal && last); fl[p] |= SIG | s << 1; mag[y * w + x] = one; } fl[p] |= SEEN; } } y += 1; },
                1 => while y < ye { let p = at(y); if fl[p] & (SIG | SEEN) == SIG { let v = match &mut f { Feed::Raw(r) => r.get(1), Feed::Mq(m) => { let c = if fl[p] & DONE != 0 { 16 } else if zc(&fl, p, y == y0 + 3) > 0 { 15 } else { 14 }; m.bit(&mut cx[c]) as u32 } }; mag[y * w + x] |= v << bp; fl[p] |= DONE; } y += 1; },
                _ => { let Feed::Mq(m) = &mut f else { return }; let mut sure = false;
                    if ye - y0 == 4 && (y0..ye).all(|y| fl[at(y)] & (SIG | SEEN) == 0 && zc(&fl, at(y), y == y0 + 3) == 0) { if m.bit(&mut cx[17]) == 0 { continue; } y += (m.bit(&mut cx[18]) << 1 | m.bit(&mut cx[18])) as usize; sure = true; }
                    while y < ye { let p = at(y); let last = y == y0 + 3; if fl[p] & (SIG | SEEN) == 0 { let v = if sure { 1 } else { let c = zc(&fl, p, last); let Feed::Mq(m) = &mut f else { return }; m.bit(&mut cx[c]) }; sure = false; if v == 1 { let s = sign(&mut f, &mut cx, &fl, p, sw, causal && last); fl[p] |= SIG | s << 1; mag[y * w + x] = one; } } y += 1; } }
            } } }
            if pass == 2 { if let (Feed::Mq(m), true) = (&mut f, style & 32 != 0) { for _ in 0..4 { m.bit(&mut cx[18]); } } for v in &mut fl { *v &= !SEEN; } bp -= 1; pass = 0; } else { pass += 1; } if style & 2 != 0 { cx = fresh(); }
        }
    }
    // lo que falta por saber se deja a la mitad
    let left = bp + 1; let half = if exact && left == 0 { 0. } else { 0.5 * (1u32 << left.max(0)) as f32 }; for y in 0..h { for x in 0..w { let v = mag[y * w + x]; if v > 0 { let v = (v as f32 + half) * band.step; o[y * stride + x] = if fl[(y + 1) * sw + x + 1] & NEG != 0 { -v } else { v }; } } }
}
/// Monta un componente: los bloques y, nivel a nivel, el doble de detalle.
fn build(b: &[u8], l: &[Level], c: &Coding, red: usize) -> Vec<f32> {
    let mut a: Vec<f32> = vec![]; let mut was = [0usize; 4];
    for (i, v) in l.iter().take(l.len() - red).enumerate() {
        let nb = v.bands.len(); let mut parts: Vec<Vec<f32>> = v.bands.iter().map(|b| vec![0.; (b.r[2] - b.r[0]) * (b.r[3] - b.r[1])]).collect();
        for (k, z) in v.zones.iter().enumerate() { let band = &v.bands[k % nb]; let w = band.r[2] - band.r[0]; for q in z.blocks.iter().filter(|q| q.n > 0) { block(b, q, band, c.style, c.exact, &mut parts[k % nb][(q.r[1] - band.r[1]) * w + q.r[0] - band.r[0]..], w); } }
        if i == 0 { a = parts.pop().unwrap(); was = v.r; continue; } let (w, h) = (v.r[2] - v.r[0], v.r[3] - v.r[1]); let mut o = vec![0f32; w * h]; let (px, py) = (v.r[0] & 1, v.r[1] & 1);
        let mut put = |s: &[f32], sw: usize, hx: usize, hy: usize| if sw > 0 { for (j, r) in s.chunks_exact(sw).enumerate() { let y = 2 * j + (hy ^ py); if y >= h { break; } for (d, v) in o[y * w..(y + 1) * w].iter_mut().skip(hx ^ px).step_by(2).zip(r) { *d = *v; } } };
        put(&a, was[2] - was[0], 0, 0); for (s, b) in parts.iter().zip(&v.bands) { put(s, b.r[2] - b.r[0], (b.kind & 1) as usize, (b.kind >> 1) as usize); } wave(&mut o, w, h, px, py, c.exact); a = o; was = v.r;
    } a
}
/// Deshace una vuelta de la transformada, a lo ancho y a lo alto.
fn wave(o: &mut [f32], w: usize, h: usize, px: usize, py: usize, exact: bool) {
    const K: f32 = 1.230_174_1; let floor = |v: f32| { let i = v as i32; (i - (i as f32 > v) as i32) as f32 }; let near = |i: usize, n: usize| (if i == 0 { 1 } else { i - 1 }, if i + 1 == n { n - 2 } else { i + 1 });
    // cada paso retoca los pares o los impares con sus dos vecinos
    let steps: &[(usize, f32)] = if exact { &[(0, 0.), (1, 0.)] } else { &[(0, -0.443_506_85), (1, -0.882_911_1), (0, 0.052_980_12), (1, 1.586_134_3)] };
    if w > 1 { for r in o.chunks_exact_mut(w) { if !exact { for (i, v) in r.iter_mut().enumerate() { *v *= if (i ^ px) & 1 == 0 { K } else { 1. / K }; } } for &(odd, k) in steps { let mut i = odd ^ px; while i < w { let (a, z) = near(i, w); let s = r[a] + r[z]; r[i] += if !exact { k * s } else if odd == 0 { -floor((s + 2.) * 0.25) } else { floor(s * 0.5) }; i += 2; } } } } else if px == 1 { for v in o.iter_mut() { *v *= 0.5; } }
    if h > 1 { if !exact { for (j, r) in o.chunks_exact_mut(w.max(1)).enumerate() { let k = if (j ^ py) & 1 == 0 { K } else { 1. / K }; for v in r { *v *= k; } } } for &(odd, k) in steps { let mut j = odd ^ py; let mut row = vec![0f32; w]; while j < h { let (a, z) = near(j, h); for ((s, a), z) in row.iter_mut().zip(&o[a * w..(a + 1) * w]).zip(&o[z * w..(z + 1) * w]) { *s = a + z; } for (v, &s) in o[j * w..(j + 1) * w].iter_mut().zip(&row) { *v += if !exact { k * s } else if odd == 0 { -floor((s + 2.) * 0.25) } else { floor(s * 0.5) }; } j += 2; } } } else if py == 1 { for v in o.iter_mut() { *v *= 0.5; } }
}
#[test] fn aritmetica() {
    let src = [0x84u8, 0xC7, 0x3B, 0xFC, 0xE1, 0xA1, 0x43, 0x04, 0x02, 0x20, 0, 0, 0x41, 0x0D, 0xBB, 0x86, 0xF4, 0x31, 0x7F, 0xFF, 0x88, 0xFF, 0x37, 0x47, 0x1A, 0xDB, 0x6A, 0xDF, 0xFF, 0xAC]; let want = [0u8, 2, 0, 0x51, 0, 0, 0, 0xC0, 3, 0x52, 0x87, 0x2A, 0xAA, 0xAA, 0xAA, 0xAA, 0x82, 0xC0, 0x20, 0, 0xFC, 0xD7, 0x9E, 0xF6, 0xBF, 0x7F, 0xED, 0x90, 0x4F, 0x46, 0xA3, 0xBF];
    let mut m = Mq::new(&src); let mut c = 0; let got: Vec<u8> = (0..32).map(|_| (0..8).fold(0, |v, _| v << 1 | m.bit(&mut c))).collect(); assert_eq!(got, want);
}
