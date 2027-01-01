//! Mac, iPhone y iPad: dónde están las cosas, la caja de cada proceso, el sonido, y el paso a Swift, que pone la ventana, el teclado y las conexiones cifradas (`apple/`).
use super::host; use super::http::Line; use super::nest::{self, Kind}; pub use super::host::{choose, prove, reveal, view};
use crate::plat::lent;
use std::ffi::{CStr, c_char, c_int, c_void};
use std::io::{ErrorKind, Result};
use std::net::{IpAddr, SocketAddr};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

const PHONE: bool = cfg!(target_os = "ios");
pub const FONTS: [&[&str]; 6] = [&["Times New Roman", "Times"], &["Arial", "Helvetica"], &["Menlo", "Courier New", "Courier"], &["System Font", ".SF NS", ".SF UI", "Helvetica Neue", "Helvetica"], &["Snell Roundhand", "Apple Chancery", "Helvetica"], &["Papyrus", "Impact", "Helvetica"]];
pub const EMOJI: &str = "Apple Color Emoji";
/** de lo nuevo a lo viejo: el chino de los últimos sistemas va en un formato que no se lee, y entonces vale el que le sigue */
pub const SPARE: &[(u32, u32, &str)] = &[(0, u32::MAX, "Helvetica"), (0x3000, 0x9FFF, "Hiragino Sans"), (0x3000, 0x9FFF, "Hiragino Kaku Gothic ProN"), (0xAC00, 0xD7AF, "Apple SD Gothic Neo"), (0x3000, 0xFFEF, "PingFang SC"), (0x3000, 0xFFEF, "Heiti SC"), (0x3000, 0xFFEF, "Hiragino Sans GB"), (0x590, 0x5FF, "Arial Hebrew"), (0x600, 0x6FF, "Geeza Pro"), (0x900, 0x97F, "Kohinoor Devanagari"), (0x900, 0x97F, "Devanagari Sangam MN"), (0xE00, 0xE7F, "Thonburi"), (0, u32::MAX, "Arial Unicode MS"), (0, u32::MAX, "Apple Symbols"), (0, u32::MAX, "Menlo"), (0, u32::MAX, "Times New Roman")];
pub fn font_dirs() -> Vec<PathBuf> { let mut l: Vec<PathBuf> = ["/System/Library/Fonts", "/System/Library/PrivateFrameworks/FontServices.framework/Resources/Fonts", "/Library/Fonts"].map(PathBuf::from).into(); if !PHONE && let Some(h) = home() { l.push(h.join("Library/Fonts")); } l }
fn home() -> Option<PathBuf> { std::env::var_os("HOME").map(PathBuf::from).filter(|p| p.is_absolute()) }
/// En el teléfono solo hay un proceso: el sistema no deja hacer otros. En el Mac, el de la red y el del sonido van aparte.
pub const INSIDE: bool = PHONE; pub const ALONE: bool = PHONE;
unsafe extern "C" {
    fn shm_open(n: *const c_char, how: c_int, ...) -> c_int; fn shm_unlink(n: *const c_char) -> c_int; fn fcntl(f: c_int, c: c_int, ...) -> c_int; fn ftruncate(f: c_int, n: i64) -> c_int; fn malloc_zone_pressure_relief(z: *mut c_void, n: usize) -> usize;
    static mach_task_self_: u32; fn task_info(t: u32, what: u32, o: *mut u64, n: *mut u32) -> c_int;
}
/// Memoria para repartir entre procesos: con un nombre que solo dura lo que se tarda en borrarlo.
pub(super) fn shared(n: usize) -> Option<std::fs::File> {
    let mut b = [0; 8]; super::random(&mut b); let name = std::ffi::CString::new(format!("/plume{:x}", u64::from_ne_bytes(b))).ok()?;
    unsafe { let f = shm_open(name.as_ptr(), 0x0A02, 0o600 as c_int); if f < 0 { return None; } shm_unlink(name.as_ptr()); let f = OwnedFd::from_raw_fd(f); fcntl(f.as_raw_fd(), 2, 1 as c_int); (ftruncate(f.as_raw_fd(), n as i64) == 0).then(|| f.into()) }
}
pub fn trim() { unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0); } }
/// Lo que gasta este proceso, contado como el Monitor de Actividad.
pub fn private_bytes() -> usize { let mut b = [0u64; 48]; let mut n = 38; if unsafe { task_info(mach_task_self_, 22, b.as_mut_ptr(), &mut n) } == 0 { b[18] as usize } else { 0 } }
pub(super) fn tls_ready() {} pub(super) fn sound_ready() {} pub(super) fn tied() {}
/// Los procesos de dentro son otro programa, que va al lado y no sabe nada de ventanas.
pub(super) fn exe() -> Option<PathBuf> { Some(std::env::current_exe().ok()?.with_file_name("nido")) }
/// La caja de cada uno, escrita como las quiere el sistema: todo prohibido menos lo que se dice.
#[cfg(target_os = "macos")] pub(super) fn cage(k: Kind) -> bool {
    unsafe extern "C" { fn sandbox_init(p: *const c_char, how: u64, e: *mut *mut c_char) -> c_int; }
    let more = match k {
        Kind::Web => "", Kind::Window => return true,
        Kind::Net => "(import \"system.sb\")(system-network)(allow network-outbound (remote ip))(allow network-outbound (literal \"/private/var/run/mDNSResponder\"))(allow mach-lookup (global-name \"com.apple.trustd\") (global-name \"com.apple.trustd.agent\") (global-name \"com.apple.SecurityServer\") (global-name \"com.apple.SystemConfiguration.configd\") (global-name \"com.apple.dnssd.service\"))(allow file-read* (subpath \"/System/Library\") (subpath \"/usr/lib\") (literal \"/private/etc/hosts\") (literal \"/private/etc/resolv.conf\"))",
        Kind::Voice => "(import \"system.sb\")(allow mach-lookup (global-name \"com.apple.audio.audiohald\") (global-name \"com.apple.audio.coreaudiod\") (global-name \"com.apple.audio.AudioComponentRegistrar\") (global-name \"com.apple.audio.AudioQueueServer\"))(allow ipc-posix-shm-read* ipc-posix-shm-write-data (ipc-posix-name-prefix \"AudioIO\"))(allow iokit-open)(allow file-read* (subpath \"/System/Library\") (subpath \"/Library/Audio\") (subpath \"/usr/lib\"))",
    };
    let p = format!("(version 1)(deny default){more}(allow sysctl-read)(allow file-read* (subpath \"/usr/share/zoneinfo\") (subpath \"/usr/share/zoneinfo.default\") (subpath \"/private/var/db/timezone\") (literal \"/private/etc/localtime\"))"); let Ok(p) = std::ffi::CString::new(p) else { return false }; let mut e = std::ptr::null_mut();
    let ok = unsafe { sandbox_init(p.as_ptr(), 0, &mut e) } == 0; if !ok && lent::LAB && !e.is_null() { eprintln!("caja {k:?}: {}", unsafe { CStr::from_ptr(e) }.to_string_lossy()); } if ok { super::BOXED.store(true, Relaxed); } ok
}
/// En el teléfono la caja es la que el sistema le pone a la aplicación entera.
#[cfg(not(target_os = "macos"))] pub(super) fn cage(_: Kind) -> bool { true }
/// Donde se guarda lo que se descarga; en el teléfono, la carpeta de Plume que enseña Archivos.
pub fn folder() -> Option<PathBuf> { lent::lab("NAV_DESCARGAS").map(PathBuf::from).or_else(|| Some(home()?.join(if PHONE { "Documents" } else { "Downloads" }))) }
/// Apunta que ha llegado de internet, para que el sistema lo mire antes de abrirlo.
pub fn stamp(_: &Path, f: &std::fs::File) {
    #[cfg(target_os = "macos")] { unsafe extern "C" { fn fsetxattr(f: c_int, n: *const c_char, v: *const c_void, len: usize, at: u32, how: c_int) -> c_int; } let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs()); let v = format!("0081;{t:08x};Plume;"); unsafe { fsetxattr(f.as_raw_fd(), c"com.apple.quarantine".as_ptr(), v.as_ptr() as _, v.len(), 0, 0); } }
    #[cfg(not(target_os = "macos"))] let _ = f;
}
/// Lo que pide la persona en los ajustes: ser el navegador de siempre, y abrir otra ventana. Como en Windows, responde si ya lo es.
pub(super) fn setup(what: u64) -> &'static str { if what > 0 && what < 6 { ask(host::ask::SETUP, what as i32, ""); } match calls().map(|c| (c.main)()) { Some(1) => "1", Some(0) => "0", _ => "" } }   // en el iPhone, eso se decide en los Ajustes del sistema

