//! Las texturas comprimidas: los puntos vienen en bloques de 4×4, y cada bloque dice dos colores y cuánto hay de cada uno en cada punto. Con tarjeta gráfica no hace falta abrirlas; aquí se abren para dibujar con el procesador.
//! Un bloque puede traer cualquier cosa: siempre sale algo, y siempre lo mismo.
use crate::texel::{Img, Px, block, half, holds};

const TINY: [&[i32]; 3] = [&[0, 21, 43, 64], &[0, 9, 18, 27, 37, 46, 55, 64], &[0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64]];
/// Mezcla dos números; `bits`, los que ocupa la proporción (de 2 a 4).
fn blend(a: i32, b: i32, bits: u32, i: u32) -> i32 { let w = TINY[bits as usize - 2][i as usize]; (a * (64 - w) + b * w + 32) >> 6 }
/// De qué grupo es cada punto cuando el bloque lleva dos (un bit por punto) o tres (dos bits por punto).
const TWO: [u16; 64] = [0xCCCC, 0x8888, 0xEEEE, 0xECC8, 0xC880, 0xFEEC, 0xFEC8, 0xEC80, 0xC800, 0xFFEC, 0xFE80, 0xE800, 0xFFE8, 0xFF00, 0xFFF0, 0xF000, 0xF710, 0x008E, 0x7100, 0x08CE, 0x008C, 0x7310, 0x3100, 0x8CCE, 0x088C, 0x3110, 0x6666, 0x366C, 0x17E8, 0x0FF0, 0x718E, 0x399C, 0xAAAA, 0xF0F0, 0x5A5A, 0x33CC, 0x3C3C, 0x55AA, 0x9696, 0xA55A, 0x73CE, 0x13C8, 0x324C, 0x3BDC, 0x6996, 0xC33C, 0x9966, 0x0660, 0x0272, 0x04E4, 0x4E40, 0x2720, 0xC936, 0x936C, 0x39C6, 0x639C, 0x9336, 0x9CC6, 0x817E, 0xE718, 0xCCF0, 0x0FCC, 0x7744, 0xEE22];
const THREE: [u32; 64] = [0xAA685050, 0x6A5A5040, 0x5A5A4200, 0x5450A0A8, 0xA5A50000, 0xA0A05050, 0x5555A0A0, 0x5A5A5050, 0xAA550000, 0xAA555500, 0xAAAA5500, 0x90909090, 0x94949494, 0xA4A4A4A4, 0xA9A59450, 0x2A0A4250, 0xA5945040, 0x0A425054, 0xA5A5A500, 0x55A0A0A0, 0xA8A85454, 0x6A6A4040, 0xA4A45000, 0x1A1A0500, 0x0050A4A4, 0xAAA59090, 0x14696914, 0x69691400, 0xA08585A0, 0xAA821414, 0x50A4A450, 0x6A5A0200, 0xA9A58000, 0x5090A0A8, 0xA8A09050, 0x24242424, 0x00AA5500, 0x24924924, 0x24499224, 0x50A50A50, 0x500AA550, 0xAAAA4444, 0x66660000, 0xA5A0A5A0, 0x50A050A0, 0x69286928, 0x44AAAA44, 0x66666600, 0xAA444444, 0x54A854A8, 0x95809580, 0x96969600, 0xA85454A8, 0x80959580, 0xAA141414, 0x96960000, 0xAAAA1414, 0xA05050A0, 0xA0A5A5A0, 0x96000000, 0x40804080, 0xA9A8A9A8, 0xAAAAAA44, 0x2A4A5254];
/// El punto de cada grupo que se guarda con un bit menos: el segundo de dos, y el segundo y el tercero de tres. El del primero es siempre el 0.
const FIX: [&[u8; 64]; 3] = [b"fffffffffffffffff282288f28228822ff6828ff28222ff66268ff22fffff22f", b"33ff83ff88666533338f336a588685ff8f356a8ff3f5ffff3f55585a5a8dfc33", b"f883ff38fffffff8f8f3f8f83f6affa8f3faa89a6f8f3668f3ffffffffff3ff8"];
/// Grupo de un punto, y si es de los que llevan un bit menos.
fn group(sets: u32, part: usize, i: usize) -> (usize, u32) { let s = match sets { 1 => 0, 2 => TWO[part] as u32 >> i & 1, _ => THREE[part] >> (i * 2) & 3 } as usize; let fix = if s == 0 { 0 } else { (FIX[sets as usize + s - 3][part] as char).to_digit(16).unwrap_or(0) as usize }; (s, (i == fix) as u32) }
fn u16_(b: &[u8]) -> u32 { u16::from_le_bytes([b[0], b[1]]) as u32 }
fn bits(b: &[u8]) -> impl FnMut(u32) -> u32 { let x = b.iter().rev().fold(0u128, |x, &b| x << 8 | b as u128); let mut at = 0; move |n| { let v = (x >> at) as u32 & ((1 << n) - 1); at += n; v } }

