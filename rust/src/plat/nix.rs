//! Lo que Linux, macOS, Android e iOS hacen igual: memoria compartida, azar, hora local, llave y conexiones. Lo propio de cada uno, en `nix/`.
#![allow(unsafe_code)]
use std::ffi::{CStr, c_char, c_int, c_void};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

mod http; pub use http::{Cord, OUTER, http}; mod pen; mod desk; mod nest; mod press; mod codes; pub use codes::decode;
#[cfg(any(target_os = "linux", target_os = "android"))] mod cage;
#[cfg(target_os = "android")] mod android; #[cfg(target_os = "android")] pub use android::*; #[cfg(target_vendor = "apple")] mod apple; #[cfg(target_vendor = "apple")] pub use apple::*; #[cfg(not(target_os = "linux"))] mod host;
#[cfg(target_os = "linux")] mod ssl; #[cfg(target_os = "linux")] mod x11; #[cfg(target_os = "linux")] mod linux; #[cfg(target_os = "linux")] pub use linux::*;

// ---------- letras ----------
pub const ICONS: &[u8] = b"plume icons"; pub const LCD: bool = false;
static ICON_FILE: &[u8] = include_bytes!("../datos/iconos.ttf"); /** así se llaman en la lista de letras, que por lo demás son archivos */ pub const OWN: &[&str] = &["/plume/iconos.ttf"];
/// Un archivo de letras entero, sin copiarlo: el sistema trae cada trozo cuando se mira.
pub fn map(p: &Path) -> Option<&'static [u8]> {
    if p == Path::new(OWN[0]) { return Some(ICON_FILE); } let f = letter(p)?; let n = f.metadata().ok()?.len() as usize; if n == 0 { return None; }
    unsafe { let a = mmap(std::ptr::null_mut(), n, 1, 2, f.as_raw_fd(), 0); (a as isize != -1).then(|| std::slice::from_raw_parts(a as *const u8, n)) }
}
fn letter(p: &Path) -> Option<std::fs::File> { match nest::letter(p) { Some(f) => f, None => std::fs::File::open(p).ok() } }   // una web, desde su caja, se las pide al lanzador

// ---------- memoria ----------
#[allow(dead_code)] unsafe extern "C" {
    fn mmap(a: *mut c_void, n: usize, prot: c_int, flags: c_int, fd: c_int, off: i64) -> *mut c_void; fn munmap(a: *mut c_void, n: usize) -> c_int; fn dlopen(n: *const c_char, how: c_int) -> *mut c_void; fn dlsym(l: *mut c_void, n: *const c_char) -> *mut c_void;
    fn poll(f: *mut Poll, n: std::ffi::c_ulong, ms: c_int) -> c_int; fn localtime_r(t: *const i64, o: *mut Tm) -> *mut Tm; fn getuid() -> u32;
}
#[repr(C)] pub(self) struct Poll { fd: c_int, want: i16, got: i16 }
#[repr(C)] struct Tm { v: [c_int; 9], off: std::ffi::c_long, zone: *const c_char, more: [u64; 4] }
/// Memoria que comparten dos procesos: la web dibuja en ella y la ventana lo enseña. Lo que cambie a medias solo son colores, así que da igual cuándo.
pub struct Sheet { p: *mut u32, n: usize }
unsafe impl Send for Sheet {}
impl Sheet {
    /// `code` es el descriptor con el que la conoce este proceso; `n`, cuántos píxeles.
    pub fn open(code: u64, n: usize, write: bool) -> Option<Sheet> { if code == 0 || n == 0 { return None; } let f = given(code)?; if (f.metadata().ok()?.len() as usize) < n * 4 { return None; } let p = unsafe { mmap(std::ptr::null_mut(), n * 4, if write { 3 } else { 1 }, 1, f.as_raw_fd(), 0) }; (p as isize != -1).then_some(Sheet { p: p as *mut u32, n }) }
    fn fits(&self, at: usize, n: usize) -> bool { at.checked_add(n).is_some_and(|e| e <= self.n) }
    pub fn put(&self, at: usize, px: &[u32]) { if self.fits(at, px.len()) { unsafe { std::ptr::copy_nonoverlapping(px.as_ptr(), self.p.add(at), px.len()); } } }
    #[allow(dead_code)] pub fn put_bytes(&self, at: usize, b: &[u8]) { if self.fits(at, b.len().div_ceil(4)) { unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), self.p.add(at) as *mut u8, b.len()); } } }
    pub fn get(&self, at: usize, px: &mut [u32]) { if self.fits(at, px.len()) { unsafe { std::ptr::copy_nonoverlapping(self.p.add(at), px.as_mut_ptr(), px.len()); } } }
    #[cfg(test)] pub fn pair(n: usize) -> (u64, u64) { use std::os::fd::IntoRawFd; let f = shared(n * 4).unwrap(); (f.try_clone().unwrap().into_raw_fd() as u64, f.into_raw_fd() as u64) }
}
impl Drop for Sheet { fn drop(&mut self) { unsafe { munmap(self.p as *mut c_void, self.n * 4); } } }
/// Un archivo que nos ha pasado otro proceso: o ya está en este, o se recoge con ese número.
pub fn given(h: u64) -> Option<std::fs::File> { if h >> 32 != 0 { return nest::lent(h); } let fd = c_int::try_from(h).ok().filter(|&f| f > 2)?; Some(unsafe { OwnedFd::from_raw_fd(fd) }.into()) }
/// Una biblioteca del sistema, si la hay, por cualquiera de sus nombres.
fn library(l: &[&CStr]) -> Option<*mut c_void> { l.iter().map(|n| unsafe { dlopen(n.as_ptr(), 2) }).find(|p| !p.is_null()) }
/// Una función de ella. Quien la pide dice de qué forma es.
unsafe fn entry<F: Copy>(l: *mut c_void, n: &CStr) -> Option<F> { assert!(size_of::<F>() == size_of::<*mut c_void>()); let p = unsafe { dlsym(l, n.as_ptr()) }; (!p.is_null()).then(|| unsafe { std::mem::transmute_copy(&p) }) }

