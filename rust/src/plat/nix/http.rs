//! Las peticiones a internet donde no está Windows: HTTP/1.1 y WebSocket. El cifrado no es nuestro, es el del sistema (ver `Line`).
use crate::net::{Ask, Heavy, Response, near, norm_path};
use std::collections::HashMap;
use std::io::{Error, ErrorKind, Result};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, Ordering::{Relaxed, SeqCst}}, mpsc::RecvTimeoutError};
use std::time::{Duration, Instant};

/// Una conexión abierta, cifrada o no. Se lee desde un hilo y se escribe desde otro, y cualquiera la puede cortar.
pub trait Line: Send + Sync { /** lo que haya; 0: el otro lado ha terminado. Nada en ese rato: `TimedOut` */ fn read(&self, b: &mut [u8], wait: Duration) -> Result<usize>; fn write(&self, b: &[u8]) -> Result<()>; fn shut(&self); }
type Hold = Arc<dyn Line>;
/// Con qué se corta una petición en marcha: despierta al hilo que la espere.
#[derive(Default)] pub struct Cord(Mutex<Option<Hold>>, AtomicBool);
impl Cord { fn hold(&self, l: &Hold) { *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(l.clone()); if self.1.load(SeqCst) { l.shut(); } } fn free(&self) { *self.0.lock().unwrap_or_else(|e| e.into_inner()) = None; } pub fn cut(&self) { self.1.store(true, SeqCst); if let Some(l) = self.0.lock().unwrap_or_else(|e| e.into_inner()).take() { l.shut(); } } }
struct Held<'a>(&'a Cord); impl Drop for Held<'_> { fn drop(&mut self) { self.0.free(); } }
/// Este proceso de la red solo sale a internet: lo que vaya a la de casa se lo deja a otro.
pub static OUTER: AtomicBool = AtomicBool::new(false);

