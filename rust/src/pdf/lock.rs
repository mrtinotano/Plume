//! Los PDF cifrados: de RC4 de 40 bits a AES de 256. Muchos llevan la contraseña en blanco, solo para prohibir imprimir o copiar, y se abren sin más.
use super::{Bad, Dict, Doc, Ob};
use crate::csp::{sha256, sha512};

#[derive(Clone, Copy, PartialEq, Debug)] enum How { Plain, Rc4, Aes, /** la llave vale tal cual para todo */ Aes3 }
pub struct Lock { key: Vec<u8>, /** los flujos y los textos */ how: [How; 2], /** el objeto que lo explica, que va sin cifrar */ pub skip: u32, meta: bool }
const PAD: [u8; 32] = *b"\x28\xBF\x4E\x5E\x4E\x75\x8A\x41\x64\x00\x4E\x56\xFF\xFA\x01\x08\x2E\x2E\x00\xB6\xD0\x68\x3E\x80\x2F\x0C\xA9\xFE\x64\x53\x69\x7A";

impl Lock {
    pub fn new(doc: &Doc, e: &Dict, id: &[u8], pass: &[u8], skip: u32) -> Result<Lock, Bad> {
        let g = |k: &str| doc.at(e, k); let int = |k: &str, n: i64| g(k).int().unwrap_or(n); let (v, r) = (int("V", 0), int("R", 0)); if !g("Filter").is("Standard") || !matches!(v, 1..=5) || !(2..=6).contains(&r) { return Err(Bad::Strange); }
        let (o, u) = (g("O").str().to_vec(), g("U").str().to_vec()); let meta = !matches!(g("EncryptMetadata"), Ob::Bool(false)); let mut n = if v == 1 { 5 } else { (int("Length", 40) / 8).clamp(5, 16) as usize }; let mut how = [How::Rc4; 2];
        if v >= 4 {
            let cf = g("CF"); for (h, k) in how.iter_mut().zip(["StmF", "StrF"]) {
                let name = g(k); if name.nil() || name.is("Identity") { *h = How::Plain; continue; } let Some(c) = cf.dict().map(|d| doc.at(d, &String::from_utf8_lossy(name.name()))) else { return Err(Bad::Strange) }; let Some(c) = c.dict() else { return Err(Bad::Strange) };
                *h = match doc.at(c, "CFM").name() { b"V2" => How::Rc4, b"AESV2" => How::Aes, b"AESV3" => How::Aes3, b"None" => How::Plain, _ => return Err(Bad::Strange) }; if v == 4 { n = 16; if let (How::Rc4, Some(l)) = (*h, doc.at(c, "Length").int()) { n = (if l >= 40 { l / 8 } else { l }).clamp(5, 16) as usize; } }
            }
        }
        let key = if r >= 5 {
            if o.len() < 48 || u.len() < 48 { return Err(Bad::Broken); } let pass = &pass[..pass.len().min(127)]; let hash = |salt: &[u8], more: &[u8]| if r == 5 { sha256(&[pass, salt, more].concat()) } else { slow(pass, salt, more) }; let (own, open) = (&u[..48], |k: &[u8], e: &[u8]| cbc(&Aes::new(k), &[0; 16], &e[..e.len().min(32)]));
            if hash(&u[32..40], &[]) == u[..32] { open(&hash(&u[40..48], &[]), g("UE").str()) } else if hash(&o[32..40], own) == o[..32] { open(&hash(&o[40..48], own), g("OE").str()) } else { return Err(Bad::Locked); }
        } else {
            let p = int("P", 0) as i32; let pad = |s: &[u8]| -> Vec<u8> { s.iter().chain(&PAD).copied().take(32).collect() }; let spin = |mut h: [u8; 16]| { if r >= 3 { for _ in 0..50 { h = md5(&h[..n]); } } h };
            let make = |s: &[u8]| spin(md5(&[&pad(s)[..], &o[..o.len().min(32)], &p.to_le_bytes(), id, if r >= 4 && !meta { &[255; 4] } else { &[] }].concat()))[..n].to_vec(); let twist = |k: &[u8], i: u8| k.iter().map(|b| b ^ i).collect::<Vec<_>>();
            let right = |k: &[u8]| if r == 2 { rc4(k, &PAD) == u } else { let mut h = md5(&[&PAD[..], id].concat()).to_vec(); for i in 0..20 { h = rc4(&twist(k, i), &h); } u.len() >= 16 && h[..] == u[..16] };
            let mine = make(pass); if right(&mine) { mine } else { let mut h = md5(&pad(pass)); if r >= 3 { for _ in 0..50 { h = md5(&h); } } let mut s = o[..o.len().min(32)].to_vec(); for i in (0..if r == 2 { 1 } else { 20 }).rev() { s = rc4(&twist(&h[..n], i), &s); } let k = make(&s); if right(&k) { k } else { return Err(Bad::Locked); } }
        };
        Ok(Lock { key, how, skip, meta })
    }
    fn open(&self, how: How, b: &[u8], id: (u32, u16)) -> Vec<u8> {
        let key = |salt: &[u8]| { let (n, g) = (id.0.to_le_bytes(), id.1.to_le_bytes()); let h = md5(&[&self.key[..], &n[..3], &g, salt].concat()); h[..(self.key.len() + 5).min(16)].to_vec() };
        let aes = |k: &[u8]| { if b.len() < 32 { return vec![]; } let mut o = cbc(&Aes::new(k), &b[..16], &b[16..]); let n = o.last().copied().unwrap_or(0) as usize; if (1..=16).contains(&n) && n <= o.len() { o.truncate(o.len() - n); } o };
        match how { How::Plain => b.to_vec(), How::Rc4 => rc4(&key(&[]), b), How::Aes => aes(&key(b"sAlT")), How::Aes3 => aes(&self.key) }
    }
    pub fn text(&self, b: &[u8], id: (u32, u16)) -> Vec<u8> { self.open(self.how[1], b, id) }
    pub fn data(&self, b: &[u8], id: (u32, u16), d: &Dict) -> Vec<u8> {
        let own = [d.get("Filter")].into_iter().chain(d.get("Filter").list()).any(|f| f.is("Crypt")); if own || (!self.meta && d.get("Type").is("Metadata")) { return b.to_vec(); } self.open(self.how[0], b, id)
    }
}
/// La cuenta lenta de los de AES de 256 bits: cuesta a propósito, para que no se puedan probar contraseñas a miles.
fn slow(pass: &[u8], salt: &[u8], more: &[u8]) -> Vec<u8> {
    let mut k = sha256(&[pass, salt, more].concat()); let mut i = 0;
    loop {
        let mut e = [pass, &k, more].concat().repeat(64); let a = Aes::new(&k[..16]); let mut iv: [u8; 16] = k[16..32].try_into().unwrap(); for c in e.chunks_exact_mut(16) { for (c, v) in c.iter_mut().zip(iv) { *c ^= v; } a.seal(c); iv.copy_from_slice(c); }
        k = match e[..16].iter().map(|&b| b as u32).sum::<u32>() % 3 { 0 => sha256(&e), 1 => sha512(&e, 384), _ => sha512(&e, 512) }; i += 1; if i >= 64 && *e.last().unwrap() as i32 <= i - 32 { k.truncate(32); return k; }
    }
}

