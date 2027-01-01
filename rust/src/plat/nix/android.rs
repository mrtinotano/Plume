//! Android: dónde están las cosas, el sonido y el paso a Java, que es donde este sistema tiene la ventana, el teclado y las conexiones cifradas (`android/`).
use super::host; use super::http::Line; use super::nest::{self, Kind}; pub use super::host::{reveal, choose, prove, view};
use crate::plat::lent;
use std::ffi::{c_char, c_int, c_long, c_void};
use std::io::{ErrorKind, Result};
use std::net::{IpAddr, SocketAddr};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicPtr, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

pub const FONTS: [&[&str]; 6] = [&["Noto Serif"], &["Roboto", "Roboto Flex"], &["Droid Sans Mono", "Cutive Mono"], &["Roboto", "Google Sans"], &["Coming Soon", "Roboto"], &["Roboto Condensed", "Roboto"]];
pub const EMOJI: &str = "Noto Color Emoji";
pub const SPARE: &[(u32, u32, &str)] = &[(0, u32::MAX, "Roboto"), (0x3000, 0xFFEF, "Noto Sans CJK JP"), (0x590, 0x5FF, "Noto Sans Hebrew"), (0x600, 0x6FF, "Noto Naskh Arabic"), (0x900, 0x97F, "Noto Sans Devanagari"), (0xE00, 0xE7F, "Noto Sans Thai"), (0, u32::MAX, "Noto Sans Symbols"), (0, u32::MAX, "Noto Sans Symbols2"), (0, u32::MAX, "Noto Sans Symbols Subsetted"), (0, u32::MAX, "Noto Serif")];
pub fn font_dirs() -> Vec<PathBuf> { ["/system/fonts", "/product/fonts"].map(PathBuf::from).into() }
/// La red y el sonido van en el proceso de la ventana: aquí los dos son del sistema, y Android ya la encierra entera.
pub const INSIDE: bool = true;
/** cada web, en un proceso suyo */ pub const ALONE: bool = false;
unsafe extern "C" { fn syscall(n: c_long, ...) -> c_long; fn fcntl(f: c_int, c: c_int, ...) -> c_int; fn prctl(what: c_int, ...) -> c_int; fn mallopt(k: c_int, v: c_int) -> c_int; }
/// Memoria para repartir entre procesos. Nadie la puede encoger después: si no, quien la mirara se caería.
pub(super) fn shared(n: usize) -> Option<std::fs::File> { let nr: c_long = if cfg!(target_arch = "x86_64") { 319 } else { 279 }; unsafe { let f = syscall(nr, c"plume".as_ptr(), 3 as c_long) as c_int; if f < 0 { return None; } let f: std::fs::File = OwnedFd::from_raw_fd(f).into(); (f.set_len(n as u64).is_ok() && fcntl(f.as_raw_fd(), 1033, 7 as c_int) == 0).then_some(f) } }
pub fn trim() { unsafe { mallopt(-101, 0); } }
pub fn private_bytes() -> usize { std::fs::read_to_string("/proc/self/statm").ok().and_then(|s| { let v: Vec<usize> = s.split(' ').filter_map(|n| n.trim().parse().ok()).collect(); Some((v.get(1)? - v.get(2)?) * 4096) }).unwrap_or(0) }
pub(super) fn tls_ready() {} pub(super) fn sound_ready() {}
pub(super) fn tied() { unsafe { prctl(1, 9 as c_long, 0 as c_long, 0 as c_long, 0 as c_long); } }
/// Dónde ha dejado Android los programas de la aplicación.
static LIBS: OnceLock<PathBuf> = OnceLock::new();
pub(super) fn exe() -> Option<PathBuf> { Some(LIBS.get()?.join("libnido.so")) }
pub(super) fn cage(k: Kind) -> bool { super::cage::cage(k, &[], &[]) }
pub fn folder() -> Option<PathBuf> { Some(lent::lab("NAV_DESCARGAS").map_or_else(|| "/storage/emulated/0/Download".into(), PathBuf::from)) }
pub fn stamp(_: &Path, _: &std::fs::File) {}
/// Lo que pide la persona en los ajustes; aquí, ser el navegador de siempre y abrir una ventana privada.
pub(super) fn setup(what: u64) -> &'static str { if what < 6 { ask(host::ask::SETUP, what as i32, ""); } if jni().is_some_and(|j| j.int(|c| c.main, &[]) == 1) { "1" } else { "0" } }

