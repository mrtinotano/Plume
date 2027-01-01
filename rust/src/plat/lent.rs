//! Los archivos de la persona, en todos los sistemas. La ventana no los ve: el lanzador crea el que se descarga (siempre uno nuevo, en Descargas) o abre los que
//! la persona elige, y le presta solo esos: para escribir en el primero, para leer los otros. No abre ni ejecuta ninguno.
use std::fs::File;
#[cfg(test)] use std::io::Write;
use std::path::{Path, PathBuf};

/// ¿Es una versión para probar? En la de verdad, no.
pub const LAB: bool = cfg!(test) || option_env!("NAV_LAB").is_some();
/// Ajustes de las pruebas; en el navegador de verdad no hay.
pub fn lab(k: &str) -> Option<std::ffi::OsString> { if LAB { std::env::var_os(k) } else { None } }
/// Lo más que puede haber descargándose a la vez.
const LIVE: usize = 32;
struct Item { id: u64, /** mientras no esté entero */ f: Option<File>, tmp: PathBuf, to: PathBuf }
#[derive(Default)] pub struct Shelf(Vec<Item>);
/// `nombre (2).pdf`, si el que toca ya está cogido.
fn nth(name: &str, k: u32) -> String { if k == 0 { return name.into(); } let (a, b) = match name.rfind('.') { Some(i) if i > 0 => name.split_at(i), _ => (name, "") }; format!("{a} ({k}){b}") }
fn part(to: &Path) -> PathBuf { let mut s = to.as_os_str().to_owned(); s.push(".parcial"); s.into() }
impl Shelf {
    /// Un archivo nuevo para ese nombre. Va con la marca de internet, donde la hay: el sistema avisa antes de abrir un programa que la lleve.
    pub fn make(&mut self, id: u64, name: &str) -> Option<(&File, String)> { self.make_in(&super::folder()?, id, name) }
    fn make_in(&mut self, dir: &Path, id: u64, name: &str) -> Option<(&File, String)> {
        if self.0.iter().filter(|i| i.f.is_some()).count() >= LIVE || self.0.iter().any(|i| i.id == id) { return None; } let _ = std::fs::create_dir_all(dir); let name = crate::save::tidy(name);
        for k in 0..1000 {
            let n = nth(&name, k); let to = dir.join(&n); let tmp = part(&to); if to.symlink_metadata().is_ok() { continue; }
            match File::create_new(&tmp) { Ok(f) => { super::stamp(&tmp, &f); self.0.push(Item { id, f: Some(f), tmp, to }); return Some((self.0.last()?.f.as_ref()?, n)); } Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {} Err(_) => return None }
        } None
    }
    /// Ya está entero: se le pone su nombre, sin pisar nada. O no, y se borra.
    pub fn keep(&mut self, id: u64, ok: bool) -> Option<String> {
        let k = self.0.iter().position(|i| i.id == id && i.f.is_some())?; if !ok { self.0.remove(k); return None; } let i = &mut self.0[k]; let name = i.to.file_name()?.to_string_lossy().into_owned(); let dir = i.to.parent()?.to_path_buf(); let mut left = 10;
        for k in 0..1000 { let n = nth(&name, k); let to = dir.join(&n); loop { if super::rename_new(&i.tmp, &to) { i.f = None; i.to = to; return Some(n); } if to.symlink_metadata().is_ok() { break; } left -= 1; if left == 0 { self.0.retain(|i| i.id != id); return None; } std::thread::sleep(std::time::Duration::from_millis(50)); } }   // el antivirus puede tenerlo cogido un momento
        None
    }
    /// Enseña uno que ya está entero en su carpeta. Abrirlo, si quiere, lo hace la persona allí.
    pub fn show(&self, id: u64) { let Some(i) = self.0.iter().find(|i| i.id == id && i.f.is_none()) else { return }; static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None); let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner()); if l.is_some_and(|t| t.elapsed().as_millis() < 700) { return; } *l = Some(std::time::Instant::now()); if !cfg!(test) { super::reveal(&i.to); } }
}
/// Lo que se quedó a medias no deja nada en Descargas.
impl Drop for Item { fn drop(&mut self) { if self.f.take().is_some() { let _ = std::fs::remove_file(&self.tmp); } } }

/// Abre los elegidos solo para leer: archivo, nombre, tamaño y fecha.
pub fn open(l: &str) -> Vec<(File, String, u64, u64)> {
    l.split('\0').filter(|p| !p.is_empty()).take(500).filter_map(|p| { let p = Path::new(p); let f = File::open(p).ok()?; let m = f.metadata().ok()?; if !m.is_file() { return None; } let date = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64); Some((f, p.file_name()?.to_string_lossy().into_owned(), m.len(), date)) }).collect()
}
/// Lo de este equipo que ve la ventana: lo que ha abierto la persona y, si es una página, lo que las páginas usan de su misma carpeta o de más adentro. Nada más, lo pida como lo pida.
pub struct Loan { file: PathBuf, page: bool }
impl Loan {
    pub fn new(a: &str) -> Option<Loan> { let file = Loan::real(a)?; let page = Loan::kind(&file, &["html", "htm", "xhtml", "svg"]); file.is_file().then_some(Loan { file, page }) }
    fn kind(f: &Path, l: &[&str]) -> bool { f.extension().is_some_and(|e| l.iter().any(|x| e.eq_ignore_ascii_case(x))) }
    /// Dónde está de verdad, sin atajos ni subidas, y solo si es de un disco.
    fn real(p: &str) -> Option<PathBuf> { let p = match p.strip_prefix("file:") { Some(u) => String::from_utf8(crate::net::unpct(u.split(['?', '#']).next()?.as_bytes())).ok()?, None => p.into() }; if cfg!(not(windows)) { return if p.starts_with('/') { std::fs::canonicalize(p).ok() } else { None }; } let p = p.trim_start_matches('/'); let b = p.as_bytes(); if b.len() < 4 || !b[0].is_ascii_alphabetic() || b[1] != b':' || p[2..].contains(':') { return None; } std::fs::canonicalize(p).ok() }
    pub fn open(&self, p: &str) -> Option<File> {
        let f = Loan::real(p)?; let by = self.page && self.file.parent().is_some_and(|d| f.starts_with(d)) && Loan::kind(&f, &["html", "htm", "xhtml", "svg", "css", "js", "mjs", "json", "wasm", "png", "jpg", "jpeg", "jfif", "gif", "webp", "avif", "bmp", "ico", "woff", "woff2", "ttf", "otf", "mp3", "ogg", "oga", "wav", "m4a", "mp4", "m4v", "webm", "vtt"]); if f != self.file && !by { return None; } File::open(f).ok()
    }
}