// ---------- las cuentas ----------
fn rc4(k: &[u8], b: &[u8]) -> Vec<u8> {
    let mut s: [u8; 256] = std::array::from_fn(|i| i as u8); let mut j = 0u8; for i in 0..256 { j = j.wrapping_add(s[i]).wrapping_add(k[i % k.len()]); s.swap(i, j as usize); }
    let (mut i, mut j) = (0u8, 0u8); b.iter().map(|c| { i = i.wrapping_add(1); j = j.wrapping_add(s[i as usize]); s.swap(i as usize, j as usize); c ^ s[s[i as usize].wrapping_add(s[j as usize]) as usize] }).collect()
}
pub fn md5(m: &[u8]) -> [u8; 16] {
    const R: [[u32; 4]; 4] = [[7, 12, 17, 22], [5, 9, 14, 20], [4, 11, 16, 23], [6, 10, 15, 21]]; let mut h = [0x6745_2301u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476]; let mut b = m.to_vec(); b.push(0x80); while b.len() % 64 != 56 { b.push(0); } b.extend((m.len() as u64 * 8).to_le_bytes());
    let k: [u32; 64] = std::array::from_fn(|i| ((i as f64 + 1.).sin().abs() * 4294967296.) as u32);
    for c in b.chunks_exact(64) {
        let w: [u32; 16] = std::array::from_fn(|i| u32::from_le_bytes(c[i * 4..i * 4 + 4].try_into().unwrap())); let [mut a, mut b, mut c, mut d] = h;
        for i in 0..64 { let (f, g) = match i / 16 { 0 => ((b & c) | (!b & d), i), 1 => ((d & b) | (!d & c), (5 * i + 1) % 16), 2 => (b ^ c ^ d, (3 * i + 5) % 16), _ => (c ^ (b | !d), 7 * i % 16) }; let t = a.wrapping_add(f).wrapping_add(k[i]).wrapping_add(w[g]); (a, d, c, b) = (d, c, b, b.wrapping_add(t.rotate_left(R[i / 16][i % 4]))); }
        for (h, v) in h.iter_mut().zip([a, b, c, d]) { *h = h.wrapping_add(v); }
    } let mut o = [0; 16]; for (o, h) in o.chunks_exact_mut(4).zip(h) { o.copy_from_slice(&h.to_le_bytes()); } o
}
const fn twice(v: u8) -> u8 { v << 1 ^ if v & 128 != 0 { 0x1B } else { 0 } }
const BOX: [u8; 256] = { let (mut s, mut p, mut q) = ([0u8; 256], 1u8, 1u8); loop { p ^= twice(p); q ^= q << 1; q ^= q << 2; q ^= q << 4; if q & 128 != 0 { q ^= 9; } s[p as usize] = q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4) ^ 0x63; if p == 1 { break; } } s[0] = 0x63; s };
const BACK: [u8; 256] = { let (mut s, mut i) = ([0u8; 256], 0); while i < 256 { s[BOX[i] as usize] = i as u8; i += 1; } s };
/// Cada letra ya cambiada y mezclada con las de su columna, al cifrar y al descifrar.
const TO: [u32; 256] = { let (mut t, mut i) = ([0u32; 256], 0); while i < 256 { let y = BOX[i]; let d = twice(y); t[i] = u32::from_be_bytes([d, y, y, d ^ y]); i += 1; } t };
const FROM: [u32; 256] = { let (mut t, mut i) = ([0u32; 256], 0); while i < 256 { let y = BACK[i]; let (a, b, c) = (twice(y), twice(twice(y)), twice(twice(twice(y)))); t[i] = u32::from_be_bytes([c ^ b ^ a, c ^ y, c ^ b ^ y, c ^ a ^ y]); i += 1; } t };
pub struct Aes { k: Vec<[u32; 4]>, d: Vec<[u32; 4]> }
impl Aes {
    pub fn new(key: &[u8]) -> Aes {
        let key = match key.len() { 24 => key, 32.. => &key[..32], _ => &key[..16] }; let n = key.len() / 4; let sub = |v: u32| u32::from_be_bytes(v.to_be_bytes().map(|b| BOX[b as usize])); let mut w: Vec<u32> = key.chunks_exact(4).map(|c| u32::from_be_bytes(c.try_into().unwrap())).collect(); let mut rc = 1u8;
        for i in n..4 * (n + 7) { let mut t = w[i - 1]; if i % n == 0 { t = sub(t.rotate_left(8)) ^ (rc as u32) << 24; rc = twice(rc); } else if n > 6 && i % n == 4 { t = sub(t); } w.push(w[i - n] ^ t); }
        let k: Vec<[u32; 4]> = w.chunks_exact(4).map(|c| c.try_into().unwrap()).collect(); let mix = |v: u32| (0..4).fold(0, |o, i| o ^ FROM[BOX[(v >> (24 - i * 8)) as usize & 255] as usize].rotate_right(i * 8)); let d = k.iter().map(|r| r.map(mix)).collect(); Aes { k, d }
    }
    pub fn go(&self, b: &mut [u8], back: bool) {
        let n = self.k.len() - 1; let mut s: [u32; 4] = std::array::from_fn(|i| u32::from_be_bytes(b[i * 4..i * 4 + 4].try_into().unwrap())); let first = &self.k[if back { n } else { 0 }]; for (s, k) in s.iter_mut().zip(first) { *s ^= k; } let step = if back { 3 } else { 1 };
        for r in 1..=n {
            let k = if r == n { &self.k[if back { 0 } else { n }] } else if back { &self.d[n - r] } else { &self.k[r] };
            s = std::array::from_fn(|c| (0..4).fold(k[c], |o, i| { let v = (s[(c + i * step) & 3] >> (24 - i * 8)) as usize & 255; o ^ if r == n { ((if back { BACK } else { BOX })[v] as u32) << (24 - i * 8) } else { (if back { &FROM } else { &TO })[v].rotate_right(i as u32 * 8) } }));
        } for (b, s) in b.chunks_exact_mut(4).zip(s) { b.copy_from_slice(&s.to_be_bytes()); }
    }
    pub fn seal(&self, b: &mut [u8]) { self.go(b, false); }
}
/// Descifra bloques encadenados.
pub fn cbc(a: &Aes, iv: &[u8], b: &[u8]) -> Vec<u8> { let mut o = b[..b.len() / 16 * 16].to_vec(); let mut last: &[u8] = iv; for (o, c) in o.chunks_exact_mut(16).zip(b.chunks_exact(16)) { a.go(o, true); for (o, l) in o.iter_mut().zip(last) { *o ^= l; } last = c; } o }

#[test] fn cifras() {
    let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02x}")).collect::<String>(); assert_eq!(hex(&md5(b"")), "d41d8cd98f00b204e9800998ecf8427e"); assert_eq!(hex(&md5(b"abc")), "900150983cd24fb0d6963f7d28e17f72"); assert_eq!(hex(&rc4(b"Key", b"Plaintext")), "bbf316e8d940af0ad3");
    let text: Vec<u8> = (0..16).map(|i| i * 0x11).collect(); for (n, want) in [(16, "69c4e0d86a7b0430d8cdb78070b4c55a"), (32, "8ea2b7ca516745bfeafc49904b496089")] { let a = Aes::new(&(0..n).collect::<Vec<u8>>()); let mut b = text.clone(); a.seal(&mut b); assert_eq!(hex(&b), want); a.go(&mut b, true); assert_eq!(b, text); }
}
