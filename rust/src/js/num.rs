//! Números a texto y al revés, con las reglas de JavaScript.
use super::heap::Sr;

pub fn to_str(v: f64, radix: u32) -> String {
    if v.is_nan() { return "NaN".into(); } if v == 0. { return "0".into(); } if v.is_infinite() { return if v > 0. { "Infinity" } else { "-Infinity" }.into(); }
    if radix != 10 { return in_radix(v, radix); } if v.fract() == 0. && v.abs() < 1e15 { return (v as i64).to_string(); }
    let mut s = format!("{:e}", v.abs()); if s.len() > 17 { let n = s.find('e').unwrap_or(2); let t = format!("{:.*e}", n - 2, v.abs()); if t.parse() == Ok(v.abs()) { s = t; } }   /* en caso de empate, la cifra par */ let (m, e) = s.split_once('e').unwrap(); let d: String = m.chars().filter(|&c| c != '.').collect(); let n = e.parse::<i32>().unwrap() + 1; let k = d.len() as i32; let sg = if v < 0. { "-" } else { "" };
    if k <= n && n <= 21 { format!("{sg}{d}{}", "0".repeat((n - k) as usize)) } else if 0 < n && n <= 21 { format!("{sg}{}.{}", &d[..n as usize], &d[n as usize..]) } else if -6 < n && n <= 0 { format!("{sg}0.{}{d}", "0".repeat(-n as usize)) }
    else { exp_form(sg, &d, n - 1) }
}
fn exp_form(sg: &str, d: &str, e: i32) -> String { format!("{sg}{}{}{}e{}{}", &d[..1], if d.len() > 1 { "." } else { "" }, &d[1..], if e < 0 { "-" } else { "+" }, e.abs()) }
fn in_radix(v: f64, radix: u32) -> String {
    let dg = |d: u32| std::char::from_digit(d, radix).unwrap_or('0'); let r = radix as f64; let a = v.abs(); let mut int = a.floor(); let mut fr = a - int; let mut delta = (0.5 * (f64::from_bits(a.to_bits() + 1) - a)).max(f64::from_bits(1)); let mut f: Vec<u32> = vec![];
    if fr >= delta { loop { fr *= r; delta *= r; let d = fr as u32; f.push(d); fr -= d as f64; if (fr > 0.5 || (fr == 0.5 && d & 1 == 1)) && fr + delta > 1. { loop { match f.pop() { None => { int += 1.; break; } Some(d) if d + 1 < radix => { f.push(d + 1); break; } _ => {} } } break; } if fr < delta { break; } } }
    let mut i = vec![]; if int == 0. { i.push('0'); } while int > 0. { i.push(dg((int % r) as u32)); int = (int / r).floor(); } if v < 0. { i.push('-'); } let mut s: String = i.iter().rev().collect(); if !f.is_empty() { s.push('.'); s.extend(f.iter().map(|&d| dg(d))); } s
}
/// Redondea hacia fuera en los empates exactos, al contrario que Rust.
pub fn fixed(v: f64, d: usize) -> String {
    let a = v.abs(); let long = format!("{:.*}", d + 30, a); let cut = long.len() - 30; let mut s = format!("{a:.d$}"); if long[cut..].starts_with('5') && long[cut + 1..].bytes().all(|c| c == b'0') { s = bump(long[..cut].trim_end_matches('.')); } if v < 0. && s.bytes().any(|c| c.is_ascii_digit() && c != b'0') { s.insert(0, '-'); } s
}
fn bump(s: &str) -> String { let mut b = s.as_bytes().to_vec(); let mut i = b.len(); loop { if i == 0 { b.insert(0, b'1'); break; } i -= 1; if b[i] == b'.' { continue; } if b[i] == b'9' { b[i] = b'0'; } else { b[i] += 1; break; } } String::from_utf8(b).unwrap_or_default() }
/// `d` cifras tras la primera y el exponente; lo que queda justo a la mitad, hacia arriba.
fn sci(a: f64, d: usize) -> String {
    let quick = format!("{a:e}"); let (q, _) = quick.split_once('e').unwrap(); if d < 14 && (q.len() != d + 3 || !q.ends_with('5')) { return format!("{a:.d$e}"); }
    let long = format!("{a:.0$e}", d + 800); let (m, e) = long.split_once('e').unwrap(); let cut = m.len() - 800; if !m[cut..].starts_with('5') || !m[cut + 1..].bytes().all(|c| c == b'0') { return format!("{a:.d$e}"); }
    let m = bump(m[..cut].trim_end_matches('.')); if m.starts_with("10") { format!("1{}{}e{}", if d > 0 { "." } else { "" }, "0".repeat(d), e.parse::<i32>().unwrap_or(0) + 1) } else { format!("{m}e{e}") }
}
pub fn exponential(v: f64, d: Option<usize>) -> String { let s = match d { Some(d) => sci(v.abs(), d), None => format!("{:e}", v.abs()) }; let (m, e) = s.split_once('e').unwrap(); exp_form(if v < 0. { "-" } else { "" }, &m.replace('.', ""), e.parse().unwrap_or(0)) }
pub fn precision(v: f64, p: usize) -> String {
    if v == 0. { return if p > 1 { format!("0.{}", "0".repeat(p - 1)) } else { "0".into() }; } let s = sci(v.abs(), p - 1); let (m, e) = s.split_once('e').unwrap(); let e: i32 = e.parse().unwrap_or(0); let d = m.replace('.', ""); let sg = if v < 0. { "-" } else { "" };
    if e < -6 || e >= p as i32 { return exp_form(sg, &d, e); } if e == p as i32 - 1 { return format!("{sg}{d}"); } if e >= 0 { format!("{sg}{}.{}", &d[..e as usize + 1], &d[e as usize + 1..]) } else { format!("{sg}0.{}{d}", "0".repeat((-e - 1) as usize)) }
}
fn blank(c: u16) -> bool { matches!(c, 9..=13 | 32 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF) }
/// Extremos del texto sin los espacios de alrededor.
pub fn trim(s: Sr, start: bool, end: bool) -> (usize, usize) { let (mut a, mut b) = (0, s.len()); if start { while a < b && blank(s.at(a)) { a += 1; } } if end { while b > a && blank(s.at(b - 1)) { b -= 1; } } (a, b) }
pub fn parse(s: Sr) -> f64 {
    let (a, b) = trim(s, true, true); if a == b { return 0.; } if b - a > 400 { return f64::NAN; } let mut t = [0u8; 400]; for (i, c) in s.sub(a, b).iter().enumerate() { if c > 127 { return f64::NAN; } t[i] = c as u8; } let t = &t[..b - a];
    if t.len() > 2 && t[0] == b'0' { let r = match t[1] | 32 { b'x' => 16, b'o' => 8, b'b' => 2, _ => 0 }; if r > 0 { return if t[2..].iter().all(|&c| (c as char).is_digit(r)) { int(&t[2..], r) } else { f64::NAN }; } }
    let (n, end) = decimal(t); if end == t.len() { n } else { f64::NAN }
}
pub fn int(t: &[u8], r: u32) -> f64 { if r == 10 { return std::str::from_utf8(t).ok().and_then(|s| s.parse().ok()).unwrap_or(f64::NAN); } t.iter().fold(0., |v, &c| v * r as f64 + (c as char).to_digit(r).unwrap_or(0) as f64) }
/// Número decimal al principio y dónde acaba (0 si no hay).
pub fn decimal(t: &[u8]) -> (f64, usize) {
    let at = |i: usize| t.get(i).copied().unwrap_or(0); let mut i = 0; if at(0) == b'-' || at(0) == b'+' { i = 1; } if t[i..].starts_with(b"Infinity") { return (if at(0) == b'-' { f64::NEG_INFINITY } else { f64::INFINITY }, i + 8); }
    let s = i; while at(i).is_ascii_digit() { i += 1; } let mut n = i - s; if at(i) == b'.' { let q = i + 1; let mut j = q; while at(j).is_ascii_digit() { j += 1; } n += j - q; if n > 0 { i = j; } } if n == 0 { return (f64::NAN, 0); }
    if at(i) | 32 == b'e' { let mut j = i + 1; if at(j) == b'-' || at(j) == b'+' { j += 1; } if at(j).is_ascii_digit() { while at(j).is_ascii_digit() { j += 1; } i = j; } } (std::str::from_utf8(&t[..i]).unwrap_or("").parse().unwrap_or(f64::NAN), i)
}
pub fn i32_of(v: f64) -> i32 { let i = v as i32; if i as f64 == v { return i; } if !v.is_finite() { return 0; } let m = v.trunc() % 4294967296.; (if m < 0. { m + 4294967296. } else { m }) as u32 as i32 }
