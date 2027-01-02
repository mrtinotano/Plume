//! Las direcciones, como manda el estándar de la web (url.spec.whatwg.org). `net` se queda con lo que hace falta para pedirlas.
use crate::charset::{Charset, UTF8};
use std::net::Ipv6Addr;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Url { pub scheme: String, pub user: String, pub pass: String, pub host: Option<String>, pub port: Option<u16>, /** sus carpetas; en `data:` y compañía, un solo trozo sin barra */ pub path: Vec<String>, pub opaque: bool, pub query: Option<String>, pub frag: Option<String> }

pub fn special(s: &str) -> bool { matches!(s, "http" | "https" | "ws" | "wss" | "ftp" | "file") }
fn def_port(s: &str) -> Option<u16> { match s { "http" | "ws" => Some(80), "https" | "wss" => Some(443), "ftp" => Some(21), _ => None } }
// qué se escribe con `%` en cada parte
pub fn in_ctl(c: u8) -> bool { c < 32 || c > 126 }
pub fn in_frag(c: u8) -> bool { in_ctl(c) || b" \"<>`".contains(&c) }
pub fn in_query(c: u8) -> bool { in_ctl(c) || b" \"#<>".contains(&c) }
pub fn in_path(c: u8) -> bool { in_query(c) || b"?^`{}".contains(&c) }
pub fn in_user(c: u8) -> bool { in_path(c) || b"/:;=@[\\]|".contains(&c) }
/// Lo de un formulario: todo menos letras, números y cuatro signos.
pub fn in_form(c: u8) -> bool { !(c.is_ascii_alphanumeric() || b"*-._".contains(&c)) }
pub fn esc(s: &str, set: fn(u8) -> bool) -> String { let mut o = String::with_capacity(s.len()); for &c in s.as_bytes() { if set(c) { o.push_str(&format!("%{c:02X}")); } else { o.push(c as char); } } o }
pub fn unesc(s: &str) -> Vec<u8> { let b = s.as_bytes(); let (mut o, mut i) = (Vec::with_capacity(b.len()), 0); while i < b.len() { let h = |k: usize| b.get(i + k).and_then(|c| (*c as char).to_digit(16)); if b[i] == b'%' && let (Some(x), Some(y)) = (h(1), h(2)) { o.push((x * 16 + y) as u8); i += 3; } else { o.push(b[i]); i += 1; } } o }

/// ¿Empieza por la letra de un disco de Windows (`C:` o `C|`)?
fn drive(s: &str) -> bool { let b = s.as_bytes(); b.len() > 1 && b[0].is_ascii_alphabetic() && matches!(b[1], b':' | b'|') && (b.len() == 2 || matches!(b[2], b'/' | b'\\' | b'?' | b'#')) }
fn is_drive(s: &str) -> bool { s.len() == 2 && drive(s) }
fn dots(s: &str) -> u8 { let t = s.to_ascii_lowercase().replace("%2e", "."); if t == "." { 1 } else if t == ".." { 2 } else { 0 } }

