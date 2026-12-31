//! Cuentas de cifrado propias: huellas (SHA), AES, RSA y curvas. Las usan las páginas a través de `crypto.subtle`; las claves las guarda el guion, aquí solo se hacen cuentas.
// límite: no tardan siempre lo mismo, así que una página podría medir su propia clave, que ya tiene; la conexión segura del navegador no pasa por aquí
use crate::pdf::lock::Aes;

// ---------- huellas ----------
const K: [u64; 80] = [
    0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc, 0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b, 0xab1c5ed5da6d8118, 0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2, 0x72be5d74f27b896f, 0x80deb1fe3b1696b1, 0x9bdc06a725c71235, 0xc19bf174cf692694,
    0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65, 0x2de92c6f592b0275, 0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5, 0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4, 0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70,
    0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed, 0x53380d139d95b3df, 0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b, 0xa2bfe8a14cf10364, 0xa81a664bbc423001, 0xc24b8b70d0f89791, 0xc76c51a30654be30, 0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8, 0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8, 0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3, 0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec, 0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915, 0xc67178f2e372532b,
    0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178, 0x06f067aa72176fba, 0x0a637dc5a2c898a6, 0x113f9804bef90dae, 0x1b710b35131c471b, 0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c, 0x4cc5d4becb3e42b6, 0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817];