// ---------- Java ----------
type Env = *mut *const [*const c_void; 232]; type Obj = *mut c_void;
/// Las funciones de Java que se usan, buscadas al arrancar.
#[derive(Clone, Copy)] struct Calls { class: Obj, ask: Obj, open: Obj, read: Obj, write: Obj, cut: Obj, main: Obj } unsafe impl Send for Calls {} unsafe impl Sync for Calls {}
static VM: AtomicPtr<*const [*const c_void; 8]> = AtomicPtr::new(std::ptr::null_mut()); static CALLS: OnceLock<Calls> = OnceLock::new();
/// Un hilo nuestro, presentado a Java mientras dure.
struct Guest(Env); impl Drop for Guest { fn drop(&mut self) { let vm = VM.load(Relaxed); unsafe { let f: extern "C" fn(*mut c_void) -> c_int = std::mem::transmute((**vm)[5]); f(vm as _); } } }
struct Jni(Env, Calls);
fn jni() -> Option<Jni> {
    thread_local! { static ME: Option<Guest> = { let vm = VM.load(Relaxed); let mut e: Env = std::ptr::null_mut(); if vm.is_null() { None } else { unsafe { let f: extern "C" fn(*mut c_void, *mut Env, *mut c_void) -> c_int = std::mem::transmute((**vm)[7]); (f(vm as _, &mut e, std::ptr::null_mut()) == 0 && !e.is_null()).then_some(Guest(e)) } } }; }
    ME.try_with(|g| g.as_ref().map(|g| g.0)).ok().flatten().zip(CALLS.get().copied()).map(|(e, c)| Jni(e, c))
}
impl Jni {
    fn f(&self, n: usize) -> *const c_void { unsafe { (**self.0)[n] } }
    /// Una función que da un número. Si Java se queja, -9.
    fn int(&self, which: impl Fn(&Calls) -> Obj, args: &[u64]) -> i32 { unsafe { let f: extern "C" fn(Env, Obj, Obj, *const u64) -> i32 = std::mem::transmute(self.f(131)); let n = f(self.0, self.1.class, which(&self.1), args.as_ptr()); let bad: extern "C" fn(Env) -> u8 = std::mem::transmute(self.f(228)); if bad(self.0) != 0 { let calm: extern "C" fn(Env) = std::mem::transmute(self.f(17)); calm(self.0); return -9; } n } }
    fn bytes(&self, n: usize) -> Obj { unsafe { let f: extern "C" fn(Env, i32) -> Obj = std::mem::transmute(self.f(176)); let o = f(self.0, n as i32); if o.is_null() { let calm: extern "C" fn(Env) = std::mem::transmute(self.f(17)); calm(self.0); } o } }
    fn fill(&self, o: Obj, b: &[u8]) { unsafe { let f: extern "C" fn(Env, Obj, i32, i32, *const u8) = std::mem::transmute(self.f(208)); f(self.0, o, 0, b.len() as i32, b.as_ptr()); } }
    fn give(&self, b: &[u8]) -> Obj { let o = self.bytes(b.len()); if !o.is_null() { self.fill(o, b); } o }
    fn take(&self, o: Obj, b: &mut [u8]) { unsafe { let f: extern "C" fn(Env, Obj, i32, i32, *mut u8) = std::mem::transmute(self.f(200)); f(self.0, o, 0, b.len() as i32, b.as_mut_ptr()); } }
    fn drop(&self, o: Obj) { unsafe { let f: extern "C" fn(Env, Obj) = std::mem::transmute(self.f(23)); f(self.0, o); } }
}
/// Le pide algo a Java, sin esperar a que lo haga.
pub(super) fn ask(what: i32, n: i32, text: &str) { if let Some(j) = jni() { let t = j.give(text.as_bytes()); if !t.is_null() { j.int(|c| c.ask, &[what as u64, n as u32 as u64, t as u64]); j.drop(t); } } }
unsafe fn given(e: Env, o: Obj) -> Vec<u8> { if o.is_null() { return vec![]; } unsafe { let len: extern "C" fn(Env, Obj) -> i32 = std::mem::transmute((**e)[171]); let mut b = vec![0; len(e, o).max(0) as usize]; let f: extern "C" fn(Env, Obj, i32, i32, *mut u8) = std::mem::transmute((**e)[200]); f(e, o, 0, b.len() as i32, b.as_mut_ptr()); b } }
fn path(b: Vec<u8>) -> PathBuf { String::from_utf8_lossy(&b).into_owned().into() }
/// Java abre la ventana: dónde guardar, dónde están los programas, en qué idioma habla la persona y qué quiere ver. Una sola vez en cada proceso.
#[unsafe(no_mangle)] extern "system" fn Java_io_github_mrtinotano_plume_Nexo_empieza(e: Env, class: Obj, dir: Obj, libs: Obj, tongue: Obj, open: Obj, private: u8) {
    unsafe {
        let mut vm = std::ptr::null_mut(); let f: extern "C" fn(Env, *mut *mut *const [*const c_void; 8]) -> i32 = std::mem::transmute((**e)[219]); f(e, &mut vm); VM.store(vm, Relaxed); let keep: extern "C" fn(Env, Obj) -> Obj = std::mem::transmute((**e)[21]); let find: extern "C" fn(Env, Obj, *const c_char, *const c_char) -> Obj = std::mem::transmute((**e)[113]); let m = |n: &std::ffi::CStr, t: &std::ffi::CStr| find(e, class, n.as_ptr(), t.as_ptr());
        let _ = CALLS.set(Calls { class: keep(e, class), ask: m(c"haz", c"(II[B)I"), open: m(c"abre", c"([BI[BI)I"), read: m(c"lee", c"(I[BI)I"), write: m(c"escribe", c"(I[B)I"), cut: m(c"corta", c"(I)I"), main: m(c"predeterminado", c"()I") });
        if !lent::LAB { std::panic::set_hook(Box::new(|_| {})); } else { std::panic::set_hook(Box::new(|i| log(&i.to_string()))); }
        let (dir, open) = (path(given(e, dir)), String::from_utf8(given(e, open)).ok().filter(|u| !u.is_empty())); let _ = LIBS.set(path(given(e, libs))); let own = std::fs::read_to_string(dir.join("datos/ajustes.txt")).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("idioma=")).map(String::from)); crate::say::set(&own.unwrap_or_else(|| crate::say::of_name(&String::from_utf8_lossy(&given(e, tongue))).into())); std::env::set_var("NAV_IDIOMA", crate::say::code());
        if let Some(d) = dir.parent() { std::env::set_var("TMPDIR", d.join("cache")); } host::start(dir, true, private != 0, open);
    }
}
#[unsafe(no_mangle)] extern "system" fn Java_io_github_mrtinotano_plume_Nexo_avisa(e: Env, _: Obj, what: i32, a: i32, b: i32, c: i32, d: f32, text: Obj) { host::heard(what, a, b, c, d, &unsafe { given(e, text) }); }
fn log(s: &str) { #[link(name = "log")] unsafe extern "C" { fn __android_log_write(p: c_int, tag: *const c_char, s: *const c_char) -> c_int; } if let Ok(s) = std::ffi::CString::new(s.replace('\0', " ")) { unsafe { __android_log_write(5, c"plume".as_ptr(), s.as_ptr()); } } }
/// Lo que hace cada proceso que no es la ventana. Lo llama `nido.rs`, que es el programa que arranca el lanzador.
#[unsafe(no_mangle)] extern "C" fn plume_nido(n: c_int, v: *const *const c_char) -> c_int {
    let args: Vec<String> = (0..n as usize).map(|i| unsafe { std::ffi::CStr::from_ptr(*v.add(i)) }.to_string_lossy().into_owned()).collect(); if !lent::LAB { std::panic::set_hook(Box::new(|_| {})); } else { std::panic::set_hook(Box::new(|i| log(&i.to_string()))); } if let Ok(l) = std::env::var("NAV_IDIOMA") { crate::say::set(&l); } nest::role(&args); 0
}
pub fn main() {}

