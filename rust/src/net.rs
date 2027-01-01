//! Direcciones y descargas. La conexión segura la pone el sistema (`plat::http`), en un proceso aparte que no tiene nada más.
use crate::util::*;
use crate::wire::{HUGE, MAX, Pipe, hear, pack};
use crate::{is, plat, sw};
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::IpAddr;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Condvar, Mutex, atomic::{AtomicBool, AtomicU32, Ordering}, mpsc::{Receiver, RecvTimeoutError, Sender, channel}};
use std::time::Duration;

#[derive(Default, Clone, Debug)]
pub struct Url { pub scheme: String, pub host: String, pub path: String, pub frag: String, pub port: u16 }
/// Archivos de una extensión: `chrome-extension://identificador/ruta`.
pub const EXT: &str = "chrome-extension";
impl Url { pub fn web(&self) -> bool { self.scheme == "http" || self.scheme == "https" } /** de la forma `esquema://sitio/ruta` */ fn sited(&self) -> bool { self.web() || self.scheme == EXT || self.sock() } fn sock(&self) -> bool { self.scheme == "wss" || self.scheme == "ws" } pub fn def_port(&self) -> u16 { if self.scheme == "https" || self.scheme == "wss" { 443 } else { 80 } } }

/// Dominios con acentos: siempre en punycode (RFC 3492), también en pantalla (evita suplantaciones).
fn punycode(label: &str) -> Option<String> {
    let low = label.to_lowercase(); if low.is_ascii() { return Some(low); }
    let cs: Vec<u32> = low.chars().map(|c| c as u32).collect(); let mut o: String = low.chars().filter(char::is_ascii).collect(); let b = o.len() as u32; if b > 0 { o.push('-'); }
    let (mut n, mut delta, mut bias, mut h) = (128u32, 0u32, 72u32, b);
    while (h as usize) < cs.len() {
        let m = *cs.iter().filter(|&&c| c >= n).min()?; delta = delta.checked_add((m - n).checked_mul(h + 1)?)?; n = m;
        for &c in &cs {
            if c < n { delta += 1; } if c != n { continue; }
            let (mut q, mut k) = (delta, 36); loop { let t = if k <= bias { 1 } else if k >= bias + 26 { 26 } else { k - bias }; let d = if q < t { q } else { t + (q - t) % (36 - t) }; o.push((if d < 26 { b'a' + d as u8 } else { b'0' + d as u8 - 26 }) as char); if q < t { break; } q = (q - t) / (36 - t); k += 36; }
            let mut d = if h == b { delta / 700 } else { delta / 2 }; d += d / (h + 1); let mut k = 0; while d > 455 { d /= 35; k += 36; } bias = k + 36 * d / (d + 38); delta = 0; h += 1;
        }
        delta += 1; n += 1;
    }
    Some(format!("xn--{o}"))
}
pub fn parse(s: &[u8]) -> Option<Url> {
    let s = s.trim_ascii(); let c = s.findc(b':', 0)?; if !s.at(0).is_ascii_alphabetic() || !s[..c].iter().all(|x| x.is_ascii_alphanumeric() || b"+-.".contains(x)) { return None; }
    let mut u = Url { scheme: s[..c].text().to_ascii_lowercase(), ..Default::default() }; let mut s = &s[c + 1..];
    if u.scheme != "data" { if let Some(h) = s.findc(b'#', 0) { u.frag = s[h + 1..].text(); s = &s[..h]; } }
    let file = u.scheme == "file"; if !u.sited() && !file { u.path = s.text(); return Some(u); }
    if s.len() > 1 << 16 { return None; } s = &s[s.iter().take_while(|&&c| c == b'/' || c == b'\\').count()..];
    if file { u.path = format!("/{}", s.text()); return Some(u); }
    let (auth, rest) = s.split_at(s.iter().position(|c| b"/\\?".contains(c)).unwrap_or(s.len())); let auth = auth.iter().rposition(|&c| c == b'@').map_or(auth, |at| &auth[at + 1..]);
    u.port = u.def_port(); let mut host = auth;
    if let Some(p) = auth.iter().rposition(|&c| c == b':').filter(|&p| auth.findc(b']', p).is_none()) { let n = numd(&auth[p + 1..], 0.); if n > 0. && n < 65536. { u.port = n as u16; } host = &auth[..p]; }
    let host = std::str::from_utf8(host).ok()?; u.host = if host.is_ascii() { host.to_ascii_lowercase() } else { host.split('.').map(punycode).collect::<Option<Vec<_>>>()?.join(".") };
    if u.host.is_empty() || u.host.len() > 255 || (u.host.contains(['[', ']']) && u.host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).is_none_or(|h| h.parse::<std::net::Ipv6Addr>().is_err())) || u.host.bytes().any(|c| c <= b' ' || b"<>\"%\x7F".contains(&c)) { return None; }
    if rest.is_empty() || rest[0] == b'?' { u.path.push('/'); }
    for &c in rest { if c <= 0x20 || c >= 0x7F || b"\"<>".contains(&c) { u.path += &format!("%{c:02X}"); } else { u.path.push(c as char); } }
    Some(u)
}
/// Quita los `.` y `..` de la ruta.
pub fn norm_path(p: &str) -> String {
    let (path, query) = p.split_at(p.find('?').unwrap_or(p.len())); let (mut seg, mut dir) = (vec![], false);
    for s in path.split('/').skip(1) { dir = match s { ".." => { seg.pop(); true } "." => true, _ => { seg.push(s); false } }; }
    let mut r = String::with_capacity(p.len() + 1); for s in seg { r.push('/'); r += s; } if dir || r.is_empty() { r.push('/'); } r + query
}
fn build(u: &Url) -> String {
    let mut r = format!("{}:", u.scheme);
    if u.sited() { r += "//"; r += &u.host; if u.port != u.def_port() { r += &format!(":{}", u.port); } r += &norm_path(&u.path); } else if u.scheme == "file" { r += "//"; r += &norm_path(&u.path); } else { r += &u.path; }
    if !u.frag.is_empty() { r.push('#'); r += &u.frag; } r
}
/// Lo mismo desde una de un esquema que no es de la web, como `x:/carpeta/`: hay quien las usa para hacer cuentas con caminos.
fn other(mut b: Url, r: &[u8]) -> String {
    if r.is_empty() { b.frag.clear(); return build(&b); } if r[0] == b'#' { b.frag = r[1..].text(); return build(&b); } if r.starts_with(b"//") { return format!("{}:{}", b.scheme, r.text()); } let (r, frag) = r.split_at(r.findc(b'#', 0).unwrap_or(r.len())); b.frag = frag.get(1..).unwrap_or(&[]).text(); let r = r.text();
    let (head, path) = match b.path.strip_prefix("//") { Some(p) => { let i = p.find(['/', '?']).unwrap_or(p.len()); (format!("//{}", &p[..i]), p[i..].to_string()) } None => (String::new(), b.path.clone()) }; let path = path.split('?').next().unwrap_or(""); let p = if r.starts_with('/') { r } else if r.starts_with('?') { format!("{path}{r}") } else { format!("{}{r}", &path[..path.rfind('/').map_or(0, |i| i + 1)]) };
    b.path = head + &norm_path(&if p.starts_with('/') { p } else { format!("/{p}") }); build(&b)
}
/// Dirección completa de un enlace, o vacío si no se puede.
pub fn resolve(base: &str, r: &[u8]) -> String {
    let clean: Vec<u8> = r.trim_ascii().iter().copied().filter(|c| !b"\n\r\t".contains(c)).collect(); let r = &clean[..];
    if let Some(u) = parse(r) { return build(&u); } if r.findc(b':', 0).is_some_and(|c| r[c + 1..].starts_with(b"//") && is!(atom(&r[..c]), "http" | "https" | "ws" | "wss" | "ftp")) { return String::new(); }   // entera y mal escrita: no es un camino
    let Some(mut b) = parse(base.as_bytes()).filter(|b| b.sited() || b.scheme == "file" || b.path.starts_with('/')) else { return String::new() }; if !b.sited() && b.scheme != "file" { return other(b, r); }
    b.frag.clear(); if r.is_empty() { return build(&b); } if r[0] == b'#' { b.frag = r[1..].text(); return build(&b); }
    let sl = |c: u8| c == b'/' || c == b'\\'; let again = |s: Vec<u8>| parse(&s).map_or(String::new(), |u| build(&u));
    if sl(r[0]) && sl(r.at(1)) { return again([b.scheme.as_bytes(), b":", r].concat()); }
    let root = if b.scheme == "file" { "file://".into() } else { format!("{}://{}:{}", b.scheme, b.host, b.port) }; let path = b.path.split('?').next().unwrap_or("");
    again(if sl(r[0]) { [root.as_bytes(), r].concat() } else { [root.as_bytes(), if r[0] == b'?' { path } else { &path[..path.rfind('/').map_or(0, |p| p + 1)] }.as_bytes(), r].concat() })
}
/// Sitio de una dirección (`https://sitio:puerto`), o `null` si no es de la web.
pub fn origin(u: &str) -> String { match parse(u.as_bytes()) { Some(u) if u.sited() => if u.port == u.def_port() { format!("{}://{}", u.scheme, u.host) } else { format!("{}://{}:{}", u.scheme, u.host, u.port) }, _ => "null".into() } }
/// ¿Puede una página pasar a llamarse así sin cargar nada? Dentro de su mismo sitio; si no es de la web, solo cambia lo de detrás de la almohadilla.
pub fn twin(a: &str, b: &str) -> bool { let (o, f) = (origin(a), |s: &str| s.split(|c| c == '#' || (c == '?' && s.starts_with("file:"))).next().unwrap_or("").to_string()); if o == "null" { f(a) == f(b) } else { o == origin(b) } }
/// Terminaciones en las que cada nombre es de alguien distinto (`co.uk`, `github.io`): la lista pública que usan todos los navegadores, por orden. Cómo se lee cada línea lo dice `tools/suffixes.py`.
static SUFFIXES: &str = include_str!("datos/sufijos.txt");
/// Lo que pone detrás de ese nombre en la lista; nada: no está.
fn suffix(k: &str) -> Option<u8> {
    let t = SUFFIXES.as_bytes(); let (mut a, mut b) = (0, t.len());
    while a < b { let m = (a + b) / 2; let i = t[a..m].iter().rposition(|&c| c == b'\n').map_or(a, |p| a + p + 1); let e = i + t[i..].iter().position(|&c| c == b'\n').unwrap_or(t.len() - i); let n = t[i..e].iter().position(|c| b"*+!".contains(c)).map_or(e, |p| i + p); match t[i..n].cmp(k.as_bytes()) { std::cmp::Ordering::Equal => return Some(if n < e { t[n] } else { 0 }), std::cmp::Ordering::Less => a = e + 1, _ => b = i } } None
}
/// El nombre de un sitio para enseñárselo a la persona en poco hueco: si es largo se ve el final, que es el que dice de quién es, y nunca menos que el dominio.
pub fn brief(h: &str) -> String { let n = h.chars().count(); if n <= 40 { return h.into(); } let s = site(h); let t: String = h.chars().skip(n - 39).collect(); format!("…{}", if t.len() < s.len() { s } else { &t }) }
/// Dominio registrable: hasta dónde llega un mismo dueño.
pub fn site(h: &str) -> &str {
    if h.ends_with(|c: char| c.is_ascii_digit() || c == ']') { return h; } let (mut k, mut last, mut own) = (h, None, None);   // `last` y `own`: con una palabra y con dos más por delante
    loop { match suffix(k) { Some(b'!') => return k, Some(b'*' | b'+') if last.is_some() => return own.unwrap_or(h), Some(0 | b'+') => return last.unwrap_or(h), _ => {} } own = last; last = Some(k); match k.split_once('.') { Some((_, up)) => k = up, None => return own.unwrap_or(h) } }
}
/// ¿Es una terminación, como `com` o `github.io`, y no un sitio?
pub fn shared(d: &str) -> bool { site(&format!("x.{d}")).len() > d.len() }
/// ¿Es de este equipo o de la red de casa?
pub fn near(ip: IpAddr) -> bool { match ip { IpAddr::V4(a) => a.is_loopback() || a.is_private() || a.is_link_local() || a.is_unspecified() || a.is_broadcast() || (a.octets()[0] == 100 && a.octets()[1] & 0xC0 == 64), IpAddr::V6(a) => a.to_ipv4_mapped().map_or(a.is_loopback() || a.is_unspecified() || a.is_unique_local() || a.is_unicast_link_local(), |a| near(a.into())) } }
/// Lo mismo por el nombre, sin preguntar a nadie.
pub fn loopback(h: &str) -> bool { let h = h.trim_end_matches('.').trim_matches(['[', ']']); h == "localhost" || h.ends_with(".localhost") || h.parse::<IpAddr>().is_ok_and(|a| a.is_loopback()) }
pub fn near_host(h: &str) -> bool { let h = h.trim_end_matches('.').trim_matches(['[', ']']); h.parse().map_or_else(|_| !h.contains('.') || [".local", ".localhost", ".internal", ".home.arpa", ".lan"].iter().any(|s| h.ends_with(s)), near) }
pub fn host(url: &str) -> String { parse(url.as_bytes()).map_or(String::new(), |u| u.host) }

