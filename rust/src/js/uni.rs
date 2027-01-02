//! Las letras según Unicode: los conjuntos de `\p{...}`, cuáles son la misma en mayúscula y minúscula, y cuáles valen en un nombre.
//! Las tablas las hace `tools/unicode.py` con los archivos oficiales; dentro está explicado cómo van guardadas.
use std::sync::OnceLock;
static BIN: &[u8] = include_bytes!("../datos/unicode.bin");
pub const TOP: u32 = 0x10FFFF;
/// Letras, en trozos ordenados que no se tocan.
pub type Rs = Vec<(u32, u32)>;

// ---------- cuentas con conjuntos ----------
pub fn join(mut r: Rs) -> Rs { r.sort_unstable(); let mut n = 0; for i in 0..r.len() { let x = r[i]; if n > 0 && x.0 <= r[n - 1].1.saturating_add(1) { r[n - 1].1 = r[n - 1].1.max(x.1); } else { r[n] = x; n += 1; } } r.truncate(n); r }
pub fn not(l: &[(u32, u32)]) -> Rs { let mut r = vec![]; let mut a = 0; for &(x, y) in l { if x > a { r.push((a, x - 1)); } a = y + 1; } if a <= TOP { r.push((a, TOP)); } r }
pub fn and(a: &[(u32, u32)], b: &[(u32, u32)]) -> Rs { let (mut i, mut j, mut r) = (0, 0, vec![]); while i < a.len() && j < b.len() { let (x, y) = (a[i].0.max(b[j].0), a[i].1.min(b[j].1)); if x <= y { r.push((x, y)); } if a[i].1 < b[j].1 { i += 1; } else { j += 1; } } r }
pub fn has(l: &[(u32, u32)], c: u32) -> bool { l.get(l.partition_point(|r| r.1 < c)).is_some_and(|r| r.0 <= c) }

// ---------- las tablas ----------
fn num(i: &mut usize) -> u32 { let (mut v, mut s) = (0, 0); loop { let b = BIN[*i]; *i += 1; v |= (b as u32 & 127) << s; if b < 128 { return v; } s += 7; } }
fn word(i: usize) -> usize { u32::from_le_bytes([BIN[i], BIN[i + 1], BIN[i + 2], BIN[i + 3]]) as usize }
/// Dónde empieza lo que se llama así.
fn find(kind: &str, name: &str) -> Option<usize> {
    let mut i = 6; let body = i + word(2); while i < body { let k = BIN[i] as usize; let s = std::str::from_utf8(&BIN[i + 1..i + 1 + k]).unwrap_or(""); i += k + 5; let (t, l) = s.split_once('=').unwrap_or(("", s)); if t == kind && l.split('|').any(|x| x == name) { return Some(body + word(i - 4)); } } None
}
fn set(mut i: usize) -> Rs { let n = num(&mut i); let (mut at, mut r) = (0, vec![]); for k in 0..n { at += num(&mut i); if k % 2 == 0 { r.push((at, TOP)); } else if let Some(x) = r.last_mut() { x.1 = at - 1; } } r }
fn category(v: &str) -> Option<Rs> {
    let r = set(find("gc", v)?); if !r.is_empty() { return Some(r); }
    // los grupos no traen letras: son la suma de los suyos
    let l: &[&str] = match v { "L" | "Letter" => &["Lu", "Ll", "Lt", "Lm", "Lo"], "LC" | "Cased_Letter" => &["Lu", "Ll", "Lt"], "M" | "Mark" | "Combining_Mark" => &["Mn", "Mc", "Me"], "N" | "Number" => &["Nd", "Nl", "No"], "P" | "Punctuation" | "punct" => &["Pc", "Pd", "Ps", "Pe", "Pi", "Pf", "Po"], "S" | "Symbol" => &["Sm", "Sc", "Sk", "So"], "Z" | "Separator" => &["Zs", "Zl", "Zp"], _ => &["Cc", "Cf", "Cs", "Co", "Cn"] };
    Some(join(l.iter().filter_map(|x| find("gc", x)).flat_map(set).collect()))
}
/// Las letras de `\p{s}`.
pub fn prop(s: &str) -> Option<Rs> {
    match s.split_once('=') {
        Some(("General_Category" | "gc", v)) => category(v), Some(("Script" | "sc", v)) => find("sc", v).map(set), Some(("Script_Extensions" | "scx", v)) => { let (a, b) = (set(find("sc", v)?), set(find("scx", v)?)); Some(and(&join([&a[..], &b].concat()), &not(&and(&a, &b)))) } Some(_) => None,
        None => match s { "Any" => Some(vec![(0, TOP)]), "ASCII" => Some(vec![(0, 127)]), "Assigned" => category("Cn").map(|r| not(&r)), _ => find("", s).map(set).or_else(|| category(s)) },
    }
}
/// Los textos de `\p{s}` cuando es una propiedad de textos (los emojis de varias letras).
pub fn strings(s: &str) -> Option<Vec<Vec<u32>>> {
    const ALL: [&str; 6] = ["Basic_Emoji", "Emoji_Keycap_Sequence", "RGI_Emoji_Flag_Sequence", "RGI_Emoji_Tag_Sequence", "RGI_Emoji_Modifier_Sequence", "RGI_Emoji_ZWJ_Sequence"]; let l = if s == "RGI_Emoji" { &ALL[..] } else { std::slice::from_ref(ALL.iter().find(|x| **x == s)?) }; let mut r = vec![];
    for n in l { let mut i = find("str", n)?; let mut t: Vec<u8> = vec![]; for _ in 0..num(&mut i) { let (k, m) = (BIN[i] as usize, BIN[i + 1] as usize); t.truncate(k); t.extend_from_slice(&BIN[i + 2..i + 2 + m]); i += 2 + m; r.push(String::from_utf8_lossy(&t).chars().map(|c| c as u32).collect()); } } Some(r)
}

