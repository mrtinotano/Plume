//! Conexiones cifradas con OpenSSL, el que trae cada Linux y se actualiza con él. Se busca al usarlo: no va dentro del navegador.
use super::http::Line;
use std::ffi::{CString, c_char, c_int, c_long, c_ulong, c_void};
use std::io::{Error, ErrorKind, Result};
use std::net::{IpAddr, TcpStream};
use std::os::fd::AsRawFd;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

type P = *mut c_void;
macro_rules! api { ($($n:ident($($a:ty),*) -> $r:ty;)*) => { #[allow(non_snake_case)] struct Api { $($n: unsafe extern "C" fn($($a),*) -> $r),*, ctx: P } impl Api { fn find(l: [P; 2]) -> Option<Api> { Some(Api { $($n: { let n = CString::new(stringify!($n)).ok()?; l.iter().find_map(|&l| unsafe { super::entry(l, &n) })? }),*, ctx: std::ptr::null_mut() }) } } } }
api! { TLS_client_method() -> P; SSL_CTX_new(P) -> P; SSL_CTX_set_default_verify_paths(P) -> c_int; SSL_CTX_set_verify(P, c_int, P) -> (); SSL_CTX_ctrl(P, c_int, c_long, P) -> c_long; SSL_CTX_load_verify_locations(P, *const c_char, *const c_char) -> c_int; SSL_new(P) -> P; SSL_free(P) -> (); SSL_ctrl(P, c_int, c_long, P) -> c_long; SSL_set1_host(P, *const c_char) -> c_int; SSL_get0_param(P) -> P; X509_VERIFY_PARAM_set1_ip_asc(P, *const c_char) -> c_int; SSL_set_alpn_protos(P, *const u8, u32) -> c_int; SSL_set_fd(P, c_int) -> c_int; SSL_connect(P) -> c_int; SSL_read(P, P, c_int) -> c_int; SSL_write(P, *const c_void, c_int) -> c_int; SSL_get_error(P, c_int) -> c_int; SSL_get_verify_result(P) -> c_long; ERR_clear_error() -> (); ERR_get_error() -> c_ulong; }
unsafe impl Send for Api {} unsafe impl Sync for Api {}
/// Lo que nos deja usar OpenSSL, ya puesto a comprobar siempre de quién es el certificado. Nada: no está.
fn api() -> Option<&'static Api> {
    static A: OnceLock<Option<Api>> = OnceLock::new(); A.get_or_init(|| unsafe {
        let pair = [[c"libssl.so.3", c"libcrypto.so.3"], [c"libssl.so.1.1", c"libcrypto.so.1.1"]].iter().find_map(|[s, c]| Some([super::library(&[s])?, super::library(&[c])?]))?; let mut a = Api::find(pair)?; a.ctx = (a.SSL_CTX_new)((a.TLS_client_method)()); if a.ctx.is_null() { return None; }
        (a.SSL_CTX_set_default_verify_paths)(a.ctx); for f in ["/etc/ssl/certs/ca-certificates.crt", "/etc/pki/tls/certs/ca-bundle.crt", "/etc/ssl/ca-bundle.pem", "/etc/ssl/cert.pem"] { if std::path::Path::new(f).exists() { let f = CString::new(f).ok()?; (a.SSL_CTX_load_verify_locations)(a.ctx, f.as_ptr(), std::ptr::null()); break; } }   // entero y ya: dentro de la caja no se podrá ir leyendo
        (a.SSL_CTX_set_verify)(a.ctx, 1, std::ptr::null_mut()); if (a.SSL_CTX_ctrl)(a.ctx, 123, 0x0303, std::ptr::null_mut()) != 1 { return None; } (a.SSL_CTX_ctrl)(a.ctx, 33, 1 | 2, std::ptr::null_mut()); Some(a)   // TLS 1.2 o más nuevo
    }).as_ref()
}
/// Se prepara antes de entrar en la caja: desde dentro no se cargan bibliotecas.
pub fn ready() -> bool { api().is_some() }
struct Ssl { p: P } unsafe impl Send for Ssl {} impl Drop for Ssl { fn drop(&mut self) { if let Some(a) = api() { unsafe { (a.SSL_free)(self.p); } } } }
/// Leer y escribir van por turnos, sin esperar nunca con el turno cogido: uno puede estar callado mientras el otro habla.
pub struct Sealed { s: Mutex<Ssl>, sock: TcpStream }
impl Sealed {
    /// Repite lo que OpenSSL no ha podido hacer todavía. `Ok(0)`: el otro lado ha terminado.
    fn turn(&self, wait: Duration, f: impl Fn(&Api, P) -> c_int) -> Result<usize> {
        let a = api().ok_or(ErrorKind::Unsupported)?; let t0 = Instant::now();
        loop {
            let (n, e) = { let g = self.s.lock().unwrap_or_else(|e| e.into_inner()); unsafe { (a.ERR_clear_error)(); let n = f(a, g.p); (n, if n > 0 { 0 } else { (a.SSL_get_error)(g.p, n) }) } }; if n > 0 { return Ok(n as usize); }
            let want = match e { 2 => 1, 3 => 4, 6 => return Ok(0), _ => return Err(ErrorKind::ConnectionAborted.into()) }; let left = wait.saturating_sub(t0.elapsed()); if left.is_zero() { return Err(ErrorKind::TimedOut.into()); }
            let mut p = [super::Poll { fd: self.sock.as_raw_fd(), want, got: 0 }]; unsafe { super::poll(p.as_mut_ptr(), 1, left.as_millis().clamp(1, 1 << 30) as c_int); }
        }
    }
}
impl Line for Sealed {
    fn read(&self, b: &mut [u8], wait: Duration) -> Result<usize> { let (p, n) = (b.as_mut_ptr() as usize, b.len().min(1 << 20) as c_int); self.turn(wait, |a, s| unsafe { (a.SSL_read)(s, p as P, n) }) }
    fn write(&self, mut b: &[u8]) -> Result<()> { while !b.is_empty() { let n = self.turn(Duration::from_secs(20), |a, s| unsafe { (a.SSL_write)(s, b.as_ptr() as P, b.len().min(16 << 10) as c_int) })?; if n == 0 { return Err(ErrorKind::BrokenPipe.into()); } b = &b[n..]; } Ok(()) }
    fn shut(&self) { let _ = self.sock.shutdown(std::net::Shutdown::Both); }
}
/// Se conecta a esa dirección, cifrado, y comprueba que al otro lado está quien dice ser. `PermissionDenied`: no lo está; `ConnectionAborted`: está, pero no se entienden.
pub fn tls(at: std::net::SocketAddr, host: &str, wait: Duration) -> Result<Box<dyn Line>> {
    let a = api().ok_or(ErrorKind::Unsupported)?; let sock = super::http::dial(at, wait)?; let h = CString::new(host).map_err(|_| ErrorKind::InvalidInput)?; sock.set_nonblocking(true)?;
    let s = unsafe { let p = (a.SSL_new)(a.ctx); if p.is_null() { return Err(ErrorKind::OutOfMemory.into()); } let s = Ssl { p }; let named = if host.parse::<IpAddr>().is_ok() { (a.X509_VERIFY_PARAM_set1_ip_asc)((a.SSL_get0_param)(p), h.as_ptr()) } else { (a.SSL_ctrl)(p, 55, 0, h.as_ptr() as P); (a.SSL_set1_host)(p, h.as_ptr()) }; if named != 1 { return Err(ErrorKind::InvalidInput.into()); } (a.SSL_set_alpn_protos)(p, b"\x08http/1.1".as_ptr(), 9); if (a.SSL_set_fd)(p, sock.as_raw_fd()) != 1 { return Err(ErrorKind::Other.into()); } s };
    let l = Sealed { s: Mutex::new(s), sock }; match l.turn(Duration::from_secs(12), |a, s| unsafe { (a.SSL_connect)(s) }) { Ok(n) if n > 0 => {} r => { let v = unsafe { (a.SSL_get_verify_result)(l.s.lock().unwrap_or_else(|e| e.into_inner()).p) }; return Err(if v != 0 { Error::new(ErrorKind::PermissionDenied, format!("{v}")) } else { ErrorKind::ConnectionAborted.into() }); } }
    if unsafe { (a.SSL_get_verify_result)(l.s.lock().unwrap_or_else(|e| e.into_inner()).p) } != 0 { return Err(ErrorKind::PermissionDenied.into()); } Ok(Box::new(l))
}
