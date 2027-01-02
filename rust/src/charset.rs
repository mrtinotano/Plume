//! Las codificaciones de texto de antes de Unicode, para leer y para escribir, como manda el estándar de la web (encoding.spec.whatwg.org).
//! Las tablas las hace `tools/charsets.py`; cada una se abre la primera vez que hace falta.
use crate::pics::le32;
use crate::util::*;
use std::collections::HashMap;
use std::sync::OnceLock;
static BIN: &[u8] = include_bytes!("datos/letras.bin");

/// Una codificación, por su sitio en la lista del estándar.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)] pub struct Charset(u8);
pub const UTF8: Charset = Charset(0);
#[derive(Clone, Copy, PartialEq, Debug)] enum Way { Utf8, Single(usize), Gbk, Gb, Big5, EucJp, Iso, Sjis, EucKr, Gone, Be, Le, User }
struct Info { name: &'static str, labels: Vec<&'static str>, way: Way }

// ---------- las tablas ----------
const JIS: usize = 0; const JIS2: usize = 1; const KR: usize = 2; const GB: usize = 3; const BIG5: usize = 4; const KATA: usize = 5; const SINGLE: usize = 6;
fn size(i: usize) -> usize { le32(BIN, 2 + i * 4).unwrap_or(0) as usize }
fn pieces() -> usize { u16::from_le_bytes([BIN[0], BIN[1]]) as usize }
fn piece(i: usize) -> Vec<u8> { let at = 2 + pieces() * 4 + (0..i).map(size).sum::<usize>(); crate::pics::unzip(&BIN[at..at + size(i)], "", 1 << 20).unwrap_or_default() }
fn list() -> &'static [Info] {
    static L: OnceLock<Vec<Info>> = OnceLock::new(); L.get_or_init(|| { let t: &'static str = Box::leak(String::from_utf8_lossy(&piece(0)).into_owned().into_boxed_str()); let mut one = SINGLE; t.lines().map(|l| { let mut w = l.split(' '); let name = w.next().unwrap_or("");
        let way = match name { "UTF-8" => Way::Utf8, "GBK" => Way::Gbk, "gb18030" => Way::Gb, "Big5" => Way::Big5, "EUC-JP" => Way::EucJp, "ISO-2022-JP" => Way::Iso, "Shift_JIS" => Way::Sjis, "EUC-KR" => Way::EucKr, "replacement" => Way::Gone, "UTF-16BE" => Way::Be, "UTF-16LE" => Way::Le, "x-user-defined" => Way::User, "ISO-8859-8-I" => Way::Single(one - 1), _ => { one += 1; Way::Single(one - 1) } }; Info { name, labels: w.collect(), way } }).collect() })
}
/// Las letras de una tabla por su posición; 0, ninguna.
fn table(i: usize) -> &'static [u32] {
    static T: [OnceLock<Vec<u32>>; 48] = [const { OnceLock::new() }; 48]; T[i].get_or_init(|| { let b = piece(i + 1); let n = b.len() / 2; let mut c = 0u16; let mut t: Vec<u32> = (0..n).map(|k| { c = c.wrapping_add(u16::from_le_bytes([b[k], b[n + k]])); c as u32 }).collect(); if i == BIG5 { for p in piece(pieces() - 1).chunks_exact(2) { t[u16::from_le_bytes([p[0], p[1]]) as usize] |= 0x20000; } } t })
}
fn at(i: usize, p: usize) -> u32 { table(i).get(p).copied().unwrap_or(0) }
/// Trozos de gb18030 con cuatro bytes: desde qué posición y desde qué letra.
fn ranges() -> &'static [(u32, u32)] { static R: OnceLock<Vec<(u32, u32)>> = OnceLock::new(); R.get_or_init(|| piece(pieces() - 2).chunks_exact(8).map(|c| (le32(c, 0).unwrap_or(0) as u32, le32(c, 4).unwrap_or(0) as u32)).collect()) }
/// Y al revés: en qué posición está cada letra. Si está repetida vale la primera, salvo unas pocas de Big5; Shift_JIS se salta un trozo.
fn back(w: Way) -> &'static HashMap<u32, u16> {
    static B: [OnceLock<HashMap<u32, u16>>; 5] = [const { OnceLock::new() }; 5]; let k = match w { Way::Sjis => 0, Way::EucKr => 1, Way::Gb | Way::Gbk => 2, Way::Big5 => 3, _ => 4 };
    B[k].get_or_init(|| { let mut m = HashMap::new(); for (p, &c) in table([JIS, KR, GB, BIG5, JIS][k]).iter().enumerate() { if c == 0 || k == 0 && (8272..8836).contains(&p) || k == 3 && p < 5024 { continue; } if k == 3 && matches!(c, 0x2550 | 0x255E | 0x2561 | 0x256A | 0x5341 | 0x5345) { m.insert(c, p as u16); } else { m.entry(c).or_insert(p as u16); } } m })
}