// ---------- Swift ----------
/// Lo que hace Swift por nosotros. Igual en `Comun.swift`.
#[repr(C)] #[derive(Clone, Copy)] pub struct Calls {
    ask: extern "C" fn(i32, i32, *const u8, usize), /** lo pintado, sus medidas y qué trozo es nuevo */ show: extern "C" fn(*const u32, i32, i32, i32, i32, i32, i32), main: extern "C" fn() -> i32,
    /** dirección, puerto, con quién y cuánto esperar: su número, o qué ha fallado */ open: extern "C" fn(*const u8, usize, i32, *const u8, usize, i32) -> i32, read: extern "C" fn(i32, *mut u8, usize, i32) -> i32, write: extern "C" fn(i32, *const u8, usize) -> i32, cut: extern "C" fn(i32),
}
static CALLS: OnceLock<Calls> = OnceLock::new(); fn calls() -> Option<Calls> { CALLS.get().copied() }
pub(super) fn ask(what: i32, n: i32, text: &str) { if let Some(c) = calls() { (c.ask)(what, n, text.as_ptr(), text.len()); } }
pub(super) fn show(px: &[u32], w: i32, h: i32, [l, t, r, b]: [i32; 4]) { let (l, t, r, b) = (l.max(0), t.max(0), r.min(w), b.min(h)); if let Some(c) = calls().filter(|_| l < r && t < b && px.len() == w as usize * h as usize) { (c.show)(px.as_ptr(), w, h, l, t, r - l, b - t); } }
unsafe fn given(p: *const c_char) -> String { if p.is_null() { String::new() } else { unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned() } }
/// Lo que Rust hace al arrancar cuando el programa es suyo: que escribir en un tubo cerrado dé un error y no mate al proceso. Y que un fallo no cuente nada.
fn wake_up() { unsafe extern "C" { fn signal(s: c_int, what: usize) -> usize; } unsafe { signal(13, 1); } if !lent::LAB { std::panic::set_hook(Box::new(|_| {})); } }
/// Si a este proceso lo ha abierto el lanzador, hace lo suyo hasta el final.
#[unsafe(no_mangle)] extern "C" fn plume_nido(n: c_int, v: *const *const c_char, c: Calls) { wake_up(); let _ = CALLS.set(c); let args: Vec<String> = (0..n.max(0) as usize).map(|i| unsafe { given(*v.add(i)) }).collect(); if let Ok(l) = std::env::var("NAV_IDIOMA") { crate::say::set(&l); } nest::role(&args); }
/// Swift abre la ventana: dónde guardar, en qué idioma habla la persona, qué quiere ver, si es privada y si se maneja con los dedos. Una sola vez.
#[unsafe(no_mangle)] extern "C" fn plume_empieza(dir: *const c_char, tongue: *const c_char, open: *const c_char, private: bool, touch: bool, c: Calls) {
    wake_up(); let _ = CALLS.set(c); let (dir, tongue, open) = unsafe { (PathBuf::from(given(dir)), given(tongue), given(open)) };
    let own = std::fs::read_to_string(dir.join("datos/ajustes.txt")).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("idioma=")).map(String::from)); crate::say::set(&own.unwrap_or_else(|| crate::say::of_name(&tongue).into())); unsafe { std::env::set_var("NAV_IDIOMA", crate::say::code()); }
    host::start(dir, touch, private, Some(open).filter(|o| !o.is_empty()));
}
#[unsafe(no_mangle)] extern "C" fn plume_avisa(what: i32, a: i32, b: i32, c: i32, d: f32, p: *const u8, n: usize) { host::heard(what, a, b, c, d, if p.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(p, n) } }); }
/// Un texto en el idioma de la persona, para los menús que pone Swift. Lo que no quepa se queda fuera.
#[unsafe(no_mangle)] extern "C" fn plume_dice(s: *const c_char, o: *mut u8, room: usize) -> usize { let s = unsafe { given(s) }; let t = crate::say::say(&s).into_owned(); let n = t.floor_char_boundary(room); unsafe { std::ptr::copy_nonoverlapping(t.as_ptr(), o, n); } n }
pub fn main() {}

