//! Lo que una web se prohíbe a sí misma, por si alguien consigue meterle código: su política de contenidos (CSP)
//! y la huella que deben tener los archivos que pide a otros sitios (`integrity`).
use crate::net::{self, Url};
use std::sync::Arc;

struct Policy(Vec<(String, Vec<String>)>);
#[derive(Default, Clone)] pub struct Csp { l: Vec<Arc<Policy>>, page: Url }

/// Todo lo que dice una respuesta sobre qué se puede hacer en su página, en una sola política: la de contenidos y, con nombres de aquí, lo que se quita a sí misma
/// (`Permissions-Policy`: `permiso-…`) y si solo admite cosas de otros sitios que se dejen usar desde fuera (`Cross-Origin-Embedder-Policy`: `solo-prestado`).
/// límite: de los permisos, solo los de lo que hay (pantalla completa, sonar solo y escribir en el portapapeles); cámara, micrófono, sitio y demás no los tiene ninguna web.
pub fn heads(l: &[(String, String)]) -> String {
    let get = |k: &str| l.iter().filter(|h| h.0 == k).map(|h| &h.1[..]).collect::<Vec<_>>().join(","); let mut o = get("content-security-policy"); if get("cross-origin-embedder-policy").split(';').next().unwrap_or("").trim() == "require-corp" { o += ",solo-prestado"; }
    for d in get("permissions-policy").split(',') { let Some((k, v)) = d.split_once('=') else { continue }; let k = k.trim(); if !["fullscreen", "autoplay", "clipboard-write"].contains(&k) { continue; } o += &format!(",permiso-{k}"); for w in v.split(';').next().unwrap_or("").split(|c: char| c.is_ascii_whitespace() || "()".contains(c)).filter(|w| !w.is_empty()) { o += " "; o += match w { "self" => "'self'", w => w.trim_matches('"') }; } } o
}
/// Lo que una página puede imponer a la que mete en un marco, y nada más: lo demás de su política lo escribe ella.
pub fn handed(s: &str) -> String { s.split([',', ';']).filter(|d| d.starts_with("da-") || *d == "solo-prestado").collect::<Vec<_>>().join(",") }
fn is(l: &[String], w: &str) -> bool { l.iter().any(|x| x.eq_ignore_ascii_case(w)) }
/// ¿Lleva la lista un permiso de un solo uso o la huella de algún código? Entonces `unsafe-inline` ya no vale.
fn keyed(l: &[String]) -> bool { l.iter().any(|x| ["'nonce-", "'sha256-", "'sha384-", "'sha512-"].iter().any(|p| x.get(..p.len()).is_some_and(|x| x.eq_ignore_ascii_case(p)))) }
fn nonce(l: &[String], n: &str) -> bool { !n.is_empty() && l.iter().any(|x| x.get(..7).is_some_and(|p| p.eq_ignore_ascii_case("'nonce-")) && x[7..].strip_suffix('\'') == Some(n)) }
/// ¿Es esta la huella del texto? `h`: `sha256-…`, en base 64.
fn hashed(h: &str, t: &[u8]) -> bool {
    let Some((kind, want)) = h.split_once('-') else { return false }; let want = want.split('?').next().unwrap_or("").replace('-', "+").replace('_', "/"); let d = match &kind.to_ascii_lowercase()[..] { "sha256" => sha256(t), "sha384" => sha512(t, 384), "sha512" => sha512(t, 512), _ => return false };
    net::to_b64(&d).trim_end_matches('=') == want.trim_end_matches('=')
}
impl Policy {
    /// La lista que manda en algo: la suya o, si no la hay, la más general.
    fn list(&self, what: &str) -> Option<&Vec<String>> {
        let l: &[&str] = match what { "script" => &["script-src-elem", "script-src", "default-src"], "handler" => &["script-src-attr", "script-src", "default-src"], "eval" => &["script-src", "default-src"], "style" => &["style-src-elem", "style-src", "default-src"], "img" => &["img-src", "default-src"], "font" => &["font-src", "default-src"], "media" => &["media-src", "default-src"], "connect" => &["connect-src", "default-src"], "frame" => &["frame-src", "child-src", "default-src"], "worker" => &["worker-src", "child-src", "script-src", "default-src"], x => return self.find(x) }; l.iter().find_map(|k| self.find(k))
    }
    fn find(&self, k: &str) -> Option<&Vec<String>> { self.0.iter().find(|d| d.0 == k).map(|d| &d.1) }
}
/// ¿Entra la dirección en este permiso? Tras una redirección ya no se mira la ruta.
fn covers(s: &str, page: &Url, u: &Url, hop: bool) -> bool {
    let s = s.to_ascii_lowercase(); let up = |a: &str| a == u.scheme || (matches!(a, "http" | "ws" | "wss") && u.scheme == "https") || (a == "ws" && u.scheme == "http"); if s == "*" { return u.web() || u.scheme == page.scheme; }
    if s == "'self'" { return u.host == page.host && up(&page.scheme) && (u.port == page.port || (u.scheme != page.scheme && u.port == 443 && page.port == 80)); } if s.starts_with('\'') { return false; } if let Some(p) = s.strip_suffix(':') { return up(p); }
    let (sch, rest) = s.split_once("://").map_or((&page.scheme[..], &s[..]), |x| x); if !u.web() || !up(sch) { return false; } let (hp, path) = rest.split_at(rest.find('/').unwrap_or(rest.len())); let (h, port) = hp.rsplit_once(':').filter(|x| x.1 == "*" || x.1.bytes().all(|c| c.is_ascii_digit())).unwrap_or((hp, ""));
    let def = if u.scheme == "https" { 443 } else { 80 }; if !(port == "*" || port.parse::<u16>().map_or(u.port == def, |p| p == u.port || (p == 80 && u.port == 443))) { return false; } if !(h == "*" || h.strip_prefix('*').map_or(u.host == h, |t| t.starts_with('.') && u.host.ends_with(t))) { return false; }
    let mine = u.path.split('?').next().unwrap_or("").to_ascii_lowercase(); hop || path.is_empty() || path == "/" || if path.ends_with('/') { mine.starts_with(path) } else { mine == path }
}
impl Csp {
    pub fn new(url: &str) -> Csp { Csp { l: vec![], page: net::parse(url.as_bytes()).unwrap_or_default() } }
    pub fn none(&self) -> bool { self.l.is_empty() }
    /// Lo mismo en listas sueltas, para pasarlo de un proceso a otro, y al revés (sin página: `at` dice cuál es).
    pub fn parts(&self) -> Vec<Vec<(String, Vec<String>)>> { self.l.iter().map(|p| p.0.clone()).collect() }
    pub fn of(l: Vec<Vec<(String, Vec<String>)>>) -> Csp { Csp { l: l.into_iter().map(|p| Arc::new(Policy(p))).collect(), page: Url::default() } }
    /// Escrita otra vez como una cabecera.
    pub fn text(&self) -> String { self.l.iter().map(|p| p.0.iter().map(|(k, v)| format!("{k} {}", v.join(" "))).collect::<Vec<_>>().join(";")).collect::<Vec<_>>().join(",") }
    /// ¿Dice algo de esto, sea lo que sea?
    pub fn names(&self, k: &str) -> bool { self.l.iter().any(|p| p.find(k).is_some()) }
    pub fn at(&self, url: &str) -> Csp { Csp { l: self.l.clone(), page: net::parse(url.as_bytes()).unwrap_or_default() } }
    /// Añade lo que diga la cabecera, o un `<meta>`, que no puede pedirlo todo. Valen todas a la vez.
    pub fn add(&mut self, text: &str, meta: bool) {
        for p in text.split(',') {
            let mut l: Vec<(String, Vec<String>)> = vec![]; for d in p.split(';') { let mut w = d.split_ascii_whitespace(); let Some(k) = w.next().map(str::to_ascii_lowercase) else { continue }; if l.iter().any(|x| x.0 == k) || (meta && matches!(&k[..], "sandbox" | "frame-ancestors" | "report-uri")) { continue; } l.push((k, w.map(str::to_string).collect())); }
            if !l.is_empty() && self.l.len() < 32 { self.l.push(Arc::new(Policy(l))); }
        }
    }
    /// ¿Se puede cargar esto? `what`: `script`, `style`, `img`, `connect`, `form-action` o `base-uri`. `hop`: ya ha habido alguna redirección.
    pub fn url(&self, what: &str, url: &str, hop: bool) -> bool {
        if self.none() { return true; } let Some(u) = net::parse(url.as_bytes()) else { return false }; self.l.iter().all(|p| p.list(what).is_none_or(|l| !(what == "script" && is(l, "'strict-dynamic'")) && l.iter().any(|s| covers(s, &self.page, &u, hop))))
    }
    /// ¿Puede usar eso la página de esa dirección? `permiso-` es lo que se quita ella; `da-`, lo que le deja la que la contiene.
    pub fn may(&self, what: &str, url: &str) -> bool { self.url(&format!("permiso-{what}"), url, true) && self.url(&format!("da-{what}"), url, true) }
    /// Lo que le toca cumplir a un marco de esta página que va a `src`. `allow`: lo que dice su etiqueta.
    // límite: `allow="clipboard-write https://otra"` se entiende como si dijera el sitio del marco
    pub fn hand(&self, me: &str, src: &str, allow: &str) -> String {
        let k = "clipboard-write"; let mut o = format!("da-{k}"); if self.may(k, me) && self.url("permiso-clipboard-write", src, true) { o += " "; o += &net::origin(me); if allow.split(';').any(|d| d.split_ascii_whitespace().next() == Some(k) && !d.contains("'none'")) { o += " "; o += &net::origin(src); } } if self.names("solo-prestado") { o += ",solo-prestado"; } o
    }
    /// ¿Vale este código escrito en la propia página? `what`: `script`, `style` o `handler`.
    pub fn inline(&self, what: &str, key: &str, text: &[u8]) -> bool {
        self.l.iter().all(|p| p.list(what).is_none_or(|l| (is(l, "'unsafe-inline'") && !keyed(l) && !(what != "style" && is(l, "'strict-dynamic'"))) || (what != "handler" && nonce(l, key)) || ((what != "handler" || is(l, "'unsafe-hashes'")) && l.iter().any(|h| h.strip_prefix('\'').and_then(|h| h.strip_suffix('\'')).is_some_and(|h| hashed(h, text))))))
    }
    /// ¿Puede convertir texto en código (`eval` y parecidos)?
    pub fn wasm(&self) -> bool { self.l.iter().all(|p| p.list("eval").is_none_or(|l| is(l, "'unsafe-eval'") || is(l, "'wasm-unsafe-eval'"))) }
    pub fn eval(&self) -> bool { self.l.iter().all(|p| p.list("eval").is_none_or(|l| is(l, "'unsafe-eval'"))) }
    /// ¿Puede ejecutar algo? límite: con `sandbox` a medias (scripts sí, pero sin ser su propio sitio) tampoco: no hay sitios de mentira donde meterla.
    pub fn runs(&self) -> bool { self.l.iter().all(|p| p.find("sandbox").is_none_or(|l| is(l, "allow-scripts") && is(l, "allow-same-origin"))) }
    fn but(self: &Arc<Csp>, ok: impl Fn(&Policy) -> bool) -> Arc<Csp> { if !self.l.iter().any(|p| ok(p)) { return self.clone(); } Arc::new(Csp { l: self.l.iter().filter(|p| !ok(p)).cloned().collect(), page: self.page.clone() }) }
    /// Lo que queda por mirar de un archivo cuya etiqueta lleva este permiso, o que mete en la página un script ya permitido.
    pub fn rest(self: &Arc<Csp>, what: &str, key: &str, made: bool) -> Arc<Csp> { self.but(|p| p.list(what).is_some_and(|l| nonce(l, key) || (made && what == "script" && is(l, "'strict-dynamic'")))) }
    /// Y de un módulo que pide otro que ya se ha permitido.
    pub fn imports(self: &Arc<Csp>) -> Arc<Csp> { self.but(|p| p.list("script").is_some_and(|l| is(l, "'strict-dynamic'") || l.iter().any(|x| x.starts_with("'nonce-")))) }
}
/// ¿Es el archivo el que la página esperaba? Manda la huella más fuerte de las que pone; si no hay ninguna que se entienda, vale.
pub fn intact(want: &str, b: &[u8]) -> bool { let l: Vec<&str> = want.split_ascii_whitespace().collect(); for k in ["sha512-", "sha384-", "sha256-"] { let l: Vec<_> = l.iter().filter(|h| h.starts_with(k)).collect(); if !l.is_empty() { return l.iter().any(|h| hashed(h, b)); } } true }