impl Charset {
    /// La que se llama así, o de alguna de sus otras maneras.
    pub fn of(s: &str) -> Option<Charset> { let s = s.trim_matches(['\t', '\n', '\x0c', '\r', ' ']).to_ascii_lowercase(); list().iter().position(|i| i.labels.contains(&&s[..])).map(|i| Charset(i as u8)) }
    pub fn name(self) -> &'static str { list()[self.0 as usize].name }
    fn way(self) -> Way { if self == UTF8 { Way::Utf8 } else { list()[self.0 as usize].way } }
    /// Con la que se escribe: no todas las que se leen valen.
    pub fn out(self) -> Charset { if matches!(self.way(), Way::Gone | Way::Be | Way::Le) { UTF8 } else { self } }

    /// Lo que pone ahí, y cuántos bytes se han leído: si puede venir más (`!last`), los que se quedan a medias esperan. `strict`: nada, si algo está mal.
    /// `st` es lo que hay que recordar entre un trozo y el siguiente; empieza en 0.
    pub fn read(self, s: &[u8], last: bool, strict: bool, st: &mut u8) -> Option<(String, usize)> {
        let w = self.way(); let mut o = String::with_capacity(s.len()); let mut i = 0;
        if w == Way::Utf8 { loop { match std::str::from_utf8(&s[i..]) { Ok(t) => { o.push_str(t); return Some((o, s.len())); } Err(e) => { let n = i + e.valid_up_to(); o.push_str(std::str::from_utf8(&s[i..n]).unwrap_or("")); if e.error_len().is_none() && !last { return Some((o, n)); } if strict { return None; } o.push('\u{FFFD}'); i = n + e.error_len().unwrap_or(s.len() - n); } } } }
        while i < s.len() {
            if !matches!(w, Way::Be | Way::Le | Way::Iso | Way::Gone) { let n = s[i..].iter().take_while(|&&c| c < 128).count(); if n > 0 { o.push_str(std::str::from_utf8(&s[i..i + n]).unwrap_or("")); i += n; continue; } }
            let (n, c) = match step(w, &s[i..], last, st) { Some(x) => x, None if last => (s.len() - i, NO), None => break };
            match c { NO => { if strict { return None; } o.push('\u{FFFD}') } NONE => {} c if c & TWO != 0 => o.extend([char::from_u32(c & 0xFFFF), char::from_u32(c >> 16 & 0x7FFF)].into_iter().flatten()), c => o.push(char::from_u32(c).unwrap_or('\u{FFFD}')) } i += n;
        } Some((o, i))
    }
    /// Un texto entero, sin su marca del principio.
    pub fn text(self, s: &[u8]) -> String { let n = if self == UTF8 { 3 * s.starts_with(b"\xEF\xBB\xBF") as usize } else { 2 * match self.way() { Way::Le => s.starts_with(b"\xFF\xFE"), Way::Be => s.starts_with(b"\xFE\xFF"), _ => false } as usize }; self.read(&s[n..], true, false, &mut 0).map_or(String::new(), |r| r.0) }
    /// Escribe el texto: `put` recibe los bytes de cada letra, o la letra que no existe en esta codificación.
    pub fn write(self, s: &str, put: &mut dyn FnMut(Result<&[u8], char>)) {
        let w = self.way(); let mut st = 0; if matches!(w, Way::Utf8 | Way::Gone | Way::Be | Way::Le) { return put(Ok(s.as_bytes())); }
        for ch in s.chars() {
            let c = ch as u32; if w == Way::Iso { iso(c, ch, &mut st, put); continue; } if c < 128 { put(Ok(&[c as u8])); continue; }
            let find = |c: u32| back(w).get(&c).map(|&p| p as usize); let c = if c == 0x2212 && matches!(w, Way::Sjis | Way::EucJp) { 0xFF0D } else { c }; let two = |a: usize, b: usize| Some([a as u8, b as u8]);
            let r = match w {
                Way::Single(t) => match table(t).iter().position(|&x| x == c) { Some(p) => { put(Ok(&[p as u8 + 128])); continue; } None => None }, Way::User => if (0xF780..0xF800).contains(&c) { put(Ok(&[(c - 0xF700) as u8])); continue; } else { None },
                Way::EucKr => find(c).and_then(|p| two(p / 190 + 0x81, p % 190 + 0x41)), Way::Big5 => find(c).and_then(|p| two(p / 157 + 0x81, p % 157 + if p % 157 < 0x3F { 0x40 } else { 0x62 })),
                Way::Sjis | Way::EucJp if c == 0xA5 || c == 0x203E => { put(Ok(&[if c == 0xA5 { 0x5C } else { 0x7E }])); continue; }
                Way::Sjis => if c == 0x80 { put(Ok(&[0x80])); continue; } else if (0xFF61..0xFFA0).contains(&c) { put(Ok(&[(c - 0xFF61 + 0xA1) as u8])); continue; } else { find(c).and_then(|p| two(p / 188 + if p / 188 < 0x1F { 0x81 } else { 0xC1 }, p % 188 + if p % 188 < 0x3F { 0x40 } else { 0x41 })) },
                Way::EucJp => if (0xFF61..0xFFA0).contains(&c) { two(0x8E, (c - 0xFF61 + 0xA1) as usize) } else { find(c).and_then(|p| two(p / 94 + 0xA1, p % 94 + 0xA1)) },
                _ => {
                    if c == 0x20AC && w == Way::Gbk { put(Ok(&[0x80])); continue; }
                    // las que cambiaron de sitio en 2022 se siguen escribiendo donde estaban
                    const OLD: [(u32, u16); 18] = [(0xE78D, 0xA6D9), (0xE78E, 0xA6DA), (0xE78F, 0xA6DB), (0xE790, 0xA6DC), (0xE791, 0xA6DD), (0xE792, 0xA6DE), (0xE793, 0xA6DF), (0xE794, 0xA6EC), (0xE795, 0xA6ED), (0xE796, 0xA6F3), (0xE81E, 0xFE59), (0xE826, 0xFE61), (0xE82B, 0xFE66), (0xE82C, 0xFE67), (0xE832, 0xFE6D), (0xE843, 0xFE7E), (0xE854, 0xFE90), (0xE864, 0xFEA0)];
                    if c == 0xE5E5 { None } else if let Some(x) = OLD.iter().find(|x| x.0 == c) { Some(x.1.to_be_bytes()) } else if let Some(p) = find(c) { two(p / 190 + 0x81, p % 190 + if p % 190 < 0x3F { 0x40 } else { 0x41 }) } else if w == Way::Gbk { None }
                    else { let p = if c == 0xE7C7 { 7457 } else { let r = ranges(); let (a, b) = r[r.partition_point(|x| x.1 <= c).max(1) - 1]; a + c - b }; put(Ok(&[(p / 12600) as u8 + 0x81, (p / 1260 % 10) as u8 + 0x30, (p / 10 % 126) as u8 + 0x81, (p % 10) as u8 + 0x30])); continue; }
                }
            }; match r { Some(b) => put(Ok(&b)), None => put(Err(ch)) }
        } if st != 0 { put(Ok(b"\x1B(B")); }
    }
    /// Lo mismo para una dirección: con `%XX` lo que diga `esc`, y `&#n;` lo que no se pueda escribir.
    pub fn percent(self, s: &str, esc: impl Fn(u8) -> bool, plus: bool, o: &mut String) {
        self.write(s, &mut |r| match r { Ok(b) => for &c in b { if c == b' ' && plus { o.push('+'); } else if c > 126 || esc(c) { o.push_str(&format!("%{c:02X}")); } else { o.push(c as char); } }, Err(c) => o.push_str(&format!("%26%23{}%3B", c as u32)) });
    }
    /// Y para mandar un formulario: lo que no se puede escribir va como `&#n;`.
    pub fn bytes(self, s: &str) -> Vec<u8> { let mut o = vec![]; self.write(s, &mut |r| match r { Ok(b) => o.extend_from_slice(b), Err(c) => o.extend_from_slice(format!("&#{};", c as u32).as_bytes()) }); o }
}
/// Dentro de ISO-2022-JP se cambia de letras a mitad de texto: 0 las corrientes, 1 las romanas de Japón, 2 las japonesas.
fn iso(c: u32, ch: char, st: &mut u8, put: &mut dyn FnMut(Result<&[u8], char>)) {
    fn go(st: &mut u8, to: u8, put: &mut dyn FnMut(Result<&[u8], char>)) { if *st != to { *st = to; put(Ok([b"\x1B(B", b"\x1B(J", b"\x1B$B"][to as usize])); } }
    if matches!(c, 14 | 15 | 27) { if *st == 2 { go(st, 0, put); } return put(Err('\u{FFFD}')); } if c < 128 { if *st != 1 || c == 0x5C || c == 0x7E { go(st, 0, put); } return put(Ok(&[c as u8])); }
    if c == 0xA5 || c == 0x203E { go(st, 1, put); return put(Ok(&[if c == 0xA5 { 0x5C } else { 0x7E }])); } let c = match c { 0x2212 => 0xFF0D, 0xFF61..0xFFA0 => at(KATA, c as usize - 0xFF61), c => c };
    match back(Way::Iso).get(&c) { Some(&p) => { go(st, 2, put); put(Ok(&[(p / 94) as u8 + 0x21, (p % 94) as u8 + 0x21])); } None => { if *st == 2 { go(st, 0, put); } put(Err(ch)); } }
}
/// Está mal; no sale nada; o salen dos letras, una encima de otra.
const NO: u32 = u32::MAX; const NONE: u32 = u32::MAX - 1; const TWO: u32 = 1 << 31;
/// La primera letra que hay ahí: cuántos bytes ocupa y cuál es. Nada: falta algo.
fn step(w: Way, s: &[u8], last: bool, st: &mut u8) -> Option<(usize, u32)> {
    let a = s[0] as usize; let hit = |c: u32| if c == 0 { NO } else { c }; let p = |ok: bool, t: usize, p: usize| if ok { at(t, p) } else { 0 };
    // si no hay letra y el segundo es de los corrientes, ese se vuelve a leer solo
    let pair = |b: usize, c: u32| (if c == 0 && b < 128 { 1 } else { 2 }, hit(c));
    Some(match w {
        Way::Single(t) => (1, if a < 128 { a as u32 } else { hit(at(t, a - 128)) }), Way::User => (1, 0xF700 + a as u32), Way::Gone => if *st == 0 { *st = 1; (s.len(), NO) } else { (s.len(), NONE) },
        Way::EucKr => { if !(0x81..0xFF).contains(&a) { return Some((1, NO)); } let b = *s.get(1)? as usize; pair(b, p((0x41..0xFF).contains(&b), KR, (a - 0x81) * 190 + b.wrapping_sub(0x41))) }
        Way::Big5 => { if !(0x81..0xFF).contains(&a) { return Some((1, NO)); } let b = *s.get(1)? as usize; let ok = (0x40..0x7F).contains(&b) || (0xA1..0xFF).contains(&b); let n = if ok { (a - 0x81) * 157 + b - if b < 0x7F { 0x40 } else { 0x62 } } else { 0 }; match n { 1133 => (2, TWO | 0x304 << 16 | 0xCA), 1135 => (2, TWO | 0x30C << 16 | 0xCA), 1164 => (2, TWO | 0x304 << 16 | 0xEA), 1166 => (2, TWO | 0x30C << 16 | 0xEA), _ => pair(b, p(ok, BIG5, n)) } }
        Way::Sjis => match a { 0x80 => (1, 0x80), 0xA1..0xE0 => (1, 0xFF61 - 0xA1 + a as u32), 0x81..0xA0 | 0xE0..0xFD => { let b = *s.get(1)? as usize; let ok = (0x40..0x7F).contains(&b) || (0x80..0xFD).contains(&b); let n = if ok { (a - if a < 0xA0 { 0x81 } else { 0xC1 }) * 188 + b - if b < 0x7F { 0x40 } else { 0x41 } } else { 0 }; if ok && (8836..10716).contains(&n) { (2, 0xE000 - 8836 + n as u32) } else { pair(b, p(ok, JIS, n)) } } _ => (1, NO) },
        Way::EucJp => { if !matches!(a, 0x8E | 0x8F | 0xA1..0xFF) { return Some((1, NO)); } let b = *s.get(1)? as usize; let hi = |x| (0xA1..0xFF).contains(&x); if a == 0x8E && (0xA1..0xE0).contains(&b) { return Some((2, 0xFF61 - 0xA1 + b as u32)); } if a == 0x8F && hi(b) { let c = *s.get(2)? as usize; let (n, r) = pair(c, p(hi(c), JIS2, (b - 0xA1) * 94 + c.wrapping_sub(0xA1))); return Some((n + 1, r)); } pair(b, p(a > 0x8F && hi(b), JIS, a.wrapping_sub(0xA1).wrapping_mul(94).wrapping_add(b.wrapping_sub(0xA1)))) }
        Way::Gbk | Way::Gb => {
            if a == 0x80 { return Some((1, 0x20AC)); } if a == 0xFF { return Some((1, NO)); } let b = *s.get(1)? as usize;
            if (0x30..0x3A).contains(&b) { let c = *s.get(2)? as usize; if !(0x81..0xFF).contains(&c) { return Some((1, NO)); } let d = *s.get(3)? as usize; if !(0x30..0x3A).contains(&d) { return Some((1, NO)); } let n = ((a - 0x81) * 12600 + (b - 0x30) * 1260 + (c - 0x81) * 10 + d - 0x30) as u32; return Some((4, if n > 39419 && n < 189000 || n > 1237575 { NO } else if n == 7457 { 0xE7C7 } else { let r = ranges(); let (x, y) = r[r.partition_point(|r| r.0 <= n).max(1) - 1]; y + n - x })); }
            let ok = (0x40..0x7F).contains(&b) || (0x80..0xFF).contains(&b); pair(b, p(ok, GB, (a - 0x81) * 190 + b.wrapping_sub(if b < 0x7F { 0x40 } else { 0x41 })))
        }
        Way::Be | Way::Le => { let u = |i: usize| Some(if w == Way::Be { u16::from_be_bytes([*s.get(i)?, *s.get(i + 1)?]) } else { u16::from_le_bytes([*s.get(i)?, *s.get(i + 1)?]) } as u32); let x = u(0)?; if x & 0xFC00 == 0xD800 { let y = u(2)?; if y & 0xFC00 == 0xDC00 { (4, 0x10000 + ((x & 0x3FF) << 10 | y & 0x3FF)) } else { (2, NO) } } else { (2, if x & 0xFC00 == 0xDC00 { NO } else { x }) } }
        // `st`: en qué letras está (0 corrientes, 1 romanas, 2 katakana, 3 japonesas) y, con el 4, si acaba de cambiar
        Way::Iso => {
            if a == 0x1B { let (b, c) = (s.get(1), s.get(2)); if !last && (b.is_none() || matches!(b, Some(0x24 | 0x28)) && c.is_none()) { return None; } let to = match (b, c) { (Some(0x28), Some(0x42)) => 0, (Some(0x28), Some(0x4A)) => 1, (Some(0x28), Some(0x49)) => 2, (Some(0x24), Some(0x40 | 0x42)) => 3, _ => { *st &= 3; return Some((1, NO)); } }; let twice = *st & 4 != 0; *st = to | 4; return Some((3, if twice { NO } else { NONE })); }
            let now = *st & 3; *st = now; match now { 2 => (1, if (0x21..0x60).contains(&a) { 0xFF61 - 0x21 + a as u32 } else { NO }), 3 => { if !(0x21..0x7F).contains(&a) { return Some((1, NO)); } let b = match s.get(1) { Some(&b) => b as usize, None if last => return Some((1, NO)), None => return None }; if b == 0x1B { (1, NO) } else { (2, hit(p((0x21..0x7F).contains(&b), JIS, (a - 0x21) * 94 + b.wrapping_sub(0x21)))) } } _ => (1, match a { 14 | 15 | 128.. => NO, 0x5C if now == 1 => 0xA5, 0x7E if now == 1 => 0x203E, _ => a as u32 }) }
        }
        Way::Utf8 => (1, NO),
    })
}