// ---------- conexiones cifradas ----------
/// Una conexión que lleva Swift, con el cifrado y los certificados del sistema.
struct Sealed(i32, Calls);
impl Line for Sealed {
    fn read(&self, b: &mut [u8], wait: Duration) -> Result<usize> { match (self.1.read)(self.0, b.as_mut_ptr(), b.len().min(1 << 20), wait.as_millis().clamp(1, 1 << 30) as i32) { -1 => Ok(0), n if n >= 0 => Ok((n as usize).min(b.len())), -2 => Err(ErrorKind::TimedOut.into()), _ => Err(ErrorKind::ConnectionAborted.into()) } }
    fn write(&self, b: &[u8]) -> Result<()> { for b in b.chunks(1 << 20) { if (self.1.write)(self.0, b.as_ptr(), b.len()) != 0 { return Err(ErrorKind::BrokenPipe.into()); } } Ok(()) }
    fn shut(&self) { (self.1.cut)(self.0); }
}
impl Drop for Sealed { fn drop(&mut self) { self.shut(); } }
/// Se conecta a esa dirección, cifrado, y comprueba que al otro lado está quien dice ser. `PermissionDenied`: no lo está; `ConnectionAborted`: está, pero no se entienden.
pub(super) fn tls(at: SocketAddr, host: &str, wait: Duration) -> Result<Box<dyn Line>> {
    let c = calls().ok_or(ErrorKind::Unsupported)?; let ip = match at.ip() { IpAddr::V4(a) => a.octets().to_vec(), IpAddr::V6(a) => a.octets().to_vec() };
    match (c.open)(ip.as_ptr(), ip.len(), at.port() as i32, host.as_ptr(), host.len(), wait.as_millis() as i32) { n if n > 0 => Ok(Box::new(Sealed(n, c))), -2 => Err(ErrorKind::TimedOut.into()), -3 => Err(ErrorKind::PermissionDenied.into()), -4 => Err(ErrorKind::ConnectionAborted.into()), _ => Err(ErrorKind::ConnectionRefused.into()) }
}