const H512: [u64; 8] = [0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1, 0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179];
const H384: [u64; 8] = [0xcbbb9d5dc1059ed8, 0x629a292a367cd507, 0x9159015a3070dd17, 0x152fecd8f70e5939, 0x67332667ffc00b31, 0x8eb44a8768581511, 0xdb0c2e0d64f98fa7, 0x47b5481dbefa4fa4];
/// Las dos familias son la misma cuenta con palabras de 32 o de 64 bits; las constantes de la corta son la mitad alta de las de la larga.
macro_rules! sha2 { ($f:ident, $t:ty, $w:literal, $rounds:literal, $k:expr, $a:expr, $b:expr, $c:expr, $d:expr) => {
    fn $f(h: &mut [$t; 8], b: &[u8]) {
        let mut w = [0 as $t; $rounds]; for (x, b) in w.iter_mut().zip(b.chunks_exact($w)) { *x = <$t>::from_be_bytes(b.try_into().unwrap()); }
        let r = |x: $t, n: [u32; 3], last: bool| x.rotate_right(n[0]) ^ x.rotate_right(n[1]) ^ if last { x >> n[2] } else { x.rotate_right(n[2]) }; for i in 16..$rounds { w[i] = w[i - 16].wrapping_add(r(w[i - 15], $c, true)).wrapping_add(w[i - 7]).wrapping_add(r(w[i - 2], $d, true)); }
        let mut s = *h; for i in 0..$rounds { let t1 = s[7].wrapping_add(r(s[4], $b, false)).wrapping_add((s[4] & s[5]) ^ (!s[4] & s[6])).wrapping_add($k(K[i])).wrapping_add(w[i]); let t2 = r(s[0], $a, false).wrapping_add((s[0] & s[1]) ^ (s[0] & s[2]) ^ (s[1] & s[2])); s = [t1.wrapping_add(t2), s[0], s[1], s[2], s[3].wrapping_add(t1), s[4], s[5], s[6]]; }
        for (h, s) in h.iter_mut().zip(s) { *h = h.wrapping_add(s); }
    }
} }
sha2!(short, u32, 4, 64, |k: u64| (k >> 32) as u32, [2, 13, 22], [6, 11, 25], [7, 18, 3], [17, 19, 10]);
sha2!(long, u64, 8, 80, |k: u64| k, [28, 34, 39], [14, 18, 41], [1, 8, 7], [19, 61, 6]);
fn old(h: &mut [u32; 5], b: &[u8]) {
    let mut w = [0u32; 80]; for (x, b) in w.iter_mut().zip(b.chunks_exact(4)) { *x = u32::from_be_bytes(b.try_into().unwrap()); } for i in 16..80 { w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1); } let [mut a, mut b, mut c, mut d, mut e] = *h;
    for (i, w) in w.iter().enumerate() { let (f, k) = match i / 20 { 0 => ((b & c) | (!b & d), 0x5A827999), 1 => (b ^ c ^ d, 0x6ED9EBA1), 2 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC), _ => (b ^ c ^ d, 0xCA62C1D6u32) }; let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(*w); (e, d, c, b, a) = (d, c, b.rotate_left(30), a, t); }
    for (h, v) in h.iter_mut().zip([a, b, c, d, e]) { *h = h.wrapping_add(v); }
}
/// Una huella a medias. `kind`: 1, 256, 384 o 512.
#[derive(Clone)] enum Sum { Old([u32; 5]), Short([u32; 8]), Long([u64; 8], usize) }
impl Sum {
    fn new(kind: i32) -> Sum { match kind { 1 => Sum::Old([0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0]), 384 => Sum::Long(H384, 48), 512 => Sum::Long(H512, 64), _ => Sum::Short(H512.map(|x| (x >> 32) as u32)) } }
    fn block(&self) -> usize { if let Sum::Long(..) = self { 128 } else { 64 } }
    fn eat(&mut self, b: &[u8]) { match self { Sum::Old(h) => old(h, b), Sum::Short(h) => short(h, b), Sum::Long(h, _) => long(h, b) } }
    /// Termina con `m`; `before`, lo que ya llevaba leído.
    fn end(mut self, m: &[u8], before: usize) -> Vec<u8> {
        let n = self.block(); let full = m.len() / n * n; for b in m[..full].chunks_exact(n) { self.eat(b); } let mut t = m[full..].to_vec(); t.push(0x80); while t.len() % n != n - n / 8 { t.push(0); } if n == 128 { t.extend([0; 8]); } t.extend(((before + m.len()) as u64 * 8).to_be_bytes()); for b in t.chunks_exact(n) { self.eat(b); }
        match self { Sum::Old(h) => h.iter().flat_map(|x| x.to_be_bytes()).collect(), Sum::Short(h) => h.iter().flat_map(|x| x.to_be_bytes()).collect(), Sum::Long(h, n) => { let mut o: Vec<u8> = h.iter().flat_map(|x| x.to_be_bytes()).collect(); o.truncate(n); o } }
    }
}
pub fn hash(kind: i32, m: &[u8]) -> Vec<u8> { Sum::new(kind).end(m, 0) }
/// Huella con clave (HMAC): guarda lo que ya se sabe de la clave para no repetirlo.
pub struct Mac(Sum, Sum);
impl Mac {
    pub fn new(kind: i32, key: &[u8]) -> Mac { let s = Sum::new(kind); let n = s.block(); let mut k = if key.len() > n { hash(kind, key) } else { key.to_vec() }; k.resize(n, 0); let half = |x: u8| { let mut s = s.clone(); s.eat(&k.iter().map(|b| b ^ x).collect::<Vec<_>>()); s }; Mac(half(0x36), half(0x5C)) }
    pub fn of(&self, m: &[u8]) -> Vec<u8> { let n = self.0.block(); let d = self.0.clone().end(m, n); self.1.clone().end(&d, n) }
}
/// PBKDF2: saca una clave de una contraseña con muchas vueltas.
pub fn stretch(kind: i32, pass: &[u8], salt: &[u8], turns: u32, len: usize) -> Vec<u8> {
    let m = Mac::new(kind, pass); let mut o = vec![]; let mut i = 1u32; while o.len() < len { let mut u = m.of(&[salt, &i.to_be_bytes()].concat()); let mut t = u.clone(); for _ in 1..turns { u = m.of(&u); for (t, u) in t.iter_mut().zip(&u) { *t ^= u; } } o.extend(t); i += 1; } o.truncate(len); o
}