// ---------- descargas ----------
/// Tipo de recurso; cada uno es un bit para poder combinarlos en las reglas.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Kind { #[default] Doc = 1, Css = 2, Img = 4, Frame = 8, List = 16, Script = 32, Xhr = 64, Font = 128, Media = 256 }
#[derive(Default)]
pub struct Request {
    pub url: String, pub post: Vec<u8>, pub page: String, pub kind: Kind, pub tab: u32, pub page_gen: u32, pub idx: usize, pub alive: Option<Arc<AtomicBool>>,
    /// Lo que piden los scripts: método, cabeceras, si hacen falta permisos entre sitios, si solo vale el mismo sitio, y cookies (0 no, 1 en el mismo sitio, 2 siempre).
    pub method: String, pub heads: Vec<(String, String)>, pub cors: bool, pub same: bool, pub creds: u8, /** de una vez, aunque tarde */ pub whole: bool,
    /// Archivo de una extensión que quien pide puede leer, y si es una extensión con permiso para ese sitio (no necesita el del propio sitio).
    pub file: Option<std::path::PathBuf>, pub free: bool, /** qué JavaScript de la página lo pide: 0 el suyo, los demás de extensiones */ pub who: u32, /** número de la petición, para las extensiones que vigilan la red */ pub num: u32, /** la pide una web de internet: no puede llegar a este equipo ni a la red de casa */ pub public: bool, /** lo que esa web se ha prohibido */ pub csp: Arc<crate::csp::Csp>, /** la pide una página que está dentro de esa web, o es para ponerla en ella: ver `Jar::room` */ pub top: String, /** es para guardarla: el nombre que propone la página, y si lo ha pedido la persona */ pub save: Option<(String, bool)>,
}
/// Una petición suelta: el sistema ni sigue las redirecciones ni guarda cookies.
pub struct Ask<'a> { pub u: &'a Url, pub method: &'a str, pub heads: &'a [(String, String)], pub body: &'a [u8], /** es para una web de internet: si resulta que quien contesta está en la red de casa, no se le manda nada */ pub public: bool, /** el contenido puede venir a trozos: 0 no, 1 si es para guardarlo, 2 sí, 3 si tarda; 4: es un WebSocket */ pub flow: u8, /** a dónde van: primero las cabeceras y luego cada trozo. Falso: ya no hace falta */ pub sink: Option<&'a dyn Fn(&Response, Vec<u8>) -> bool>, /** lo que se le va diciendo a un WebSocket */ pub talk: Option<Receiver<(u8, Vec<u8>)>>, /** para poder cortarla desde otro hilo */ pub cord: Option<&'a plat::Cord> }
/// Lo que mide un trozo de una descarga.
pub const PIECE: usize = 256 << 10;
impl Request { /** vale guardada en memoria para otra página */ fn cacheable(&self) -> bool { (matches!(self.kind, Kind::Css | Kind::Img | Kind::Script) && !self.cors) || self.kind == Kind::Font } /** cada origen tiene las suyas: lo que uno haya cargado no lo nota ni lo recibe otro, y su permiso solo vale para él */ fn key(&self) -> String { format!("{} {} {}", self.top, origin(&self.page), self.url) } pub fn dead(&self) -> bool { self.alive.as_ref().is_some_and(|a| !a.load(Ordering::Relaxed)) } }
#[derive(Default)]
pub struct Response { pub req: Request, pub url: String, pub ctype: String, pub body: Vec<u8>, pub error: String, pub status: u16, pub heads: Vec<(String, String)>, /** de otro sitio, y sin permiso para leerla */ pub cross: bool, pub opaque: bool, /** la ha desviado una extensión */ pub swapped: bool, /** ha contestado alguien de este equipo o de la red de casa */ pub near: bool, /** se pidió sin cifrar y se ha cambiado a cifrado */ pub raised: bool, /** el contenido, si viene a trozos */ pub flow: Option<Flow>, /** lo que pide un script, si no llega de una vez: 1 el principio, 2 otro trozo, 3 el final */ pub part: u8 }
impl Response { pub fn head(&self, k: &str) -> &str { self.heads.iter().find(|h| h.0 == k).map_or("", |h| &h.1) } }
pub const BODY_MAX: usize = 32 << 20; /** lo que pide un script puede ser más grande: juegos, mapas… */ pub const BIG_MAX: usize = 160 << 20;
/// Lo que ocupan ahora mismo las descargas por encima de `BODY_MAX`: entre todas, no más de `BIG_MAX` y medio.
pub struct Heavy(usize);
static HEAVY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
impl Heavy { pub const NONE: Heavy = Heavy(0); /** apunta que una llega a `n` bytes; falso: no cabe */ pub fn room(&mut self, n: usize) -> bool { while n > BODY_MAX + self.0 { if n > BIG_MAX || HEAVY.fetch_add(4 << 20, Ordering::Relaxed) + (4 << 20) > BIG_MAX / 2 * 3 { if n <= BIG_MAX { HEAVY.fetch_sub(4 << 20, Ordering::Relaxed); } return false; } self.0 += 4 << 20; } true } }
impl Drop for Heavy { fn drop(&mut self) { HEAVY.fetch_sub(self.0, Ordering::Relaxed); } }
const CACHE_MAX: usize = 12 << 20; const THREADS: usize = 24; /** de una sola pestaña a la vez: así ninguna deja sin red a las demás */ const PER_TAB: usize = 10;

#[derive(Default)]
struct Queue { v: VecDeque<Request>, idle: usize, total: usize, /** lo que sigue abierto después de contestar, por si alguien le dice algo */ lines: HashMap<Line, (u32, Arc<Mutex<Desk>>, Arc<AtomicBool>)>, /** hilos parados preguntando a una extensión */ held: usize, /** en marcha en cada pestaña */ run: HashMap<u32, usize> }
#[derive(Default)]
struct Cache { /** de qué tipo es cada uno, si se deja usar desde fuera (CORP) y lo que es */ m: HashMap<String, (String, String, Arc<[u8]>)>, size: usize }
pub type Jar = Arc<Mutex<crate::cookies::Jar>>;
/// Pestaña, página, quién de ella y qué número le puso.
pub type Line = (u32, u32, u32, usize); /** abiertas a la vez en todo el navegador, y en una sola pestaña */ const LINES: usize = 256; const PER_TAB_LINES: usize = 64;
/// Un sitio que ha pedido no abrirse nunca sin cifrar: cuál, hasta cuándo (segundos desde 1970; 0: ya no) y si vale para los que cuelgan de él.
pub type Vow = (String, u64, bool);
#[derive(Default)] struct Vows { m: HashMap<String, (u64, bool)>, /** hay algo que guardar */ fresh: bool }
/// Terminaciones que solo admiten webs cifradas, y sitios de sobra conocidos que siempre lo están: a estos no se entra sin cifrar ni la primera vez, aunque alguien por el camino haga creer que no hay otra forma.
/// límite: lista corta y escrita a mano; los demás sitios avisan antes de abrirse sin cifrar, y desde la primera visita se recuerda lo que pidan.
const SEALED: &str = " app dev page new day foo gle google chrome android youtube bank insurance boo dad phd prof esq rsvp meme ing zip mov nexus channel ";
const KNOWN: &str = " google.com google.es gmail.com youtube.com facebook.com messenger.com instagram.com whatsapp.com web.whatsapp.com x.com twitter.com tiktok.com reddit.com linkedin.com pinterest.com discord.com telegram.org web.telegram.org signal.org twitch.tv snapchat.com accounts.google.com mail.google.com drive.google.com docs.google.com pay.google.com \
microsoft.com live.com login.live.com outlook.com outlook.live.com office.com login.microsoftonline.com account.microsoft.com apple.com icloud.com appleid.apple.com yahoo.com mail.yahoo.com proton.me mail.proton.me protonmail.com dropbox.com mega.nz wetransfer.com zoom.us slack.com notion.so figma.com adobe.com canva.com \
amazon.com amazon.es amazon.co.uk amazon.de amazon.fr amazon.it ebay.com ebay.es aliexpress.com paypal.com stripe.com wise.com revolut.com n26.com bizum.es visa.com mastercard.com americanexpress.com coinbase.com binance.com kraken.com etsy.com wallapop.com booking.com airbnb.com airbnb.es uber.com netflix.com spotify.com accounts.spotify.com open.spotify.com steampowered.com store.steampowered.com steamcommunity.com epicgames.com \
bbva.es bancosantander.es caixabank.es bankinter.com ing.es bancsabadell.com openbank.es unicajabanco.es abanca.com kutxabank.es evobanco.com chase.com bankofamerica.com wellsfargo.com citi.com hsbc.co.uk barclays.co.uk sede.agenciatributaria.gob.es sede.seg-social.gob.es clave.gob.es \
github.com gitlab.com bitbucket.org stackoverflow.com npmjs.com crates.io rust-lang.org mozilla.org wikipedia.org es.wikipedia.org en.wikipedia.org wikimedia.org duckduckgo.com bing.com startpage.com search.brave.com ecosia.org qwant.com cloudflare.com dash.cloudflare.com openai.com chatgpt.com claude.ai anthropic.com ko-fi.com ";
fn known(h: &str) -> bool { let is = |l: &str, k: &str| !k.is_empty() && !k.contains(' ') && l.contains(&format!(" {k} ")); is(SEALED, h.rsplit_once('.').map_or("", |x| x.1)) || is(KNOWN, h.strip_prefix("www.").unwrap_or(h)) }
fn secs() -> u64 { (crate::js::date::now() / 1000.) as u64 }
impl Vows {
    fn holds(&self, h: &str) -> bool { let t = secs(); let mut k = h; loop { if self.m.get(k).is_some_and(|v| v.0 > t && (v.1 || k == h)) { return true; } match k.split_once('.') { Some((_, up)) => k = up, None => return false } } }
    /// Lo que dice la cabecera `Strict-Transport-Security`, que solo vale si ha llegado cifrada.
    fn hear(&mut self, h: &str, v: &str) {
        let get = |k: &str| v.split(';').find_map(|d| { let (a, b) = d.split_once('=').unwrap_or((d, "")); a.trim().eq_ignore_ascii_case(k).then(|| b.trim().trim_matches('"')) }); let Some(n) = get("max-age").and_then(|n| n.parse::<u64>().ok()) else { return }; if h.parse::<IpAddr>().is_ok() || h.starts_with('[') { return; }
        let new = (if n == 0 { 0 } else { secs() + n.min(63_072_000) }, get("includesubdomains").is_some()); let old = self.m.get(h); if n == 0 && old.is_none() || self.m.len() > 5000 && old.is_none() { return; } self.fresh |= old.is_none_or(|o| o.1 != new.1 || o.0.abs_diff(new.0) > 86400 || n == 0); self.m.insert(h.into(), new);
    }
}
struct Pool { jar: Jar, q: Mutex<Queue>, cv: Condvar, tx: Mutex<Sender<Response>>, cache: Mutex<Cache>, /** qué momentos vigila alguna extensión y, 16 bits más arriba, en cuáles quiere decidir */ watch: AtomicU32, asks: Mutex<Sender<Event>>, /** sitios que la persona ha aceptado ver sin cifrar, y los que han dicho que nunca */ clear: Mutex<HashSet<String>>, strict: Mutex<Vows>, far: Mutex<Option<Far>>, /** el que entra en la red de casa; el de siempre no puede */ casa: Mutex<Option<Far>> }
pub struct Net { pub jar: Jar, pool: Arc<Pool>, pub rx: Receiver<Response>, pub inflight: usize, pub asks: Receiver<Event>, count: u32 }