// ---------- sonido ----------
type P = *mut c_void;
#[repr(C)] struct Form { rate: f64, id: u32, flags: u32, packet: u32, frames: u32, frame: u32, channels: u32, bits: u32, zero: u32 }
#[repr(C)] struct Tray { room: u32, data: P, n: u32, user: P, d_room: u32, d: P, d_n: u32 }
#[link(name = "AudioToolbox", kind = "framework")] unsafe extern "C" { fn AudioQueueNewOutput(f: *const Form, done: extern "C" fn(P, P, *mut Tray), user: P, l: P, mode: P, flags: u32, o: *mut P) -> i32; fn AudioQueueAllocateBuffer(q: P, n: u32, o: *mut *mut Tray) -> i32; fn AudioQueueEnqueueBuffer(q: P, b: *mut Tray, n: u32, d: P) -> i32; fn AudioQueueStart(q: P, t: P) -> i32; fn AudioQueueDispose(q: P, now: u8) -> i32; }
/// Las bandejas que ya han sonado, para volver a llenarlas, y cuántas muestras llevaban.
struct Done { free: Mutex<Vec<usize>>, n: AtomicU64 }
extern "C" fn sounded(user: P, _: P, b: *mut Tray) { let d = unsafe { &*(user as *const Done) }; d.n.fetch_add(unsafe { (*b).n } as u64 / 4, Relaxed); d.free.lock().unwrap_or_else(|e| e.into_inner()).push(b as usize); }
/// El altavoz del sistema, que ya sigue él solo a los auriculares.
pub struct Speaker { q: P, done: Arc<Done>, put: u64, rate: u32 } unsafe impl Send for Speaker {}
impl Speaker {
    pub fn open(rate: u32) -> Option<Speaker> { let f = Form { rate: rate as f64, id: u32::from_be_bytes(*b"lpcm"), flags: 12, packet: 4, frames: 1, frame: 4, channels: 2, bits: 16, zero: 0 }; let done = Arc::new(Done { free: Mutex::new(vec![]), n: AtomicU64::new(0) }); let mut q = std::ptr::null_mut(); let none = std::ptr::null_mut(); unsafe { if AudioQueueNewOutput(&f, sounded, Arc::as_ptr(&done) as P, none, none, 0, &mut q) != 0 || q.is_null() { return None; } let s = Speaker { q, done, put: 0, rate }; (AudioQueueStart(q, none) == 0).then_some(s) } }
    pub fn room(&self) -> bool { self.put.saturating_sub(self.played()) < self.rate as u64 / 10 }
    pub fn put(&mut self, b: &[[i16; 2]]) {
        let n = b.len() * 4; if n == 0 { return; } self.put += b.len() as u64; let was = { let mut l = self.done.free.lock().unwrap_or_else(|e| e.into_inner()); l.iter().position(|&t| unsafe { (*(t as *mut Tray)).room as usize } >= n).map(|i| l.swap_remove(i)) };
        unsafe { let mut t = was.map_or(std::ptr::null_mut(), |t| t as *mut Tray); if t.is_null() && AudioQueueAllocateBuffer(self.q, n.max(8192) as u32, &mut t) != 0 { self.done.n.fetch_add(b.len() as u64, Relaxed); return; } std::ptr::copy_nonoverlapping(b.as_ptr() as *const u8, (*t).data as *mut u8, n); (*t).n = n as u32; if AudioQueueEnqueueBuffer(self.q, t, 0, std::ptr::null_mut()) != 0 { self.done.n.fetch_add(b.len() as u64, Relaxed); } }
    }
    /// Muestras que han salido ya; nunca va hacia atrás.
    pub fn played(&self) -> u64 { self.done.n.load(Relaxed) }
}
impl Drop for Speaker { fn drop(&mut self) { unsafe { AudioQueueDispose(self.q, 1); } } }