// ---------- SHA-2 ----------
pub fn sha256(m: &[u8]) -> Vec<u8> { crate::crypt::hash(256, m) }
pub fn sha512(m: &[u8], bits: usize) -> Vec<u8> { crate::crypt::hash(bits as i32, m) }

#[test] fn huellas_y_politicas() {
    let hex = |d: Vec<u8>| d.iter().map(|b| format!("{b:02x}")).collect::<String>(); assert_eq!(hex(sha256(b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"); assert_eq!(hex(sha256(b"")), "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855");
    assert_eq!(&hex(sha512(b"abc", 512))[..32], "ddaf35a193617abacc417349ae204131"); assert_eq!(&hex(sha512(b"abc", 384))[..32], "cb00753f45a35e8bb5a03d699ac65007"); for n in [55, 56, 63, 64, 111, 112, 119, 127, 128, 200] { assert_eq!((sha256(&vec![7; n]).len(), sha512(&vec![7; n], 512).len()), (32, 64)); }
    assert_eq!(hex(sha256(&[b'a'; 1000])), "41edece42d63e8d9bf515a9ba6932e1c20cbc9f5a5d134645adb5db1b9737ea3"); let h = |t: &[u8]| format!("sha256-{}", net::to_b64(&sha256(t))); assert!(intact("", b"x") && intact("md5-x", b"x") && intact(&h(b"x"), b"x") && !intact(&h(b"x"), b"y") && intact(&format!("{} {}", h(b"y"), h(b"x")), b"x")); assert!(!intact(&format!("sha512-AAAA {}", h(b"x")), b"x"), "manda la más fuerte");
    let c = |s: &str| { let mut c = Csp::new("https://a.com/pag"); c.add(s, false); Arc::new(c) }; let p = c("default-src 'self'; img-src * data:; connect-src https://api.a.com/v1/ *.b.com; script-src 'self' 'nonce-abc' https://cdn.com/x.js; form-action 'none'; base-uri 'none'");
    for (w, u, ok) in [("script", "https://a.com/1.js", true), ("script", "https://cdn.com/x.js", true), ("script", "https://cdn.com/y.js", false), ("script", "http://cdn.com/x.js", false), ("script", "data:text/javascript,1", false), ("img", "data:image/png,1", true), ("img", "http://z.com/1.png", true), ("connect", "https://api.a.com/v1/x", true), ("connect", "https://api.a.com/v2", false), ("connect", "https://x.b.com/", true), ("connect", "https://b.com/", false), ("connect", "https://malo.com/?robo", false), ("connect", "https://x.b.com:444/", false), ("style", "https://a.com/1.css", true), ("style", "https://z.com/1.css", false), ("media", "https://a.com/1.mp4", true), ("media", "https://z.com/1.mp4", false), ("form-action", "https://a.com/", false), ("base-uri", "https://malo.com/", false)] { assert_eq!(p.url(w, u, false), ok, "{w} {u}"); }
    assert!(p.url("script", "https://cdn.com/otra", true), "tras saltar no se mira la ruta"); assert!(p.inline("script", "abc", b"1") && !p.inline("script", "", b"1") && !p.inline("script", "ABC", b"1") && !p.inline("handler", "abc", b"1") && !p.eval() && p.runs()); assert!(p.rest("script", "abc", false).url("script", "https://z.com/", false) && !p.rest("script", "no", true).url("script", "https://z.com/", false));
    let q = c("script-src 'unsafe-inline' https: 'strict-dynamic' 'nonce-1' 'unsafe-eval'"); assert!(!q.inline("script", "", b"1") && q.eval() && !q.url("script", "https://a.com/", false) && q.rest("script", "", true).url("script", "https://z.com/", false) && q.inline("style", "", b"")); let q = c(&format!("script-src '{}'", h(b"alerta()"))); assert!(q.inline("script", "", b"alerta()") && !q.inline("script", "", b"otra()") && !q.inline("handler", "", b"alerta()"));
    let q = c("script-src 'unsafe-inline', script-src 'none'"); assert!(!q.inline("script", "", b"1"), "valen todas a la vez"); assert!(!c("sandbox").runs() && !c("sandbox allow-scripts").runs() && c("sandbox allow-scripts allow-same-origin").runs()); let mut m = Csp::new("https://a.com/"); m.add("sandbox", true); assert!(m.none());
    // lo que se quita una web a sí misma, y lo que llega a sus marcos
    let hs = |l: &[(&str, &str)]| heads(&l.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect::<Vec<_>>()); let (me, otra) = ("https://a.com/pag", "https://b.com/x"); let q = c(&hs(&[("permissions-policy", "fullscreen=(), camera=(), autoplay=(self \"https://b.com\");report-to=x, clipboard-write=(self)")])); assert!(!q.may("fullscreen", me) && q.may("autoplay", me) && q.may("autoplay", otra) && !q.may("autoplay", "https://c.com/") && q.may("clipboard-write", me) && !q.may("clipboard-write", otra) && q.url("script", otra, false) && q.eval());
    for (p, allow, mine, kid) in [("", "", true, false), ("", "autoplay; clipboard-write", true, true), ("", "clipboard-write 'none'", true, false), ("clipboard-write=(self)", "clipboard-write", true, false), ("clipboard-write=*", "clipboard-write", true, true), ("clipboard-write=()", "clipboard-write", false, false)] { let q = c(&hs(&[("permissions-policy", p)])); let to = |src: &str, at: &str| { let mut k = Csp::new(at); k.add(&handed(&q.hand(me, src, allow)), false); k.may("clipboard-write", at) }; assert_eq!((q.may("clipboard-write", me), to("https://a.com/2", "https://a.com/2"), to(otra, otra)), (mine, mine, kid), "{p} {allow}"); assert!(!to(otra, "https://c.com/"), "si se va a otro sitio, no se lo lleva"); }
    assert_eq!((handed("da-x a,script-src 'none'; sandbox,solo-prestado"), hs(&[("cross-origin-embedder-policy", "require-corp; report-to=x")]), hs(&[("cross-origin-embedder-policy", "unsafe-none")])), ("da-x a,solo-prestado".into(), ",solo-prestado".into(), String::new()));
}