// ---------- AES ----------
fn bump(c: &mut [u8; 16], bits: u32) { let v = u128::from_be_bytes(*c); let m = if bits >= 128 { !0 } else { (1u128 << bits) - 1 }; *c = ((v & !m) | (v.wrapping_add(1) & m)).to_be_bytes(); }
/// Va sumando uno a `c`, solo en sus últimos `bits`, y mezcla lo que sale con los datos.
fn ctr(a: &Aes, mut c: [u8; 16], bits: u32, b: &[u8]) -> Vec<u8> { let mut o = b.to_vec(); for l in o.chunks_mut(16) { let mut k = c; a.seal(&mut k); for (x, k) in l.iter_mut().zip(k) { *x ^= k; } bump(&mut c, bits); } o }
fn ghash(h: u128, parts: [&[u8]; 2]) -> u128 {
    let mut t = [0u128; 16]; t[8] = h; let half = |x: u128| x >> 1 ^ if x & 1 != 0 { 0xE1 << 120 } else { 0 }; for i in [4, 2, 1] { t[i] = half(t[i * 2]); } for i in 0..16usize { if !i.is_power_of_two() { t[i] = [1, 2, 4, 8].iter().filter(|&&k| i & k != 0).fold(0, |v, &k| v ^ t[k]); } }
    let low: [u128; 16] = std::array::from_fn(|i| (0..4).fold(i as u128, |x, _| half(x))); let mul = |x: u128| { let mut z = 0u128; for i in 0..32 { z = z >> 4 ^ low[(z & 15) as usize]; z ^= t[(x >> (i * 4)) as usize & 15]; } z };
    let mut y = 0; for p in parts { for b in p.chunks(16) { let mut l = [0; 16]; l[..b.len()].copy_from_slice(b); y = mul(y ^ u128::from_be_bytes(l)); } } mul(y ^ ((parts[0].len() as u128 * 8) << 64 | parts[1].len() as u128 * 8))
}
fn same(a: &[u8], b: &[u8]) -> bool { a.len() == b.len() && a.iter().zip(b).fold(0, |v, (a, b)| v | a ^ b) == 0 }
/// Con sello (GCM): al abrir, nada si no cuadra. El sello va detrás, de `tag` bytes.
pub fn gcm(key: &[u8], iv: &[u8], b: &[u8], aad: &[u8], tag: usize, open: bool) -> Option<Vec<u8>> {
    let a = Aes::new(key); let mut z = [0; 16]; a.seal(&mut z); let h = u128::from_be_bytes(z); let j: [u8; 16] = if iv.len() == 12 { let mut j = [0; 16]; j[..12].copy_from_slice(iv); j[15] = 1; j } else { ghash(h, [&[], iv]).to_be_bytes() }; let mut next = j; bump(&mut next, 32);
    let seal = |c: &[u8]| { let mut k = j; a.seal(&mut k); (ghash(h, [aad, c]) ^ u128::from_be_bytes(k)).to_be_bytes() }; if open { let (c, t) = b.split_at_checked(b.len().checked_sub(tag)?)?; same(&seal(c)[..tag], t).then(|| ctr(&a, next, 32, c)) } else { let mut c = ctr(&a, next, 32, b); let t = seal(&c); c.extend(&t[..tag]); Some(c) }
}
pub fn count(key: &[u8], c: &[u8], bits: u32, b: &[u8]) -> Option<Vec<u8>> { Some(ctr(&Aes::new(key), c.try_into().ok()?, bits, b)) }
/// Bloques encadenados, con el relleno de siempre al final.
pub fn cbc(key: &[u8], iv: &[u8], b: &[u8], open: bool) -> Option<Vec<u8>> {
    let a = Aes::new(key); let mut last: [u8; 16] = iv.try_into().ok()?; if open { if b.is_empty() || b.len() % 16 != 0 { return None; } let mut o = crate::pdf::lock::cbc(&a, iv, b); let n = *o.last()? as usize; if !(1..=16).contains(&n) || o[o.len() - n..].iter().any(|&x| x as usize != n) { return None; } o.truncate(o.len() - n); return Some(o); }
    let mut o = b.to_vec(); let n = 16 - o.len() % 16; o.extend(vec![n as u8; n]); for l in o.chunks_exact_mut(16) { for (x, k) in l.iter_mut().zip(last) { *x ^= k; } a.seal(l); last.copy_from_slice(l); } Some(o)
}
/// Envuelve una clave con otra (AES-KW).
pub fn wrap(key: &[u8], b: &[u8], open: bool) -> Option<Vec<u8>> {
    if b.len() % 8 != 0 || b.len() < 16 + open as usize * 8 { return None; } let k = Aes::new(key); let mut r: Vec<[u8; 8]> = b.chunks_exact(8).map(|c| c.try_into().unwrap()).collect(); let mut a = if open { r.remove(0) } else { [0xA6; 8] }; let n = r.len(); let mut l = [0; 16];
    let mut turn = |t: usize, i: usize| { let x = (t as u64).to_be_bytes(); if open { for (a, x) in a.iter_mut().zip(x) { *a ^= x; } } l[..8].copy_from_slice(&a); l[8..].copy_from_slice(&r[i]); k.go(&mut l, open); a.copy_from_slice(&l[..8]); r[i].copy_from_slice(&l[8..]); if !open { for (a, x) in a.iter_mut().zip(x) { *a ^= x; } } };
    if open { for t in (1..=n * 6).rev() { turn(t, (t - 1) % n); } if a != [0xA6; 8] { return None; } Some(r.concat()) } else { for t in 1..=n * 6 { turn(t, (t - 1) % n); } Some([&[a][..], &r].concat().concat()) }
}

