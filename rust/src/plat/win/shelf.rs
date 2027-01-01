//! Los archivos de la persona. La ventana está encerrada y no los ve: el lanzador, que está fuera, crea el que se descarga (siempre uno nuevo, en Descargas) o
//! abre los que la persona elige, y le presta solo esos: para escribir en el primero, para leer los otros. No abre ni ejecuta ninguno.
use super::*; pub(super) use crate::plat::lent::{LAB, Shelf, lab, open};
use std::fs::File;
use std::io::Read;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};

#[link(name = "kernel32")] unsafe extern "system" { fn MoveFileExW(a: *const u16, b: *const u16, fl: u32) -> i32; }
#[link(name = "user32")] unsafe extern "system" { fn MessageBoxW(w: H, t: *const u16, c: *const u16, fl: u32) -> i32; }
/// La carpeta Descargas de la persona, esté donde esté.
pub fn folder() -> Option<PathBuf> { static D: OnceLock<Option<PathBuf>> = OnceLock::new(); D.get_or_init(|| lab("NAV_DESCARGAS").map(PathBuf::from).or_else(|| known(&(0x374D_E290, 0x123F, 0x4565, [0x91, 0x64, 0x39, 0xC4, 0x92, 0x5E, 0x46, 0x7B])))).clone() }
/// La marca de internet: Windows avisa antes de abrir un programa que la lleve.
pub fn stamp(tmp: &Path, _: &File) { let mut mark = tmp.as_os_str().to_owned(); mark.push(":Zone.Identifier"); let _ = std::fs::write(mark, "[ZoneTransfer]\r\nZoneId=3\r\n"); }
/// Le cambia el nombre, sin pisar nada.
pub fn rename_new(a: &Path, b: &Path) -> bool { unsafe { MoveFileExW(wide(&a.to_string_lossy()).as_ptr(), wide(&b.to_string_lossy()).as_ptr(), 0) != 0 } }
/// Lo enseña en su carpeta.
pub fn reveal(f: &Path) { let exe = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("explorer.exe"); let _ = std::process::Command::new(exe).raw_arg(format!("/select,\"{}\"", f.display())).spawn(); }
/// Una de las carpetas que Windows conoce por su número.
pub(super) fn known(id: &(u32, u16, u16, [u8; 8])) -> Option<PathBuf> {
    unsafe {
        let f = GetProcAddress(LoadLibraryExW(wide("shell32.dll").as_ptr(), null_mut(), 0x800), c"SHGetKnownFolderPath".as_ptr() as *const u8); let mut p: *mut u16 = null_mut();
        if !f.is_null() { let f: unsafe extern "system" fn(*const (u32, u16, u16, [u8; 8]), u32, H, *mut *mut u16) -> i32 = transmute(f); if f(id, 0, null_mut(), &mut p) >= 0 && !p.is_null() { let n = (0..).take_while(|&i| *p.add(i) != 0).count(); return Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)).into()); } } None }
}
/// Pregunta a la persona por archivos, en otro proceso que solo hace eso: el cuadro de Windows carga cosas de otros programas (miniaturas, nubes…) que aquí no tienen que quedarse.
#[derive(Default)] pub struct Asking(Option<std::process::Child>);
impl Asking {
    /// `text`: si son varios, qué se admite y qué web los pide, uno por línea. Lo elegido llega luego, detrás de `then`. Falso: ya hay uno abierto.
    pub fn ask(&mut self, owner: H, text: &str, tx: std::sync::mpsc::Sender<([u64; 4], String)>, then: [u64; 4]) -> bool {
        let mut l = text.splitn(3, '\n'); let mut arg = || l.next().unwrap_or("").chars().filter(|&c| !crate::save::sly(c)).collect::<String>(); let (many, what, who) = (arg(), arg(), arg()); let what = if what.chars().all(|c| c.is_ascii_alphanumeric() || "*.;".contains(c)) { what } else { String::new() };
        self.run(owner, &["--elegir", &(owner as usize).to_string(), &many, &what, &who], tx, then)
    }
    /// Arranca el navegador para eso, y manda lo que escriba por la salida.
    pub fn run(&mut self, owner: H, args: &[&str], tx: std::sync::mpsc::Sender<([u64; 4], String)>, then: [u64; 4]) -> bool {
        if owner.is_null() || self.0.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))) { return false; }
        let Ok(mut c) = std::env::current_exe().and_then(|e| std::process::Command::new(e).args(args).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).creation_flags(0x0800_0000).spawn()) else { return false };
        let o = c.stdout.take(); self.0 = Some(c); std::thread::Builder::new().stack_size(64 << 10).spawn(move || { let mut s = String::new(); if let Some(o) = o { let _ = o.take(1 << 20).read_to_string(&mut s); } let _ = tx.send((then, s)); }).is_ok()
    }
}
/// Si el navegador se cierra con el cuadro abierto, el cuadro se va con él.
impl Drop for Asking { fn drop(&mut self) { if let Some(c) = &mut self.0 { let _ = c.kill(); } } }
/// `--guardar`: antes de guardar un programa lo pregunta Windows, desde fuera de la caja: aunque alguien se hiciera con la ventana, no podría dejar ninguno en Descargas sin que se viera. Por defecto, no.
pub fn allow(args: &[String]) {
    if let Some(l) = lab("NAV_GUARDAR") { print!("{}", l.to_string_lossy()); return; } let own = args.get(2).and_then(|a| a.parse::<usize>().ok()).unwrap_or(0) as H; let name = args.get(3).map_or("", |s| s);   // las pruebas: sin cuadro
    let t = format!("{}\n\n{}\n\n{}", crate::say::say("¿Guardar este programa?"), name, crate::say::say("Al abrirlo podría cambiar cosas de tu equipo. Guárdalo solo si lo has pedido tú y te fías de quien lo da.")); unsafe { SetProcessDpiAwarenessContext(-4); if MessageBoxW(own, wide(&t).as_ptr(), wide("Plume").as_ptr(), 0x1_0134) == 6 { print!("1"); } }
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