/// Una conexión con lo que ha llegado de más.
struct Src { l: Hold, buf: Vec<u8>, at: usize, near: bool, /** cuánto se espera callado */ wait: Duration }
impl Src {
    fn more(&mut self) -> Result<usize> { if self.at > 0 { self.buf.drain(..self.at); self.at = 0; } let o = self.buf.len(); self.buf.resize(o + (32 << 10), 0); let r = self.l.read(&mut self.buf[o..], self.wait); self.buf.truncate(o + *r.as_ref().unwrap_or(&0)); r }
    fn left(&self) -> &[u8] { &self.buf[self.at..] }
    fn line(&mut self, max: usize) -> Result<String> { let mut from = 0; loop { if let Some(i) = self.left()[from..].iter().position(|&c| c == b'\n') { let l = self.left()[..from + i].strip_suffix(b"\r").unwrap_or(&self.left()[..from + i]); let s = l.iter().map(|&c| c as char).collect::<String>(); let s = if s.is_ascii() { s } else { String::from_utf8(l.to_vec()).unwrap_or(s) }; self.at += from + i + 1; return Ok(s); } from = self.left().len(); if from > max { return Err(ErrorKind::InvalidData.into()); } if self.more()? == 0 { return Err(ErrorKind::UnexpectedEof.into()); } } }
    /// Hasta `n` bytes de los que ya estén o de los siguientes.
    fn take(&mut self, n: usize, to: &mut Vec<u8>) -> Result<usize> { if self.left().is_empty() && self.more()? == 0 { return Ok(0); } let n = n.min(self.left().len()); to.extend_from_slice(&self.buf[self.at..self.at + n]); self.at += n; Ok(n) }
    fn exact(&mut self, n: usize) -> Result<Vec<u8>> { let mut o = vec![]; while o.len() < n { if self.take(n - o.len(), &mut o)? == 0 { return Err(ErrorKind::UnexpectedEof.into()); } } Ok(o) }
}
/// Cuánto queda: un número de bytes, trozos (y lo que falta del de ahora), hasta que cierre, o nada.
enum Left { Len(u64), Chunks(u64, bool), Close, Done }
impl Left {
    /// Añade lo siguiente; falso: ya está entero.
    fn next(&mut self, s: &mut Src, to: &mut Vec<u8>) -> Result<bool> {
        let end = || Err(ErrorKind::UnexpectedEof.into());
        match self {
            Left::Done => return Ok(false), Left::Len(0) => *self = Left::Done, Left::Len(n) => { let k = s.take((*n).min(1 << 20) as usize, to)?; if k == 0 { return end(); } *n -= k as u64; if *n > 0 { return Ok(true); } *self = Left::Done; }
            Left::Close => match s.take(1 << 20, to) { Ok(0) => *self = Left::Done, Ok(_) => {} Err(e) if e.kind() == ErrorKind::ConnectionAborted => *self = Left::Done, Err(e) => return Err(e) },
            Left::Chunks(0, first) => { if !std::mem::take(first) { s.line(64)?; } let l = s.line(4096)?; let Ok(n) = u64::from_str_radix(l.split(';').next().unwrap_or("").trim(), 16) else { return Err(ErrorKind::InvalidData.into()) }; if n == 0 { while !s.line(64 << 10)?.is_empty() {} *self = Left::Done; } else { *self = Left::Chunks(n, false); } }
            Left::Chunks(n, _) => { let k = s.take((*n).min(1 << 20) as usize, to)?; if k == 0 { return end(); } *n -= k as u64; }
        } Ok(true)
    }
}
type Key = (bool, String, u16); type Idle = HashMap<Key, Vec<(Src, Instant)>>;
/// Las que se han quedado abiertas por si se vuelve a pedir algo al mismo sitio.
static IDLE: Mutex<Option<Idle>> = Mutex::new(None); const REST: Duration = Duration::from_secs(50);
fn spare(k: &Key) -> Option<Src> { let mut g = IDLE.lock().unwrap_or_else(|e| e.into_inner()); let m = g.as_mut()?; m.retain(|_, l| { l.retain(|s| s.1.elapsed() < REST); !l.is_empty() }); m.get_mut(k)?.pop().map(|s| s.0) }
fn rest(k: Key, s: Src) { let mut g = IDLE.lock().unwrap_or_else(|e| e.into_inner()); let m = g.get_or_insert_default(); if m.values().map(Vec::len).sum::<usize>() < 40 { let l = m.entry(k).or_default(); if l.len() < 8 { l.push((s, Instant::now())); } } }