// ---------- números enormes, siempre con el resto de dividir por uno impar ----------
type N = Vec<u64>;
fn add_to(a: &mut [u64], b: &[u64]) -> bool { let mut c = false; for (a, &b) in a.iter_mut().zip(b) { let (x, p) = a.overflowing_add(b); let (x, q) = x.overflowing_add(c as u64); *a = x; c = p | q; } c }
fn sub_to(a: &mut [u64], b: &[u64]) -> bool { let mut c = false; for (a, &b) in a.iter_mut().zip(b) { let (x, p) = a.overflowing_sub(b); let (x, q) = x.overflowing_sub(c as u64); *a = x; c = p | q; } c }
fn less(a: &[u64], b: &[u64]) -> bool { a.iter().rev().lt(b.iter().rev()) }
struct Mod { n: N, k: u64, /** el uno, y lo que hace falta para entrar */ one: N, rr: N }
impl Mod {
    /// De un número impar escrito de mayor a menor.
    fn new(b: &[u8]) -> Option<Mod> {
        let b = &b[b.iter().position(|&x| x != 0)?..]; if b.last()? & 1 == 0 || b.len() > 2048 || b == [1] { return None; } let n: N = b.rchunks(8).map(|c| c.iter().fold(0, |v, &x| v << 8 | x as u64)).collect(); let mut k = 1u64; for _ in 0..6 { k = k.wrapping_mul(2u64.wrapping_sub(n[0].wrapping_mul(k))); }
        let mut m = Mod { one: vec![0; n.len()], rr: vec![], k: k.wrapping_neg(), n }; let mut x = vec![0; m.n.len()]; x[0] = 1; for i in 0..m.n.len() * 128 { if i == m.n.len() * 64 { m.one.clone_from(&x); } x = m.add(&x, &x); } m.rr = x; Some(m)
    }
    fn add(&self, a: &[u64], b: &[u64]) -> N { let mut r = a.to_vec(); if add_to(&mut r, b) || !less(&r, &self.n) { sub_to(&mut r, &self.n); } r }
    fn sub(&self, a: &[u64], b: &[u64]) -> N { let mut r = a.to_vec(); if sub_to(&mut r, b) { add_to(&mut r, &self.n); } r }
    fn mul(&self, a: &[u64], b: &[u64]) -> N {
        let l = self.n.len(); let mut t = vec![0u64; l + 2];
        for &x in a { let mut c = 0u128; for j in 0..l { c += t[j] as u128 + x as u128 * b[j] as u128; t[j] = c as u64; c >>= 64; } c += t[l] as u128; t[l] = c as u64; t[l + 1] = (c >> 64) as u64; let m = t[0].wrapping_mul(self.k); c = (t[0] as u128 + m as u128 * self.n[0] as u128) >> 64; for j in 1..l { c += t[j] as u128 + m as u128 * self.n[j] as u128; t[j - 1] = c as u64; c >>= 64; } c += t[l] as u128; t[l - 1] = c as u64; t[l] = t[l + 1] + (c >> 64) as u64; }
        let over = t[l] != 0; t.truncate(l); if over || !less(&t, &self.n) { sub_to(&mut t, &self.n); } t
    }
    fn sq(&self, a: &[u64]) -> N { self.mul(a, a) }
    /// Entra un número cualquiera, de mayor a menor, y sale en la forma en la que se hacen las cuentas.
    fn load(&self, b: &[u8]) -> N { let mut x = vec![0; self.n.len()]; let mut w = x.clone(); for &c in b { for _ in 0..8 { x = self.add(&x, &x); } w[0] = c as u64; if !less(&w, &self.n) { for i in (0..8).rev() { let mut b = vec![0; self.n.len()]; b[0] = (c >> i & 1) as u64; w = self.add(&w, &w); w = self.add(&w, &b); } } x = self.add(&x, &w); } self.mul(&x, &self.rr) }
    fn plain(&self, a: &[u64]) -> N { let mut u = vec![0; self.n.len()]; u[0] = 1; self.mul(a, &u) }
    fn save(&self, a: &[u64], len: usize) -> Vec<u8> { let mut o: Vec<u8> = self.plain(a).iter().flat_map(|x| x.to_le_bytes()).collect(); o.resize(len, 0); o.reverse(); o }
    fn pow(&self, a: &[u64], e: &[u8]) -> N { let mut t = vec![self.one.clone()]; for i in 1..16 { t.push(self.mul(&t[i - 1], a)); } let mut r = self.one.clone(); for &b in e { for h in [b >> 4, b & 15] { for _ in 0..4 { r = self.sq(&r); } r = self.mul(&r, &t[h as usize]); } } r }
    /// El inverso, si el módulo es primo.
    fn inv(&self, a: &[u64]) -> N { let mut e = self.n.clone(); let mut two = vec![0; e.len()]; two[0] = 2; sub_to(&mut e, &two); let mut e: Vec<u8> = e.iter().flat_map(|x| x.to_le_bytes()).collect(); e.reverse(); self.pow(a, &e) }
}
pub fn powmod(b: &[u8], e: &[u8], n: &[u8]) -> Option<Vec<u8>> { let m = Mod::new(n)?; Some(m.save(&m.pow(&m.load(b), e), n.len())) }
/// Un primo de esos bits, con los dos de arriba puestos, que no se lleve mal con el exponente `e`.
pub fn prime(bits: usize, e: u64) -> Option<Vec<u8>> {
    if !(256..=2048).contains(&bits) || bits % 8 != 0 || e < 3 { return None; } let small: Vec<u64> = (3..4000u64).step_by(2).filter(|n| (3..).take_while(|d| d * d <= *n).all(|d| n % d != 0)).collect(); let mut b = vec![0; bits / 8];
    for _ in 0..200_000 {
        crate::plat::random(&mut b); b[0] |= 0xC0; *b.last_mut()? |= 1; let rest = |d: u64| b.iter().fold(0u128, |r, &x| (r << 8 | x as u128) % d as u128) as u64; if small.iter().any(|&d| rest(d) == 0) || rest(e) == 1 { continue; }
        let m = Mod::new(&b)?; let mut d = b.clone(); *d.last_mut()? -= 1; let less = m.load(&d); let mut s = 0; while d.last()? & 1 == 0 { let mut c = 0; for x in d.iter_mut() { let v = *x; *x = v >> 1 | c << 7; c = v & 1; } s += 1; }
        let ok = (0..12).all(|_| { let mut a = vec![0; bits / 8 - 1]; crate::plat::random(&mut a); a[0] |= 1; let mut x = m.pow(&m.load(&a), &d); if x == m.one || x == less { return true; } (1..s).any(|_| { x = m.sq(&x); x == less }) }); if ok { return Some(b); }
    } None
}

