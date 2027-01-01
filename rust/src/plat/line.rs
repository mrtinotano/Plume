//! Lo que se dicen la ventana y el lanzador, y la memoria que comparten: lo mismo en todos los sistemas.
#![allow(unsafe_code)]
use super::Sheet;
use std::fs::File;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender};

/// Cada orden son cuatro números: cuál, para qué proceso, cuántos bytes y con qué número. Se contesta a todas menos a la de quitar, por orden, con cuatro: cuál, con qué número, y por
/// dónde se escribe y se lee o cómo conoce cada uno la memoria. La última es el proceso de la tarjeta de una web: la respuesta son tres números que solo valen en ella (los dos tubos van juntos en el primero).
/// Las de los archivos (`shelf.rs`): uno nuevo en Descargas (detrás va su nombre, y el tercer número es lo que ocupa), ya está entero o no (se contesta con cómo se llama al final), y enseñarlo en su carpeta.
pub(super) const BORN: u64 = 1; pub(super) const SHEET: u64 = 2; pub(super) const KILL: u64 = 3; #[cfg(windows)] pub(super) const CARD: u64 = 4; pub(super) const STORE: u64 = 5; pub(super) const SHELVE: u64 = 6; pub(super) const SHOW: u64 = 7; /** preguntar a la persona por archivos: para qué web, y detrás qué se admite, de quién es y si son varios. Se contesta con los que ha elegido, ya abiertos en esa web y solo para leer */ pub(super) const PICK: u64 = 8; /** imprimir: para qué web, y detrás qué es y de quién. Se contesta con el tubo por el que mandar las hojas, ya abierto en esa web y solo para escribir, y cómo son */ pub(super) const PRINT: u64 = 9; /** la persona ha elegido impresora, o que no: también se lo dice el lanzador a sí mismo */ #[cfg(windows)] pub(super) const PAPER: u64 = u64::MAX - 1; /** la persona ha terminado; no viene de la ventana, se lo dice el lanzador a sí mismo */ pub(super) const CHOSE: u64 = u64::MAX; /** dejar eso en uno de nuestros archivos, o quitarlo: el segundo número es lo que ocupa el nombre y el cuarto, si es para quitarlo. Se contesta con si se ha podido */ pub(super) const KEEP: u64 = 11; /** apuntarse en Windows o quitarse (ver `deed.rs`). Se contesta con cómo está */ pub(super) const SETUP: u64 = 10; /** que la persona demuestre quién es (ver `proof.rs`). Se contesta con 1 si lo es */ pub(super) const PROVE: u64 = 12; /** leer un archivo de este equipo: detrás va cuál. Se contesta con él, ya abierto en la ventana, si se le puede prestar */ pub(super) const LEND: u64 = 13; /** ya ha contestado: se lo dice el lanzador a sí mismo */ pub(super) const SURE: u64 = u64::MAX - 2; /** y si deja guardar un programa */ #[cfg(windows)] pub(super) const LEAVE: u64 = u64::MAX - 3; /** la versión nueva (ver `renew::ask`): el segundo número, si la ventana ya quiere cerrarse para que se ponga */ pub(super) const RENEW: u64 = 14; pub(super) const TEXT: u64 = 4096; /** el archivo más grande que se guarda */ pub(super) const HEAVY: u64 = 64 << 20; pub(super) const MOST: usize = 250;
pub(super) fn nums(b: &[u8]) -> [u64; 4] { std::array::from_fn(|k| u64::from_le_bytes(b[k * 8..][..8].try_into().unwrap())) }
/// Escucha a la ventana en un hilo aparte y apunta lo que pide. Algo que no cuadre, y se deja de escuchar: el lanzador se cierra.
pub(super) fn listen(mut r: impl Read + Send + 'static, at: PathBuf, tx: Sender<([u64; 4], String)>) {
    let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(move || { let mut q = [0u8; 32]; while r.read_exact(&mut q).is_ok() { let q = nums(&q); let mut b = vec![]; if q[0] == KEEP { if q[1] > q[2] || q[2] > HEAVY { break; } b.resize(q[2] as usize, 0); if r.read_exact(&mut b).is_err() { break; } let (n, b) = b.split_at(q[1] as usize); let n = String::from_utf8_lossy(n); let ok = crate::kept::ours(&n) && crate::kept::put(&at.join(&*n), (q[3] == 0).then_some(b)); if tx.send(([KEEP, ok as u64, 0, 0], String::new())).is_err() { break; } continue; } if matches!(q[0], STORE | PICK | PRINT | LEND) { if q[2] > TEXT { break; } b.resize(q[2] as usize, 0); if r.read_exact(&mut b).is_err() { break; } } if tx.send((q, String::from_utf8_lossy(&b).into_owned())).is_err() { break; } } let _ = tx.send(([0; 4], String::new())); });
}
/// Un extremo de un tubo que todavía no existe: quien lo use espera a que nazca el proceso. Nunca es la ventana, son los hilos que hablan con él.
pub(super) struct Late(pub Receiver<File>, pub Option<File>);
impl Late { fn get(&mut self) -> std::io::Result<&mut File> { if self.1.is_none() { self.1 = self.0.recv().ok(); } self.1.as_mut().ok_or(std::io::ErrorKind::NotFound.into()) } }
impl Read for Late { fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> { self.get()?.read(b) } }
impl Write for Late { fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.get()?.write(b) } fn flush(&mut self) -> std::io::Result<()> { Ok(()) } }

impl Sheet {
    fn fits(&self, at: usize, n: usize) -> bool { at.checked_add(n).is_some_and(|e| e <= self.n) }
    pub fn put(&self, at: usize, px: &[u32]) { if self.fits(at, px.len()) { unsafe { std::ptr::copy_nonoverlapping(px.as_ptr(), self.p.add(at), px.len()); } } }
    #[allow(dead_code)] pub fn put_bytes(&self, at: usize, b: &[u8]) { if self.fits(at, b.len().div_ceil(4)) { unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), self.p.add(at) as *mut u8, b.len()); } } }
    pub fn get(&self, at: usize, px: &mut [u32]) { if self.fits(at, px.len()) { unsafe { std::ptr::copy_nonoverlapping(self.p.add(at), px.as_mut_ptr(), px.len()); } } }
}
pub fn print(s: &str) { let _ = std::io::stdout().write_all(s.as_bytes()); let _ = std::io::stdout().flush(); }