// ---------- el lienzo ----------
#[repr(C)] struct Buf { w: i32, h: i32, stride: i32, form: i32, bits: *mut u32, more: [u32; 6] }
#[link(name = "android")] unsafe extern "C" { fn ANativeWindow_fromSurface(e: Env, s: Obj) -> *mut c_void; fn ANativeWindow_release(w: *mut c_void); fn ANativeWindow_setBuffersGeometry(w: *mut c_void, x: i32, y: i32, f: i32) -> i32; fn ANativeWindow_lock(w: *mut c_void, b: *mut Buf, r: *mut [i32; 4]) -> i32; fn ANativeWindow_unlockAndPost(w: *mut c_void) -> i32; }
struct Pane(*mut c_void); unsafe impl Send for Pane {} impl Drop for Pane { fn drop(&mut self) { unsafe { ANativeWindow_release(self.0); } } }
static PANE: Mutex<Option<Pane>> = Mutex::new(None);
/// El sistema da un lienzo, cambia el que había o se lo lleva. Cuando vuelve, ya no se usa el anterior.
#[unsafe(no_mangle)] extern "system" fn Java_io_github_mrtinotano_plume_Nexo_lienzo(e: Env, _: Obj, s: Obj, w: i32, h: i32, dpi: f32) {
    let p = if s.is_null() { None } else { unsafe { let p = ANativeWindow_fromSurface(e, s); (!p.is_null()).then(|| { ANativeWindow_setBuffersGeometry(p, 0, 0, 2); Pane(p) }) } }; let on = p.is_some(); *PANE.lock().unwrap_or_else(|e| e.into_inner()) = p; if on { host::heard(1, w, h, 0, dpi, &[]); }
}
/// Enseña ese trozo de lo pintado, y lo que al lienzo le falte de otras veces.
pub(super) fn show(px: &[u32], w: i32, h: i32, mut r: [i32; 4]) {
    let g = PANE.lock().unwrap_or_else(|e| e.into_inner()); let Some(p) = &*g else { return }; let mut b = Buf { w: 0, h: 0, stride: 0, form: 0, bits: std::ptr::null_mut(), more: [0; 6] };
    unsafe { if ANativeWindow_lock(p.0, &mut b, &mut r) != 0 { return; } if !b.bits.is_null() { let (x0, x1) = (r[0].max(0), r[2].min(w).min(b.w)); for y in r[1].max(0)..r[3].min(h).min(b.h) { if x1 <= x0 { break; } let n = (x1 - x0) as usize; let to = std::slice::from_raw_parts_mut(b.bits.add((y * b.stride + x0) as usize), n); let from = &px[(y * w + x0) as usize..][..n]; for (t, f) in to.iter_mut().zip(from) { *t = 0xFF00_0000 | f & 0xFF00 | (f >> 16 & 0xFF) | (f & 0xFF) << 16; } } } ANativeWindow_unlockAndPost(p.0); }
}