// ---------- curvas ----------
struct Curve { p: Mod, b: N, g: [N; 3], len: usize }
fn unhex(s: &str) -> Vec<u8> { let s = if s.len() % 2 == 1 { format!("0{s}") } else { s.into() }; (0..s.len() / 2).filter_map(|i| u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).ok()).collect() }
fn curve(id: i32) -> Option<Curve> {
    let (p, b, x, y) = match id {
        256 => ("ffffffff00000001000000000000000000000000ffffffffffffffffffffffff", "5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b", "6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296", "4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5"),
        384 => ("fffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000ffffffff", "b3312fa7e23ee7e4988e056be3f82d19181d9c6efe8141120314088f5013875ac656398d8a2ed19d2a85c8edd3ec2aef", "aa87ca22be8b05378eb1c71ef320ad746e1d3b628ba79b9859f741e082542a385502f25dbf55296c3a545e3872760ab7", "3617de4a96262c6f5d9e98bf9292dc29f8f41dbd289a147ce9da3113b5f0b8c00a60b1ce1d7e819d7a431d7c90ea0e5f"),
        521 => ("01ffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff", "0051953eb9618e1c9a1f929a21a0b68540eea2da725b99b315f3b8b489918ef109e156193951ec7e937b1652c0bd3bb1bf073573df883d2c34f1ef451fd46b503f00", "00c6858e06b70404e9cd9e3ecb662395b4429c648139053fb521f828af606b4d3dbaa14b5e77efe75928fe1dc127a2ffa8de3348b3c1856a429bf97e7e31c2e5bd66", "011839296a789a3bc0045c8a5fb42c7d1bd998f54449579b446817afbd17273e662c97ee72995ef42640c550b9013fad0761353c7086a272c24088be94769fd16650"),
        _ => return None,
    }; let p = unhex(p); let m = Mod::new(&p)?; let l = |s| m.load(&unhex(s)); Some(Curve { b: l(b), g: [l(x), l(y), m.one.clone()], len: p.len(), p: m })
}
impl Curve {
    fn dbl(&self, [x, y, z]: &[N; 3]) -> [N; 3] {
        let p = &self.p; let (d, g) = (p.sq(z), p.sq(y)); let b = p.mul(x, &g); let a = p.mul(&p.sub(x, &d), &p.add(x, &d)); let a = p.add(&a, &p.add(&a, &a)); let b4 = { let t = p.add(&b, &b); p.add(&t, &t) }; let x3 = p.sub(&p.sq(&a), &p.add(&b4, &b4));
        let z3 = p.sub(&p.sub(&p.sq(&p.add(y, z)), &g), &d); let g8 = { let t = p.sq(&g); let t = p.add(&t, &t); let t = p.add(&t, &t); p.add(&t, &t) }; let y3 = p.sub(&p.mul(&a, &p.sub(&b4, &x3)), &g8); [x3, y3, z3]
    }
    fn add(&self, a: &[N; 3], b: &[N; 3]) -> [N; 3] {
        let zero = |x: &N| x.iter().all(|&v| v == 0); if zero(&a[2]) { return b.clone(); } if zero(&b[2]) { return a.clone(); } let p = &self.p; let (z1, z2) = (p.sq(&a[2]), p.sq(&b[2])); let (u1, u2) = (p.mul(&a[0], &z2), p.mul(&b[0], &z1)); let (s1, s2) = (p.mul(&a[1], &p.mul(&b[2], &z2)), p.mul(&b[1], &p.mul(&a[2], &z1)));
        let (h, r) = (p.sub(&u2, &u1), p.sub(&s2, &s1)); if zero(&h) { return if zero(&r) { self.dbl(a) } else { [p.one.clone(), p.one.clone(), vec![0; p.n.len()]] }; } let hh = p.sq(&h); let h3 = p.mul(&h, &hh); let v = p.mul(&u1, &hh); let x = p.sub(&p.sub(&p.sq(&r), &h3), &p.add(&v, &v)); let y = p.sub(&p.mul(&r, &p.sub(&v, &x)), &p.mul(&s1, &h3)); [x, y, p.mul(&h, &p.mul(&a[2], &b[2]))]
    }
    fn times(&self, k: &[u8], q: &[N; 3]) -> [N; 3] { let o = [self.p.one.clone(), self.p.one.clone(), vec![0; self.p.n.len()]]; let mut t = vec![o.clone()]; for i in 1..16 { t.push(self.add(&t[i - 1], q)); } let mut r = o; for &b in k { for h in [b >> 4, b & 15] { for _ in 0..4 { r = self.dbl(&r); } r = self.add(&r, &t[h as usize]); } } r }
}
/// `k1` veces el punto de partida de la curva más `k2` veces `q` (sus dos coordenadas, que tienen que estar en ella). Nada si no lo está o si sale el infinito.
pub fn on_curve(id: i32, k1: &[u8], k2: &[u8], q: &[u8]) -> Option<Vec<u8>> {
    let c = curve(id)?; let p = &c.p; let mut r = c.times(k1, &c.g); if !q.is_empty() { if q.len() != c.len * 2 { return None; } let (x, y) = (p.load(&q[..c.len]), p.load(&q[c.len..])); if p.save(&x, c.len) != q[..c.len] || p.save(&y, c.len) != q[c.len..] { return None; } let t = p.add(&x, &p.add(&x, &x)); if p.sq(&y) != p.add(&p.sub(&p.mul(&p.sq(&x), &x), &t), &c.b) { return None; } r = c.add(&r, &c.times(k2, &[x, y, p.one.clone()])); }
    if r[2].iter().all(|&v| v == 0) { return None; } let i = p.inv(&r[2]); let i2 = p.sq(&i); let mut o = p.save(&p.mul(&r[0], &i2), c.len); o.extend(p.save(&p.mul(&r[1], &p.mul(&i, &i2)), c.len)); Some(o)
}
fn f255() -> Mod { let mut b = [0xFF; 32]; b[0] = 0x7F; b[31] = 0xED; Mod::new(&b).unwrap() }
fn flip(b: &[u8]) -> Vec<u8> { b.iter().rev().copied().collect() }
/// X25519: `k` veces `u`. Nada si sale cero.
pub fn x25519(k: &[u8], u: &[u8]) -> Option<Vec<u8>> {
    if k.len() != 32 || u.len() != 32 { return None; } let p = f255(); let mut k = k.to_vec(); k[0] &= 248; k[31] = k[31] & 127 | 64; let mut u = flip(u); u[0] &= 127; let x1 = p.load(&u); let (mut x2, mut z2, mut x3, mut z3, mut swap) = (p.one.clone(), vec![0; 4], x1.clone(), p.one.clone(), false); let a24 = p.load(&121665u32.to_be_bytes());
    for t in (0..255).rev() {
        let b = k[t / 8] >> (t % 8) & 1 != 0; if b != swap { std::mem::swap(&mut x2, &mut x3); std::mem::swap(&mut z2, &mut z3); } swap = b; let (a, b) = (p.add(&x2, &z2), p.sub(&x2, &z2)); let (aa, bb) = (p.sq(&a), p.sq(&b)); let e = p.sub(&aa, &bb); let (da, cb) = (p.mul(&p.sub(&x3, &z3), &a), p.mul(&p.add(&x3, &z3), &b));
        x3 = p.sq(&p.add(&da, &cb)); z3 = p.mul(&x1, &p.sq(&p.sub(&da, &cb))); x2 = p.mul(&aa, &bb); z2 = p.mul(&e, &p.add(&aa, &p.mul(&a24, &e)));
    } if swap { std::mem::swap(&mut x2, &mut x3); std::mem::swap(&mut z2, &mut z3); } let o = flip(&p.save(&p.mul(&x2, &p.inv(&z2)), 32)); o.iter().any(|&b| b != 0).then_some(o)
}
/// Ed25519: `k1` veces el punto de partida más `k2` veces `q`, que viene encogido, como el resultado. Los multiplicadores, de mayor a menor.
pub fn ed25519(k1: &[u8], k2: &[u8], q: &[u8]) -> Option<Vec<u8>> {
    let p = f255(); let num = |v: u32| p.load(&v.to_be_bytes()); let d = p.sub(&vec![0; 4], &p.mul(&num(121665), &p.inv(&num(121666)))); let d2 = p.add(&d, &d);
    let open = |b: &[u8]| -> Option<[N; 4]> {
        if b.len() != 32 { return None; } let mut y = flip(b); let odd = y[0] >> 7; y[0] &= 127; let yy = p.load(&y); if p.save(&yy, 32) != y { return None; } let y = yy; let y2 = p.sq(&y); let (u, v) = (p.sub(&y2, &p.one), p.add(&p.mul(&d, &y2), &p.one)); let v3 = p.mul(&p.sq(&v), &v); let v7 = p.mul(&p.sq(&v3), &v); let mut e = [0xFF; 32]; e[0] = 0x0F; e[31] = 0xFD; let mut x = p.mul(&p.mul(&u, &v3), &p.pow(&p.mul(&u, &v7), &e));
        let t = p.mul(&v, &p.sq(&x)); if t != u { if t != p.sub(&vec![0; 4], &u) { return None; } let mut e = [0xFF; 32]; e[0] = 0x1F; e[31] = 0xFB; x = p.mul(&x, &p.pow(&num(2), &e)); } let s = p.save(&x, 32); if s.iter().all(|&b| b == 0) && odd == 1 { return None; } if s[31] & 1 != odd { x = p.sub(&vec![0; 4], &x); } let t = p.mul(&x, &y); Some([x, y, p.one.clone(), t])
    };
    let add = |a: &[N; 4], b: &[N; 4]| { let (m, n) = (p.mul(&p.sub(&a[1], &a[0]), &p.sub(&b[1], &b[0])), p.mul(&p.add(&a[1], &a[0]), &p.add(&b[1], &b[0]))); let c = p.mul(&p.mul(&a[3], &d2), &b[3]); let z = p.mul(&a[2], &b[2]); let z = p.add(&z, &z); let (e, f, g, h) = (p.sub(&n, &m), p.sub(&z, &c), p.add(&z, &c), p.add(&n, &m)); [p.mul(&e, &f), p.mul(&g, &h), p.mul(&f, &g), p.mul(&e, &h)] };
    let zero = [vec![0; 4], p.one.clone(), p.one.clone(), vec![0; 4]]; let times = |k: &[u8], q: &[N; 4]| { let mut t = vec![zero.clone()]; for i in 1..16 { t.push(add(&t[i - 1], q)); } let mut r = zero.clone(); for &b in k { for h in [b >> 4, b & 15] { for _ in 0..4 { r = add(&r, &r); } r = add(&r, &t[h as usize]); } } r };
    let mut base = [0x66; 32]; base[0] = 0x58; let mut r = times(k1, &open(&base)?); if !q.is_empty() { r = add(&r, &times(k2, &open(q)?)); } let i = p.inv(&r[2]); let (x, y) = (p.save(&p.mul(&r[0], &i), 32), p.save(&p.mul(&r[1], &i), 32)); let mut o = flip(&y); o[31] |= (x[31] & 1) << 7; Some(o)
}

