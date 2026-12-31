//! Los archivos de la persona. La ventana está encerrada y no los ve: el lanzador, que está fuera, crea el que se descarga (siempre uno nuevo, en Descargas) o
//! abre los que la persona elige, y le presta solo esos: para escribir en el primero, para leer los otros. No abre ni ejecuta ninguno.
use super::*;
use std::fs::File;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

#[link(name = "kernel32")] unsafe extern "system" { fn MoveFileExW(a: *const u16, b: *const u16, fl: u32) -> i32; }
/// Lo más que puede haber descargándose a la vez.
const LIVE: usize = 32;
struct Item { id: u64, /** mientras no esté entero */ f: Option<File>, tmp: PathBuf, to: PathBuf }
#[derive(Default)] pub struct Shelf(Vec<Item>);
/// Ajustes de las pruebas; en el navegador de verdad no hay.
pub(super) fn lab(k: &str) -> Option<std::ffi::OsString> { if cfg!(test) || option_env!("NAV_LAB").is_some() { std::env::var_os(k) } else { None } }
/// La carpeta Descargas de la persona, esté donde esté.
fn folder() -> Option<PathBuf> { static D: OnceLock<Option<PathBuf>> = OnceLock::new(); D.get_or_init(|| lab("NAV_DESCARGAS").map(PathBuf::from).or_else(|| known(&(0x374D_E290, 0x123F, 0x4565, [0x91, 0x64, 0x39, 0xC4, 0x92, 0x5E, 0x46, 0x7B])))).clone() }
/// Una de las carpetas que Windows conoce por su número.
pub(super) fn known(id: &(u32, u16, u16, [u8; 8])) -> Option<PathBuf> {
    unsafe {
        let f = GetProcAddress(LoadLibraryExW(wide("shell32.dll").as_ptr(), null_mut(), 0x800), c"SHGetKnownFolderPath".as_ptr() as *const u8); let mut p: *mut u16 = null_mut();
        if !f.is_null() { let f: unsafe extern "system" fn(*const (u32, u16, u16, [u8; 8]), u32, H, *mut *mut u16) -> i32 = transmute(f); if f(id, 0, null_mut(), &mut p) >= 0 && !p.is_null() { let n = (0..).take_while(|&i| *p.add(i) != 0).count(); return Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)).into()); } } None }
}
/// `nombre (2).pdf`, si el que toca ya está cogido.
fn nth(name: &str, k: u32) -> String { if k == 0 { return name.into(); } let (a, b) = match name.rfind('.') { Some(i) if i > 0 => name.split_at(i), _ => (name, "") }; format!("{a} ({k}){b}") }
fn part(to: &Path) -> PathBuf { let mut s = to.as_os_str().to_owned(); s.push(".parcial"); s.into() }
impl Shelf {
    /// Un archivo nuevo para ese nombre. Va con la marca de internet: Windows avisa antes de abrir un programa que la lleve.
    pub fn make(&mut self, id: u64, name: &str) -> Option<(&File, String)> { self.make_in(&folder()?, id, name) }
    fn make_in(&mut self, dir: &Path, id: u64, name: &str) -> Option<(&File, String)> {
        if self.0.iter().filter(|i| i.f.is_some()).count() >= LIVE || self.0.iter().any(|i| i.id == id) { return None; } let _ = std::fs::create_dir_all(dir); let name = crate::save::tidy(name);
        for k in 0..1000 {
            let n = nth(&name, k); let to = dir.join(&n); let tmp = part(&to); if to.symlink_metadata().is_ok() { continue; }
            match File::create_new(&tmp) { Ok(f) => { let mut mark = tmp.clone().into_os_string(); mark.push(":Zone.Identifier"); let _ = std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n"); self.0.push(Item { id, f: Some(f), tmp, to }); return Some((self.0.last()?.f.as_ref()?, n)); } Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {} Err(_) => return None }
        } None
    }
    /// Ya está entero: se le pone su nombre, sin pisar nada. O no, y se borra.
    pub fn keep(&mut self, id: u64, ok: bool) -> Option<String> {
        let k = self.0.iter().position(|i| i.id == id && i.f.is_some())?; if !ok { self.0.remove(k); return None; } let i = &mut self.0[k]; let name = i.to.file_name()?.to_string_lossy().into_owned(); let dir = i.to.parent()?.to_path_buf(); let mut left = 10;
        for k in 0..1000 { let n = nth(&name, k); let to = dir.join(&n); loop { if unsafe { MoveFileExW(wide(&i.tmp.to_string_lossy()).as_ptr(), wide(&to.to_string_lossy()).as_ptr(), 0) } != 0 { i.f = None; i.to = to; return Some(n); } if to.symlink_metadata().is_ok() { break; } left -= 1; if left == 0 { self.0.retain(|i| i.id != id); return None; } std::thread::sleep(std::time::Duration::from_millis(50)); } }   // el antivirus puede tenerlo cogido un momento
        None
    }
    /// Enseña uno que ya está entero en su carpeta. Abrirlo, si quiere, lo hace la persona allí.
    pub fn show(&self, id: u64) { let Some(i) = self.0.iter().find(|i| i.id == id && i.f.is_none()) else { return }; let exe = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("explorer.exe"); if !cfg!(test) { let _ = std::process::Command::new(exe).raw_arg(format!("/select,\"{}\"", i.to.display())).spawn(); } }
}
/// Pregunta a la persona por archivos, en otro proceso que solo hace eso: el cuadro de Windows carga cosas de otros programas (miniaturas, nubes…) que aquí no tienen que quedarse.
#[derive(Default)] pub struct Asking(Option<std::process::Child>);
impl Asking {
    /// `text`: si son varios, qué se admite y qué web los pide, uno por línea. Lo elegido llega luego, detrás de `then`. Falso: ya hay uno abierto.
    pub fn ask(&mut self, owner: H, text: &str, tx: std::sync::mpsc::Sender<([u64; 4], String)>, then: [u64; 4]) -> bool {
        if owner.is_null() || self.0.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) { return false; } let mut l = text.splitn(3, '\n'); let mut arg = || l.next().unwrap_or("").chars().filter(|&c| !crate::save::sly(c)).collect::<String>(); let (many, what, who) = (arg(), arg(), arg()); let what = if what.chars().all(|c| c.is_ascii_alphanumeric() || "*.;".contains(c)) { what } else { String::new() };
        let Ok(mut c) = std::env::current_exe().and_then(|e| std::process::Command::new(e).args(["--elegir", &(owner as usize).to_string(), &many, &what, &who]).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).creation_flags(0x0800_0000).spawn()) else { return false };
        let o = c.stdout.take(); self.0 = Some(c); std::thread::Builder::new().stack_size(64 << 10).spawn(move || { let mut s = String::new(); if let Some(o) = o { let _ = o.take(1 << 20).read_to_string(&mut s); } let _ = tx.send((then, s)); }).is_ok()
    }
}
/// Si el navegador se cierra con el cuadro abierto, el cuadro se va con él.
impl Drop for Asking { fn drop(&mut self) { if let Some(c) = &mut self.0 { let _ = c.kill(); } } }
/// Abre los elegidos solo para leer: archivo, nombre, tamaño y fecha.
pub fn open(l: &str) -> Vec<(File, String, u64, u64)> {
    l.split('\0').filter(|p| !p.is_empty()).take(500).filter_map(|p| { let p = Path::new(p); let f = File::open(p).ok()?; let m = f.metadata().ok()?; if !m.is_file() { return None; } let date = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64); Some((f, p.file_name()?.to_string_lossy().into_owned(), m.len(), date)) }).collect()
}
/// Lo que devuelve el cuadro: un archivo, o la carpeta y varios nombres; acaba en dos ceros.
fn listed(b: &[u16]) -> Vec<String> { let l: Vec<String> = b.split(|&c| c == 0).take_while(|s| !s.is_empty()).map(String::from_utf16_lossy).collect(); match &l[..] { [_] | [] => l, [d, r @ ..] => r.iter().map(|n| Path::new(d).join(n).to_string_lossy().into_owned()).collect() } }
/// `--elegir`: el cuadro de Windows para elegir archivos, delante de la ventana del navegador. Escribe los elegidos por la salida.
pub fn choose(args: &[String]) {
    #[repr(C)] struct Ofn { n: u32, own: H, inst: H, filter: *const u16, cust: H, n_cust: u32, idx: u32, file: *mut u16, n_file: u32, title: *mut u16, n_title: u32, dir: *const u16, cap: *const u16, fl: u32, off: u16, ext: u16, def: *const u16, data: isize, hook: H, tpl: *const u16, res: H, rsv: u32, fl2: u32 }
    let arg = |i: usize| args.get(i).map_or("", |s| s); let own = arg(2).parse::<usize>().unwrap_or(0) as H; if let Some(l) = lab("NAV_ELEGIR") { print!("{}", l.to_string_lossy().replace('|', "\0")); return; }   // las pruebas: sin cuadro
    unsafe {
        let get = |d: &str, n: &std::ffi::CStr| GetProcAddress(LoadLibraryExW(wide(d).as_ptr(), null_mut(), 0x800), n.as_ptr() as *const u8); let (com, ask) = (get("ole32.dll", c"CoInitializeEx"), get("comdlg32.dll", c"GetOpenFileNameW")); if com.is_null() || ask.is_null() { return; } SetProcessDpiAwarenessContext(-4);
        let (com, ask): (unsafe extern "system" fn(H, u32) -> i32, unsafe extern "system" fn(*mut Ofn) -> i32) = (transmute(com), transmute(ask)); com(null_mut(), 2);
        let say = |s| crate::say::say(s).into_owned(); let all = say("Todos los archivos") + "\0*.*\0"; let filter: Vec<u16> = if arg(4).is_empty() { all } else { format!("{}\0{}\0{all}", say("Los que valen"), arg(4)) }.encode_utf16().chain([0, 0]).collect(); let cap = wide(&if arg(5).is_empty() { say("Elegir archivos") } else { format!("{}: {}", say("Elegir archivos"), arg(5)) }); let mut buf = vec![0u16; 1 << 16];
        let mut o: Ofn = zeroed(); (o.n, o.own, o.filter, o.idx, o.file, o.n_file, o.cap, o.fl) = (size_of::<Ofn>() as u32, own, filter.as_ptr(), 1, buf.as_mut_ptr(), buf.len() as u32, cap.as_ptr(), 0x0208_180C | if arg(3) == "1" { 0x200 } else { 0 });   // que existan, sin cambiar de carpeta, sin «solo lectura» y sin apuntarlo en los recientes
        if ask(&mut o) != 0 { let mut out = std::io::stdout(); let _ = out.write_all(listed(&buf).join("\0").as_bytes()); let _ = out.flush(); }
    }
}
/// Lo que se quedó a medias no deja nada en Descargas.
impl Drop for Item { fn drop(&mut self) { if self.f.take().is_some() { let _ = std::fs::remove_file(&self.tmp); } } }