// ---------- en qué está escrita una página ----------
/// Lo que pone detrás de `charset=`.
fn said(s: &[u8]) -> Option<Charset> {
    let mut p = 0; loop { p = s.ifind(b"charset", p)? + 7; while s.at(p).is_ascii_whitespace() { p += 1; } if s.at(p) != b'=' { continue; } p += 1; while s.at(p).is_ascii_whitespace() { p += 1; } let q = s.at(p); let e = if q == b'"' || q == b'\'' { p += 1; s.findc(q, p)? } else { (p..s.len()).find(|&i| s[i].is_ascii_whitespace() || s[i] == b';').unwrap_or(s.len()) }; return Charset::of(&s[p..e].text()); }
}
/// Lo que dice la cabecera con que ha llegado.
pub fn header(ctype: &str) -> Option<Charset> { said(ctype.as_bytes()) }
/// La marca del principio del texto manda sobre todo lo demás.
pub fn mark(b: &[u8]) -> Option<Charset> { if b.starts_with(b"\xEF\xBB\xBF") { Some(UTF8) } else if b.starts_with(b"\xFE\xFF") { Charset::of("utf-16be") } else if b.starts_with(b"\xFF\xFE") { Charset::of("utf-16le") } else { None } }
/// La que dice la propia página en un `<meta>`. El estándar la busca en los primeros 1024 bytes y, si luego aparece otra, vuelve a empezar: aquí se sigue mirando, sin entrar en los guiones.
fn meta(b: &[u8]) -> Option<Charset> {
    if b.starts_with(b"<?xml") { let e = b.findc(b'>', 0)?; if let Some(p) = b[..e].find(b"encoding", 0) { let v = b[p + 8..e].trim_ascii_start().strip_prefix(b"=")?.trim_ascii_start(); let q = v.at(0); if q == b'"' || q == b'\'' { if let Some(c) = v[1..].findc(q, 0).and_then(|n| Charset::of(&v[1..n + 1].text())) { return Some(c.out()); } } } }
    let mut i = 0; let sp = |c: u8| matches!(c, 9 | 10 | 12 | 13 | 32); while i < b.len() {
        let Some(p) = b.findc(b'<', i) else { break }; i = p; let t = &b[i..]; if t.starts_with(b"<!--") { i = b.find(b"-->", i + 2)? + 3; continue; }
        let close = t.at(1) == b'/'; if !t.at(1 + close as usize).is_ascii_alphabetic() { if matches!(t.at(1), b'!' | b'/' | b'?') { i = b.findc(b'>', i)? + 1; } else { i += 1; } continue; }
        let n = t.iter().position(|&c| sp(c) || c == b'>').unwrap_or(t.len()); let tag = &t[1..n]; i += n; let is_meta = ieq(tag, b"meta"); let (mut http, mut cs, mut need, mut seen) = (false, None, None, vec![]);
        while let Some((k, v)) = attr(b, &mut i) { if !is_meta || seen.contains(&k) { continue; } match &k[..] { b"http-equiv" => http |= ieq(&v, b"content-type"), b"content" => if cs.is_none() && let Some(c) = said(&v) { cs = Some(c); need = Some(true); }, b"charset" => { cs = Charset::of(&v.text()); need = Some(false); } _ => {} } seen.push(k); }
        if is_meta && need.is_some_and(|n| !n || http) { if let Some(c) = cs { return Some(match c.way() { Way::User => Charset::of("windows-1252")?, Way::Be | Way::Le => UTF8, _ => c }); } }
        if i > 1024 && !close { for raw in [&b"script"[..], b"style", b"title", b"textarea"] { if ieq(tag, raw) { i = b.ifind(&[b"</", raw].concat(), i).unwrap_or(b.len()); } } } if ieq(tag, b"body") && i > 1024 { break; }
    } None
}
/// El siguiente atributo de una etiqueta: su nombre en minúsculas y lo que vale.
fn attr(b: &[u8], i: &mut usize) -> Option<(Vec<u8>, Vec<u8>)> {
    let sp = |c: u8| matches!(c, 9 | 10 | 12 | 13 | 32); while *i < b.len() && (sp(b[*i]) || b[*i] == b'/') { *i += 1; } if *i >= b.len() || b[*i] == b'>' { return None; }
    let s = *i; while *i < b.len() && !(b[*i] == b'=' && *i > s) && !sp(b[*i]) && !matches!(b[*i], b'/' | b'>') { *i += 1; } let k = b[s..*i].to_ascii_lowercase(); while sp(b.at(*i)) { *i += 1; } if b.at(*i) != b'=' { return Some((k, vec![])); } *i += 1; while sp(b.at(*i)) { *i += 1; }
    let q = b.at(*i); if q == b'"' || q == b'\'' { let s = *i + 1; let e = b.findc(q, s).unwrap_or(b.len()); *i = (e + 1).min(b.len()); return Some((k, b[s..e].to_ascii_lowercase())); } let s = *i; while *i < b.len() && !sp(b[*i]) && b[*i] != b'>' { *i += 1; } Some((k, b[s..*i].to_ascii_lowercase()))
}
/// Si nadie lo dice: UTF-8 si cuadra y, si no, la de Europa occidental.
fn guess(b: &[u8]) -> Charset { if !b.is_ascii() && std::str::from_utf8(b).is_ok() { UTF8 } else { Charset::of("windows-1252").unwrap_or(UTF8) } }
/// En qué está escrita una página, por este orden: su marca, la cabecera, lo que diga ella y la de la que la contiene.
pub fn of_page(b: &[u8], ctype: &str, up: Option<Charset>) -> Charset { mark(b).or_else(|| header(ctype)).or_else(|| meta(b)).or(up).unwrap_or_else(|| guess(b)) }
pub fn of_text(b: &[u8], ctype: &str) -> Charset { mark(b).or_else(|| header(ctype)).unwrap_or_else(|| guess(b)) }
/// En qué está escrito un documento de XML: si no lo dice nadie, en UTF-8.
pub fn of_xml(b: &[u8], ctype: &str) -> Charset { mark(b).or_else(|| header(ctype)).or_else(|| { let s = b.strip_prefix(b"<?xml")?; let s = &s[..s.find(b"?>", 0)?]; let v = s[s.find(b"encoding", 0)? + 8..].trim_ascii_start().strip_prefix(b"=")?.trim_ascii_start(); let q = *v.first()?; Charset::of(&v[1..].split(|&c| c == q).next()?.text()) }).map_or(UTF8, Charset::out) }
/// Lo que diga la propia hoja de estilo en su primera línea; si no dice nada, como la página.
pub fn of_sheet(b: &[u8], page: Charset) -> Charset { b.strip_prefix(b"@charset \"").and_then(|r| { let e = r[..r.len().min(100)].iter().position(|&c| c == b'"')?; (r.at(e + 1) == b';').then(|| Charset::of(&r[..e].text()))? }).map_or(page, Charset::out) }
/// Un guion, una hoja o una página, en UTF-8. `def`: en qué está si nadie dice otra cosa.
pub fn to_utf8(b: Vec<u8>, ctype: &str, def: Charset) -> Vec<u8> { let c = mark(&b).or_else(|| header(ctype)).unwrap_or(def); if c == UTF8 { utf8(b) } else { c.text(&b).into_bytes() } }
/// Lo que siempre está en UTF-8, diga lo que diga quien lo manda.
pub fn utf8(b: Vec<u8>) -> Vec<u8> { if !b.starts_with(b"\xEF\xBB\xBF") && std::str::from_utf8(&b).is_ok() { return b; } UTF8.text(&b).into_bytes() }