/// Un archivo descargado: siempre nuevo, en su carpeta, con la marca de internet, y sin dejar restos si se corta.
#[cfg(test)] #[test] fn estante() {
    let d = crate::tests::dir("estante"); let _ = std::fs::remove_dir_all(&d); let mut s = Shelf::default(); let ls = || { let mut l: Vec<String> = std::fs::read_dir(&d).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect(); l.sort(); l };
    let mut put = |s: &mut Shelf, id: u64, name: &str, t: &str| { let (f, n) = s.make_in(&d, id, name).unwrap(); let mut f = f; f.write_all(t.as_bytes()).unwrap(); n }; assert_eq!(put(&mut s, 1, "..\\..\\a.txt", "uno"), "a.txt"); assert_eq!(put(&mut s, 2, "a.txt", "dos"), "a (1).txt"); assert_eq!(ls(), ["a (1).txt.parcial", "a.txt.parcial"]); assert!(s.make_in(&d, 1, "b").is_none());
    std::fs::write(d.join("a.txt"), "mío").unwrap(); assert_eq!(s.keep(1, true).unwrap(), "a (1).txt"); assert_eq!(s.keep(2, true).unwrap(), "a (1) (1).txt"); assert!(s.keep(1, true).is_none() && s.keep(9, true).is_none()); assert_eq!(ls(), ["a (1) (1).txt", "a (1).txt", "a.txt"]); let r = |n: &str| std::fs::read_to_string(d.join(n)).unwrap(); assert_eq!((r("a.txt"), r("a (1).txt"), r("a (1) (1).txt")), ("mío".into(), "uno".into(), "dos".into())); if cfg!(windows) { assert!(r("a (1).txt:Zone.Identifier").contains("ZoneId=3")); }
    put(&mut s, 3, "c.bin", "x"); put(&mut s, 4, "d", "x"); s.keep(3, false); assert!(!ls().iter().any(|n| n.starts_with("c.bin"))); drop(s); assert_eq!(ls().len(), 3); assert_eq!((nth(".config", 1), nth("a.tar.gz", 2)), (".config (1)".into(), "a.tar (2).gz".into()));
}
/// Solo se presta lo abierto y lo que una página usa de su carpeta para dentro.
#[cfg(test)] #[test] fn prestado() {
    let d = crate::tests::dir("prestado"); let _ = std::fs::remove_dir_all(&d); for f in ["web/pag ina.html", "web/otra.html", "web/fotos/a.png", "web/clave.txt", "web/cuentas.xlsx", "web2/b.png", "fuera.png", "web/doc.pdf", "web/100% de C#.pdf"] { let f = d.join(f); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, "x").unwrap(); } let at = d.to_string_lossy().replace('\\', "/"); let p = |s: &str| format!("{at}/{s}");
    for a in [p("web/pag ina.html"), format!("file://{}{}", if cfg!(windows) { "/" } else { "" }, p("web/pag%20ina.html#x"))] { let l = Loan::new(&a).unwrap(); for (f, ok) in [("web/pag ina.html", true), ("WEB/Pag Ina.html", cfg!(any(windows, target_os = "macos"))), ("web/otra.html", true), ("web/fotos/a.png", true), ("web/fotos/../otra.html", true), ("web/clave.txt", false), ("web/cuentas.xlsx", false), ("web/doc.pdf", false), ("web2/b.png", false), ("web/../fuera.png", false), ("web/fotos/a.png:x", false), ("web", false), ("web/no.png", false)] { assert_eq!(l.open(&p(f)).is_some(), ok, "{f}"); } }
    let l = Loan::new(&p("web/doc.pdf")).unwrap(); assert!(l.open(&p("web/doc.pdf")).is_some() && l.open(&p("web/otra.html")).is_none() && Loan::new(&p("web")).is_none() && Loan::new("https://uno.example/").is_none() && Loan::new("\\\\equipo\\x.html").is_none()); for a in [p("web/100% de C#.pdf"), format!("file://{}{}", if cfg!(windows) { "/" } else { "" }, p("web/100%25 de C%23.pdf"))] { assert!(Loan::new(&a).unwrap().open(&format!("{}{}", if cfg!(windows) { "/" } else { "" }, p("web/100% de C#.pdf"))).is_some()); }
}