impl Url {
    fn special(&self) -> bool { special(&self.scheme) }
    /// Con `auth`, también quién entra, si lo lleva.
    pub fn href(&self, auth: bool) -> String {
        let mut o = format!("{}:", self.scheme); match &self.host { Some(h) => { o += "//"; if auth && !(self.user.is_empty() && self.pass.is_empty()) { o += &self.user; if !self.pass.is_empty() { o.push(':'); o += &self.pass; } o.push('@'); } o += h; if let Some(p) = self.port { o += &format!(":{p}"); } } None => if !self.opaque && self.path.len() > 1 && self.path[0].is_empty() { o += "/."; } }
        o += &self.pathname(); if let Some(q) = &self.query { o.push('?'); o += q; } if let Some(f) = &self.frag { o.push('#'); o += f; } o
    }
    pub fn pathname(&self) -> String { if self.opaque { return self.path.concat(); } self.path.iter().fold(String::new(), |o, p| o + "/" + p) }
    pub fn origin(&self) -> String { match &self.scheme[..] { "blob" => parse(&self.pathname(), None, UTF8).filter(|u| matches!(&u.scheme[..], "http" | "https")).map_or("null".into(), |u| u.origin()), "http" | "https" | "ws" | "wss" | "ftp" => format!("{}://{}{}", self.scheme, self.host.as_deref().unwrap_or(""), self.port.map_or(String::new(), |p| format!(":{p}"))), _ => "null".into() } }
    fn shorten(&mut self) { if self.scheme == "file" && self.path.len() == 1 && is_drive(&self.path[0]) && self.path[0].ends_with(':') { return; } self.path.pop(); }
    /// Añade un camino a las carpetas que hay. `whole`: no acaba en `?` ni en `#`. Devuelve lo que queda.
    fn walk<'a>(&mut self, mut s: &'a str, whole: bool) -> &'a str {
        let sp = self.special(); loop {
            let e = s.find(|c| c == '/' || sp && c == '\\' || !whole && (c == '?' || c == '#')).unwrap_or(s.len()); let more = s[e..].starts_with(['/', '\\']); let mut p = esc(&s[..e], in_path);
            match dots(&p) { 2 => { self.shorten(); if !more { self.path.push(String::new()); } } 1 => if !more { self.path.push(String::new()); }, _ => { if self.scheme == "file" && self.path.is_empty() && is_drive(&p) { p.replace_range(1..2, ":"); } self.path.push(p); } }
            if !more { return &s[e..]; } s = &s[e + 1..];
        }
    }
    /// El principio del camino: con o sin barra.
    fn path_from<'a>(&mut self, s: &'a str) -> &'a str { if self.special() { return self.walk(s.strip_prefix(['/', '\\']).unwrap_or(s), false); } if s.is_empty() || s.starts_with(['?', '#']) { return s; } self.walk(s.strip_prefix('/').unwrap_or(s), false) }
    fn ask(&mut self, q: &str, cs: Charset) { let sp = self.special(); let cs = if sp && !self.scheme.starts_with("ws") { cs.out() } else { UTF8 }; let mut o = String::with_capacity(q.len()); if cs == UTF8 { o = if sp { esc(q, |c| in_query(c) || c == b'\'') } else { esc(q, in_query) }; } else { cs.percent(q, |c| in_query(c) || sp && c == b'\'', false, &mut o); } self.query = Some(o); }
    /// Lo de detrás del camino.
    fn tail(mut self, s: &str, cs: Charset) -> Option<Url> { let (q, f) = match s.split_once('#') { Some((q, f)) => (q, Some(f)), None => (s, None) }; if let Some(q) = q.strip_prefix('?') { self.ask(q, cs); } if let Some(f) = f { self.frag = Some(esc(f, in_frag)); } Some(self) }
    /// Sitio, puerto y quién entra; y lo que queda.
    fn sited<'a>(&mut self, s: &'a str) -> Option<&'a str> {
        let sp = self.special(); let e = s.find(|c| matches!(c, '/' | '?' | '#') || sp && c == '\\').unwrap_or(s.len()); let (mut a, rest) = s.split_at(e); let mut signed = false;
        if let Some((w, h)) = a.rsplit_once('@') { signed = true; if h.is_empty() { return None; } let (u, p) = w.split_once(':').unwrap_or((w, "")); self.user = esc(u, in_user); self.pass = esc(p, in_user); a = h; }
        let (h, p) = cut_port(a); if h.is_empty() && (sp || p.is_some() || signed) { return None; } self.host = Some(host(h, sp)?); if let Some(p) = p.filter(|p| !p.is_empty()) { if !p.bytes().all(|c| c.is_ascii_digit()) { return None; } self.put_port(p)?; } Some(rest)
    }
    fn put_port(&mut self, p: &str) -> Option<()> { let n = p.bytes().try_fold(0u32, |n, c| Some(n * 10 + (c - b'0') as u32).filter(|&n| n < 65536))? as u16; self.port = Some(n).filter(|_| def_port(&self.scheme) != Some(n)); Some(()) }
    fn no_auth(&self) -> bool { self.host.as_deref().unwrap_or("").is_empty() || self.scheme == "file" }
    /// Cambia una parte, como al escribir en `url.host` y compañía; si no vale, se queda como estaba.
    pub fn set(&mut self, what: &str, v: &str, cs: Charset) {
        let raw = v; let v: String = v.chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect(); let sp = self.special(); let digits = |s: &str| s[..s.bytes().take_while(u8::is_ascii_digit).count()].to_string();
        match what {
            "protocol" => { let s = v.split(':').next().unwrap_or("").to_ascii_lowercase(); if !scheme_ok(&s) || special(&s) != sp || s == "file" && (!self.user.is_empty() || !self.pass.is_empty() || self.port.is_some()) || self.scheme == "file" && self.host.as_deref().unwrap_or("").is_empty() { return; } self.scheme = s; if self.port == def_port(&self.scheme) { self.port = None; } }
            "username" => if !self.no_auth() { self.user = esc(&v, in_user); }, "password" => if !self.no_auth() { self.pass = esc(&v, in_user); },
            "host" | "hostname" => {
                if self.opaque { return; } let e = v.find(|c| matches!(c, '/' | '?' | '#') || sp && c == '\\').unwrap_or(v.len()); let a = &v[..e]; if self.scheme == "file" { if let Some(h) = host(a, true).or(a.is_empty().then(String::new)) { self.host = Some(if h == "localhost" { String::new() } else { h }); } return; }
                let (h, p) = cut_port(a); if p.is_some() && what == "hostname" { return; } if h.is_empty() && (sp || p.is_some() || !self.user.is_empty() || !self.pass.is_empty() || self.port.is_some()) { return; } let Some(h) = host(h, sp) else { return }; self.host = Some(h); if let Some(p) = p { let p = digits(p); if !p.is_empty() { self.put_port(&p); } }
            }
            "port" => if !self.no_auth() { if raw.is_empty() { self.port = None; } else { let p = digits(&v); if !p.is_empty() { self.put_port(&p); } } },
            "pathname" => if !self.opaque { self.path.clear(); if sp { self.walk(v.strip_prefix(['/', '\\']).unwrap_or(&v), true); } else if !v.is_empty() { self.walk(v.strip_prefix('/').unwrap_or(&v), true); } else if self.host.is_none() { self.path.push(String::new()); } },
            "search" => if v.is_empty() { self.query = None; } else { self.ask(v.strip_prefix('?').unwrap_or(&v), cs); },
            "hash" => self.frag = if v.is_empty() { None } else { Some(esc(v.strip_prefix('#').unwrap_or(&v), in_frag)) }, _ => {}
        }
    }
}
fn scheme_ok(s: &str) -> bool { s.as_bytes().first().is_some_and(u8::is_ascii_alphabetic) && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"+-.".contains(&c)) }
/// El puerto va detrás de los últimos dos puntos que no estén entre corchetes.
fn cut_port(a: &str) -> (&str, Option<&str>) { let mut deep = false; for (i, c) in a.char_indices() { match c { '[' => deep = true, ']' => deep = false, ':' if !deep => return (&a[..i], Some(&a[i + 1..])), _ => {} } } (a, None) }