/// Contra los resultados de otra biblioteca (`datos/cifras.txt`), y lo que no tiene que valer.
#[cfg(test)] #[test] fn cuentas_de_cifrado() {
    let mut n = 0; for l in include_str!("datos/cifras.txt").lines() {
        let f: Vec<&str> = l.split(' ').collect(); let b = |i: usize| unhex(f[i].trim_start_matches('-')); let k = |i: usize| f[i].parse::<i32>().unwrap(); let want = b(f.len() - 1); let sum = |c: &Option<Vec<u8>>| c.clone().unwrap_or_default();
        let got = match f[0] {
            "hash" => Some(hash(k(1), &b(2))), "mac" => Some(Mac::new(k(1), &b(2)).of(&b(3))), "stretch" => Some(stretch(k(1), &b(2), &b(3), k(4) as u32, k(5) as usize)), "pow" => powmod(&b(1), &b(2), &b(3)), "curve" => on_curve(k(1), &b(2), &[], &[]), "x" => x25519(&b(1), &b(2)), "ed" => ed25519(&b(1), &b(2), &b(3)), "ecdh" => on_curve(k(1), &[], &b(2), &b(3)).map(|v| v[..v.len() / 2].to_vec()),
            "cbc" => { let c = cbc(&b(1), &b(2), &b(3), false); assert_eq!(cbc(&b(1), &b(2), &sum(&c), true), Some(b(3))); c } "ctr" => count(&b(1), &b(2), 128, &b(3)), "wrap" => { let c = wrap(&b(1), &b(2), false); assert_eq!(wrap(&b(1), &sum(&c), true), Some(b(2))); let mut m = sum(&c); m[3] ^= 1; assert!(wrap(&b(1), &m, true).is_none()); c }
            _ => { let c = gcm(&b(1), &b(2), &b(3), &b(4), 16, false); assert_eq!(gcm(&b(1), &b(2), &sum(&c), &b(4), 16, true), Some(b(3))); let mut m = sum(&c); m[0] ^= 1; assert!(gcm(&b(1), &b(2), &m, &b(4), 16, true).is_none() && gcm(&b(1), &b(2), &sum(&c), b"otro", 16, true).is_none()); c }
        }; assert_eq!(got, Some(want), "{}", &l[..l.len().min(300)]); n += 1;
    } assert!(n > 150, "{n}");
    let q = on_curve(256, &[5], &[], &[]).unwrap(); let mut bad = q.clone(); bad[40] ^= 1; assert!(on_curve(256, &[], &[3], &bad).is_none() && on_curve(256, &[], &[3], &q[..63]).is_none() && on_curve(256, &[], &[0], &q).is_none() && on_curve(256, &[], &[2], &q) == on_curve(256, &[10], &[], &[]) && on_curve(256, &[1], &[2], &q) == on_curve(256, &[11], &[], &[]) && on_curve(1, &[1], &[], &[]).is_none());
    assert!(x25519(&[9; 32], &[0; 32]).is_none() && ed25519(&[1], &[1], &[2; 31]).is_none() && powmod(&[2], &[3], &[8]).is_none() && powmod(&[2], &[3], &[0, 0]).is_none() && powmod(&[2], &[3], &[]).is_none() && gcm(&[0; 16], &[], &[1; 5], &[], 16, true).is_none() && cbc(&[0; 16], &[0; 16], &[1; 16], true).is_none());
    let (p, q) = (prime(512, 65537).unwrap(), prime(512, 65537).unwrap()); assert!(p != q && p[63] & 1 == 1 && p[0] >= 0xC0); let mut e = p.clone(); e[63] -= 1; let mut one = vec![0; 64]; one[63] = 1; assert_eq!(powmod(&[7], &e, &p), Some(one)); assert!(prime(100, 3).is_none() && prime(512, 1).is_none());
}