// ---------- conexiones cifradas ----------
/// Una conexión que lleva Java, con el cifrado y los certificados de Android.
struct Sealed(i32);
impl Line for Sealed {
    fn read(&self, b: &mut [u8], wait: Duration) -> Result<usize> { let j = jni().ok_or(ErrorKind::Unsupported)?; let o = j.bytes(b.len().min(32 << 10)); if o.is_null() { return Err(ErrorKind::OutOfMemory.into()); } let n = j.int(|c| c.read, &[self.0 as u64, o as u64, wait.as_millis().clamp(1, 1 << 30) as u64]); if n > 0 { let n = (n as usize).min(b.len()); j.take(o, &mut b[..n]); } j.drop(o); match n { -1 => Ok(0), n if n >= 0 => Ok(n as usize), -2 => Err(ErrorKind::TimedOut.into()), _ => Err(ErrorKind::ConnectionAborted.into()) } }
    fn write(&self, b: &[u8]) -> Result<()> { let j = jni().ok_or(ErrorKind::Unsupported)?; for b in b.chunks(32 << 10) { let o = j.give(b); if o.is_null() { return Err(ErrorKind::OutOfMemory.into()); } let n = j.int(|c| c.write, &[self.0 as u64, o as u64]); j.drop(o); if n != 0 { return Err(ErrorKind::BrokenPipe.into()); } } Ok(()) }
    fn shut(&self) { if let Some(j) = jni() { j.int(|c| c.cut, &[self.0 as u64]); } }
}
impl Drop for Sealed { fn drop(&mut self) { self.shut(); } }
/// Se conecta a esa dirección, cifrado, y comprueba que al otro lado está quien dice ser. `PermissionDenied`: no lo está; `ConnectionAborted`: está, pero no se entienden.
pub(super) fn tls(at: SocketAddr, host: &str, wait: Duration) -> Result<Box<dyn Line>> {
    let j = jni().ok_or(ErrorKind::Unsupported)?; let ip = match at.ip() { IpAddr::V4(a) => a.octets().to_vec(), IpAddr::V6(a) => a.octets().to_vec() }; let (ip, h) = (j.give(&ip), j.give(host.as_bytes())); if ip.is_null() || h.is_null() { return Err(ErrorKind::OutOfMemory.into()); } let n = j.int(|c| c.open, &[ip as u64, at.port() as u64, h as u64, wait.as_millis() as u64]); j.drop(ip); j.drop(h);
    match n { n if n > 0 => Ok(Box::new(Sealed(n))), -2 => Err(ErrorKind::TimedOut.into()), -3 => Err(ErrorKind::PermissionDenied.into()), -4 => Err(ErrorKind::ConnectionAborted.into()), _ => Err(ErrorKind::ConnectionRefused.into()) }
}