/// Lee una dirección, sola o desde la página en la que está. `cs`: en qué está escrita esa página, que cambia lo de detrás de la interrogación.
pub fn parse(s: &str, base: Option<&Url>, cs: Charset) -> Option<Url> {
    let s = s.trim_matches(|c: char| c <= ' '); let clean: String; let s = if s.contains(['\t', '\n', '\r']) { clean = s.chars().filter(|c| !matches!(c, '\t' | '\n' | '\r')).collect(); &clean[..] } else { s };
    let skip = |s: &str| s.len() - s.trim_start_matches(['/', '\\']).len();
    if let Some((k, r)) = s.split_once(':').filter(|x| scheme_ok(x.0)) {
        let mut u = Url { scheme: k.to_ascii_lowercase(), ..Default::default() }; if u.scheme == "file" { return file(u, r, base, cs); }
        if u.special() { if let Some(b) = base.filter(|b| b.scheme == u.scheme && !r.starts_with("//")) { return relative(b, r, cs); } let r = u.sited(&r[skip(r)..])?; let r = u.path_from(r); return u.tail(r, cs); }
        if let Some(r) = r.strip_prefix("//") { let r = u.sited(r)?; let r = u.path_from(r); return u.tail(r, cs); } if r.starts_with('/') { let r = u.path_from(r); return u.tail(r, cs); }
        let e = r.find(['?', '#']).unwrap_or(r.len()); u.opaque = true; let mut p = esc(&r[..e], in_ctl); if e < r.len() && p.ends_with(' ') { p.pop(); p += "%20"; } u.path = vec![p]; return u.tail(&r[e..], cs);
    }
    let b = base?; if b.opaque { let f = s.strip_prefix('#')?; return Some(Url { frag: Some(esc(f, in_frag)), ..b.clone() }); } if b.scheme == "file" { return file(Url { scheme: "file".into(), ..Default::default() }, s, base, cs); } relative(b, s, cs)
}
fn relative(b: &Url, s: &str, cs: Charset) -> Option<Url> {
    let sp = b.special(); let sl = |c: Option<char>| c == Some('/') || sp && c == Some('\\'); let mut c = s.chars(); let (x, y) = (c.next(), c.next()); let mut u = Url { frag: None, ..b.clone() };
    if sl(x) && sl(y) { let r = if sp { s.trim_start_matches(['/', '\\']) } else { &s[2..] }; u = Url { scheme: u.scheme, ..Default::default() }; let r = u.sited(r)?; let r = u.path_from(r); return u.tail(r, cs); }
    if sl(x) { u.query = None; u.path.clear(); let r = u.walk(&s[1..], false); return u.tail(r, cs); } if s.is_empty() || s.starts_with('#') { return u.tail(s, cs); } u.query = None; if s.starts_with('?') { return u.tail(s, cs); } u.shorten(); let r = u.walk(s, false); u.tail(r, cs)
}
fn file(mut u: Url, s: &str, base: Option<&Url>, cs: Charset) -> Option<Url> {
    u.host = Some(String::new()); let b = base.filter(|b| b.scheme == "file"); let sl = |s: &str| s.starts_with(['/', '\\']);
    if sl(s) {
        let s = &s[1..]; if sl(s) { let s = &s[1..]; let e = s.find(['/', '\\', '?', '#']).unwrap_or(s.len()); if is_drive(&s[..e]) { let r = u.walk(s, false); return u.tail(r, cs); } if e > 0 { let h = host(&s[..e], true)?; if h != "localhost" { u.host = Some(h); } } let r = u.path_from(&s[e..]); return u.tail(r, cs); }
        if let Some(b) = b { u.host.clone_from(&b.host); if !drive(s) && let Some(d) = b.path.first().filter(|d| is_drive(d) && d.ends_with(':')) { u.path.push(d.clone()); } } let r = u.walk(s, false); return u.tail(r, cs);
    }
    if let Some(b) = b { u.host.clone_from(&b.host); u.path.clone_from(&b.path); u.query.clone_from(&b.query); if s.is_empty() || s.starts_with('#') { return u.tail(s, cs); } u.query = None; if s.starts_with('?') { return u.tail(s, cs); } if drive(s) { u.path.clear(); } else { u.shorten(); } }
    let r = u.walk(s, false); u.tail(r, cs)
}