#[cfg(test)] #[test] fn codificaciones() {
    let c = |n: &str| Charset::of(n).unwrap(); let d = |n: &str, b: &[u8]| c(n).text(b); let e = |n: &str, s: &str| c(n).bytes(s);
    assert_eq!(c(" SJIS\n").name(), "Shift_JIS"); assert_eq!(c("latin1").name(), "windows-1252"); assert_eq!(c("utf8"), UTF8); assert!(Charset::of("nada").is_none() && Charset::of("").is_none()); assert_eq!(list().len(), 40); for i in list() { assert_eq!(i.labels.iter().filter_map(|l| Charset::of(l)).filter(|c| c.name() == i.name).count(), i.labels.len()); }
    assert_eq!(d("windows-1251", b"\xcf\xf0\xe8\xe2\xe5\xf2!"), "Привет!"); assert_eq!(d("windows-1250", b"\x9dabc\xea"), "ťabcę"); assert_eq!(d("koi8-r", b"\xf0"), "П"); assert_eq!(d("latin1", b"ma\xF1ana \x80"), "mañana €"); assert_eq!(d("iso-8859-8-i", b"\xe0"), "א"); assert_eq!(d("x-user-defined", b"a\xff"), "a\u{F7FF}");
    assert_eq!(d("sjis", b"\x93\xfa\x96\x7b\xb1a"), "日本ｱa"); assert_eq!(d("euc-jp", b"\xc6\xfc\xcb\xdc\x8e\xb1a\xa4\xa2\x8f\xb0\xa1"), "日本ｱaあ丂"); assert_eq!(d("gbk", b"\xd6\xd0\xce\xc4\x80\x81\x30\x81\x30"), "中文€\u{80}"); assert_eq!(d("big5", b"\xa4\xa4\x87\x40\x88\x62"), "中䏰Ê̄"); assert_eq!(d("euc-kr", b"\xc7\xd1\xb1\xdb"), "한글"); assert_eq!(d("iso-2022-jp", b"a\x1b$BF|K\\\x1b(B!\x1b(J\\"), "a日本!¥"); assert_eq!(d("gb18030", b"\x94\x39\xda\x33"), "💩");
    // lo que está mal: un rombo, y lo que se pueda leer de detrás no se pierde
    assert_eq!(d("sjis", b"\x81<\xff"), "\u{FFFD}<\u{FFFD}"); assert_eq!(d("euc-kr", b"\xc7"), "\u{FFFD}"); assert_eq!(d("big5", b"\x80\x81"), "\u{FFFD}\u{FFFD}"); assert_eq!(d("gb18030", b"\x81\x30\x81 "), "\u{FFFD}0\u{FFFD} "); assert_eq!(d("iso-2022-jp", b"\x1b$a\x0e"), "\u{FFFD}$a\u{FFFD}"); assert_eq!(d("utf-16le", b"a\0\0\xd8b\0c"), "a\u{FFFD}b\u{FFFD}"); assert_eq!(d("hz-gb-2312", b"abc"), "\u{FFFD}"); assert!(c("sjis").read(b"\x81<", true, true, &mut 0).is_none());
    for (n, s) in [("sjis", "日本ｱ¥‾−"), ("euc-jp", "日本ｱ−"), ("gbk", "中文€"), ("gb18030", "中💩\u{80}€"), ("big5", "中十"), ("euc-kr", "한글"), ("windows-1251", "Привет"), ("iso-2022-jp", "a日本b")] { let b = e(n, s); let want: String = s.chars().map(|c| match c { '¥' => '\\', '‾' => '~', '−' => '－', c => c }).collect(); assert_eq!(d(n, &b), want, "{n}"); let mut st = 0; let (mut o, mut rest) = (String::new(), vec![]); for (k, &x) in b.iter().enumerate() { rest.push(x); let (t, m) = c(n).read(&rest, k + 1 == b.len(), true, &mut st).unwrap(); o += &t; rest.drain(..m); } assert_eq!(o, want, "{n} a trozos"); }
    assert_eq!(e("sjis", "é"), b"&#233;"); assert_eq!(e("iso-2022-jp", "あé¥"), b"\x1b$B$\"\x1b(B&#233;\x1b(J\\\x1b(B"); let mut o = String::new(); c("euc-kr").percent("한 é", |c| c == b' ', false, &mut o); assert_eq!(o, "%C7%D1%20%26%23233%3B"); assert_eq!(c("utf-16").out(), UTF8);
    for (b, want) in [("<meta charset=euc-kr>", "EUC-KR"), ("<!-- <meta charset=big5> --><META http-equiv='Content-Type' content='text/html; charset=\"gbk\"'>", "GBK"), ("<meta content='text/html; charset=gbk'><meta charset='utf-16'>", "UTF-8"), ("<p a='<meta charset=big5>'>", "windows-1252"), ("<?xml version='1.0' encoding='euc-jp'?>", "EUC-JP"), ("ñ", "UTF-8"), ("<meta charset=nada><meta name=x charset=x-user-defined>", "windows-1252")] { assert_eq!(of_page(b.as_bytes(), "text/html", None).name(), want, "{b}"); }
    assert_eq!(of_page(b"\xFF\xFEa\0", "text/html; charset=big5", None).name(), "UTF-16LE"); assert_eq!(of_page(b"<meta charset=big5>", "text/html;charset='gbk'", None).name(), "GBK"); assert_eq!(of_page(b"a", "", Some(c("sjis"))).name(), "Shift_JIS");
}