// ---------- mayúsculas y minúsculas ----------
/// Parejas (letra, la que las representa a todas), por la primera y por la segunda.
type Same = (Vec<(u32, u32)>, Vec<(u32, u32)>);
fn both(mut a: Vec<(u32, u32)>) -> Same { a.sort_unstable(); let mut b = a.clone(); b.sort_unstable_by_key(|x| (x.1, x.0)); (a, b) }
/// Sin las banderas `u` ni `v` se compara en mayúsculas; con ellas, con la tabla de Unicode.
pub fn upper(c: u32) -> u32 { if c < 128 { return if (97..123).contains(&c) { c - 32 } else { c }; } let Some(x) = char::from_u32(c) else { return c }; let mut u = x.to_uppercase(); match (u.next(), u.next()) { (Some(r), None) if r as u32 >= 128 => r as u32, _ => c } }
pub fn fold(c: u32) -> u32 { if c < 128 { return if (65..91).contains(&c) { c + 32 } else { c }; } let f = &same(true).0; f.binary_search_by_key(&c, |x| x.0).map_or(c, |i| f[i].1) }
fn same(uni: bool) -> &'static Same {
    static A: OnceLock<Same> = OnceLock::new(); static B: OnceLock<Same> = OnceLock::new();
    if !uni { return A.get_or_init(|| both((97..0x10000).map(|c| (c, upper(c))).filter(|x| x.0 != x.1).collect())); }
    B.get_or_init(|| { let mut i = find("", "fold").unwrap_or(0); let (mut at, mut r) = (0, vec![]); for _ in 0..num(&mut i) { at += num(&mut i); let (n, d) = (num(&mut i), num(&mut i)); let d = if d % 2 == 0 { d as i32 / 2 } else { -(d as i32 / 2) - 1 }; for k in 0..n / 2 { let c = at + k * (n % 2 + 1); r.push((c, (c as i32 + d) as u32)); } } both(r) })
}
/// ¿Hay otra letra que sea la misma que esta?
pub fn cased(c: u32, uni: bool) -> bool { if c < 128 { return (c as u8).is_ascii_alphabetic(); } let s = same(uni); s.0.binary_search_by_key(&c, |x| x.0).is_ok() || s.1.binary_search_by_key(&c, |x| x.1).is_ok() }
/// El conjunto con todas las que son la misma que alguna de las suyas.
pub fn close(r: Rs, uni: bool) -> Rs {
    let Some(&(_, top)) = r.last() else { return r }; let s = &same(uni).1; let (mut out, mut i) = (r.clone(), 0);
    while i < s.len() { let k = s[i].1; if top < 128 && k > 127 { break; } let e = i + s[i..].partition_point(|x| x.1 == k); if has(&r, k) || s[i..e].iter().any(|x| has(&r, x.0)) { out.push((k, k)); out.extend(s[i..e].iter().map(|x| (x.0, x.0))); } i = e; } join(out)
}

/// ¿Puede ir esta letra en un nombre, o empezarlo?
pub fn id(c: u32, start: bool) -> bool {
    if c < 128 { let b = c as u8; return b.is_ascii_alphabetic() || b == b'$' || b == b'_' || !start && b.is_ascii_digit(); } static T: OnceLock<[Rs; 2]> = OnceLock::new(); let t = T.get_or_init(|| ["ID_Start", "ID_Continue"].map(|n| prop(n).unwrap_or_default())); has(&t[!start as usize], c) || !start && matches!(c, 0x200C | 0x200D)
}