pub fn b64(s: &[u8]) -> Vec<u8> {
    let (mut o, mut v, mut bits) = (Vec::with_capacity(s.len() * 3 / 4), 0u32, 0);
    for &c in s { let d = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, _ => continue }; v = v << 6 | d as u32; bits += 6; if bits >= 8 { bits -= 8; o.push((v >> bits) as u8); } }
    o
}
pub fn to_b64(s: &[u8]) -> String { const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"; let mut o = String::with_capacity(s.len() * 4 / 3 + 4); for c in s.chunks(3) { let v = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; for i in 0..4 { o.push(if i > c.len() { '=' } else { T[(v >> (18 - 6 * i) & 63) as usize] as char }); } } o }
pub fn unpct(s: &[u8]) -> Vec<u8> {
    let (mut o, mut i) = (Vec::with_capacity(s.len()), 0);
    while i < s.len() { if s[i] == b'%' { if let (Some(x), Some(y)) = (hexv(s.at(i + 1)), hexv(s.at(i + 2))) { o.push((x * 16 + y) as u8); i += 3; continue; } } o.push(s[i]); i += 1; }
    o
}
/// Quien presta a la ventana los archivos de este equipo, que desde su caja no los ve: el lanzador, y solo lo que ha abierto la persona y lo que eso lleva al lado.
pub type Lender = Box<dyn FnMut(&str) -> Option<std::fs::File> + Send>; pub static LENDER: Mutex<Option<Lender>> = Mutex::new(None);
/// `own`: es nuestro (de una extensión), y ese sí se ve.
fn read_file(p: &str, own: bool, r: &mut Response) {
    use std::io::Read; let f = match &mut *LENDER.lock().unwrap_or_else(|e| e.into_inner()) { Some(l) if !own => match l(p) { Some(f) => f, None => { r.error = "El navegador está encerrado para que ninguna web pueda llegar a tus archivos, así que él tampoco los ve. Para abrir uno, arrástralo sobre el icono del navegador.".into(); return; } }, _ => match std::fs::File::open(p) { Ok(f) => f, Err(_) => { r.error = "No se encuentra el archivo.".into(); return; } } };
    let most = if p.to_ascii_lowercase().ends_with(".pdf") { BIG_MAX } else { BODY_MAX } as u64; if f.metadata().is_ok_and(|m| m.len() > most) { r.error = "Archivo demasiado grande.".into(); return; } let mut b = vec![]; if f.take(most).read_to_end(&mut b).is_err() { r.error = "No se puede leer el archivo.".into(); return; } (r.body, r.status) = (b, 200);
    let ext = p.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    r.ctype = sw!(atom(ext.as_bytes()); "html" | "htm" => "text/html".into(), "css" => "text/css".into(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" => format!("image/{ext}"), "js" | "mjs" => "text/javascript".into(), "json" => "application/json".into(), "pdf" => "application/pdf".into(), _ => "text/plain; charset=utf-8".into());
}
fn pair(k: &str, v: &str) -> (String, String) { (k.into(), v.into()) }
/// En qué sistema dice que está: el que es, sin más detalle del que dan los demás navegadores.
#[cfg(windows)] macro_rules! on { ($t:literal) => { concat!("Mozilla/5.0 (Windows NT 10.0; Win64; x64)", $t) } }
#[cfg(target_os = "macos")] macro_rules! on { ($t:literal) => { concat!("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)", $t) } }
#[cfg(target_os = "ios")] macro_rules! on { ($t:literal) => { concat!("Mozilla/5.0 (iPhone; CPU iPhone OS 18_5 like Mac OS X)", $t) } }
#[cfg(target_os = "android")] macro_rules! on { ($t:literal) => { concat!("Mozilla/5.0 (Linux; Android 10; K)", $t) } }
#[cfg(not(any(windows, target_vendor = "apple", target_os = "android")))] macro_rules! on { ($t:literal) => { concat!("Mozilla/5.0 (X11; Linux x86_64)", $t) } }
#[cfg(not(any(target_os = "ios", target_os = "android")))] const ALIKE: &str = on!(" AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36"); #[cfg(not(any(target_os = "ios", target_os = "android")))] pub const UA: &str = on!(" AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Safari/537.36 Plume/0.4");
#[cfg(any(target_os = "ios", target_os = "android"))] const ALIKE: &str = on!(" AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Mobile Safari/537.36"); #[cfg(any(target_os = "ios", target_os = "android"))] pub const UA: &str = on!(" AppleWebKit/537.36 (KHTML, like Gecko) Chrome/159.0.0.0 Mobile Safari/537.36 Plume/0.4");
/// Con qué nombre se presenta el navegador ante esa web. El suyo va al final, como hacen casi todos; WhatsApp no abre si ve uno que no conoce, y el buscador de Google exige pruebas a quien dice ser Chrome sin serlo; la Wikipedia, si además no se conecta como Chrome.
pub fn ua(host: &str) -> &'static str { let is = |d: &str| host == d || host.strip_suffix(d).is_some_and(|h| h.ends_with('.')); if is("whatsapp.com") || is("whatsapp.net") { ALIKE } else if host.starts_with("www.google.") || cfg!(not(windows)) && ["wikipedia.org", "wikimedia.org", "wiktionary.org", "wikidata.org", "wikibooks.org", "wikiquote.org", "wikisource.org", "mediawiki.org"].iter().any(|d| is(d)) { on!(" Plume/0.4") } else { UA } }
fn lang() -> (String, String) { ("Accept-Language".into(), crate::say::wanted()) }
/// ¿Dice el servidor que este script vale para mucho rato? Los demás pueden ser distintos cada vez.
fn lasting(r: &Response) -> bool { let c = r.head("cache-control").to_ascii_lowercase(); !c.contains("no-") && c.split("max-age=").nth(1).is_some_and(|v| numd(v.as_bytes(), 0.) >= 3600.) }
// ---------- lo que vigilan las extensiones ----------
/// Momentos de una petición. En los `WAITS` primeros una extensión puede cambiar lo que va a pasar; los demás solo se cuentan.
pub const STAGES: [&str; 8] = ["onBeforeRequest", "onBeforeSendHeaders", "onHeadersReceived", "onSendHeaders", "onBeforeRedirect", "onResponseStarted", "onCompleted", "onErrorOccurred"];
pub const WAITS: usize = 3; const BLOCKED: &str = "net::ERR_BLOCKED_BY_CLIENT";
/// Lo que han decidido: cortarla, mandarla a otra dirección (con su archivo, si es de una extensión) o cambiar las cabeceras.
#[derive(Default)] pub struct Verdict { pub cancel: bool, pub to: Option<(String, Option<std::path::PathBuf>)>, pub heads: Option<Vec<(String, String)>> }
/// Un momento de una petición. `more`: a dónde se desvía o qué ha fallado. `back`: por dónde se espera la decisión; soltarlo es dejarla seguir.
pub struct Event { pub num: u32, pub stage: usize, pub url: String, pub method: String, pub kind: Kind, pub page: String, pub tab: u32, pub status: u16, pub heads: Vec<(String, String)>, pub body: Vec<u8>, pub more: String, pub cached: bool, pub at: std::time::Instant, pub back: Option<Sender<Verdict>> }
/// Lo que se sabe de una petición en marcha al contarla.
struct Hop<'a> { p: &'a Arc<Pool>, url: &'a str, method: &'a str }
impl Hop<'_> {
    /// Cuenta un momento a quien lo vigile y, si alguien quiere decidir, espera. Si no vigila nadie, no hace nada.
    fn tell(&self, stage: usize, r: &Response, heads: &[(String, String)], body: &[u8], more: &str, cached: bool) -> Verdict {
        let w = self.p.watch.load(Ordering::Relaxed); if w >> stage & 1 == 0 || r.req.kind == Kind::List { return Verdict::default(); } let (tx, rx) = channel(); let back = (stage < WAITS && w >> (stage + 16) & 1 == 1).then_some(tx); let waits = back.is_some();
        let e = Event { num: r.req.num, stage, url: self.url.into(), method: self.method.into(), kind: r.req.kind, page: r.req.page.clone(), tab: r.req.tab, status: r.status, heads: heads.to_vec(), body: body.get(..1 << 20).unwrap_or(body).to_vec(), more: more.into(), cached, at: std::time::Instant::now(), back }; if self.p.asks.lock().unwrap_or_else(|e| e.into_inner()).send(e).is_err() { return Verdict::default(); } plat::wake(); if !waits { return Verdict::default(); }
        // Mientras espera, otro hilo puede ocupar su puesto: quien decide puede necesitar la red.
        { let mut q = self.p.q.lock().unwrap_or_else(|e| e.into_inner()); q.total -= 1; q.held += 1; self.p.grow(&mut q); } let v = rx.recv_timeout(Duration::from_secs(20)).unwrap_or_default(); { let mut q = self.p.q.lock().unwrap_or_else(|e| e.into_inner()); q.total += 1; q.held -= 1; } v
    }
    /// Cumple lo decidido: cortarla o desviarla, como si lo hubiera hecho el servidor. Falso: sigue como iba.
    fn obey(&self, v: &mut Verdict, r: &mut Response) -> bool {
        if v.cancel || v.to.is_some() { r.flow = None; } if v.cancel { (r.error, r.status) = ("Bloqueado por una extensión.".into(), 0); r.body.clear(); r.heads.clear(); self.tell(7, r, &[], &[], BLOCKED, false); return true; } let Some((to, file)) = v.to.take() else { return false }; let u = parse(to.as_bytes()); r.swapped = true; r.body.clear();
        r.heads = vec![pair("location", &to), pair("access-control-allow-origin", &origin(&r.req.page)), pair("access-control-allow-credentials", "true")]; r.status = 307; self.tell(4, r, &r.heads, &[], &to, false);
        match u { Some(u) if u.scheme == "data" => { r.status = 0; r.url = to; inline(&u, r); } Some(u) if u.scheme == EXT => { r.status = 0; r.url = to; match file { Some(f) => read_file(&f.to_string_lossy(), true, r), None => r.error = STOPPED.into() } } _ => {} } true
    }
}
impl Pool {
    /// Pone otro hilo si hay más trabajo que hilos libres.
    fn grow(self: &Arc<Pool>, q: &mut Queue) { if q.idle < q.v.len() && q.total < THREADS && q.total + q.held < THREADS * 4 { let p = self.clone(); if std::thread::Builder::new().stack_size(512 << 10).spawn(move || worker(p)).is_ok() { q.total += 1; } } }
    /// Reparte lo que va llegando de algo que un script dejó abierto: lo que tarda, o un WebSocket. Mientras, otro hilo ocupa el sitio de este.
    fn stream(self: &Arc<Pool>, f: Flow, r: Response) {
        let line = (r.req.tab, r.req.page_gen, r.req.who, r.req.idx); let alive = r.req.alive.clone(); let cut = Arc::new(AtomicBool::new(false)); let lock = || self.q.lock().unwrap_or_else(|e| e.into_inner()); let put = |r: Response| { let ok = self.tx.lock().unwrap_or_else(|e| e.into_inner()).send(r).is_ok(); plat::wake(); ok };
        let part = |part, status, body, error: String| Response { req: Request { kind: Kind::Xhr, tab: line.0, page_gen: line.1, who: line.2, idx: line.3, ..Default::default() }, part, status, body, error, ..Default::default() };
        { let mut q = lock(); if q.lines.len() >= LINES || q.lines.keys().filter(|l| l.0 == line.0).count() >= PER_TAB_LINES { drop(q); put(part(0, 0, vec![], "Demasiadas conexiones abiertas.".into())); return; } q.lines.insert(line, (f.n, f.desk.clone(), cut.clone())); q.total -= 1; self.grow(&mut q); }
        let stop = || cut.load(Ordering::Relaxed) || alive.as_ref().is_some_and(|a| !a.load(Ordering::Relaxed));
        if put(Response { part: 1, ..r }) { while let Some((n, _, b, e, how)) = f.turn(1000, stop) { if stop() { break; } let more = how & MORE != 0; if !put(part(if more { 2 } else { 3 }, n, b, e)) || !more { break; } } } let mut q = lock(); q.total += 1; q.lines.remove(&line);
    }
    /// Le dice algo a lo que sigue abierto: 0 que se deje; a un WebSocket, 5 un texto, 6 unos datos y 7 que se cierre (dos bytes con el código, y por qué).
    fn say(&self, line: Line, op: u8, b: Vec<u8>) {
        let q = self.q.lock().unwrap_or_else(|e| e.into_inner()); let Some((n, desk, cut)) = q.lines.get(&line) else { return }; if op == 0 { cut.store(true, Ordering::Relaxed); } else if !matches!(op, 5..=7) { return; }
        let m: Errand = (if op == 0 { None } else { Some((Url::default(), String::new(), vec![], b, false)) }, op); if let Some(w) = &desk.lock().unwrap_or_else(|e| e.into_inner()).out { let _ = w.send(pack(*n, 0, &m)); }
    }
    fn cached(&self, r: &mut Response) -> bool { let c = self.cache.lock().unwrap_or_else(|e| e.into_inner()); let Some((t, lent, b)) = c.m.get(&r.req.key()) else { return false }; r.ctype = t.clone(); if !lent.is_empty() { r.heads = vec![("cross-origin-resource-policy".into(), lent.clone())]; } r.body = b.to_vec(); r.status = 200; true }
}

// ---------- el proceso de la red ----------
/// Abre el proceso de la red, en vez del que hubiera, y da por dónde hablarle.
pub type Dial = Box<dyn FnMut() -> Option<Pipe> + Send>;
/// Lo que se le encarga: una petición suelta, sin decirle de qué página es, y si puede venir a trozos (`Ask::flow`). Sin petición: 1, el siguiente trozo de la de ese número; 0, ya no hace falta.
type Errand = (Option<(Url, String, Vec<(String, String)>, Vec<u8>, bool)>, u8);
/// Lo que contesta: estado, cabeceras, contenido, qué ha fallado, y suma de: 1 si era de la red de casa, 2 si hay más trozos. Con el número 0, saluda.
type Reply = (u16, Vec<(String, String)>, Vec<u8>, String, u8); const MORE: u8 = 2;
/// Un contenido que llega a trozos, y solo cuando se pide el siguiente: por grande que sea, no ocupa memoria.
pub struct Flow { n: u32, desk: Arc<Mutex<Desk>>, rx: Receiver<Reply> }
impl Flow {
    fn say(&self, how: u8) { if let Some(w) = &self.desk.lock().unwrap_or_else(|e| e.into_inner()).out { let m: Errand = (None, how); let _ = w.send(pack(self.n, 0, &m)); } }
    /// El siguiente trozo; nada: ya está todo. Si se deja, el fallo no dice nada.
    pub fn next(&self, stop: &AtomicBool) -> Result<Option<Vec<u8>>, String> { match self.turn(100, || stop.load(Ordering::Relaxed)) { Some((_, _, b, _, f)) if f & MORE != 0 => Ok(Some(b)), Some((_, _, _, e, _)) if e.is_empty() => Ok(None), Some((_, _, _, e, _)) => Err(e), None => Err(String::new()) } }
    /// Lo siguiente que llegue, mirando cada `ms` si se ha dejado; nada: se ha dejado.
    fn turn(&self, ms: u64, stop: impl Fn() -> bool) -> Option<Reply> { self.say(1); loop { match self.rx.recv_timeout(Duration::from_millis(ms)) { Ok(r) => return Some(r), Err(RecvTimeoutError::Timeout) if !stop() => {} Err(RecvTimeoutError::Timeout) => return None, Err(_) => return Some((1006, vec![], vec![], "La conexión se cortó.".into(), 0)) } } }
}
impl Drop for Flow { fn drop(&mut self) { self.desk.lock().unwrap_or_else(|e| e.into_inner()).waits.remove(&self.n); self.say(0); } }
/// Quién espera cada respuesta, y por dónde se habla con el proceso (nada: ha terminado). `met`: ya ha saludado.
#[derive(Default)] struct Desk { waits: HashMap<u32, Sender<Reply>>, out: Option<Sender<Vec<u8>>>, met: bool }
/// El proceso de la red, visto desde la ventana. Nace cuando hace falta, y otra vez si se cae o se va.
struct Far { dial: Dial, now: Arc<Mutex<Desk>>, n: u32 }
impl Far {
    /// Que haya uno en marcha.
    fn up(&mut self) -> Option<()> {
        if self.now.lock().unwrap_or_else(|e| e.into_inner()).out.is_some() { return Some(()); } let desk = Arc::new(Mutex::new(Desk::default())); let d = desk.clone(); let mut g = desk.lock().unwrap_or_else(|e| e.into_inner());
        g.out = Some(hear((self.dial)()?, HUGE, move |m: Option<(u32, u32, Reply)>| {
            let mut d = d.lock().unwrap_or_else(|e| e.into_inner());
            match m {
                None => { d.out = None; d.waits.clear(); } Some((0, ..)) if !d.met => { d.met = true; }
                Some((0, ..)) => if d.waits.is_empty() { d.out = None; }   // saludar otra vez es querer irse. Lo decide la ventana: así nunca se va con algo recién pedido
                Some((n, _, r)) => if r.4 & MORE != 0 { if let Some(t) = d.waits.get(&n) { let _ = t.send(r); } } else if let Some(t) = d.waits.remove(&n) { let _ = t.send(r); }
            } true
        })?); drop(g); self.now = desk; Some(())
    }
    fn send(&mut self, a: &Ask) -> Option<(u32, Arc<Mutex<Desk>>, Receiver<Reply>)> {
        self.n = self.n.checked_add(1).unwrap_or(1); let m: Errand = (Some((a.u.clone(), a.method.into(), a.heads.to_vec(), a.body.to_vec(), a.public)), a.flow); let b = pack(self.n, 0, &m); drop(m); if b.len() > MAX { return None; }
        self.up()?; let (tx, rx) = channel(); { let mut d = self.now.lock().unwrap_or_else(|e| e.into_inner()); if let Some(w) = &d.out { let _ = w.send(b); d.waits.insert(self.n, tx); } } Some((self.n, self.now.clone(), rx))
    }
}
impl Pool {
    /// ¿Ha pedido ese sitio que nunca se abra sin cifrar? Y si es una dirección sin cifrar de uno que sí.
    fn sworn(&self, h: &str) -> bool { known(h) || self.strict.lock().unwrap_or_else(|e| e.into_inner()).holds(h) }
    fn vowed(&self, url: &str) -> bool { url.starts_with("http:") && self.sworn(&host(url)) }
    /// Una petición suelta, desde el proceso de la red. Sin él (solo en las pruebas), desde este mismo.
    fn http(&self, a: &Ask, r: &mut Response) {
        self.by(&self.far, a, r); let inner = |r: &Response| r.near && r.status == 0 && r.error.is_empty() && !a.public; if !inner(r) { return; }   // es de la red de casa y la persona la quiere ver: el de siempre no le ha dicho nada, y va otro
        r.near = false; if self.casa.lock().unwrap_or_else(|e| e.into_inner()).is_some() { self.by(&self.casa, a, r); } if r.status == 0 && r.error.is_empty() { r.error = "No se ha podido hacer la petición.".into(); }
    }
    fn by(&self, who: &Mutex<Option<Far>>, a: &Ask, r: &mut Response) {
        let call = { let mut f = who.lock().unwrap_or_else(|e| e.into_inner()); let Some(f) = f.as_mut() else { drop(f); return plat::http(a, r) }; f.send(a) }; let Some((n, desk, rx)) = call else { r.error = "No se ha podido hacer la petición.".into(); return }; let t0 = std::time::Instant::now();
        loop {
            match rx.recv_timeout(Duration::from_millis(100)) {
                Ok((status, heads, body, error, how)) => { (r.status, r.body, r.error, r.near) = (status, body, error, how & 1 != 0); if how & MORE != 0 { r.flow = Some(Flow { n, desk, rx }); } r.heads = heads.into_iter().map(|(k, v)| (k.to_ascii_lowercase(), v)).collect(); r.ctype = r.head("content-type").to_ascii_lowercase(); return; }
                Err(RecvTimeoutError::Timeout) if !r.req.dead() && t0.elapsed().as_secs() < 180 => {}
                Err(RecvTimeoutError::Timeout) => { let mut d = desk.lock().unwrap_or_else(|e| e.into_inner()); d.waits.remove(&n); if let Some(w) = &d.out { let m: Errand = (None, 0); let _ = w.send(pack(n, 0, &m)); } r.error = "El sitio tarda demasiado en responder.".into(); return; }
                // Uno que se cae puede haberlo tirado un sitio, y uno que no nace no es excusa: jamás se hace desde la ventana.
                Err(_) => { r.error = "La conexión se cortó.".into(); return; }
            }
        }
    }
}
/// Lo que aguanta sin nada que hacer. Lo que Windows guarda por cada sitio (conexiones, certificados) pasa de 20 MB con unas pocas webs, y solo se suelta al irse.
const IDLE: Duration = if cfg!(test) { Duration::from_millis(300) } else { Duration::from_secs(60) };
/// Una petición en marcha: si aún interesa, por dónde se pide el trozo siguiente, por dónde se le habla y con qué se corta.
struct Live { on: Arc<AtomicBool>, go: Sender<()>, say: Sender<(u8, Vec<u8>)>, cord: Arc<plat::Cord> }
/// El proceso de la red por dentro: hace cada encargo y lo devuelve. No sabe de quién es ni guarda nada.
pub fn serve(p: Pipe) {
    let (tx, rx) = channel(); let Some(w) = hear(p, MAX, move |m: Option<(u32, u32, Errand)>| tx.send(m).is_ok()) else { return }; let hello = || { let _ = w.send(pack(0, 0, &Reply::default())); }; hello(); let live = Arc::new(Mutex::new(HashMap::<u32, Live>::new()));
    loop {
        let (n, _, m) = match rx.recv_timeout(IDLE) { Ok(Some(m)) => m, Err(RecvTimeoutError::Timeout) => { if live.lock().unwrap_or_else(|e| e.into_inner()).is_empty() { hello(); } continue; } _ => return };
        let (Some((u, method, heads, body, public)), flow) = m else { if let Some(t) = live.lock().unwrap_or_else(|e| e.into_inner()).get(&n) { if m.1 == 0 { t.on.store(false, Ordering::Relaxed); t.cord.cut(); } let _ = t.go.send(()); } continue }; if flow > 4 { if let Some(t) = live.lock().unwrap_or_else(|e| e.into_inner()).get(&n) { let _ = t.say.send((flow, body)); } continue; }
        let (alive, (go, more), (say, talk), cord) = (Arc::new(AtomicBool::new(true)), channel(), channel(), Arc::new(plat::Cord::default())); live.lock().unwrap_or_else(|e| e.into_inner()).insert(n, Live { on: alive.clone(), go, say, cord: cord.clone() }); let (out, live) = (w.clone(), live.clone());
        let ok = std::thread::Builder::new().stack_size(512 << 10).spawn(move || {
            let mut r = Response { req: Request { alive: Some(alive), ..Default::default() }, ..Default::default() }; let met = std::cell::Cell::new(false);   // las cabeceras salen solas; después, cada trozo espera a que lo pidan
            let sink = |r: &Response, b: Vec<u8>| { if met.replace(true) { return more.recv().is_ok() && !r.req.dead() && out.send(pack(n, 0, &(r.status, Vec::<(String, String)>::new(), b, String::new(), MORE))).is_ok(); } let m: Reply = (r.status, r.heads.clone(), vec![], String::new(), r.near as u8 | MORE); out.send(pack(n, 0, &m)).is_ok() };
            plat::http(&Ask { u: &u, method: &method, heads: &heads, body: &body, public, flow, sink: (flow > 0).then_some(&sink), talk: Some(talk), cord: Some(&cord) }, &mut r); if met.get() { let _ = more.recv(); } if !r.req.dead() { let m: Reply = (r.status, r.heads, r.body, r.error, r.near as u8); let _ = out.send(pack(n, 0, &m)); }
            let idle = { let mut l = live.lock().unwrap_or_else(|e| e.into_inner()); l.remove(&n); l.is_empty() }; if idle { plat::trim(); }
        }).is_ok(); if !ok { let m: Reply = (0, vec![], vec![], "No se ha podido hacer la petición.".into(), 0); let _ = w.send(pack(n, 0, &m)); }
    }
}

/// Una dirección `data:`, que lleva dentro su contenido.
fn inline(u: &Url, r: &mut Response) { if let Some((t, d)) = u.path.split_once(',') { let t = t.to_ascii_lowercase(); let cut = t.trim_end().strip_suffix("base64").and_then(|t| t.trim_end().strip_suffix(';')); let d = unpct(d.as_bytes()); r.body = if cut.is_some() { b64(&d) } else { d }; let t = cut.unwrap_or(&t); r.ctype = if t.contains('/') { t.into() } else if t.starts_with(';') { format!("text/plain{t}") } else { "text/plain;charset=us-ascii".into() }; r.heads.push(("content-type".into(), r.ctype.clone())); r.status = 200; } }
pub const INSIDE: &str = "Bloqueado: una web de internet intentaba entrar en este equipo o en la red de casa.";
/// La única salida a la red. Lo que pide una web de internet no llega a este equipo ni a la red de casa (el router, una impresora, un programa abierto),
/// tampoco si el nombre parece de fuera y lleva dentro: quien conecta (`plat::http`) mira a qué dirección va y lo deja antes de decir nada. Por una conexión que ya estuviera
/// abierta no se vuelve a mirar, así que los nombres que han llevado a casa se recuerdan lo que Windows las guarda, y algo más.
fn out(p: &Pool, a: &Ask, r: &mut Response) {
    static HOMES: Mutex<Vec<(String, std::time::Instant)>> = Mutex::new(vec![]); let home = |on: bool| { let mut l = HOMES.lock().unwrap_or_else(|e| e.into_inner()); l.retain(|h| h.1.elapsed().as_secs() < 300 && !(on && h.0 == a.u.host)); if on { l.push((a.u.host.clone(), std::time::Instant::now())); } l.iter().any(|h| h.0 == a.u.host) };
    if a.public && (near_host(&a.u.host) || home(false)) { r.error = INSIDE.into(); return; } p.http(a, r); if r.near { home(true); } if a.public && r.near { *r = Response { req: std::mem::take(&mut r.req), url: std::mem::take(&mut r.url), error: INSIDE.into(), ..Default::default() }; }
}
/// Quién pide y para qué, como lo cuentan los demás navegadores: así el servidor puede rechazar lo que venga de otra web.
fn meta(q: &Request, far: u8, mode: &str) -> [(String, String); 3] { [pair("Sec-Fetch-Site", ["none", "same-origin", "same-site", "cross-site"][far as usize]), pair("Sec-Fetch-Mode", mode), pair("Sec-Fetch-Dest", match q.kind { Kind::Doc => "document", Kind::Css => "style", Kind::Img => "image", Kind::Script => "script", Kind::Font => "font", Kind::Media => "video", Kind::Frame => "iframe", _ => "empty" })] }
/// Lo lejos que queda de quien pide: 0 la persona, 1 el mismo origen, 2 el mismo sitio, 3 otro.
fn far(page: &str, url: &str) -> u8 { if page.is_empty() { 0 } else if origin(page) == origin(url) { 1 } else if site(&host(page)) == site(&host(url)) && page.starts_with("https:") == url.starts_with("https:") { 2 } else { 3 } }
/// ¿Es de un tipo que no puede ser un script o una hoja de estilos? Con `nosniff`, solo vale el tipo exacto.
fn wrong(r: &Response) -> bool { let t = r.ctype.split(';').next().unwrap_or("").trim(); let firm = r.head("x-content-type-options").trim().eq_ignore_ascii_case("nosniff"); match r.req.kind { Kind::Script => t == "text/csv" || ["image/", "audio/", "video/"].iter().any(|k| t.starts_with(k)) || (firm && !matches!(t, "text/javascript" | "application/javascript" | "application/x-javascript" | "text/ecmascript" | "application/ecmascript" | "text/x-javascript")), Kind::Css => firm && t != "text/css", _ => false } }
/// ¿Ha dicho su sitio que no se use desde otros (`Cross-Origin-Resource-Policy`)? A lo que se pide con permiso (CORS) y a las páginas no les afecta.
fn kept_in(r: &Response) -> bool { let (a, b) = (&r.req.page, &r.url); !r.req.cors && a.starts_with("http") && matches!(r.req.kind, Kind::Css | Kind::Img | Kind::Script | Kind::Media) && match r.head("cross-origin-resource-policy").trim() { "same-origin" => origin(a) != origin(b), "same-site" => origin(a) != origin(b) && (site(&host(a)) != site(&host(b)) || a.starts_with("https:") != b.starts_with("https:")), "cross-origin" => false, _ => r.req.csp.names("solo-prestado") && origin(a) != origin(b) } }
impl Response { fn hold(&mut self) { self.error = "El otro sitio no deja que se use desde fuera (CORP).".into(); self.body.clear(); } }
/// Una petición con las cookies que tocan, contándosela a las extensiones que vigilen la red; se queda con las cookies que manden de vuelta.
fn send(p: &Arc<Pool>, url: &str, u: &Url, method: &str, mut heads: Vec<(String, String)>, body: &[u8], cookies: bool, cross: u8, r: &mut Response) {
    r.flow = None; r.body.clear(); r.heads.clear(); r.status = 0; let h = Hop { p, url, method }; let mut v = h.tell(0, r, &[], body, "", false); if h.obey(&mut v, r) { return; }
    if cookies { let c = p.jar.lock().unwrap_or_else(|e| e.into_inner()).room(&r.req.top, u).sent(u, cross); if !c.is_empty() { heads.push(pair("Cookie", &c)); } }
    if p.watch.load(Ordering::Relaxed) != 0 {
        heads.push(pair("User-Agent", ua(&host(&url)))); let mut v = h.tell(1, r, &heads, &[], "", false); if h.obey(&mut v, r) { return; } if let Some(l) = v.heads { heads = l; heads.retain(|(k, v)| token(k) && !v.bytes().any(|c| c < 32 && c != b'\t' || c == 127) && !matches!(&k.to_ascii_lowercase()[..], "host" | "content-length" | "transfer-encoding" | "connection" | "expect" | "te" | "trailer" | "upgrade" | "keep-alive")); }
        h.tell(3, r, &heads, &[], "", false); heads.retain(|h| h.0 != "User-Agent" || h.1 != ua(&host(&url))); if r.req.cacheable() && url == r.req.url && p.cached(r) { for s in [5, 6] { h.tell(s, r, &[], &[], "", true); } return; }
    }
    let flow = if r.req.save.is_some() { 2 } else if r.req.kind == Kind::Xhr && !r.req.whole { 3 } else { matches!(r.req.kind, Kind::Doc | Kind::Frame) as u8 }; out(p, &Ask { u, method, heads: &heads, body, public: r.req.public, flow, sink: None, talk: None, cord: None }, r); if r.body.len() > BODY_MAX && r.req.kind != Kind::Xhr && !crate::save::pdf(&r.ctype) { r.body.clear(); r.error = "Respuesta demasiado grande.".into(); } if !r.error.is_empty() { h.tell(7, r, &[], &[], "net::ERR_FAILED", false); return; }
    let mut v = h.tell(2, r, &r.heads, &[], "", false); if h.obey(&mut v, r) { return; } if let Some(l) = v.heads { r.heads = l.into_iter().map(|(k, v)| (k.to_ascii_lowercase(), v)).collect(); r.ctype = r.head("content-type").to_ascii_lowercase(); }
    if u.scheme == "https" && let v = r.head("strict-transport-security") && !v.is_empty() { p.strict.lock().unwrap_or_else(|e| e.into_inner()).hear(&u.host, v); }
    if cookies { let mut j = p.jar.lock().unwrap_or_else(|e| e.into_inner()); for (_, v) in r.heads.iter().filter(|h| h.0 == "set-cookie") { j.room(&r.req.top, u).set(u, v, true); } }
    if moved(r) { h.tell(4, r, &r.heads, &[], &resolve(url, r.head("location").as_bytes()), false); } else { for s in [5, 6] { h.tell(s, r, &r.heads, &[], "", false); } }
}
/// ¿Se lo ha prohibido la propia web? Se mira en cada salto; lo que desvía una extensión es cosa de la persona.
fn barred(r: &Response, url: &str, hop: bool) -> bool { let what = match r.req.kind { Kind::Script => "script", Kind::Css => "style", Kind::Img => "img", Kind::Xhr => "connect", Kind::Font => "font", Kind::Media => "media", _ => return false }; !r.swapped && r.req.file.is_none() && !r.req.csp.url(what, &if url.starts_with("ws") { url.replacen("ws", "http", 1) } else { url.into() }, hop) }
/// Lo que se contesta a lo que no deja pasar el bloqueador.
pub const STOPPED: &str = "Bloqueado.";
const BARRED: &str = "Bloqueado: la propia web lo prohíbe (CSP).";
fn moved(r: &Response) -> bool { matches!(r.status, 301 | 302 | 303 | 307 | 308) && !r.head("location").is_empty() }
/// Páginas, estilos, imágenes y scripts normales. Sin cookies de terceros.
/// Un formulario con archivos empieza por la raya que separa sus partes, y uno corriente no puede empezar así: con mirarlo se sabe de qué clase es.
fn form_type(b: &[u8]) -> String { match b.strip_prefix(b"--").and_then(|r| r[..r.len().min(72)].windows(2).position(|w| w == b"\r\n").map(|i| &r[..i])).filter(|m| !m.is_empty() && m.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'-')) { Some(m) => format!("multipart/form-data; boundary={}", m.text()), None => "application/x-www-form-urlencoded".into() } }
fn plain(p: &Arc<Pool>, r: &mut Response) {
    let q = &mut r.req; let doc = matches!(q.kind, Kind::Doc | Kind::Frame); let mut body = std::mem::take(&mut q.post); let extra = std::mem::take(&mut q.heads); let home = host(&q.page); let safe = q.kind != Kind::Doc && q.page.starts_with("https:"); let (mut way, mut last) = (0, String::new()); let accept = match q.kind { Kind::Img => "image/webp,image/png,image/jpeg,image/*;q=0.8", Kind::Css => "text/css,*/*;q=0.1", Kind::Script | Kind::Media => "*/*", _ => "text/html,application/xhtml+xml,*/*;q=0.8" }; let mut url = r.url.clone();
    for _ in 0..20 {
        // Las páginas se piden siempre cifradas; si un sitio no puede, lo decide la persona.
        r.raised = doc && url.starts_with("http:") && { let h = host(&url); !near_host(&h) && (!p.clear.lock().unwrap_or_else(|e| e.into_inner()).contains(&h) || p.sworn(&h)) }; if r.raised || p.vowed(&url) { url.replace_range(..5, "https:"); } r.url.clone_from(&url); if r.raised && url == last { r.error = "El sitio solo funciona sin cifrar.".into(); return; }
        let Some(u) = parse(url.as_bytes()).filter(|u| u.web()) else { r.error = "Dirección no válida.".into(); return }; last.clone_from(&url); way = far(&r.req.page, &url).max(way); let mut h = vec![pair("Accept", accept), lang()]; if !body.is_empty() { h.push(pair("Content-Type", &form_type(&body))); if !r.req.page.is_empty() { h.push(pair("Origin", &origin(&r.req.page))); } } h.extend(meta(&r.req, way, if doc { "navigate" } else { "no-cors" })); if r.req.kind == Kind::Frame && r.req.page.starts_with("http") { h.push(pair("Referer", &(origin(&r.req.page) + "/"))); } if option_env!("NAV_LAB").is_some() && r.req.kind == Kind::Doc && let Ok(v) = std::env::var("NAV_REF") { h.push(pair("Referer", &v)); }   // la única vez que se dice de dónde se viene, y solo el sitio: hay vídeos que sin eso no se dejan poner
         h.extend(extra.iter().filter(|(k, v)| k.eq_ignore_ascii_case("range") && span(v)).cloned()); let same = site(&home) == site(&u.host);
        send(p, &url, &u, if body.is_empty() { "GET" } else { "POST" }, h, &body, doc || same, if same || r.req.page.is_empty() { 0 } else if body.is_empty() && r.req.kind == Kind::Doc { 1 } else { 2 }, r); if !r.error.is_empty() || r.req.dead() || !moved(r) { return; }
        let mut to = resolve(&url, r.head("location").as_bytes()); if safe && to.starts_with("http:") { to.replace_range(..5, "https:"); } if !to.contains('#') && !u.frag.is_empty() { to.push('#'); to += &u.frag; } if barred(r, &to, true) { r.error = BARRED.into(); r.body.clear(); return; } if r.status < 304 { body.clear(); } url = to; r.req.public |= doc && !r.near;   // la persona ha pedido una de internet: que ella no la mande a su casa sin avisar
    }
    r.error = "Demasiadas redirecciones.".into(); r.body.clear();
}
/// Cabeceras que un script puede mandar a otro sitio sin pedir permiso antes.
fn simple(k: &str, v: &str) -> bool { v.len() <= 128 && match k { "accept" | "accept-language" | "content-language" => true, "content-type" => { let t = v.split(';').next().unwrap_or("").trim().to_ascii_lowercase(); matches!(&t[..], "application/x-www-form-urlencoded" | "multipart/form-data" | "text/plain") } _ => false } }
/// Pedir un trozo corriente, que tampoco necesita permiso previo: `bytes=0-99`.
fn span(v: &str) -> bool { v.strip_prefix("bytes=").and_then(|v| v.split_once('-')).is_some_and(|(a, b)| !a.is_empty() && a.bytes().chain(b.bytes()).all(|c| c.is_ascii_digit())) }
fn token(s: &str) -> bool { !s.is_empty() && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&c)) }
/// Las que pone el navegador y ningún script puede cambiar.
fn reserved(k: &str) -> bool { k.starts_with("proxy-") || k.starts_with("sec-") || k.starts_with("access-control-") || matches!(k, "accept-charset" | "accept-encoding" | "connection" | "content-length" | "cookie" | "cookie2" | "date" | "dnt" | "expect" | "host" | "keep-alive" | "origin" | "referer" | "set-cookie" | "te" | "trailer" | "transfer-encoding" | "upgrade" | "via") }
fn lists(v: &str, x: &str) -> bool { v.split(',').any(|w| w.trim().eq_ignore_ascii_case(x)) }
/// ¿Deja el otro sitio que esta página lea su respuesta?
fn allows(r: &Response, me: &str, creds: bool) -> bool { let a = r.head("access-control-allow-origin").trim(); (a == "*" && !creds) || (a == me && (!creds || r.head("access-control-allow-credentials") == "true")) }
/// Lo que pide un script con `fetch` y similares. Entre sitios distintos manda la norma CORS: sin permiso, no se entrega nada.
fn scripted(p: &Arc<Pool>, r: &mut Response) {
    fn fail(r: &mut Response, m: &str) { r.error = m.into(); r.url.clear(); r.body.clear(); r.heads.clear(); r.status = 0; }
    let q = &mut r.req; let me = origin(&q.page); let mut org = me.clone(); let safe = q.page.starts_with("https:"); let mut url = std::mem::take(&mut r.url); url.truncate(url.find('#').unwrap_or(url.len())); let (mut body, mut method) = (std::mem::take(&mut q.post), std::mem::take(&mut q.method)); if method.is_empty() { method = "GET".into(); }
    if !token(&method) || ["CONNECT", "TRACE", "TRACK"].iter().any(|m| method.eq_ignore_ascii_case(m)) { return fail(r, "Método no permitido."); } let mut heads: Vec<(String, String)> = std::mem::take(&mut q.heads).into_iter().map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_string())).filter(|(k, v)| token(k) && !reserved(k) && !v.bytes().any(|c| c < 32 && c != b'\t' || c == 127)).collect(); let creds = q.creds == 2;
    for _ in 0..12 {
        if p.vowed(&url) { url.replace_range(..5, "https:"); } let Some(u) = parse(url.as_bytes()).filter(|u| u.web()) else { return fail(r, "Dirección no válida.") }; r.cross |= origin(&url) != me && !r.req.free; if r.cross && r.req.same { return fail(r, "Esta petición solo puede ir al mismo sitio."); }
        let mut odd: Vec<&str> = heads.iter().filter(|(k, v)| !simple(k, v) && !(r.req.cors && k == "range" && span(v))).map(|h| &h.0[..]).collect(); odd.sort_unstable(); odd.dedup(); let easy = matches!(&method[..], "GET" | "HEAD" | "POST"); if r.cross && !r.req.cors { if !easy { return fail(r, "Método no permitido entre sitios distintos."); } let l: Vec<String> = odd.iter().map(|s| s.to_string()).collect(); heads.retain(|h| !l.contains(&h.0)); }
        else if r.cross && (!easy || !odd.is_empty()) {
            let mut h = vec![pair("Origin", &org), pair("Access-Control-Request-Method", &method)]; if !odd.is_empty() { h.push(pair("Access-Control-Request-Headers", &odd.join(","))); } let mut o = Response::default(); out(p, &Ask { u: &u, method: "OPTIONS", heads: &h, body: &[], public: r.req.public, flow: 0, sink: None, talk: None, cord: None }, &mut o); let (ms, hs) = (o.head("access-control-allow-methods"), o.head("access-control-allow-headers"));
            if !(200..300).contains(&o.status) || !allows(&o, &org, creds) || !(easy || lists(ms, &method) || (lists(ms, "*") && !creds)) || !odd.iter().all(|k| lists(hs, k) || (lists(hs, "*") && !creds && *k != "authorization")) { return fail(r, "El otro sitio no permite esta petición (CORS)."); }
        }
        let mut h = heads.clone(); if !h.iter().any(|h| h.0 == "accept") { h.push(pair("Accept", "*/*")); } if !h.iter().any(|h| h.0 == "accept-language") { h.push(lang()); } if (r.cross && r.req.cors) || !matches!(&method[..], "GET" | "HEAD") { h.push(pair("Origin", &org)); }
        h.extend(meta(&r.req, far(&r.req.page, &url).max(if r.cross { 2 } else { 1 }), if r.req.cors { "cors" } else if r.req.same { "same-origin" } else { "no-cors" })); let cookies = match r.req.creds { 0 => false, 1 => !r.cross, _ => true } && (site(&host(&r.req.page)) == site(&u.host) || (r.req.free && !r.cross)); send(p, &url, &u, &method, h, &body, cookies, 0, r); if !r.error.is_empty() || r.req.dead() { return fail(r, "Error de red."); }
        if moved(r) {
            if r.cross && r.req.cors && !allows(r, &org, creds) { return fail(r, "El otro sitio no permite leer su respuesta (CORS)."); } let mut to = resolve(&url, r.head("location").as_bytes()); if safe && to.starts_with("http:") { to.replace_range(..5, "https:"); }
            if barred(r, &to, true) { return fail(r, BARRED); } if (r.status == 303 && method != "HEAD") || (r.status < 303 && method == "POST") { method = "GET".into(); body.clear(); heads.retain(|h| !h.0.starts_with("content-")); } if origin(&to) != origin(&url) { r.req.free = false; heads.retain(|h| h.0 != "authorization"); if r.cross { org = "null".into(); } } url = to; continue;
        }
        r.url = url; r.heads.retain(|h| h.0 != "set-cookie" && h.0 != "set-cookie2"); if !r.cross { return; }
        if !r.req.cors { r.opaque = true; r.url.clear(); r.body.clear(); r.heads.clear(); r.status = 0; return; } if !allows(r, &org, creds) { return fail(r, "El otro sitio no permite leer su respuesta (CORS)."); }
        let more = r.head("access-control-expose-headers").to_string(); r.heads.retain(|(k, _)| matches!(&k[..], "cache-control" | "content-language" | "content-length" | "content-type" | "expires" | "last-modified" | "pragma") || lists(&more, k) || (lists(&more, "*") && !creds)); return;
    }
    fail(r, "Demasiadas redirecciones.");
}
/// Una conexión que se queda abierta para hablar en los dos sentidos (WebSocket). Quien la pide, sus cookies y a dónde puede ir lo dice la ventana, como en lo demás.
// límite: las extensiones que vigilan la red no la ven; el bloqueador sí
fn socket(p: &Arc<Pool>, r: &mut Response) {
    let Some(mut u) = parse(r.url.as_bytes()).filter(|u| u.sock()) else { r.error = "Dirección no válida.".into(); return }; if u.scheme == "ws" && p.sworn(&u.host) { u.scheme = "wss".into(); if u.port == 80 { u.port = 443; } } u.scheme = if u.scheme == "wss" { "https" } else { "http" }.into(); if plat::caged() && loopback(&u.host) { r.error = STOPPED.into(); return; } let q = &r.req; let mut h = vec![pair("Origin", &origin(&q.page))];
    h.extend(q.heads.iter().filter(|(k, v)| k == "sec-websocket-protocol" && v.split(',').all(|v| token(v.trim()))).cloned()); if site(&host(&q.page)) == site(&u.host) { let c = p.jar.lock().unwrap_or_else(|e| e.into_inner()).room(&q.top, &u).sent(&u, 0); if !c.is_empty() { h.push(pair("Cookie", &c)); } }
    let public = q.public; out(p, &Ask { u: &u, method: "GET", heads: &h, body: &[], public, flow: 4, sink: None, talk: None, cord: None }, r); r.heads.retain(|h| h.0 == "sec-websocket-protocol"); if r.error.is_empty() && r.flow.is_none() { r.error = "El sitio no acepta la conexión.".into(); }
}
/// Una página del disco solo carga lo que está en su carpeta o más adentro: la que se ha descargado no llega a lo demás.
fn beside(page: &str, url: &str) -> bool { let f = |u: &str| u.strip_prefix("file:").map(|p| { let p = unpct(p.split(['?', '#']).next().unwrap_or("").as_bytes()).text().replace('\\', "/"); if cfg!(windows) { p.to_lowercase() } else { p } }); let (Some(a), Some(b)) = (f(page), f(url)) else { return false }; !b.split('/').any(|s| s == "..") && a.rfind('/').is_some_and(|i| b.starts_with(&a[..=i])) }
fn work(req: Request, p: &Arc<Pool>) -> Response {
    let mut r = Response { url: req.url.clone(), req, ..Default::default() }; if r.req.dead() { return r; } if barred(&r, &r.url, false) { r.error = BARRED.into(); return r; }
    let cacheable = r.req.cacheable(); if cacheable && p.watch.load(Ordering::Relaxed) == 0 && p.cached(&mut r) { if kept_in(&r) { r.hold(); } return r; }
    let Some(u) = parse(r.url.as_bytes()) else { r.error = "Dirección no válida.".into(); return r };
    match &u.scheme[..] {
        "data" => inline(&u, &mut r),
        "file" => if r.req.kind == Kind::Xhr || (r.req.kind != Kind::Doc && !beside(&r.req.page, &r.url)) { r.error = STOPPED.into(); } else { let p = unpct(u.path.split('?').next().unwrap_or("").as_bytes()).text(); if !cfg!(windows) { read_file(&p, false, &mut r); } else { let p = p.trim_start_matches('/'); let b = p.as_bytes(); if b.len() > 2 && b[0].is_ascii_alphabetic() && b[1] == b':' && b"/\\".contains(&b[2]) && !p[2..].contains(':') { read_file(p, false, &mut r); } else { r.error = "Solo se pueden abrir archivos de un disco, como C:/carpeta/archivo.html.".into(); } } },   // una web no lee archivos locales
        "ws" | "wss" if r.req.kind == Kind::Xhr && r.req.method.is_empty() => socket(p, &mut r),
        EXT => match r.req.file.take() { Some(f) => read_file(&f.to_string_lossy(), true, &mut r), None => r.error = STOPPED.into() },
        "http" | "https" if plat::caged() && loopback(&u.host) => r.error = "El navegador está encerrado y no llega a los programas de este equipo. Para esta dirección, ábrelo con: Plume.exe --local dirección".into(),
        "http" | "https" => {
            if r.req.kind == Kind::Font { (r.req.cors, r.req.creds) = (true, 1); }   // una fuente de otro sitio, solo si él la deja, como en los demás navegadores
            if r.req.kind == Kind::Xhr || r.req.cors { scripted(p, &mut r); } else { plain(p, &mut r); }
            if r.error.is_empty() && r.status == 200 && !r.opaque && wrong(&r) { r.error = "El tipo de archivo no es el que tocaba.".into(); r.body.clear(); }
            if r.error.is_empty() && !r.swapped && kept_in(&r) { r.hold(); }
            // una foto que ha acabado en otro sitio no se guarda: al volver parecería de este, y los guiones podrían leerla
            if cacheable && !r.swapped && (r.req.kind != Kind::Img || origin(&r.url) == origin(&r.req.url)) && r.status == 200 && (r.req.kind != Kind::Script || lasting(&r)) && r.error.is_empty() && r.body.len() < 2 << 20 {
                let mut c = p.cache.lock().unwrap_or_else(|e| e.into_inner()); if c.size + r.body.len() > CACHE_MAX { *c = Cache::default(); }   // límite: se vacía entera al llenarse; LRU si se nota
                if c.m.insert(r.req.key(), (r.ctype.clone(), r.head("cross-origin-resource-policy").into(), r.body[..].into())).is_none() { c.size += r.body.len(); }
            }
        }
        s => r.error = format!("Tipo de dirección no soportado: {s}"),
    }
    r
}
/// Los hilos nacen cuando hacen falta y se van tras 10 s sin trabajo.
fn worker(p: Arc<Pool>) {
    loop {
        let req = {
            let mut q = p.q.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if let Some(k) = q.v.iter().position(|r| r.kind == Kind::Doc || q.run.get(&r.tab).is_none_or(|&n| n < PER_TAB)) { let r = q.v.remove(k).unwrap(); *q.run.entry(r.tab).or_default() += 1; break r; } q.idle += 1; let (g, t) = p.cv.wait_timeout(q, Duration::from_secs(10)).unwrap_or_else(|e| e.into_inner()); q = g; q.idle -= 1;
                if t.timed_out() && q.v.is_empty() { q.total -= 1; return; }
            }
        };
        // Un fallo del motor en una descarga la estropea a ella, no a la red entera.
        let (kind, tab, page_gen, idx, who) = (req.kind, req.tab, req.page_gen, req.idx, req.who); let mut r = catch_unwind(AssertUnwindSafe(|| work(req, &p))).unwrap_or_else(|_| Response { error: "El motor ha fallado con esta descarga.".into(), req: Request { kind, tab, page_gen, idx, who, ..Default::default() }, ..Default::default() });
        { let mut q = p.q.lock().unwrap_or_else(|e| e.into_inner()); if let Some(n) = q.run.get_mut(&tab) { *n -= 1; if *n == 0 { q.run.remove(&tab); } } } if r.req.kind == Kind::Xhr && r.req.save.is_none() && let Some(f) = r.flow.take() { p.stream(f, r); continue; } if p.tx.lock().unwrap_or_else(|e| e.into_inner()).send(r).is_err() { return; } plat::wake();
    }
}
impl Response {
    /// Antes de entregarla al proceso de una web: fuera las cookies y, si es de otro sitio, lo que no es lo que dice ser.
    /// Si una web pide como imagen o guion el correo de la persona, ni su proceso, aunque lo controle un atacante, llega a verlo.
    pub fn shield(&mut self) {
        self.heads.retain(|h| h.0 != "set-cookie" && h.0 != "set-cookie2"); if !matches!(self.req.kind, Kind::Img | Kind::Script | Kind::Css | Kind::Media) || self.req.cors || origin(&self.req.page) == origin(&self.url) || self.url.starts_with("data:") { return; } self.heads.clear();
        let t = self.ctype.split(';').next().unwrap_or("").trim(); let b = self.body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&self.body).trim_ascii_start(); let html = [&b"<!doctype html"[..], b"<html", b"<?xml", b"<head", b"<body", b"<script"].iter().any(|k| istarts(b, k)) && !t.contains("svg");
        let j = t.contains("json"); let data = b.starts_with(b")]}'") || (j && self.req.kind != Kind::Script) || ((j || b.starts_with(b"{")) && crate::ext::json(b).is_some()); let other = matches!(t, "application/pdf" | "application/zip" | "text/csv");
        let plain = self.req.kind == Kind::Img && !["image/", "application/octet-stream", "binary/"].iter().any(|k| t.starts_with(k)) && !t.is_empty() && ![&b"\x89PNG"[..], b"\xFF\xD8\xFF", b"GIF8", b"BM", b"RIFF"].iter().any(|k| b.starts_with(k));   // solo la firma: leer imágenes de fuera es cosa de los procesos de las webs
        // De un vídeo o un sonido, que lo diga su tipo o su principio; el trozo de en medio de uno no se puede mirar, y ahí manda el tipo.
        let odd = self.req.kind == Kind::Media && !["audio/", "video/", "application/octet-stream", "binary/", "application/ogg", "application/mp4"].iter().any(|k| t.starts_with(k)) && !b.get(4..8).is_some_and(|k| k == b"ftyp") && ![&b"ID3"[..], b"RIFF", b"OggS", b"fLaC", b"\x1A\x45\xDF\xA3", b"\xFF\xFB", b"\xFF\xF1"].iter().any(|k| b.starts_with(k));
        if html || data || other || plain || odd { self.body = vec![]; }
    }
}
impl Net {
    pub fn new() -> Net { let (tx, rx) = channel(); let (ask, asks) = channel(); let jar = Jar::default(); Net { jar: jar.clone(), pool: Arc::new(Pool { jar, q: Mutex::default(), cv: Condvar::new(), tx: Mutex::new(tx), cache: Mutex::default(), watch: AtomicU32::new(0), asks: Mutex::new(ask), clear: Mutex::default(), strict: Mutex::default(), far: Mutex::default(), casa: Mutex::default() }), rx, inflight: 0, asks, count: 0 } }
    /// La persona acepta ver este sitio sin cifrar mientras el navegador esté abierto. Falso: el sitio ha dicho que nunca.
    pub fn allow_clear(&self, h: &str) -> bool { let ok = !self.strict(h); if ok { self.pool.clear.lock().unwrap_or_else(|e| e.into_inner()).insert(h.into()); } ok }
    pub fn strict(&self, h: &str) -> bool { self.pool.sworn(h) }
    /// Los sitios que piden ir siempre cifrados, si hay alguno nuevo que guardar; y los que se guardaron otra vez.
    pub fn vows(&self) -> Option<Vec<Vow>> { let mut v = self.pool.strict.lock().unwrap_or_else(|e| e.into_inner()); std::mem::take(&mut v.fresh).then(|| v.m.iter().map(|(h, x)| (h.clone(), x.0, x.1)).collect()) }
    pub fn vow(&self, l: Vec<Vow>) { let mut v = self.pool.strict.lock().unwrap_or_else(|e| e.into_inner()); *v = Vows { m: l.into_iter().map(|(h, a, b)| (h, (a, b))).collect(), fresh: false }; }
    /// Desde ahora, a internet solo sale el proceso que abra `dial`.
    pub fn far(&self, dial: Dial) { *self.pool.far.lock().unwrap_or_else(|e| e.into_inner()) = Some(Far { dial, now: Arc::default(), n: 0 }); }
    /// Y a la red de casa, solo el que abra este.
    pub fn casa(&self, dial: Dial) { *self.pool.casa.lock().unwrap_or_else(|e| e.into_inner()) = Some(Far { dial, now: Arc::default(), n: 0 }); }
    /// Se va a pedir algo enseguida: que el proceso de la red vaya naciendo.
    pub fn warm(&self) { if let Some(f) = self.pool.far.lock().unwrap_or_else(|e| e.into_inner()).as_mut() { f.up(); } }
    pub fn watch(&self, w: u32) { self.pool.watch.store(w, Ordering::Relaxed); }
    /// Algo para lo que esa página dejó abierto (`Pool::say`).
    pub fn say(&self, line: Line, op: u8, b: Vec<u8>) { if let Some(l) = crate::wire::link() { l.send(line.0, line.1, crate::wire::Out::Say((line.2, line.3 as u32, op, b))); } else { self.pool.say(line, op, b); } }
    pub fn fetch(&mut self, mut r: Request) {
        if let Some(l) = crate::wire::link() { self.inflight += 1; l.send(r.tab, r.page_gen, crate::wire::Out::Fetch(Box::new(r))); return; }   // el proceso de una web no tiene red: se lo pide a la ventana
        self.inflight += 1; self.count += 1; r.num = self.count; let mut q = self.pool.q.lock().unwrap_or_else(|e| e.into_inner()); if r.kind == Kind::Doc { q.v.push_front(r); } else { q.v.push_back(r); }
        self.pool.grow(&mut q);
        self.pool.cv.notify_one();
    }
}