/// Dos colores de 16 bits y los dos o uno que salen de ellos. `four`: siempre cuatro.
fn dxt(b: &[u8], four: bool, o: &mut [u32; 16]) {
    let c = [u16_(b), u16_(&b[2..])]; let e = c.map(|c| { let (r, g, b) = (c >> 11, c >> 5 & 63, c & 31); [r << 3 | r >> 2, g << 2 | g >> 4, b << 3 | b >> 2] }); let mix = |p: u32, q: u32| (0..3).fold(0xFF00_0000, |v, k| v | ((e[0][k] * p + e[1][k] * q + (p + q) / 2) / (p + q)) << (k * 8));
    let l = if four || c[0] > c[1] { [mix(1, 0), mix(0, 1), mix(2, 1), mix(1, 2)] } else { [mix(1, 0), mix(0, 1), mix(1, 1), 0] }; let i = u16_(&b[4..]) | u16_(&b[6..]) << 16; for (k, o) in o.iter_mut().enumerate() { *o = l[(i >> (k * 2) & 3) as usize]; }
}
/// Un número por punto, entre dos.
fn ramp(b: &[u8], sign: bool) -> [f32; 16] {
    let v = |b: u8| if sign { (b as i8 as f32 / 127.).max(-1.) } else { b as f32 / 255. }; let (p, q) = (v(b[0]), v(b[1])); let mut l = [p, q, 0., 0., 0., 0., if sign { -1. } else { 0. }, 1.]; let n = if if sign { b[0] as i8 > b[1] as i8 } else { b[0] > b[1] } { 7 } else { 5 }; for i in 1..n { l[i + 1] = (p * (n - i) as f32 + q * i as f32) / n as f32; } let mut take = bits(&b[2..8]); std::array::from_fn(|_| l[take(3) as usize])
}
/// Ocho maneras de repartir los bits: grupos, los bits de cuál reparto, giro y cambio, los del color y la opacidad, los de afinar cada extremo o los dos, y los de las proporciones.
const SEVEN: [[u32; 10]; 8] = [[3, 4, 0, 0, 4, 0, 1, 0, 3, 0], [2, 6, 0, 0, 6, 0, 0, 1, 3, 0], [3, 6, 0, 0, 5, 0, 0, 0, 2, 0], [2, 6, 0, 0, 7, 0, 1, 0, 2, 0], [1, 0, 2, 1, 5, 6, 0, 0, 2, 3], [1, 0, 2, 0, 7, 8, 0, 0, 2, 2], [1, 0, 0, 0, 7, 7, 1, 0, 4, 0], [2, 6, 0, 0, 5, 5, 1, 0, 2, 0]];
fn seven(b: &[u8], o: &mut [u32; 16]) {
    let mode = b[0].trailing_zeros() as usize; if mode > 7 { return o.fill(0); } let [sets, pb, rb, ib, cb, ab, one, both, i1, i2] = SEVEN[mode]; let mut take = bits(b); take(mode as u32 + 1); let part = take(pb) as usize; let turn = take(rb) as usize; let swap = take(ib) != 0; let n = sets as usize; let mut e = [[[0u32; 4]; 2]; 3];
    for c in 0..4 { for e in &mut e[..n] { for e in e { e[c] = take(if c < 3 { cb } else { ab }); } } } for e in &mut e[..n] { let mut p = 0; for k in 0..2 { if one > 0 || both > 0 && k == 0 { p = take(1); } for c in 0..4 { let n = if c < 3 { cb } else { ab }; let (v, n) = if one + both > 0 { (e[k][c] << 1 | p, n + 1) } else { (e[k][c], n) }; e[k][c] = if c == 3 && ab == 0 { 255 } else { v << (8 - n) | v >> (2 * n - 8) }; } } }
    let at: [(usize, u32); 16] = std::array::from_fn(|i| group(sets, part, i)); let a: [u32; 16] = std::array::from_fn(|i| take(i1 - at[i].1)); let z: [u32; 16] = if i2 > 0 { std::array::from_fn(|i| take(i2 - (i == 0) as u32)) } else { a }; let (mut c, mut z) = ((a, i1), (z, if i2 > 0 { i2 } else { i1 })); if swap { std::mem::swap(&mut c, &mut z); }
    for i in 0..16 { let [p, q] = e[at[i].0]; let mut v: [u32; 4] = std::array::from_fn(|k| { let (l, n) = if k < 3 { &c } else { &z }; blend(p[k] as i32, q[k] as i32, *n, l[i]) as u32 }); if turn > 0 { v.swap(3, turn - 1); } o[i] = u32::from_le_bytes(v.map(|v| v as u8)); }
}
/// Con decimales: cómo empieza, cuántos bits tiene el primer extremo y los demás, y dónde está cada bit de cada uno (w es el primero, y x, y, z los demás).
const SIX: [(u32, u32, [u32; 3], &str); 14] = [
    (0, 10, [5, 5, 5], "gy4by4bz4rw09gw09bw09rx04gz4gy03gx04bz0gz03bx04bz1by03ry04bz2rz04bz3"), (1, 7, [6, 6, 6], "gy5gz4gz5rw06bz0bz1by4gw06by5bz2gy4bw06bz3bz5bz4rx05gy03gx05gz03bx05by03ry05rz05"), (2, 11, [5, 4, 4], "rw09gw09bw09rx04rwAgy03gx03gwAbz0gz03bx03bwAbz1by03ry04bz2rz04bz3"), (6, 11, [4, 5, 4], "rw09gw09bw09rx03rwAgz4gy03gx04gwAgz03bx03bwAbz1by03ry03bz0bz2rz03gy4bz3"),
    (10, 11, [4, 4, 5], "rw09gw09bw09rx03rwAby4gy03gx03gwAbz0gz03bx04bwAby03ry03bz1bz2rz03bz4bz3"), (14, 9, [5, 5, 5], "rw08by4gw08gy4bw08bz4rx04gz4gy03gx04bz0gz03bx04bz1by03ry04bz2rz04bz3"), (18, 8, [6, 5, 5], "rw07gz4by4gw07bz2gy4bw07bz3bz4rx05gy03gx04bz0gz03bx04bz1by03ry05rz05"), (22, 8, [5, 6, 5], "rw07bz0by4gw07gy5gy4bw07gz5bz4rx04gz4gy03gx05gz03bx04bz1by03ry04bz2rz04bz3"),
    (26, 8, [5, 5, 6], "rw07bz1by4gw07by5gy4bw07bz5bz4rx04gz4gy03gx04bz0gz03bx05by03ry04bz2rz04bz3"), (30, 6, [6, 6, 6], "rw05gz4bz0bz1by4gw05gy5by5bz2gy4bw05gz5bz3bz5bz4rx05gy03gx05gz03bx05by03ry05rz05"), (3, 10, [10, 10, 10], "rw09gw09bw09rx09gx09bx09"), (7, 11, [9, 9, 9], "rw09gw09bw09rx08rwAgx08gwAbx08bwA"), (11, 12, [8, 8, 8], "rw09gw09bw09rx07rwBAgx07gwBAbx07bwBA"), (15, 16, [4, 4, 4], "rw09gw09bw09rx03rwFAgx03gwFAbx03bwFA"),
];
fn six(b: &[u8], sign: bool, o: &mut [[f32; 4]; 16]) {
    let mut take = bits(b); let mut m = take(2); if m > 1 { m |= take(3) << 2; } let Some(&(_, n, d, map)) = SIX.iter().find(|s| s.0 == m) else { return o.fill([0., 0., 0., 1.]) }; let mut e = [[0i32; 3]; 4]; let t = map.as_bytes(); let hex = |c: u8| (c as char).to_digit(16).unwrap_or(0); let mut i = 0;
    while i < t.len() { let (c, k, a) = (b"rgb".iter().position(|x| *x == t[i]).unwrap_or(0), (t[i + 1] - b'w') as usize, hex(t[i + 2])); let z = t.get(i + 3).filter(|c| !c.is_ascii_lowercase()).map(|c| hex(*c)); i += 3 + z.is_some() as usize; let z = z.unwrap_or(a); for j in 0..=a.abs_diff(z) { e[k][c] |= (take(1) as i32) << if z < a { a - j } else { a + j }; } }
    let ext = |v: i32, n: u32| v << (32 - n) >> (32 - n); let sets = if m & 3 == 3 { 1 } else { 2 }; let part = if sets > 1 { take(5) as usize } else { 0 }; let moved = m != 3 && m != 30; for c in 0..3 { if sign { e[0][c] = ext(e[0][c], n); } for k in 1..4 { if sign || moved { e[k][c] = ext(e[k][c], d[c]); } if moved { e[k][c] = (e[0][c] + e[k][c]) & ((1 << n) - 1); if sign { e[k][c] = ext(e[k][c], n); } } } }
    let open = |v: i32| if sign { if n > 15 { return v; } let a = v.abs(); let a = if a == 0 { 0 } else if a >= (1 << (n - 1)) - 1 { 0x7FFF } else { ((a << 15) + 0x4000) >> (n - 1) }; if v < 0 { -a } else { a } } else if n > 14 || v == 0 { v } else if v == (1 << n) - 1 { 0xFFFF } else { ((v << 16) + 0x8000) >> n }; let e = e.map(|e| e.map(open)); let w = if sets > 1 { 3 } else { 4 };
    for (i, o) in o.iter_mut().enumerate() { let (s, fix) = group(sets, part, i); let k = take(w - fix); *o = std::array::from_fn(|c| if c > 2 { 1. } else { let v = blend(e[s * 2][c], e[s * 2 + 1][c], w, k); half(if !sign { (v * 31 >> 6) as u16 } else if v < 0 { (-v * 31 >> 5) as u16 | 0x8000 } else { (v * 31 >> 5) as u16 }) }); }
}
/// Mete en la imagen un trozo hecho de bloques. Falso: faltan datos.
pub fn put(m: &mut Img, [x, y, z]: [usize; 3], [w, h, d]: [usize; 3], b: &[u8]) -> bool {
    let Some((size, kind)) = block(m.fmt) else { return false }; let (cols, rows) = (w.div_ceil(4), h.div_ceil(4)); if b.len() < cols * rows * d * size { return false; } let (keep, fill) = holds(m.fmt); let sign = matches!(m.fmt, 0x8DBC | 0x8DBE | 0x8E8E); let (mw, mh) = (m.w, m.h); let (mut c, mut f) = ([0u32; 16], [[0f32; 4]; 16]);
    for (n, b) in b.chunks_exact(size).take(cols * rows * d).enumerate() {
        match kind { 1 => dxt(b, false, &mut c), 2 => { dxt(&b[8..], true, &mut c); for (i, c) in c.iter_mut().enumerate() { *c = *c & 0xFF_FFFF | ((b[i / 2] >> (i % 2 * 4) & 15) as u32 * 17) << 24; } } 3 => { dxt(&b[8..], true, &mut c); for (c, a) in c.iter_mut().zip(ramp(b, false)) { *c = *c & 0xFF_FFFF | ((a * 255. + 0.5) as u32) << 24; } }
            4 | 5 => { let r = ramp(b, sign); let g = if kind == 5 { ramp(&b[8..], sign) } else { [0.; 16] }; for i in 0..16 { f[i] = [r[i], g[i], 0., 1.]; c[i] = (r[i] * 255. + 0.5) as u32 | ((g[i] * 255. + 0.5) as u32) << 8; } } 6 => six(b, sign, &mut f), _ => seven(b, &mut c) }
        let (i, j, k) = (n % cols, n / cols % rows, n / cols / rows); for q in 0..16 { let (px, py) = (x + i * 4 + q % 4, y + j * 4 + q / 4); if px >= mw || py >= mh { continue; } let at = ((z + k) * mh + py) * mw + px; match &mut m.px { Px::B(v) => v[at] = c[q] & keep | fill, Px::F(v) => v[at] = f[q], _ => return false } }
    } true
}
