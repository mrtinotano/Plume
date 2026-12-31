//! Las cookies de todos los sitios, las mande el servidor o las ponga un script. Las que tienen fecha pasan al disco (`kept.rs`); las demás, y las de una web dentro de otra, duran lo que el navegador abierto.
use crate::ext::{quote, under};
use crate::js::date::{now, parse_date};
use crate::net::{Url, shared, site};
use crate::wire::Wire;
use std::collections::HashMap;

/// `own`: solo de ese servidor, sin subdominios. `hidden`: los scripts no la ven (`HttpOnly`). `same`: 0 sin decir, 1 lax, 2 strict, 3 none. `until`: milisegundos desde 1970.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cookie { pub name: String, pub value: String, pub domain: String, pub own: bool, pub path: String, pub secure: bool, pub hidden: bool, pub same: u8, pub until: Option<f64>, seq: u64 }
#[derive(Default)]
pub struct Jar { /** las de las webs que están dentro de otra, aparte para cada una de las de fuera */ rooms: HashMap<String, Jar>, pub l: Vec<Cookie>, seq: u64, /** alguna extensión quiere saber los cambios */ pub watch: bool, /** cuál, si se ha ido, y por qué */ pub news: Vec<(Cookie, bool, &'static str)>, /** hay quien las guarde en el disco, y lo que aún no se le ha dicho */ keep: bool, fresh: Vec<(Cookie, bool)> }

pub const SAME: [&str; 4] = ["unspecified", "lax", "strict", "no_restriction"];
fn route(u: &Url) -> &str { let p = u.path.split('?').next().unwrap_or("/"); if p.starts_with('/') { p } else { "/" } }
fn safe(u: &Url) -> bool { u.scheme == "https" || u.host == "localhost" || u.host == "127.0.0.1" }
impl Cookie {
    fn gone(&self, t: f64) -> bool { self.until.is_some_and(|e| e <= t) }
    /// ¿Va en las peticiones a esa dirección?
    pub fn fits(&self, u: &Url) -> bool { let p = route(u); !self.gone(now()) && if self.own { u.host == self.domain } else { under(&u.host, &self.domain) } && (!self.secure || safe(u)) && p.strip_prefix(&self.path[..]).is_some_and(|r| r.is_empty() || r.starts_with('/') || self.path.ends_with('/')) }
    /// ¿Es la misma, aunque valga otra cosa?
    pub fn twin(&self, o: &Cookie) -> bool { self.name == o.name && self.domain == o.domain && self.own == o.own && self.path == o.path }
    /// Cuanto mayor, más nueva.
    pub fn age(&self) -> u64 { self.seq }
    pub fn json(&self) -> String { format!("{{\"name\":{},\"value\":{},\"domain\":{},\"hostOnly\":{},\"path\":{},\"secure\":{},\"httpOnly\":{},\"sameSite\":\"{}\",\"session\":{},\"storeId\":\"0\"{}}}", quote(&self.name), quote(&self.value), quote(&format!("{}{}", if self.own { "" } else { "." }, self.domain)), self.own, quote(&self.path), self.secure, self.hidden, SAME[self.same as usize], self.until.is_none(), self.until.map_or(String::new(), |t| format!(",\"expirationDate\":{}", t / 1000.))) }
}
impl Wire for Cookie {
    fn put(&self, o: &mut Vec<u8>) { for s in [&self.name, &self.value, &self.domain, &self.path] { s.put(o); } (self.own, self.secure, self.hidden, self.same).put(o); self.until.put(o); }
    fn get(r: &mut &[u8]) -> Option<Cookie> { let (name, value, domain, path) = Wire::get(r)?; let (own, secure, hidden, same) = Wire::get(r)?; let same: u8 = same; Some(Cookie { name, value, domain, path, own, secure, hidden, same: same.min(3), until: Wire::get(r)?, seq: 0 }) }
}
/// Dominio de una cookie: el del servidor o uno que lo contenga, sin salirse de su sitio. `None`: no vale.
fn domain(u: &Url, d: &str) -> Option<(String, bool)> { let d = d.trim().trim_start_matches('.').to_ascii_lowercase(); if d.is_empty() { return Some((u.host.clone(), true)); } if shared(&d) { return (d == u.host).then_some((d, true)); } under(&u.host, &d).then_some((d, false)) }
/// Los nombres que prometen que la cookie es segura, y si además es solo de ese servidor.
fn vow(s: &str) -> Option<bool> { let is = |p: &str| s.get(..p.len()).is_some_and(|x| x.eq_ignore_ascii_case(p)); if is("__Host-") { Some(true) } else if is("__Secure-") { Some(false) } else { None } }

impl Jar {
    /// Las que tocan a una dirección cuando se la pide desde dentro de la web `top` (vacío: desde ninguna). Una web metida en otra no ve las suyas de siempre: tiene otras, distintas en cada sitio que la mete. Así no se puede seguir a nadie de web en web, ni hacer nada en su nombre desde un marco.
    pub fn room(&mut self, top: &str, u: &Url) -> &mut Jar { if top.is_empty() || site(&u.host) == top { return self; } if self.rooms.len() > 200 && !self.rooms.contains_key(top) { self.rooms.clear(); } self.rooms.entry(top.into()).or_default() }
    /// Las que ve un script en `document.cookie`.
    pub fn seen(&self, u: &Url) -> String { self.line(u, |c| !c.hidden) }
    /// Las que van en una petición. `cross`: 0 del mismo sitio, 1 se llega desde otro siguiendo un enlace, 2 desde otro mandándole datos.
    pub fn sent(&self, u: &Url, cross: u8) -> String { self.line(u, |c| match cross { 0 => true, 1 => c.same != 2, _ => c.same == 3 }) }
    fn line(&self, u: &Url, f: impl Fn(&Cookie) -> bool) -> String { let mut l: Vec<&Cookie> = self.l.iter().filter(|c| f(c) && c.fits(u)).collect(); l.sort_by_key(|c| (std::cmp::Reverse(c.path.len()), c.seq)); l.iter().map(|c| if c.name.is_empty() { c.value.clone() } else { format!("{}={}", c.name, c.value) }).collect::<Vec<_>>().join("; ") }
    /// Lee una cabecera `Set-Cookie`, o lo que un script escribe en `document.cookie`.
    pub fn set(&mut self, u: &Url, s: &str, http: bool) {
        if !u.web() { return; } let mut it = s.split(';'); let first = it.next().unwrap_or("").trim(); let (name, value) = first.split_once('=').map_or(("", first), |(k, v)| (k.trim(), v.trim())); let p = route(u); let mut c = Cookie { name: name.into(), value: value.into(), path: p[..p.rfind('/').unwrap_or(0).max(1)].into(), ..Default::default() }; let (mut dom, mut age) = ("", None);
        for a in it { let (k, v) = a.split_once('=').map_or((a.trim(), ""), |(k, v)| (k.trim(), v.trim())); match &k.to_ascii_lowercase()[..] { "domain" => dom = v, "path" => if v.starts_with('/') { c.path = v.into(); }, "secure" => c.secure = true, "httponly" => c.hidden = true, "samesite" => c.same = match &v.to_ascii_lowercase()[..] { "lax" => 1, "strict" => 2, "none" => 3, _ => 0 }, "max-age" => if let Ok(n) = v.parse::<f64>() { age = Some(if n <= 0. { 0. } else { now() + n * 1000. }); }, "expires" => { let t = parse_date(v); if t.is_finite() { c.until = Some(t); } } _ => {} } }
        if age.is_some() { c.until = age; } let Some((d, own)) = domain(u, dom) else { return }; (c.domain, c.own) = (d, own); if vow(&c.name) == Some(true) && (!dom.is_empty() || c.path != "/") { return; } let _ = self.put(c, Some(u), http);
    }
    /// `u`: desde dónde se pone; sin ella, no se mira. Una que ya ha caducado borra la que hubiera.
    pub fn put(&mut self, mut c: Cookie, u: Option<&Url>, http: bool) -> Result<(), &'static str> {
        let odd = |s: &str| s.bytes().any(|b| b < 32 && b != b'\t' || b == 127 || b == b';'); let far = u.is_some_and(|u| !safe(u)); if (c.name.is_empty() && c.value.is_empty()) || c.name.len() + c.value.len() > 4096 || c.path.len() > 1024 || odd(&c.name) || odd(&c.value) || odd(&c.path) || c.name.contains('=') { return Err("invalid value"); }
        if (c.hidden && !http) || (c.secure && far) || (c.same == 3 && !c.secure) || (vow(&c.name).is_some() && !c.secure) || (c.name.is_empty() && vow(&c.value).is_some()) { return Err("not allowed"); }
        let t = now(); self.drop_if(|k| k.gone(t), "expired"); if far && self.l.iter().any(|k| k.secure && k.name == c.name && (under(&k.domain, &c.domain) || under(&c.domain, &k.domain)) && (c.path == k.path || c.path.strip_prefix(&k.path[..]).is_some_and(|r| k.path.ends_with('/') || r.starts_with('/')))) { return Err("not allowed"); } let old = self.l.iter().position(|k| k.twin(&c)); if let Some(k) = old { let k = &self.l[k]; if (k.hidden && !http) || (k.secure && far) { return Err("not allowed"); } }
        let gone = c.gone(t); self.seq += 1; c.seq = self.seq; if let Some(k) = old { let k = self.l.remove(k); c.seq = k.seq; if k != c { self.tell(k, true, if gone { "expired_overwrite" } else { "overwrite" }); if !gone { self.tell(c.clone(), false, "explicit"); } } } else if !gone { self.tell(c.clone(), false, "explicit"); } if gone { return Ok(()); }
        let home = site(&c.domain).to_string(); self.l.push(c); while self.l.iter().filter(|k| site(&k.domain) == home).count() > 180 { let k = self.l.iter().enumerate().filter(|x| site(&x.1.domain) == home).min_by_key(|x| x.1.seq).unwrap().0; let k = self.l.remove(k); self.tell(k, true, "evicted"); } if self.l.len() > 3000 { let k = self.l.remove(0); self.tell(k, true, "evicted"); } Ok(())
    }
    pub fn drop_if(&mut self, f: impl Fn(&Cookie) -> bool, why: &'static str) -> bool { let l: Vec<Cookie> = self.l.extract_if(.., |c| f(c)).collect(); let any = !l.is_empty(); for c in l { self.tell(c, true, why); } any }
    /// Las que había en el disco. Desde aquí se apunta lo que cambie.
    pub fn fill(&mut self, l: Vec<Cookie>) { let t = now(); self.keep = true; for mut c in l { if c.until.is_none() || c.gone(t) { continue; } self.seq += 1; c.seq = self.seq; self.l.push(c); } }
    pub fn changes(&mut self) -> Vec<(Cookie, bool)> { std::mem::take(&mut self.fresh) }
    /// Fuera todas, también del disco.
    pub fn wipe(&mut self) { self.rooms.clear(); self.drop_if(|_| true, "explicit"); self.fresh.clear(); }
    fn tell(&mut self, c: Cookie, gone: bool, why: &'static str) { if self.keep && c.until.is_some() { self.fresh.push((c.clone(), gone)); } if self.watch && self.news.len() < 1000 { self.news.push((c, gone, why)); } }
}

#[cfg(test)] mod tests {
    use super::*;
    use crate::net::parse;
    /// Lo que una web guarda estando dentro de otra no lo ve cuando se abre por su cuenta, ni dentro de una tercera, ni al revés.
    #[test] fn cookies_de_un_marco() {
        let u = |s: &str| parse(s.as_bytes()).unwrap(); let (v, a) = (u("https://www.video.com/ver"), u("https://a.com/")); let mut j = Jar::default(); j.set(&v, "yo=1", true); j.set(&a, "a=1", true);
        assert_eq!(j.room("a.com", &v).sent(&v, 0), ""); j.room("a.com", &v).set(&v, "en=a", true); assert_eq!((j.room("a.com", &v).sent(&v, 0), j.room("b.com", &v).sent(&v, 0), j.room("", &v).sent(&v, 0)), ("en=a".into(), "".into(), "yo=1".into()));
        assert_eq!(j.room("a.com", &a).sent(&a, 0), "a=1"); assert_eq!(j.room("a.com^", &a).sent(&a, 0), "");   // la misma web dentro de otra que está dentro de ella: tampoco
        for i in 0..500 { j.room(&format!("s{i}.com"), &v).set(&v, "x=1", true); } assert!(j.rooms.len() < 210);
    }
    #[test] fn cookies() {
        let u = |s: &str| parse(s.as_bytes()).unwrap(); let mut j = Jar { watch: true, ..Default::default() }; let a = u("https://www.ejemplo.com/uno/dos?x=1");
        for s in ["a=1", "b=2; Path=/; Secure; HttpOnly", "c=3; Domain=ejemplo.com; Path=/uno", "d=4; Domain=com", "e=5; Domain=otro.com", "f=6; Max-Age=0", "g=7; expires=Thu, 01 Jan 1970 00:00:00 GMT", "h=8; Max-Age=100; expires=Thu, 01 Jan 1970 00:00:00 GMT", "i=9; SameSite=None", "__Host-k=1; Secure; Domain=ejemplo.com; Path=/", "__Secure-l=1", "sola", "m=a=b; path=/unoo"] { j.set(&a, s, true); }
        assert_eq!(j.sent(&a, 0), "a=1; c=3; h=8; sola; b=2"); assert_eq!(j.seen(&a), "a=1; c=3; h=8; sola"); assert_eq!(j.sent(&u("https://ejemplo.com/uno"), 0), "c=3"); assert_eq!(j.sent(&u("https://otra.ejemplo.com/unodos"), 0), ""); assert_eq!(j.sent(&u("http://www.ejemplo.com/"), 0), ""); assert_eq!(j.sent(&u("https://malejemplo.com/uno"), 0), ""); assert_eq!(j.sent(&u("https://www.ejemplo.com/unoo/x"), 0), "m=a=b; b=2");
        // un script no ve ni cambia las que son solo del servidor, ni una página sin cifrar las seguras
        j.set(&a, "b=mal; path=/", false); j.set(&a, "n=1; HttpOnly", false); j.set(&u("http://www.ejemplo.com/"), "b=mal; path=/", true); j.set(&u("http://www.ejemplo.com/"), "z=1; Secure", true); assert_eq!(j.sent(&a, 0), "a=1; c=3; h=8; sola; b=2"); j.set(&a, "a=2", false); j.set(&a, "a=; max-age=0", false); assert_eq!(j.seen(&a), "c=3; h=8; sola");
        assert_eq!(j.news.iter().rev().take(3).map(|n| (&n.0.value[..], n.1, n.2)).collect::<Vec<_>>(), [("2", true, "expired_overwrite"), ("2", false, "explicit"), ("1", true, "overwrite")]); j.set(&u("https://a.co.uk/"), "x=1; domain=co.uk", true); assert_eq!(j.sent(&u("https://b.co.uk/"), 0), ""); let l = u("http://127.0.0.1:80/"); j.set(&l, "ip=1; domain=127.0.0.1", true); assert_eq!(j.sent(&l, 0), "ip=1"); j.set(&u("file:///c:/x"), "f=1", true);
        let b = u("https://b.es/"); for s in ["n=1", "l=1; SameSite=Lax", "s=1; SameSite=Strict", "t=1; SameSite=None; Secure"] { j.set(&b, s, true); } assert_eq!([0, 1, 2].map(|c| j.sent(&b, c)), ["n=1; l=1; s=1; t=1", "n=1; l=1; t=1", "t=1"]);
        for i in 0..200 { j.set(&a, &format!("n{i}=1"), true); } assert_eq!(j.l.iter().filter(|c| c.domain.ends_with("ejemplo.com")).count(), 180);
        // vecinos del mismo alojamiento, nombres que mienten y una red que intenta tapar una cookie segura
        let mut j = Jar::default(); let v = u("https://mala.github.io/"); j.set(&v, "x=1; domain=github.io", true); assert!(j.l.is_empty()); j.set(&v, "=__Host-s=1", true); j.set(&v, "__host-s=1", true); assert!(j.l.is_empty()); j.set(&u("https://www.rae.es/"), "y=1; domain=rae.es", true); assert_eq!(j.sent(&u("https://dle.rae.es/"), 0), "y=1"); j.set(&u("https://b.es/"), "s=buena; Secure; Path=/", true); j.set(&u("http://b.es/"), "s=mala; Path=/entrar", true); j.set(&u("http://a.b.es/"), "s=mala; Domain=b.es", true); assert_eq!(j.sent(&u("https://b.es/entrar"), 0), "s=buena");
    }
}