// ---------- el sitio ----------
fn host(s: &str, sp: bool) -> Option<String> {
    if let Some(s) = s.strip_prefix('[') { return Some(format!("[{}]", v6(s.strip_suffix(']')?.parse().ok()?))); } let bad = |c: u8| b"\0\t\n\r #/:<>?@[\\]^|".contains(&c);
    if !sp { return (!s.bytes().any(bad)).then(|| esc(s, in_ctl)); }
    let d = String::from_utf8_lossy(&unesc(s)).into_owned(); let d = ascii(&d)?; if d.is_empty() || d.bytes().any(|c| bad(c) || c < 32 || c == b'%' || c == 127) { return None; } if numeric(&d) { return v4(&d); } Some(d)
}
/// Un dominio, con las letras que no son del inglés escritas como manda la red (punycode): también en pantalla, que evita suplantaciones.
pub fn ascii(d: &str) -> Option<String> {
    if d.is_ascii() { return Some(d.to_ascii_lowercase()); }
    crate::norm::site(d)
}
fn turn(mut d: u32, n: u32, first: bool) -> u32 { d = if first { d / 700 } else { d / 2 }; d += d / n; let mut k = 0; while d > 455 { d /= 35; k += 36; } k + 36 * d / (d + 38) }
/// Punycode (RFC 3492).
pub fn puny(s: &str) -> Option<String> {
    let cs: Vec<u32> = s.chars().map(|c| c as u32).collect(); let mut o: String = s.chars().filter(char::is_ascii).collect(); let b = o.len() as u32; if b > 0 { o.push('-'); } let (mut n, mut delta, mut bias, mut h) = (128u32, 0u32, 72u32, b);
    while (h as usize) < cs.len() {
        let m = *cs.iter().filter(|&&c| c >= n).min()?; delta = delta.checked_add((m - n).checked_mul(h + 1)?)?; n = m;
        for &c in &cs { if c < n { delta += 1; } if c != n { continue; } let (mut q, mut k) = (delta, 36u32); loop { let t = k.saturating_sub(bias).clamp(1, 26); let d = if q < t { q } else { t + (q - t) % (36 - t) }; o.push((if d < 26 { b'a' + d as u8 } else { b'0' + d as u8 - 26 }) as char); if q < t { break; } q = (q - t) / (36 - t); k += 36; } bias = turn(delta, h + 1, h == b); delta = 0; h += 1; } delta += 1; n += 1;
    } Some(format!("xn--{o}"))
}
pub fn unpuny(s: &str) -> Option<String> {
    let (a, r) = s.rsplit_once('-').unwrap_or(("", s)); let mut o: Vec<char> = a.chars().collect(); let (mut n, mut i, mut bias) = (128u32, 0u32, 72u32); let mut it = r.bytes().peekable();
    while it.peek().is_some() { let (was, mut w, mut k) = (i, 1u32, 36u32); loop { let d = match it.next()? { c @ b'a'..=b'z' => c - b'a', c @ b'0'..=b'9' => c - b'0' + 26, _ => return None } as u32; i = i.checked_add(d.checked_mul(w)?)?; let t = k.saturating_sub(bias).clamp(1, 26); if d < t { break; } w = w.checked_mul(36 - t)?; k += 36; } let m = o.len() as u32 + 1; bias = turn(i - was, m, was == 0); n = n.checked_add(i / m)?; i %= m; o.insert(i as usize, char::from_u32(n)?); i += 1; } Some(o.into_iter().collect())
}
/// Un número de los que valen en una dirección: también en octal y en hexadecimal.
fn number(s: &str) -> Option<u64> { if s.is_empty() { return None; } let (t, r) = if let Some(t) = s.strip_prefix("0x").or(s.strip_prefix("0X")) { (t, 16) } else if s.len() > 1 && s.starts_with('0') { (&s[1..], 8) } else { (s, 10) }; if t.is_empty() { return Some(0); } if !t.chars().all(|c| c.is_digit(r)) { return None; } Some(u64::from_str_radix(t, r).unwrap_or(u64::MAX)) }
fn numeric(d: &str) -> bool { let d = d.strip_suffix('.').unwrap_or(d); let l = d.rsplit('.').next().unwrap_or(""); !l.is_empty() && l.bytes().all(|c| c.is_ascii_digit()) || number(l).is_some() }
fn v4(d: &str) -> Option<String> {
    let l: Vec<u64> = d.strip_suffix('.').unwrap_or(d).split('.').map(number).collect::<Option<_>>()?; let (&z, h) = l.split_last()?; if l.len() > 4 || h.iter().any(|&n| n > 255) || z >= 256u64.pow(5 - l.len() as u32) { return None; } let n = h.iter().enumerate().fold(z, |n, (i, &x)| n + (x << (24 - 8 * i))) as u32; Some(std::net::Ipv4Addr::from(n).to_string())
}
fn v6(a: Ipv6Addr) -> String {
    let s = a.segments(); let mut best = (0, 0); let mut i = 0; while i < 8 { let n = s[i..].iter().take_while(|&&x| x == 0).count(); if n > best.1 && n > 1 { best = (i, n); } i += n.max(1); } let hex = |l: &[u16]| l.iter().map(|x| format!("{x:x}")).collect::<Vec<_>>().join(":"); if best.1 == 0 { hex(&s) } else { format!("{}::{}", hex(&s[..best.0]), hex(&s[best.0 + best.1..])) }
}