// ---------- sonido ----------
type P = *mut c_void;
#[link(name = "aaudio")] unsafe extern "C" { fn AAudio_createStreamBuilder(b: *mut P) -> i32; fn AAudioStreamBuilder_setFormat(b: P, f: i32); fn AAudioStreamBuilder_setChannelCount(b: P, n: i32); fn AAudioStreamBuilder_setSampleRate(b: P, n: i32); fn AAudioStreamBuilder_openStream(b: P, s: *mut P) -> i32; fn AAudioStreamBuilder_delete(b: P) -> i32; fn AAudioStream_requestStart(s: P) -> i32; fn AAudioStream_write(s: P, b: *const c_void, n: i32, wait: i64) -> i32; fn AAudioStream_getFramesRead(s: P) -> i64; fn AAudioStream_close(s: P) -> i32; }
/// El altavoz de Android. Si cambia (unos auriculares que se quitan), se abre el nuevo y se sigue contando.
pub struct Speaker { s: P, rate: u32, put: u64, /** lo sonado en los anteriores */ past: u64, told: AtomicU64 } unsafe impl Send for Speaker {}
fn stream(rate: u32) -> Option<P> { unsafe { let (mut b, mut s) = (std::ptr::null_mut(), std::ptr::null_mut()); if AAudio_createStreamBuilder(&mut b) != 0 { return None; } AAudioStreamBuilder_setFormat(b, 1); AAudioStreamBuilder_setChannelCount(b, 2); AAudioStreamBuilder_setSampleRate(b, rate as i32); let ok = AAudioStreamBuilder_openStream(b, &mut s) == 0; AAudioStreamBuilder_delete(b); if !ok || s.is_null() { return None; } if AAudioStream_requestStart(s) != 0 { AAudioStream_close(s); return None; } Some(s) } }
impl Speaker {
    pub fn open(rate: u32) -> Option<Speaker> { Some(Speaker { s: stream(rate)?, rate, put: 0, past: 0, told: AtomicU64::new(0) }) }
    pub fn room(&self) -> bool { self.put.saturating_sub(self.played()) < self.rate as u64 / 10 }
    pub fn put(&mut self, b: &[[i16; 2]]) { let mut at = 0; for _ in 0..20 { if at >= b.len() { break; } let n = unsafe { AAudioStream_write(self.s, b[at..].as_ptr() as _, (b.len() - at) as i32, 20_000_000) }; if n >= 0 { at += n as usize; } else { self.past = self.put; if let Some(s) = stream(self.rate) { unsafe { AAudioStream_close(self.s); } self.s = s; } else { break; } } } self.put += b.len() as u64; }
    /// Muestras que han salido ya; nunca va hacia atrás.
    pub fn played(&self) -> u64 { let n = self.past + unsafe { AAudioStream_getFramesRead(self.s) }.max(0) as u64; self.told.fetch_max(n, Relaxed).max(n) }
}
impl Drop for Speaker { fn drop(&mut self) { unsafe { AAudioStream_close(self.s); } } }