/// Una sin cifrar, tal cual la da el sistema.
struct Plain(TcpStream);
impl Line for Plain {
    fn read(&self, b: &mut [u8], wait: Duration) -> Result<usize> { self.0.set_read_timeout(Some(wait))?; match std::io::Read::read(&mut &self.0, b) { Err(e) if e.kind() == ErrorKind::WouldBlock => Err(ErrorKind::TimedOut.into()), r => r } }
    fn write(&self, b: &[u8]) -> Result<()> { std::io::Write::write_all(&mut &self.0, b) } fn shut(&self) { let _ = self.0.shutdown(std::net::Shutdown::Both); }
}
/// Una conexión corriente a esa dirección.
pub fn dial(at: SocketAddr, wait: Duration) -> Result<TcpStream> { let s = TcpStream::connect_timeout(&at, wait)?; let _ = s.set_nodelay(true); let _ = s.set_write_timeout(Some(Duration::from_secs(20))); Ok(s) }
/// Por qué no se ha podido conectar: la dirección es de casa y no puede ser, o lo que hay que decirle a la persona.
enum No { Home, Say(String) }
fn open(a: &Ask, secure: bool) -> std::result::Result<Src, No> {
    let h = &a.u.host; let bare = h.trim_matches(['[', ']']); let none = || No::Say(format!("No existe el sitio {h} o no hay conexión.")); let mut l: Vec<SocketAddr> = match bare.parse::<IpAddr>() { Ok(ip) => vec![(ip, a.u.port).into()], Err(_) => (bare, a.u.port).to_socket_addrs().map_err(|_| none())?.collect() };
    if l.is_empty() { return Err(none()); } if (a.public || OUTER.load(Relaxed)) && l.iter().any(|x| near(x.ip())) { return Err(No::Home); }   // de la red de casa: se acaba aquí, no le llega ni un byte
    l.dedup(); l.truncate(6); let n = l.len(); let mut why = ErrorKind::TimedOut;
    for (i, at) in l.into_iter().enumerate() {
        // límite: una dirección detrás de otra; si la primera no contesta, se pierden dos segundos
        let wait = Duration::from_secs(if i + 1 < n { 2 } else { 8 }); let l: Result<Hold> = if secure { super::tls(at, bare, wait).map(|l| l.into()) } else { dial(at, wait).map(|s| Arc::new(Plain(s)) as Hold) };
        let l = match l { Ok(l) => l, Err(e) => { why = e.kind(); match why { ErrorKind::PermissionDenied => return Err(No::Say(format!("Conexión no segura: el certificado de {h} no es válido. No se ha cargado la página."))), ErrorKind::Unsupported => return Err(No::Say("Este sistema no tiene con qué abrir conexiones cifradas: falta OpenSSL.".into())), ErrorKind::ConnectionAborted => return Err(No::Say(format!("La conexión con {h} se ha cortado (el servidor, tu red o tu operador la rechazan)."))), _ => continue } } };
        return Ok(Src { l, buf: vec![], at: 0, near: near(at.ip()), wait: Duration::from_secs(20) });
    } Err(No::Say(if why == ErrorKind::TimedOut { "El sitio tarda demasiado en responder.".into() } else { "El sitio rechaza la conexión.".into() }))
}
pub fn http(a: &Ask, r: &mut Response) {
    let (u, secure, own) = (a.u, a.u.scheme == "https", Cord::default()); let cord = a.cord.unwrap_or(&own); let _held = Held(cord); let key: Key = (secure, u.host.clone(), u.port); let sock = a.flow == 4;
    let secret = sock.then(|| { let mut k = [0; 16]; super::random(&mut k); crate::net::to_b64(&k) });
    let mut q = format!("{} {} HTTP/1.1\r\nHost: {}{}\r\n", a.method, norm_path(&u.path), u.host, if u.port == u.def_port() { String::new() } else { format!(":{}", u.port) }); let clean = |s: &str| !s.bytes().any(|c| matches!(c, 0 | 10 | 13)); let has = |k: &str| a.heads.iter().any(|h| h.0.eq_ignore_ascii_case(k));
    if !has("user-agent") { q += &format!("User-Agent: {}\r\n", crate::net::ua(&u.host)); } for (k, v) in a.heads { if clean(k) && clean(v) && !k.is_empty() && !["host", "connection", "content-length", "transfer-encoding"].iter().any(|x| k.eq_ignore_ascii_case(x)) { q += &format!("{k}: {v}\r\n"); } }
    if let Some(k) = &secret { q += &format!("Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Version: 13\r\nSec-WebSocket-Key: {k}\r\n"); } else { q += "Connection: keep-alive\r\n"; if !has("accept-encoding") && !has("range") { q += if matches!(a.flow, 1 | 2) { "Accept-Encoding: identity\r\n" } else { "Accept-Encoding: gzip, deflate\r\n" }; } }
    if !a.body.is_empty() || matches!(a.method, "POST" | "PUT" | "PATCH") { q += &format!("Content-Length: {}\r\n", a.body.len()); } q += "\r\n"; let mut q = q.into_bytes(); q.extend_from_slice(a.body);
    // Una que ya estaba abierta puede haberse cerrado mientras tanto: si no llega ni la primera letra, se prueba con otra nueva.
    let (mut s, status) = loop {
        let old = spare(&key).filter(|_| !sock); let used = old.is_some(); let mut s = match old.map_or_else(|| open(a, secure), Ok) { Ok(s) => s, Err(No::Home) => { r.near = true; return; } Err(No::Say(t)) => { r.error = t; return; } };
        if s.near && (a.public || OUTER.load(Relaxed)) { r.near = true; return; } cord.hold(&s.l); if r.req.dead() { return; } s.wait = Duration::from_secs(if a.flow > 2 { 170 } else if used { 20 } else { 25 }); let mut first = s.l.write(&q).and_then(|_| s.line(8192));
        while first.as_ref().is_ok_and(|l| l.split(' ').nth(1).is_some_and(|c| c.len() == 3 && c.starts_with('1') && c != "101")) { while !matches!(s.line(64 << 10).as_deref(), Ok("") | Err(_)) {} first = s.line(8192); }
        match first { Ok(l) => break (s, l), Err(e) if used && e.kind() != ErrorKind::TimedOut && !r.req.dead() => continue, Err(e) => { r.error = if e.kind() == ErrorKind::TimedOut { "El sitio tarda demasiado en responder.".into() } else { format!("La conexión con {} se ha cortado (el servidor, tu red o tu operador la rechazan).", u.host) }; return; } }
    };
    r.near = s.near; let mut w = status.split(' '); let (ver, code) = (w.next().unwrap_or("").to_string(), w.next().and_then(|c| c.parse().ok()).unwrap_or(0u16)); if !ver.starts_with("HTTP/") || code < 100 { r.error = "La conexión se cortó.".into(); return; } r.status = code; let mut sum = 0;
    loop { match s.line(256 << 10) { Ok(l) if l.is_empty() => break, Ok(l) => { sum += l.len(); if sum > 512 << 10 { r.error = "Respuesta demasiado grande.".into(); return; } if let Some((k, v)) = l.split_once(':') { r.heads.push((k.trim().to_ascii_lowercase(), v.trim().to_string())); } } Err(_) => { r.error = "La conexión se cortó.".into(); return; } } } r.ctype = r.head("content-type").to_ascii_lowercase();
    if let Some(k) = secret { if code == 101 { let want = crate::net::to_b64(&crate::crypt::hash(1, format!("{k}258EAFA5-E914-47DA-95CA-C5AB0DC85B11").as_bytes())); if r.head("sec-websocket-accept") != want { r.status = 0; r.error = "El sitio no acepta la conexión (0).".into(); return; } talk(a, r, cord, s); } return; }
    let chunks = r.head("transfer-encoding").to_ascii_lowercase().contains("chunked"); let size = r.head("content-length").parse::<u64>().ok(); let mut left = if a.method == "HEAD" || matches!(code, 204 | 304) { Left::Done } else if chunks { Left::Chunks(0, true) } else if let Some(n) = size { Left::Len(n) } else { Left::Close };
    let keep = !matches!(left, Left::Close) && !r.head("connection").to_ascii_lowercase().contains("close") && ver == "HTTP/1.1"; let zip = match &r.head("content-encoding").to_ascii_lowercase()[..] { "gzip" | "x-gzip" => "gzip", "deflate" => "deflate", _ => "" }; if !zip.is_empty() { r.heads.retain(|h| !matches!(&h.0[..], "content-encoding" | "content-length")); }
    let t0 = Instant::now(); let mut heavy = Heavy::NONE; let ok = (200..300).contains(&code); let slow = ["text/event-stream", "application/x-ndjson", "application/stream+json", "text/x-component"].iter().any(|t| r.ctype.starts_with(t)) || (r.ctype.starts_with("text/plain") && chunks); let live = a.flow == 3 && ok && slow;
    let mut sink = a.sink.filter(|_| ok && (a.flow == 2 || live || (a.flow == 1 && crate::save::keeps(r)))); if sink.is_some_and(|f| !f(r, vec![])) { return; } if live { s.wait = Duration::from_secs(1 << 20); }
    // `raw`: lo comprimido que va llegando, y cuánto de lo descomprimido se ha dado ya.
    let (mut raw, mut given, mut last) = (vec![], 0, t0);
    loop {
        if r.req.dead() { return; } if sink.is_none() && t0.elapsed().as_secs() > 120 { r.error = "El sitio tarda demasiado en enviar la página.".into(); r.body.clear(); return; }
        match left.next(&mut s, if zip.is_empty() { &mut r.body } else { &mut raw }) { Ok(true) => {} Ok(false) => { if keep && s.left().is_empty() { s.wait = Duration::from_secs(20); cord.free(); rest(key, s); } break; } Err(_) => { if sink.is_some() || (r.body.is_empty() && raw.is_empty()) { r.error = "La conexión se cortó.".into(); } break; } }
        if !heavy.room(r.body.len().max(raw.len())) { r.error = "Respuesta demasiado grande.".into(); r.body.clear(); return; } let lull = last.elapsed().as_millis();
        if a.flow == 3 && ok && sink.is_none() && zip.is_empty() && lull > 200 { sink = a.sink; if sink.is_some_and(|f| !f(&Response { req: crate::net::Request { alive: r.req.alive.clone(), ..Default::default() }, heads: r.heads.clone(), ctype: r.ctype.clone(), status: r.status, near: r.near, ..Default::default() }, vec![])) { return; } heavy = Heavy::NONE; }   // lo que un script espera y no acaba de llegar, se le va dando
        if let Some(f) = sink && (live || r.body.len() >= crate::net::PIECE || (a.flow == 3 && lull > 100)) { last = Instant::now(); if !zip.is_empty() { let o = unzip(&raw, zip); if o.len() <= given { continue; } r.body = o[given..].to_vec(); given = o.len(); } let b = std::mem::take(&mut r.body); if !b.is_empty() && !f(r, b) { return; } }
    }
    if !zip.is_empty() { let o = unzip(&raw, zip); if !heavy.room(o.len()) { r.error = "Respuesta demasiado grande.".into(); return; } r.body = if given > 0 { o[given.min(o.len())..].to_vec() } else { o }; }
    if let Some(f) = sink { let b = std::mem::take(&mut r.body); if !b.is_empty() && r.error.is_empty() { f(r, b); } }
}
/// Lo que se pueda sacar de lo que ha llegado. Hay servidores que dicen `deflate` y lo mandan sin su cabecera.
fn unzip(b: &[u8], kind: &str) -> Vec<u8> {
    let at = if kind == "gzip" { let Some(f) = b.get(..10).filter(|h| h[..3] == [31, 139, 8]).map(|h| h[3]) else { return if b.len() < 10 { vec![] } else { b.to_vec() } }; let mut i = 10; if f & 4 > 0 { i += 2 + b.get(10..12).map_or(0, |n| n[0] as usize | (n[1] as usize) << 8); } for bit in [8, 16] { if f & bit > 0 { i += b.get(i..).and_then(|b| b.iter().position(|&c| c == 0)).unwrap_or(0) + 1; } } i + if f & 2 > 0 { 2 } else { 0 } } else if b.len() > 1 && b[0] & 15 == 8 && (b[0] as u32 * 256 + b[1] as u32) % 31 == 0 { 2 } else { 0 };
    let (mut z, mut o) = (crate::pics::Inflate::raw(b.get(at..).unwrap_or(&[])), vec![]); while z.more(&mut o) { if o.len() > crate::net::BIG_MAX { break; } } o
}
/// Un WebSocket ya aceptado: lo que llega va a `sink` (con 1 un texto y con 2 unos datos) y lo que se le dice sale en otro hilo. Al acabar quedan en la respuesta el código y el porqué.
fn talk(a: &Ask, r: &mut Response, cord: &Cord, mut s: Src) {
    let Some(sink) = a.sink else { return }; if !sink(r, vec![]) { return; } (r.status, r.heads) = (1006, vec![]); let (end, shut, out) = (AtomicBool::new(false), AtomicBool::new(false), s.l.clone()); s.wait = Duration::from_secs(1 << 20);
    let send = |op: u8, b: &[u8]| -> Result<()> { let mut m = [0; 4]; super::random(&mut m); let mut f = vec![0x80 | op]; match b.len() { n @ 0..126 => f.push(0x80 | n as u8), n @ 126..65536 => { f.push(0x80 | 126); f.extend((n as u16).to_be_bytes()); } n => { f.push(0x80 | 127); f.extend((n as u64).to_be_bytes()); } } f.extend(m); f.extend(b.iter().enumerate().map(|(i, c)| c ^ m[i & 3])); out.write(&f) };
    std::thread::scope(|t| {
        if let Some(l) = a.talk.as_ref().map(Say) { let (send, end, shut) = (&send, &end, &shut); t.spawn(move || { let l = l; loop {
            let (op, b) = match l.0.recv_timeout(Duration::from_millis(500)) { Ok(m) => m, Err(RecvTimeoutError::Timeout) if !end.load(SeqCst) => continue, _ => return }; if end.load(SeqCst) { return; }
            if op == 7 { shut.store(true, SeqCst); let code = b.get(..2).map_or(0, |c| u16::from_le_bytes([c[0], c[1]])); let why = b.get(2..).unwrap_or(&[]); let _ = send(8, &if code == 0 { vec![] } else { [&code.to_be_bytes()[..], &why[..why.len().min(123)]].concat() }); return; }
            if send(if op == 5 { 1 } else { 2 }, &b).is_err() { return; }
        } }); }
        let mut heard = || -> Result<()> { let (mut kind, mut m) = (0, vec![]); loop {
            if r.req.dead() { return Ok(()); } let h = s.exact(2)?; let (op, fin) = (h[0] & 15, h[0] & 0x80 != 0); let n = match h[1] & 127 { 126 => { let b = s.exact(2)?; u16::from_be_bytes([b[0], b[1]]) as u64 } 127 => u64::from_be_bytes(s.exact(8)?.try_into().unwrap()), n => n as u64 };
            if h[0] & 0x70 != 0 || h[1] & 0x80 != 0 || (op > 7 && (n > 125 || !fin)) { let _ = send(8, &1002u16.to_be_bytes()); return Err(ErrorKind::InvalidData.into()); } if n as usize + m.len() > crate::net::BODY_MAX { r.error = "Mensaje demasiado grande.".into(); return Ok(()); } let b = s.exact(n as usize)?;
            match op {
                0..=2 => { if op > 0 { kind = op; m.clear(); } m.extend(b); if fin && kind > 0 { r.status = kind as u16; let ok = sink(r, std::mem::take(&mut m)); r.status = 1006; kind = 0; if !ok { return Ok(()); } } }
                8 => { r.status = b.get(..2).map_or(1005, |c| u16::from_be_bytes([c[0], c[1]])); r.body = b.get(2..).unwrap_or(&[]).to_vec(); if !shut.load(SeqCst) { let _ = send(8, &if matches!(r.status, 0 | 1005) { vec![] } else { r.status.to_be_bytes().to_vec() }); } return Ok(()); }
                9 => send(10, &b)?, _ => {}
            }
        } }; if heard().is_err() && r.error.is_empty() { r.error = "La conexión se cortó.".into(); } end.store(true, SeqCst); cord.cut(); s.l.shut();
    });
}
/// Lo que se le va diciendo a un WebSocket: solo lo oye un hilo, el que lo manda.
struct Say<'a>(&'a std::sync::mpsc::Receiver<(u8, Vec<u8>)>);
#[allow(unsafe_code)] unsafe impl Send for Say<'_> {}
#[allow(dead_code)] pub fn bad(s: &str) -> Error { Error::new(ErrorKind::PermissionDenied, s.to_string()) }
