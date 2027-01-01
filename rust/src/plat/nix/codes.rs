//! Los textos de las webs antiguas, que no vienen en UTF-8. Windows los entiende él solo; para los demás sistemas están aquí las tablas (las hace `tools/codes.py`).
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

static PACK: &[u8] = include_bytes!("../../datos/signos.bin");
fn table(cp: u32) -> Option<&'static [u16]> {
    static T: Mutex<Option<HashMap<u32, &'static [u16]>>> = Mutex::new(None); let mut t = T.lock().unwrap_or_else(|e| e.into_inner()); let t = t.get_or_insert_default(); if let Some(l) = t.get(&cp) { return Some(l); }
    let mut b = PACK; while b.len() > 6 { let (k, n) = (u16::from_le_bytes([b[0], b[1]]) as u32, u32::from_le_bytes([b[2], b[3], b[4], b[5]]) as usize); if k == cp { let v: Vec<u16> = crate::pics::unzip(&b[6..6 + n], "deflate-raw", 1 << 20)?.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect(); let v: &'static [u16] = v.leak(); t.insert(cp, v); return Some(v); } b = &b[6 + n..]; } None
}
/// Los que en GB 18030 van con cuatro bytes: los que no caben en dos, por orden.
fn rest() -> &'static [u16] { static R: OnceLock<Vec<u16>> = OnceLock::new(); R.get_or_init(|| { let mut on = vec![false; 1 << 16]; for &c in table(54936).unwrap_or(&[]) { on[c as usize] = true; } (0x80..=0xFFFFu16).filter(|&c| !on[c as usize] && !(0xD800..0xE000).contains(&c)).collect() }) }
/// Ese texto, en esa página de códigos de Windows. Lo que no se entiende sale como un rombo.
pub fn decode(cp: u32, b: &[u8]) -> Option<String> {
    let (jp, cp) = (cp == 20932, match cp { 936 => 54936, 20932 => 932, c => c }); let t = table(cp)?; let mut o = String::with_capacity(b.len()); let mut i = 0; let fix = |c: u32| char::from_u32(c).filter(|&c| c != '\0').unwrap_or('\u{FFFD}'); let pair = |a: u8, b: u8| if a > 0x80 && a < 0xFF && b >= 0x40 && b < 0xFF { t[(a as usize - 0x81) * 191 + b as usize - 0x40] as u32 } else { 0 };
    while i < b.len() {
        let (a, n) = (b[i], b.get(i + 1).copied().unwrap_or(0)); i += 1; if a < 128 { o.push(a as char); continue; } if t.len() == 128 { o.push(fix(t[a as usize - 128] as u32)); continue; }
        let c = if jp { if a == 0x8E { i += 1; if (0xA1..=0xDF).contains(&n) { 0xFF61 + n as u32 - 0xA1 } else { 0 } } else if a == 0x8F { i += 2; 0 } else if a > 0xA0 && n > 0xA0 { i += 1; let (r, c) = (a - 0xA1, n - 0xA1); let l = r / 2 + if r < 62 { 0x81 } else { 0xC1 }; pair(l, if r % 2 == 0 { c + 0x40 + (c > 62) as u8 } else { c + 0x9F }) } else { 0 } }
            else if cp == 932 && (0xA1..=0xDF).contains(&a) { 0xFF61 + a as u32 - 0xA1 } else if cp == 54936 && n.is_ascii_digit() { let (x, y) = (b.get(i + 1).copied().unwrap_or(0), b.get(i + 2).copied().unwrap_or(0)); if x > 0x80 && y.is_ascii_digit() { i += 3; let k = (((a as usize - 0x81) * 10 + (n - 48) as usize) * 126 + x as usize - 0x81) * 10 + (y - 48) as usize; if k >= 189_000 { 0x10000 + (k - 189_000) as u32 } else { rest().get(k).map_or(0, |&c| c as u32) } } else { 0 } } else { let c = pair(a, n); if c != 0 || n >= 128 { i += 1; } c };
        o.push(fix(c));
    } Some(o)
}
#[cfg(test)] #[test] fn textos_antiguos() {
    let d = |cp, b: &[u8]| decode(cp, b).unwrap(); assert_eq!(d(1251, b"\xcf\xf0\xe8\xe2\xe5\xf2!"), "Привет!"); assert_eq!(d(1250, b"\x9dabc\xea"), "ťabcę"); assert_eq!(d(20866, b"\xf0"), "П"); assert_eq!(d(28605, b"\xa4"), "€");
    assert_eq!(d(932, b"\x93\xfa\x96\x7b\xb1a"), "日本ｱa"); assert_eq!(d(20932, b"\xc6\xfc\xcb\xdc\x8e\xb1a\xa4\xa2"), "日本ｱaあ"); assert_eq!(d(936, b"\xd6\xd0\xce\xc4"), "中文"); assert_eq!(d(54936, b"\x81\x30\x81\x30\x95\x32\x82\x36\xd6\xd0"), "\u{80}𠀀中"); assert_eq!(d(950, b"\xa4\xa4\xa4\xe5"), "中文"); assert_eq!(d(949, b"\xc7\xd1\xb1\xdb"), "한글"); assert_eq!((d(932, b"\x93"), d(949, b"\xffa"), decode(1, b"a")), ("\u{FFFD}".into(), "\u{FFFD}a".into(), None));
}
