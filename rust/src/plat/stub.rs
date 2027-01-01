//! Sistema sin ventana y sin red. Sirve para compilar y probar el motor en cualquier
//! sistema; es también la lista exacta de lo que hay que escribir para llevarlo a uno nuevo.
use crate::app::App;
use crate::net::{Ask, Response};
use std::path::Path;
use std::sync::{Arc, Mutex, atomic::{AtomicU32, Ordering::Relaxed}};

pub const FONTS: [&[&str]; 6] = [&["Liberation Serif", "DejaVu Serif", "Noto Serif", "Times New Roman", "Times"], &["Liberation Sans", "DejaVu Sans", "Noto Sans", "Roboto", "Arial", "Helvetica"], &["Liberation Mono", "DejaVu Sans Mono", "Noto Sans Mono", "Menlo", "Courier New"], &["Cantarell", "Ubuntu", "Noto Sans", "Roboto", "Liberation Sans", "DejaVu Sans"], &["Comic Neue"], &["Impact"]];
pub const ICONS: &[u8] = b"icons"; pub const EMOJI: &str = "Noto Color Emoji"; pub const LCD: bool = false;
// límite: los emojis de Noto son fotos (tabla CBDT), no contornos, y aún no se leen: salen los de DejaVu, sin color
pub const SPARE: &[(u32, u32, &str)] = &[(0, u32::MAX, "DejaVu Sans"), (0, u32::MAX, "Noto Sans"), (0, u32::MAX, "Noto Sans Symbols"), (0, u32::MAX, "Arial Unicode MS")];
pub fn font_dirs() -> Vec<std::path::PathBuf> { ["/usr/share/fonts", "/usr/local/share/fonts", "/System/Library/Fonts", "/Library/Fonts", "/system/fonts"].map(Into::into).into() }
// límite: lo lee entero; con ventana en estos sistemas, `mmap`
pub fn map(p: &Path) -> Option<&'static [u8]> { Some(Vec::leak(std::fs::read(p).ok()?)) }

/// Memoria que comparten la web y la ventana. Aquí todavía no hay procesos aparte: solo la usan las pruebas, con los dos lados en el mismo.
pub struct Sheet(Arc<[AtomicU32]>);
static SHEETS: Mutex<Vec<Arc<[AtomicU32]>>> = Mutex::new(vec![]);
impl Sheet {
    pub fn pair(n: usize) -> (u64, u64) { let mut l = SHEETS.lock().unwrap(); l.push((0..n).map(|_| AtomicU32::new(0)).collect()); (l.len() as u64, l.len() as u64) }
    pub fn open(code: u64, _: usize, _: bool) -> Option<Sheet> { Some(Sheet(SHEETS.lock().ok()?.get((code as usize).checked_sub(1)?)?.clone())) }
    pub fn put(&self, at: usize, px: &[u32]) { for (a, p) in self.0.iter().skip(at).zip(px) { a.store(*p, Relaxed); } }
    pub fn get(&self, at: usize, px: &mut [u32]) { for (a, p) in self.0.iter().skip(at).zip(px) { *p = a.load(Relaxed); } }
}
#[derive(Default)] pub struct Cord; impl Cord { pub fn cut(&self) {} }
pub fn http(a: &Ask, r: &mut Response) { if cfg!(test) && a.u.host.ends_with(".example") { std::thread::sleep(std::time::Duration::from_secs(10)); } r.error = "Este sistema todavía no tiene conexión.".into(); }
pub fn decode(_: u32, _: &[u8]) -> Option<String> { None }
/// Sin altavoz todavía: el sonido se da por oído a su hora.
pub struct Speaker; impl Speaker { pub fn open(_: u32) -> Option<Speaker> { None } pub fn room(&self) -> bool { false } pub fn put(&mut self, _: &[[i16; 2]]) {} pub fn played(&self) -> u64 { 0 } }
/// La tarjeta gráfica, todavía no.
pub fn card() -> Option<(crate::wire::Pipe, Option<Sheet>)> { None }
pub fn trim() {}
pub fn to_local(u: [u16; 8]) -> [u16; 8] { u }
pub fn wake() {}
pub fn given(_: u64) -> Option<std::fs::File> { None }
pub fn private_bytes() -> usize { std::fs::read_to_string("/proc/self/statm").ok().and_then(|s| s.split(' ').nth(5)?.parse::<usize>().ok()).map_or(0, |p| p * 4096) }
pub fn boxed() -> bool { false } pub fn caged() -> bool { false }
pub fn night() -> bool { false }
pub fn random(b: &mut [u8]) { std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, b)).expect("sin azar"); }
// límite: sin llave no se guarda nada en el disco; hará falta un AES propio o el del sistema cuando haya ventana aquí
pub fn lock(_: &[u8; 32], _: &str, _: Vec<u8>) -> Option<Vec<u8>> { None }
pub fn unlock(_: &[u8; 32], _: &str, _: Vec<u8>) -> Option<Vec<u8>> { None }
pub fn print(s: &str) { print!("{s}"); }
pub fn main() {
    let args: Vec<String> = std::env::args().collect(); let exe = std::env::current_exe().unwrap_or_default();
    if args.len() < 4 || args[1] != "--shot" { eprintln!("En este sistema solo funciona: navegador --shot <url> <salida.bmp>"); std::process::exit(1); }
    std::process::exit(App::new(exe.parent().unwrap_or(Path::new(".")), true).shot(&args[2], &args[3], 0.));
}