/// Un archivo descargado: siempre nuevo, en su carpeta, con la marca de internet, y sin dejar restos si se corta.
#[cfg(test)] #[test] fn estante() {
    let d = crate::tests::dir("estante"); let _ = std::fs::remove_dir_all(&d); let mut s = Shelf::default(); let ls = || { let mut l: Vec<String> = std::fs::read_dir(&d).unwrap().map(|f| f.unwrap().file_name().to_string_lossy().into_owned()).collect(); l.sort(); l };
    let mut put = |s: &mut Shelf, id: u64, name: &str, t: &str| { let (f, n) = s.make_in(&d, id, name).unwrap(); let mut f = f; f.write_all(t.as_bytes()).unwrap(); n }; assert_eq!(put(&mut s, 1, "..\\..\\a.txt", "uno"), "a.txt"); assert_eq!(put(&mut s, 2, "a.txt", "dos"), "a (1).txt"); assert_eq!(ls(), ["a (1).txt.parcial", "a.txt.parcial"]); assert!(s.make_in(&d, 1, "b").is_none());
    std::fs::write(d.join("a.txt"), "mío").unwrap(); assert_eq!(s.keep(1, true).unwrap(), "a (1).txt"); assert_eq!(s.keep(2, true).unwrap(), "a (1) (1).txt"); assert!(s.keep(1, true).is_none() && s.keep(9, true).is_none()); assert_eq!(ls(), ["a (1) (1).txt", "a (1).txt", "a.txt"]); let r = |n: &str| std::fs::read_to_string(d.join(n)).unwrap(); assert_eq!((r("a.txt"), r("a (1).txt"), r("a (1) (1).txt")), ("mío".into(), "uno".into(), "dos".into())); assert!(r("a (1).txt:Zone.Identifier").contains("ZoneId=3"));
    put(&mut s, 3, "c.bin", "x"); put(&mut s, 4, "d", "x"); s.keep(3, false); assert!(!ls().iter().any(|n| n.starts_with("c.bin"))); drop(s); assert_eq!(ls().len(), 3); assert_eq!((nth(".config", 1), nth("a.tar.gz", 2)), (".config (1)".into(), "a.tar (2).gz".into()));
}