#[cfg(test)] #[test] fn direcciones_del_estandar() {
    let p = |s: &str, b: &str| { let b = (!b.is_empty()).then(|| parse(b, None, UTF8).unwrap()); parse(s, b.as_ref(), UTF8).map_or("mal".to_string(), |u| u.href(true)) };
    for (s, b, w) in [("http://example\t.\norg", "", "http://example.org/"), ("http://user:pass@foo:21/bar;par?b#c", "", "http://user:pass@foo:21/bar;par?b#c"), ("https:foo.com", "", "https://foo.com/"), ("http:foo.com", "http://a.org/foo/bar", "http://a.org/foo/foo.com"), ("  \x1f \t :foo.com \n", "http://a.org/foo/bar", "http://a.org/foo/:foo.com"), ("http://f:00000000000080/c", "", "http://f/c"), ("http://f:b/c", "", "mal"), ("http://f:65536/c", "", "mal"), ("http://f: 21 / b ? d # e ", "", "mal"), ("http://[1::2]:3:4", "", "mal"), ("http://[::1.2.3.4]/", "", "http://[::102:304]/"), ("http://[1:0:0:2:0:0:0:3]", "", "http://[1:0:0:2::3]/"), ("file:///C|/m/", "", "file:///C:/m/"), ("/c:/foo/bar", "file:///c:/baz/qux", "file:///c:/foo/bar"), ("/x", "file:///c:/baz/qux", "file:///c:/x"), ("../../..", "file:///C:/a/b", "file:///C:/"), ("//C|/x", "file:///tmp/a", "file:///C:/x"), ("file://localhost/x", "", "file:///x"), ("file:..", "http://a.com", "file:///"), ("mailto:/../", "", "mailto:/"), ("javascript:/../x", "", "javascript:/x"), ("data:text/html,test#test", "", "data:text/html,test#test"), ("data: a b #x", "", "data: a b%20#x"), ("#x", "about:blank", "about:blank#x"), ("x", "about:blank", "mal"), ("http://0x7f.1/", "", "http://127.0.0.1/"), ("http://256.256.256.256", "", "mal"), ("http://1.2.3.08", "", "mal"), ("http://4294967295", "", "http://255.255.255.255/"), ("http://foo.0x4", "", "mal"), ("http://GOO\u{200b}\u{2060}\u{feff}goo.com", "", "http://googoo.com/"), ("http://ＧＯ.com", "", "http://go.com/"), ("http://a%C3%B1o.es", "", "http://xn--ao-zja.es/"), ("http://a%41.com", "", "http://aa.com/"), ("http://a%00.com", "", "mal"), ("non-special://test:@test/x", "", "non-special://test@test/x"), ("web+demo:/.//not-a-host/", "", "web+demo:/.//not-a-host/"), ("web+demo:/..//x", "", "web+demo:/.//x"), ("a:/b/../c", "", "a:/c"), ("//x/y", "a:b/c", "mal"), ("x://h/a b?c'd#e`f", "", "x://h/a%20b?c'd#e%60f"), ("http://h/a'b?c'd", "", "http://h/a'b?c%27d"), ("http://h/%2e%2E/x/%2e", "", "http://h/x/"), ("http:\\\\x:80\\a", "", "http://x/a"), ("?q", "http://a/b?c#d", "http://a/b?q"), ("", "http://a/b?c#d", "http://a/b?c"), ("http://@/x", "", "mal"), ("http://::@c@d:2", "", "http://:%3A%40c@d:2/"), ("http://xn--a.ß", "", "mal")] { assert_eq!(p(s, b), w, "{s:?} desde {b:?}"); }
    assert_eq!(parse("?한 é'", Some(&parse("http://a/b", None, UTF8).unwrap()), Charset::of("euc-kr").unwrap()).unwrap().href(true), "http://a/b?%C7%D1%20%26%23233%3B%27"); assert_eq!(parse("blob:https://a.com:443/x", None, UTF8).unwrap().origin(), "https://a.com");
    for (u, k, v, w) in [("a://example.net", "protocol", "b", "b://example.net"), ("http://x:443", "protocol", "https:foo", "https://x/"), ("http://x/", "protocol", "b", "http://x/"), ("file://h/", "protocol", "http", "http://h/"), ("http://x/", "username", "me@", "http://me%40@x/"), ("file:///x", "username", "a", "file:///x"), ("http://x:8080/p", "host", "y:90/z", "http://y:90/p"), ("http://x:8080/p", "host", "y:", "http://y:8080/p"), ("http://x:8080/p", "hostname", "y:90", "http://x:8080/p"), ("http://x/p", "hostname", "", "http://x/p"), ("http://x/p", "port", "90abc", "http://x:90/p"), ("http://x/p", "port", "65536", "http://x/p"), ("http://x:1/p", "port", "", "http://x/p"), ("http://x/p", "pathname", "a?b#c", "http://x/a%3Fb%23c"), ("data:x", "pathname", "y", "data:x"), ("http://x/p?q", "search", "", "http://x/p"), ("http://x/p", "search", "??a'", "http://x/p??a%27"), ("http://x/p", "hash", "#a b", "http://x/p#a%20b"), ("http://x/p#q", "hash", "", "http://x/p"), ("web+demo:/.//x/", "pathname", "", "web+demo:/")] { let mut x = parse(u, None, UTF8).unwrap(); x.set(k, v, UTF8); assert_eq!(x.href(true), w, "{u} {k} {v}"); }
}
/// Las listas de casos del examen (`url/resources/*.json`), si se le dice dónde están.
#[cfg(test)] #[test] #[ignore] fn listas() {
    use crate::ext::{J, json}; let dir = std::env::var("LISTAS").unwrap(); let read = |f: &str| json(&std::fs::read(format!("{dir}/{f}")).unwrap()).unwrap(); let (mut ok, mut bad) = (0, 0); let mut see = |good: bool, s: String| if good { ok += 1; } else { bad += 1; println!("{s}"); };
    if let J::Arr(l) = read("urls.json") { for j in &l { if let J::Str(_) = j { continue; } let b = j.get("base").str(); let b = if b.is_empty() { None } else { parse(b, None, UTF8) }; let u = parse(j.get("input").str(), b.as_ref(), UTF8); let want = if j.get("failure").is(true) { None } else { Some(j.get("href").str().to_string()) }; let got = u.as_ref().map(|u| u.href(true)); see(got == want, format!("{:?} desde {:?}: {got:?}, no {want:?}", j.get("input").str(), j.get("base").str())); } }
    if let J::Arr(l) = read("ascii.json") { for j in &l { if let J::Str(_) = j { continue; } let got = host(j.get("input").str(), true); let want = if let J::Str(s) = j.get("output") { Some(s.clone()) } else { None }; see(got == want, format!("sitio {:?}: {got:?}, no {want:?}", j.get("input").str())); } }
    if let J::Obj(m) = read("sets.json") { for (k, l) in &m { if let J::Arr(l) = l { for j in l { if let J::Str(_) = j { continue; } let Some(mut u) = parse(j.get("href").str(), None, UTF8) else { continue }; if k == "href" { continue; } u.set(k, j.get("new_value").str(), UTF8); let want = j.get("expected").get("href").str().to_string(); see(want.is_empty() || u.href(true) == want, format!("{k} de {} = {:?}: {}, no {want}", j.get("href").str(), j.get("new_value").str(), u.href(true))); } } } }
    println!("{ok} bien, {bad} mal");
}