#[cfg(test)]
mod tests {
    use super::*; use crate::wire::unpack; use std::io::{PipeReader, PipeWriter, Write};
    type Ends = (PipeReader, PipeWriter); type Asked = (u32, u32, Errand);
    const HEAD: &str = "text/plain"; fn wait() -> Duration { Duration::from_secs(8) }
    fn say(w: &mut PipeWriter, n: u32, body: &str) { w.write_all(&pack(n, 0, &(200u16, vec![pair("Content-Type", HEAD), pair("SET-COOKIE", "k=v")], body.as_bytes().to_vec(), String::new(), false))).unwrap(); }
    /// Lo que se queda abierto, con el proceso de la red de verdad y un servidor de la prueba: una respuesta que llega poco a poco, otra que se deja, y un WebSocket de ida y vuelta.
    #[test] fn abiertas() {
        use std::io::{BufRead, BufReader}; let srv = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let port = srv.local_addr().unwrap().port(); let (gone, left) = channel::<&str>();
        std::thread::spawn(move || for s in srv.incoming() { let mut s = s.unwrap(); let gone = gone.clone(); std::thread::spawn(move || {
            let mut r = BufReader::new(s.try_clone().unwrap()); let (mut l, mut path, mut key, mut org) = (String::new(), String::new(), String::new(), String::new()); loop { l.clear(); if r.read_line(&mut l).unwrap_or(0) < 3 { break; } let t = l.trim(); if path.is_empty() { path = t.split(' ').nth(1).unwrap().into(); } else if let Some((k, v)) = t.split_once(": ") { if k.eq_ignore_ascii_case("sec-websocket-key") { key = v.into(); } if k.eq_ignore_ascii_case("origin") { org = v.into(); } } }
            if path == "/sock" {
                let ok = to_b64(&crate::crypt::hash(1, format!("{key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes())); s.write_all(format!("HTTP/1.1 101 x\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {ok}\r\nSec-WebSocket-Protocol: dos\r\n\r\n").as_bytes()).unwrap(); let mut put = |op: u8, b: &[u8]| { s.write_all(&[0x80 | op, b.len() as u8]).unwrap(); s.write_all(b).unwrap(); }; put(1, org.as_bytes());
                loop { let mut h = [0; 6]; if std::io::Read::read_exact(&mut r, &mut h).is_err() { let _ = gone.send("sock"); return; } let mut b = vec![0; (h[1] & 127) as usize]; std::io::Read::read_exact(&mut r, &mut b).unwrap(); for (i, c) in b.iter_mut().enumerate() { *c ^= h[2 + i % 4]; } put(h[0] & 15, &b); if h[0] & 15 == 8 { return; } }
            }
            s.write_all(b"HTTP/1.1 200 x\r\nContent-Type: text/event-stream\r\nConnection: close\r\n\r\n").unwrap(); for i in 0..if path == "/tres" { 3 } else { 2000 } { if s.write_all(format!("data: {i}\n\n").as_bytes()).is_err() { let _ = gone.send("flujo"); return; } std::thread::sleep(Duration::from_millis(60)); }
        }); });
        let mut n = Net::new(); n.far(Box::new(|| { let ((r1, w1), (r2, w2)) = (std::io::pipe().ok()?, std::io::pipe().ok()?); std::thread::spawn(move || serve((Box::new(r1), Box::new(w2)))); Some((Box::new(r2), Box::new(w1))) }));
        let ask = |n: &mut Net, u: String, idx: usize| n.fetch(Request { url: u, page: "https://uno.example/x".into(), tab: 5, page_gen: 6, idx, kind: Kind::Xhr, cors: false, method: if idx == 3 { String::new() } else { "GET".into() }, heads: if idx == 3 { vec![pair("sec-websocket-protocol", "uno, dos")] } else { vec![] }, free: true, ..Default::default() }); let next = |n: &Net| n.rx.recv_timeout(wait()).unwrap();
        ask(&mut n, format!("http://127.0.0.1:{port}/tres"), 1); let a = next(&n); assert_eq!((a.part, a.status, a.req.idx), (1, 200, 1), "{}", a.error); let mut l = vec![a.body]; loop { let r = next(&n); l.push(r.body); if r.part == 3 { assert_eq!(r.error, ""); break; } } assert!(l.len() > 3, "de una vez"); assert_eq!(l.concat(), b"data: 0\n\ndata: 1\n\ndata: 2\n\n");
        ask(&mut n, format!("http://127.0.0.1:{port}/mucho"), 2); assert_eq!(next(&n).part, 1); assert_eq!(next(&n).part, 2); n.say((5, 6, 0, 9), 0, vec![]); n.say((4, 6, 0, 2), 0, vec![]); assert_eq!(next(&n).part, 2); n.say((5, 6, 0, 2), 0, vec![]); assert_eq!(left.recv_timeout(wait()).unwrap(), "flujo"); while n.rx.recv_timeout(Duration::from_millis(300)).is_ok() {}
        ask(&mut n, format!("ws://127.0.0.1:{port}/sock"), 3); let a = next(&n); assert_eq!((a.part, a.status, a.head("sec-websocket-protocol")), (1, 101, "dos"), "{}", a.error); let a = next(&n); assert_eq!((a.part, a.status, &a.body[..]), (2, 1, &b"https://uno.example"[..])); let me = (5, 6, 0, 3);
        n.say(me, 5, "ñu".into()); let a = next(&n); assert_eq!((a.status, a.body), (1, "ñu".as_bytes().to_vec())); n.say(me, 6, vec![0, 255]); let a = next(&n); assert_eq!((a.status, a.body), (2, vec![0, 255])); n.say(me, 5, vec![]); let a = next(&n); assert_eq!((a.status, a.body.len()), (1, 0)); n.say(me, 7, [&3001u16.to_le_bytes()[..], b"ya"].concat()); let a = next(&n); assert_eq!((a.part, a.status, &a.body[..]), (3, 3001, &b"ya"[..]), "{}", a.error); n.say(me, 5, b"tarde".to_vec());
        // una web de internet no llega así a este equipo
        n.fetch(Request { url: format!("ws://127.0.0.1:{port}/sock"), page: "https://uno.example/x".into(), kind: Kind::Xhr, public: true, ..Default::default() }); let a = next(&n); assert!(a.part == 0 && a.error.starts_with("Bloqueado"));
    }
    /// Lo que se para aunque el otro sitio lo mande, y lo que una web no puede añadir a lo que pide.
    #[test] fn cerrojos() {
        let (tx, born) = channel::<Ends>(); let mut n = Net::new(); n.far(Box::new(move || { let ((r1, w1), (r2, w2)) = (std::io::pipe().ok()?, std::io::pipe().ok()?); tx.send((r1, w2)).ok()?; Some((Box::new(r2), Box::new(w1))) })); let (mut ends, mut asked): (Option<Ends>, u32) = (None, 0);
        let mut go = |n: &mut Net, kind: Kind, url: &str, heads: &[(&str, &str)], body: &[u8], more: &[(&str, &str)]| -> (Url, Vec<(String, String)>, Response) {
            asked += 1; let url = &if kind == Kind::Img { format!("{url}?{asked}") } else { url.into() };   // que ninguna salga de las guardadas
            n.fetch(Request { url: url.into(), page: format!("{}://uno.example/x", url.split(':').next().unwrap()), kind, heads: more.iter().map(|h| pair(h.0, h.1)).collect(), ..Default::default() }); let (r, w) = ends.get_or_insert_with(|| { let mut e = born.recv_timeout(wait()).unwrap(); e.1.write_all(&pack(0, 0, &Reply::default())).unwrap(); e });
            let (id, _, m): Asked = unpack(r, MAX).unwrap(); let (u, _, sent, ..) = m.0.unwrap(); w.write_all(&pack(id, 0, &(200u16, heads.iter().map(|h| pair(h.0, h.1)).collect::<Vec<_>>(), body.to_vec(), String::new(), 0u8))).unwrap(); (u, sent, n.rx.recv_timeout(wait()).unwrap())
        };
        let has = |l: &[(String, String)], k: &str| l.iter().any(|h| h.0.eq_ignore_ascii_case(k)); let any = "Access-Control-Allow-Origin"; let kind = "Content-Type";
        // a una foto o un vídeo solo se le puede pedir un trozo
        let (_, s, _) = go(&mut n, Kind::Media, "https://dos.example/v", &[], b"", &[("Range", "bytes=0-9"), ("Cookie", "robada=1"), ("Host", "tres.example"), ("X-Api", "1")]); assert!(has(&s, "range") && !has(&s, "cookie") && !has(&s, "host") && !has(&s, "x-api"), "{s:?}"); let (_, s, _) = go(&mut n, Kind::Img, "https://dos.example/v", &[], b"", &[("Range", "bytes=0-9\r\nCookie: x")]); assert!(!has(&s, "range"));
        // una fuente de otro sitio, solo con su permiso
        let (_, s, r) = go(&mut n, Kind::Font, "https://dos.example/f", &[], b"letra", &[]); assert!(has(&s, "origin") && r.body.is_empty() && !r.error.is_empty()); let (_, _, r) = go(&mut n, Kind::Font, "https://dos.example/f", &[(any, "*")], b"letra", &[]); assert_eq!((&r.body[..], &r.error[..]), (&b"letra"[..], "")); let (_, _, r) = go(&mut n, Kind::Font, "https://uno.example/f", &[], b"letra", &[]); assert_eq!(r.body, b"letra");
        // lo que su sitio dice que no se use desde fuera
        for (u, v, ok) in [("https://dos.example/i", "same-origin", false), ("https://dos.example/i", "same-site", false), ("https://a.uno.example/i", "same-site", true), ("https://a.uno.example/i", "same-origin", false), ("https://uno.example/i", "same-origin", true), ("https://dos.example/i", "cross-origin", true)] { let (_, _, r) = go(&mut n, Kind::Img, u, &[("Cross-Origin-Resource-Policy", v)], b"foto", &[]); assert_eq!(r.body == b"foto", ok, "{u} {v}"); }
        // y una página que solo admite lo prestado (COEP) no acepta lo que no diga nada, venga de la red o de la memoria
        use crate::csp::Csp; for (v, u, ok) in [("", "https://dos.example/i", false), ("", "https://uno.example/i", true), ("cross-origin", "https://dos.example/i", true), ("same-site", "https://dos.example/i", false)] { let mut c = Csp::new("https://uno.example/"); c.add(&crate::csp::heads(&[("cross-origin-embedder-policy".into(), "require-corp".into())]), false); let r = |c: Csp| Response { url: u.into(), heads: vec![("cross-origin-resource-policy".into(), v.into())], req: Request { url: u.into(), page: "https://uno.example/".into(), kind: Kind::Img, csp: Arc::new(c), ..Default::default() }, ..Default::default() }; assert_eq!(!kept_in(&r(c)), ok, "{u} {v}"); assert_eq!(!kept_in(&r(Csp::default())), v != "same-site" , "{u} {v}"); }
        // como vídeo o sonido, solo lo que lo es
        for (t, b, ok) in [("text/html", &b"<!doctype html>correo"[..], false), ("text/plain", b"secreto", false), ("application/json", b"{\"a\":1}", false), ("video/mp4", b"xx", true), ("application/octet-stream", b"xx", true), ("", b"\0\0\0\x18ftypmp42", true), ("text/plain", b"ID3\x04", true)] { let (_, _, mut r) = go(&mut n, Kind::Media, "https://dos.example/v", &[(kind, t)], b, &[]); r.shield(); assert_eq!(!r.body.is_empty(), ok, "{t}"); }
        // un sitio que pide ir siempre cifrado, él y los que cuelgan de él, hasta que diga lo contrario
        let sts = "Strict-Transport-Security"; let at = |r: (Url, Vec<(String, String)>, Response)| r.0.scheme; assert_eq!(at(go(&mut n, Kind::Img, "http://seg.example/", &[(sts, "max-age=99")], b"", &[])), "http"); assert_eq!(at(go(&mut n, Kind::Img, "http://seg.example/", &[], b"", &[])), "http", "sin cifrar no vale"); go(&mut n, Kind::Img, "https://seg.example/", &[(sts, "Max-Age=\"99\" ; IncludeSubDomains")], b"", &[]); go(&mut n, Kind::Img, "https://solo.example/", &[(sts, "max-age=99")], b"", &[]);
        for (u, s) in [("http://seg.example/a", "https"), ("http://b.a.seg.example/a", "https"), ("http://xseg.example/a", "http"), ("http://solo.example/a", "https"), ("http://a.solo.example/a", "http")] { assert_eq!(at(go(&mut n, Kind::Img, u, &[], b"", &[])), s, "{u}"); } let mut l = n.vows().unwrap(); l.sort(); assert_eq!(l.iter().map(|v| (&v.0[..], v.2)).collect::<Vec<_>>(), [("seg.example", true), ("solo.example", false)]); assert!(n.vows().is_none());
        go(&mut n, Kind::Img, "https://seg.example/", &[(sts, "max-age=0")], b"", &[]); assert!(!n.strict("a.seg.example") && n.vows().is_some()); for (h, ok) in [("github.com", true), ("www.bbva.es", true), ("x.bbva.es", false), ("malogithub.com", false), ("com", false), ("cosa.dev", true), ("dev", false), ("dev.example", false), ("", false)] { assert_eq!(n.strict(h), ok, "{h}"); } assert!(!n.allow_clear("paypal.com") && n.allow_clear("otra.example")); n.vow(vec![("de.antes.example".into(), u64::MAX, false), ("caducado.example".into(), 5, true)]); assert!(n.strict("de.antes.example") && !n.strict("caducado.example") && !n.strict("solo.example"));
        // una página del disco, solo lo que tiene al lado
        let p = "file:///C:/Users/yo/Descargas/pag%20a.html?x#y"; for (u, ok) in [("file:///C:/Users/yo/Descargas/a.png", true), ("file:///c:/users/YO/descargas/pag_files/b.js?1", cfg!(windows)), ("file:///C:/Users/yo/clave.txt", false), ("file:///C:/Users/yo/Descargas/../clave.txt", false), ("file:///C:/Users/yo/Descargas/%2e%2e/clave.txt", false), ("file:///C:/Users/yo/Descargas/..%5Cclave.txt", false), ("file:///C:/Users/yo/Descargas2/a.png", false), ("https://uno.example/", false)] { assert_eq!(beside(p, u), ok, "{u}"); } assert!(!beside("https://uno.example/", "file:///C:/a"));
        assert_eq!((brief("uno.example"), brief("www.banco.com.entrar.cuenta.segura.1234567890.malo.example")), ("uno.example".into(), "…r.cuenta.segura.1234567890.malo.example".to_string()).clone()); let long = format!("a.{}.example", "x".repeat(60)); assert_eq!(brief(&long), format!("…{}.example", "x".repeat(60)));
    }
    /// Un nombre de internet que lleva a la red de casa: se deja antes de mandar nada, así que ese programa ni se entera.
    #[test] fn nombre_al_dia() { let v = option_env!("CARGO_PKG_VERSION").unwrap(); assert!(v.starts_with(UA.rsplit('/').next().unwrap()), "{UA} y es la {v}"); }
    #[test] fn no_llega_ni_un_byte() {
        let (port, seen) = crate::tests::server(|_| crate::tests::answer("", "dentro")); let go = |public: bool, u: &str| { let u = parse(u.as_bytes()).unwrap(); let mut r = Response::default(); plat::http(&Ask { u: &u, method: "POST", heads: &[], body: b"orden", public, flow: 0, sink: None, talk: None, cord: None }, &mut r); (r.status, r.near) };
        assert_eq!(go(true, &format!("http://127.0.0.1:{port}/a")), (0, true)); assert_eq!(go(true, &format!("http://localhost:{port}/b")), (0, true)); std::thread::sleep(Duration::from_millis(100)); assert!(seen.lock().unwrap().is_empty()); assert_eq!(go(false, &format!("http://127.0.0.1:{port}/c")), (200, true)); assert_eq!(*seen.lock().unwrap(), ["POST /c"]);
    }
    /// A la red de casa va otro proceso, y solo con lo que quiere la persona. El de siempre no puede colar ahí lo que pide una web.
    #[test] fn casa_aparte() {
        let mut n = Net::new(); let desk = |n: &Net, casa: bool| { let (tx, born) = channel::<Ends>(); let d: Dial = Box::new(move || { let ((r1, w1), (r2, w2)) = (std::io::pipe().ok()?, std::io::pipe().ok()?); tx.send((r1, w2)).ok()?; Some((Box::new(r2), Box::new(w1))) }); if casa { n.casa(d) } else { n.far(d) } born }; let (fuera, casa) = (desk(&n, false), desk(&n, true));
        let ask = |n: &mut Net, u: &str, public: bool| n.fetch(Request { url: u.into(), page: u.into(), public, kind: Kind::Xhr, method: "POST".into(), post: b"orden".to_vec(), ..Default::default() }); let near = |w: &mut PipeWriter, id: u32| { let m: Reply = (0, vec![], vec![], String::new(), 1); w.write_all(&pack(id, 0, &m)).unwrap(); };
        ask(&mut n, "https://fuera.example/", false); let (mut r, mut w) = fuera.recv_timeout(wait()).unwrap(); let (id, ..): Asked = unpack(&mut r, MAX).unwrap(); say(&mut w, id, "fuera"); assert_eq!(n.rx.recv_timeout(wait()).unwrap().body, b"fuera"); assert!(casa.try_recv().is_err());
        ask(&mut n, "http://router.example/", true); let (id, ..): Asked = unpack(&mut r, MAX).unwrap(); near(&mut w, id); let x = n.rx.recv_timeout(wait()).unwrap(); assert!(x.status == 0 && !x.error.is_empty() && x.body.is_empty()); assert!(casa.try_recv().is_err());
        ask(&mut n, "http://equipo.example/", false); let (id, ..): Asked = unpack(&mut r, MAX).unwrap(); near(&mut w, id); let (mut r2, mut w2) = casa.recv_timeout(wait()).unwrap(); let (id, _, m): Asked = unpack(&mut r2, MAX).unwrap(); let (u, method, _, body, public) = m.0.unwrap(); assert_eq!((&u.host[..], &method[..], &body[..], public), ("equipo.example", "POST", &b"orden"[..], false)); let m: Reply = (200, vec![], b"casa".to_vec(), String::new(), 1); w2.write_all(&pack(id, 0, &m)).unwrap(); assert_eq!(n.rx.recv_timeout(wait()).unwrap().body, b"casa");
        ask(&mut n, "http://equipo.example/", true); let x = n.rx.recv_timeout(wait()).unwrap(); assert!(x.status == 0 && !x.error.is_empty() && x.body.is_empty());
    }
    /// El proceso de la red en manos de un atacante: habla la prueba.
    #[test] fn red_en_malas_manos() {
        let (tx, born) = channel::<Ends>(); let mut n = Net::new(); n.far(Box::new(move || { let ((r1, w1), (r2, w2)) = (std::io::pipe().ok()?, std::io::pipe().ok()?); tx.send((r1, w2)).ok()?; Some((Box::new(r2), Box::new(w1))) }));
        let ask = |n: &mut Net, u: &str, alive: Option<Arc<AtomicBool>>| n.fetch(Request { url: format!("https://banco.example/{u}"), page: "https://banco.example/privado?saldo".into(), tab: 77, kind: Kind::Xhr, creds: 2, alive, ..Default::default() }); let hello = |w: &mut PipeWriter| w.write_all(&pack(0, 0, &Reply::default())).unwrap();
        n.jar.lock().unwrap().set(&parse(b"https://banco.example/").unwrap(), "sesion=1", true); n.jar.lock().unwrap().set(&parse(b"https://otra.example/").unwrap(), "secreta=1", true); let next = |r: &mut PipeReader| -> Asked { unpack(r, MAX).unwrap() };
        // solo sabe lo de esa petición: ni qué página o pestaña la pide, ni cookies de otros sitios
        ask(&mut n, "a", None); let (mut r, mut w) = born.recv_timeout(wait()).unwrap(); hello(&mut w); let (id, _, m) = next(&mut r); let (u, method, heads, ..) = m.0.unwrap(); let all = format!("{u:?} {method} {heads:?}"); assert!(u.path == "/a" && all.contains("sesion=1") && !all.contains("secreta") && !all.contains("saldo"), "{all}");
        // contestar a lo que nadie ha pedido, o dos veces, no llega a ninguna parte
        for k in [id + 1, id + 7, u32::MAX, 0] { say(&mut w, k, "falsa"); } say(&mut w, id, "buena"); say(&mut w, id, "otra"); let a = n.rx.recv_timeout(wait()).unwrap(); assert_eq!((&a.body[..], a.status, &a.ctype[..], a.req.tab, a.head("set-cookie")), (&b"buena"[..], 200, HEAD, 77, "")); assert!(n.jar.lock().unwrap().sent(&parse(b"https://banco.example/").unwrap(), 0).contains("k=v"));
        // lo que pide el propio navegador (las listas, la versión nueva) va sin cookies, y las que le den no se guardan
        n.fetch(Request { url: "https://banco.example/l".into(), kind: Kind::List, ..Default::default() }); let (id, _, m) = next(&mut r); let all = format!("{:?}", m.0.unwrap().2); assert!(!all.to_lowercase().contains("cookie") && !all.contains("sesion"), "{all}"); let had = n.jar.lock().unwrap().sent(&parse(b"https://banco.example/").unwrap(), 0); n.jar.lock().unwrap().set(&parse(b"https://banco.example/").unwrap(), "k=; max-age=0", true); say(&mut w, id, "lista"); assert_eq!(n.rx.recv_timeout(wait()).unwrap().body, b"lista"); assert!(had.contains("k=v") && !n.jar.lock().unwrap().sent(&parse(b"https://banco.example/").unwrap(), 0).contains("k=v"));
        // lo que ya no hace falta se le dice, y no deja a nadie esperando
        let alive = Arc::new(AtomicBool::new(true)); ask(&mut n, "b", Some(alive.clone())); let (id, ..) = next(&mut r); alive.store(false, Ordering::Relaxed); assert!(matches!(next(&mut r), (k, _, (None, 0)) if k == id)); assert!(!n.rx.recv_timeout(wait()).unwrap().error.is_empty());
        // querer irse con algo pendiente no vale; sin nada, se le deja, y lo siguiente estrena proceso. Avisar de que hará falta no abre dos
        ask(&mut n, "e", None); let (id, ..) = next(&mut r); hello(&mut w); say(&mut w, id, "sigue"); assert_eq!(n.rx.recv_timeout(wait()).unwrap().body, b"sigue"); hello(&mut w); assert!(unpack::<Errand>(&mut r, MAX).is_none()); n.warm(); n.warm(); (r, w) = born.recv_timeout(wait()).unwrap(); hello(&mut w); ask(&mut n, "f", None); let (id, ..) = next(&mut r); say(&mut w, id, "nuevo"); assert_eq!(n.rx.recv_timeout(wait()).unwrap().body, b"nuevo"); assert!(born.try_recv().is_err());
        // decir tonterías, o caerse: falla lo que estaba en marcha, no se repite en la ventana, y lo siguiente estrena proceso
        for bad in [&[0xFF; 64][..], &[3, 0, 0, 0, 1, 1, 1], &[]] {
            ask(&mut n, "c", None); next(&mut r); w.write_all(bad).unwrap(); drop((r, w)); let c = n.rx.recv_timeout(wait()).unwrap(); assert!(!c.error.is_empty() && c.body.is_empty());
            ask(&mut n, "d", None); (r, w) = born.recv_timeout(wait()).unwrap(); hello(&mut w); let (id, ..) = next(&mut r); say(&mut w, id, "otra vez"); assert_eq!(n.rx.recv_timeout(wait()).unwrap().body, b"otra vez");
        }
    }
}