// ---------- varios ----------
/// Números al azar, del núcleo: así también desde dentro de la caja, donde no se abre ni `/dev/urandom`.
pub fn random(b: &mut [u8]) { unsafe extern "C" { fn getentropy(b: *mut c_void, n: usize) -> c_int; } for c in b.chunks_mut(256) { assert!(unsafe { getentropy(c.as_mut_ptr() as _, c.len()) } == 0, "sin azar"); } }
const SEAL: &[u8] = b"NAV1";
/// Cierra unos datos con llave. `what` va comprobado: lo cerrado con un nombre no se abre con otro.
pub fn lock(key: &[u8; 32], what: &str, b: Vec<u8>) -> Option<Vec<u8>> { let mut nonce = [0; 12]; random(&mut nonce); Some([SEAL, &nonce, &crate::crypt::gcm(key, &nonce, &b, what.as_bytes(), 16, false)?].concat()) }
pub fn unlock(key: &[u8; 32], what: &str, b: Vec<u8>) -> Option<Vec<u8>> { crate::crypt::gcm(key, b.strip_prefix(SEAL)?.get(..12)?, &b[16..], what.as_bytes(), 16, true) }
/// La llave de lo que se guarda en el disco: la primera vez se hace, y solo la puede leer la cuenta de la persona.
// límite: aquí no la cierra el sistema, como hace Windows; quien lea los archivos de la persona la tiene
pub fn secret(dir: &Path) -> Option<[u8; 32]> {
    use std::io::Write; use std::os::unix::fs::OpenOptionsExt; let f = dir.join("llave.bin");
    for _ in 0..4 { match std::fs::read(&f) { Ok(b) if b.len() == 32 => return b.try_into().ok(), Ok(_) => { std::thread::sleep(std::time::Duration::from_millis(40)); continue; } Err(e) if e.kind() == std::io::ErrorKind::NotFound => { let mut k = [0; 32]; random(&mut k); let _ = std::fs::create_dir_all(dir); if std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&f).is_ok_and(|mut f| f.write_all(&k).is_ok()) { return Some(k); } } Err(_) => return None } } None
}
/// Le cambia el nombre, sin pisar nada.
pub fn rename_new(a: &Path, b: &Path) -> bool { match std::fs::hard_link(a, b) { Ok(()) => std::fs::remove_file(a).is_ok(), Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => false, Err(_) => b.symlink_metadata().is_err() && std::fs::rename(a, b).is_ok() } }   // los discos sin enlaces, a la antigua
pub fn print(s: &str) { use std::io::Write; let _ = std::io::stdout().write_all(s.as_bytes()); let _ = std::io::stdout().flush(); }
/// Fecha universal (año, mes, día de la semana, día, hora, minuto, segundo, milésima) en la hora local de ese día.
pub fn to_local(u: [u16; 8]) -> [u16; 8] {
    let (y, m) = (u[0] as i64 - (u[1] <= 2) as i64, (u[1] as i64 + 9) % 12); let era = y.div_euclid(400); let yoe = y - era * 400; let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (m * 153 + 2) / 5 + u[3] as i64 - 1 - 719468; let t = days * 86400 + u[4] as i64 * 3600 + u[5] as i64 * 60 + u[6] as i64;
    let mut o = Tm { v: [0; 9], off: 0, zone: std::ptr::null(), more: [0; 4] }; if unsafe { localtime_r(&t, &mut o) }.is_null() { return u; } let v = o.v; [(v[5] + 1900) as u16, (v[4] + 1) as u16, v[6] as u16, v[3] as u16, v[2] as u16, v[1] as u16, v[0] as u16, u[7]]
}
/// Un aviso a la ventana de que ha llegado algo, y solo uno hasta que se atienda, aunque lleguen miles.
pub fn wake() { let f = BELL.load(Ordering::Relaxed); if f > 0 && !WOKEN.swap(true, Ordering::SeqCst) { let f = std::mem::ManuallyDrop::new(unsafe { std::fs::File::from_raw_fd(f) }); let _ = std::io::Write::write(&mut &*f, &[1]); } }
static BELL: AtomicI32 = AtomicI32::new(0); static WOKEN: AtomicBool = AtomicBool::new(false);
/// El timbre de la ventana: lo que hay que vigilar para enterarse.
#[allow(dead_code)] fn bell() -> Option<std::io::PipeReader> { use std::os::fd::IntoRawFd; let (r, w) = std::io::pipe().ok()?; BELL.store(w.into_raw_fd(), Ordering::Relaxed); Some(r) }
#[allow(dead_code)] fn rung(mut r: &std::io::PipeReader) -> bool { let mut b = [0; 16]; let any = std::io::Read::read(&mut r, &mut b).is_ok_and(|n| n > 0); WOKEN.store(false, Ordering::SeqCst); any }
/// Espera a que llegue algo por cualquiera de ellos, o a que pase ese rato.
#[allow(dead_code)] fn wait(l: &[c_int], d: Option<std::time::Duration>) -> Vec<bool> { let mut f: Vec<Poll> = l.iter().map(|&fd| Poll { fd, want: 1, got: 0 }).collect(); unsafe { poll(f.as_mut_ptr(), f.len() as _, d.map_or(-1, |d| d.as_micros().div_ceil(1000).min(1 << 30) as c_int)); } f.iter().map(|f| f.got != 0).collect() }
#[allow(dead_code)] fn rest_on(f: &mut [Poll], ms: c_int) -> bool { unsafe { poll(f.as_mut_ptr(), f.len() as _, ms) > 0 } }
static NIGHT: AtomicBool = AtomicBool::new(false); pub fn night() -> bool { NIGHT.load(Ordering::Relaxed) }
/// ¿No se llega a los programas de este equipo? Aquí sí: los alcanza el proceso de la red de casa.
pub fn caged() -> bool { false }
/// ¿Está ya este proceso en su caja?
pub fn boxed() -> bool { BOXED.load(Ordering::Relaxed) } static BOXED: AtomicBool = AtomicBool::new(false);
/// La tarjeta gráfica, todavía no.
pub fn card() -> Option<(crate::wire::Pipe, Option<Sheet>)> { None }
#[cfg(test)] #[test] fn hora_y_llave() {
    unsafe extern "C" { fn tzset(); } unsafe { std::env::set_var("TZ", "XXX-3"); tzset(); } assert_eq!(to_local([2024, 2, 4, 29, 22, 30, 5, 7]), [2024, 3, 5, 1, 1, 30, 5, 7]); let d = crate::tests::dir("llave"); let _ = std::fs::remove_dir_all(&d); let k = secret(&d).unwrap(); assert_eq!(secret(&d), Some(k)); use std::os::unix::fs::PermissionsExt; assert_eq!(std::fs::metadata(d.join("llave.bin")).unwrap().permissions().mode() & 0o777, 0o600);
    let c = lock(&k, "a", b"hola".to_vec()).unwrap(); assert_eq!(unlock(&k, "a", c.clone()).unwrap(), b"hola"); assert!(unlock(&k, "b", c.clone()).is_none()); for i in 0..c.len() { let mut x = c.clone(); x[i] ^= 1; assert!(unlock(&k, "a", x).is_none()); assert!(unlock(&k, "a", c[..i].to_vec()).is_none()); }
}
