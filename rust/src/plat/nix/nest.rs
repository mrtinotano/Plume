//! Los procesos de las webs, el de la red y el que suena, en los sistemas que no son Windows. Los crea el lanzador, que no hace nada más que cumplir unas pocas
//! órdenes de la ventana. Cada uno nace con dos tubos para hablar con la ventana y uno con el lanzador; por ese llegan, ya abiertos, los archivos y la memoria que le tocan.
use super::*;
use crate::app::{App, Filed};
use crate::plat::lent::{LAB, Loan, Shelf, open};
use crate::wire::{Chosen, Pipe, Wire, join};
use std::collections::{HashMap, VecDeque};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsFd, RawFd};
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::AtomicU64;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};

/// Las mismas órdenes que en Windows (ver `win/nest.rs`), de cuatro números. Aquí lo abierto va pegado a la respuesta, y a una web le llega por su tubo con un número que solo vale en ella.
const BORN: u64 = 1; const SHEET: u64 = 2; const KILL: u64 = 3; const STORE: u64 = 5; const SHELVE: u64 = 6; const SHOW: u64 = 7; const PICK: u64 = 8; const PRINT: u64 = 9; const SETUP: u64 = 10; const KEEP: u64 = 11; /** que la persona demuestre quién es: se contesta con 1 si lo es */ const PROVE: u64 = 12; const LEND: u64 = 13; /** ya ha contestado */ const SURE: u64 = u64::MAX - 2; /** la persona ha elegido archivos; se lo dice el lanzador a sí mismo */ const CHOSE: u64 = u64::MAX;
const TEXT: u64 = 4096; /** el archivo más grande que se guarda */ const HEAVY: u64 = 64 << 20; const MOST: usize = 250;
/// El número del proceso de la red y el del que suena; los de las webs empiezan en 1 y caben en 32 bits.
const RED: u64 = 0; const VOZ: u64 = 1 << 32; /** el de la red que sí puede entrar en la de casa */ const CASA: u64 = 2 << 32;

// ---------- archivos abiertos, de un proceso a otro ----------
#[repr(C)] struct Iov { p: *mut c_void, n: usize }
#[cfg(target_vendor = "apple")] type Len = u32; #[cfg(target_vendor = "apple")] type Count = c_int; #[cfg(not(target_vendor = "apple"))] type Len = usize; #[cfg(not(target_vendor = "apple"))] type Count = usize;
#[repr(C)] struct Msg { name: *mut c_void, name_n: u32, iov: *mut Iov, iov_n: Count, ctl: *mut c_void, ctl_n: Len, flags: c_int }
unsafe extern "C" { fn sendmsg(s: c_int, m: *const Msg, f: c_int) -> isize; fn recvmsg(s: c_int, m: *mut Msg, f: c_int) -> isize; fn fcntl(f: c_int, c: c_int, ...) -> c_int; }
const SOL: i32 = if cfg!(target_vendor = "apple") { 0xFFFF } else { 1 }; const LEAD: usize = size_of::<Len>() + 8; /** caben en un envío */ const FEW: usize = 8;
fn put_fds(s: &UnixStream, b: &[u8], fds: &[RawFd]) -> bool {
    let mut ctl = [0u64; 8]; let n = LEAD + fds.len() * 4; if fds.len() > FEW || b.is_empty() { return false; } let c = ctl.as_mut_ptr() as *mut u8; let mut iov = Iov { p: b.as_ptr() as *mut c_void, n: b.len() };
    unsafe { (c as *mut Len).write(n as Len); (c.add(size_of::<Len>()) as *mut [i32; 2]).write([SOL, 1]); for (k, f) in fds.iter().enumerate() { (c.add(LEAD + k * 4) as *mut i32).write(*f); } let some = !fds.is_empty(); let m = Msg { name: std::ptr::null_mut(), name_n: 0, iov: &mut iov, iov_n: 1, ctl: if some { c as *mut c_void } else { std::ptr::null_mut() }, ctl_n: if some { n.next_multiple_of(8) as Len } else { 0 }, flags: 0 };
        let sent = loop { let r = sendmsg(s.as_raw_fd(), &m, 0); if r >= 0 || std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted { break r; } }; sent > 0 && { let mut w = s; w.write_all(&b[sent as usize..]).is_ok() } }
}
/// Lee justo eso, y apunta detrás de los que haya lo que venga abierto.
fn get_fds(s: &UnixStream, b: &mut [u8], got: &mut VecDeque<OwnedFd>) -> bool {
    let mut at = 0; while at < b.len() {
        let mut ctl = [0u64; 8]; let mut iov = Iov { p: b[at..].as_mut_ptr() as *mut c_void, n: b.len() - at }; let mut m = Msg { name: std::ptr::null_mut(), name_n: 0, iov: &mut iov, iov_n: 1, ctl: ctl.as_mut_ptr() as *mut c_void, ctl_n: 64, flags: 0 };
        let n = unsafe { recvmsg(s.as_raw_fd(), &mut m, if cfg!(target_vendor = "apple") { 0 } else { 0x4000_0000 }) }; if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted { continue; } if n <= 0 { return false; } at += n as usize;
        if m.ctl_n as usize >= LEAD { unsafe { let c = ctl.as_ptr() as *const u8; let n = (c as *const Len).read() as usize; if (c.add(size_of::<Len>()) as *const [i32; 2]).read() == [SOL, 1] { for k in 0..(n.min(64) - LEAD) / 4 { let f = OwnedFd::from_raw_fd((c.add(LEAD + k * 4) as *const i32).read()); if cfg!(target_vendor = "apple") { fcntl(f.as_raw_fd(), 2, 1 as c_int); } got.push_back(f); } } } }
    } true
}
fn nums(b: &[u8]) -> [u64; 4] { std::array::from_fn(|k| u64::from_le_bytes(b[k * 8..][..8].try_into().unwrap())) }
fn raw(f: File) -> u64 { use std::os::fd::IntoRawFd; f.into_raw_fd() as u64 }

// ---------- el lanzador ----------
struct Web { id: u64, /** en iOS no hay más que un proceso, y cada web es un hilo */ c: Option<Child>, desk: Option<UnixStream> }
impl Drop for Web { fn drop(&mut self) { if let Some(c) = &mut self.c { let _ = c.kill(); let _ = c.wait(); } } }
impl Web {
    /// Le pasa algo abierto, y con qué número lo va a conocer. 0: no se ha podido.
    fn pass(&self, f: &impl AsFd) -> u64 { static LAST: AtomicU64 = AtomicU64::new(1 << 32); let Some(d) = &self.desk else { return f.as_fd().try_clone_to_owned().map_or(0, |f| raw(f.into())) }; let n = LAST.fetch_add(1, Ordering::Relaxed); if put_fds(d, &n.to_le_bytes(), &[f.as_fd().as_raw_fd()]) { n } else { 0 } }
}
/// Lo que heredan de las variables de entorno: el idioma, la hora y, el que suena, por dónde se llega al sonido. Las demás pueden llevar claves de otros programas.
fn environ(voice: bool) -> Vec<(String, String)> { std::env::vars().filter(|(k, _)| k.starts_with("NAV_") && k != PIPE || ["TZ", "LANG", "ANDROID_ROOT", "ANDROID_DATA", "ANDROID_TZDATA_ROOT", "SSL_CERT_FILE"].contains(&&k[..]) || voice && ["HOME", "XDG_RUNTIME_DIR", "PULSE_SERVER", "PULSE_COOKIE", "ALSA_CONFIG_PATH"].contains(&&k[..])).collect() }
pub const PIPE: &str = "NAV_TUBO";
unsafe extern "C" { fn setrlimit(what: c_int, l: *const [u64; 2]) -> c_int; }
/// Lo que se hace ya dentro del proceso nuevo, antes de que sea él: que herede esos tubos y nada más, que muera con el lanzador, y que no pueda con toda la memoria.
pub fn hatch(c: &mut Command, keep: Vec<RawFd>, mem: u64) { unsafe { c.pre_exec(move || { for &f in &keep { fcntl(f, 2, 0 as c_int); } setrlimit(4, &[0, 0]); if mem > 0 { setrlimit(2, &[mem, mem]); } super::tied(); Ok(()) }); } }
fn born(id: u64) -> Option<(Web, [OwnedFd; 2])> {
    if super::ALONE { let ((r1, w1), (r2, w2)) = (std::io::pipe().ok()?, std::io::pipe().ok()?); std::thread::Builder::new().stack_size(16 << 20).spawn(move || { let _ = std::panic::catch_unwind(|| { join((Box::new(r1), Box::new(w2))); App::new(Path::new(""), false).live(); }); }).ok()?; return Some((Web { id, c: None, desk: None }, [w1.into(), r2.into()])); }
    let job = match id { RED | CASA => "--red", VOZ => "--voz", _ => "--web" }; let ((r1, w1), (r2, w2), (a, b)) = (std::io::pipe().ok()?, std::io::pipe().ok()?, UnixStream::pair().ok()?); let keep = vec![r1.as_raw_fd(), w2.as_raw_fd(), b.as_raw_fd()];
    let mut c = Command::new(super::exe()?); c.arg(job).args(keep.iter().map(|f| f.to_string())).arg(if id == RED { "1" } else { "0" }).env_clear().envs(environ(id == VOZ)).stdin(Stdio::null()).stdout(Stdio::null()).stderr(if LAB { Stdio::inherit() } else { Stdio::null() }); hatch(&mut c, keep, if id == VOZ { 512 << 20 } else { 3 << 30 }); let c = c.spawn().ok()?;
    if let Ok(mut d) = a.try_clone() && ![RED, CASA, VOZ].contains(&id) { let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(move || serve_letters(&mut d)); } Some((Web { id, c: Some(c), desk: Some(a) }, [w1.into(), r2.into()]))
}
/// Las letras que pide una web, que no puede abrir ningún archivo: solo las del sistema. Acaba cuando acaba ella.
fn serve_letters(d: &mut UnixStream) {
    let dirs = super::font_dirs(); let mut n = [0; 2]; while d.read_exact(&mut n).is_ok() {
        let mut p = vec![0; u16::from_le_bytes(n) as usize]; if d.read_exact(&mut p).is_err() { return; } let p = PathBuf::from(String::from_utf8_lossy(&p).into_owned());
        let ok = p.extension().is_some_and(|e| ["ttf", "ttc", "otf"].iter().any(|x| e.eq_ignore_ascii_case(x))) && dirs.iter().any(|d| p.starts_with(d)) && !p.components().any(|c| c == std::path::Component::ParentDir); let f = Some(p).filter(|_| ok).and_then(|p| File::open(p).ok()).filter(|f| f.metadata().is_ok_and(|m| m.is_file())); if !put_fds(d, &[0; 8], f.as_ref().map(|f| f.as_raw_fd()).as_slice()) { return; }
    }
}
/// Se queda a las órdenes de la ventana hasta que se cierre. `loan`: lo que ha abierto la persona.
pub fn attend(dir: &Path, line: UnixStream, loan: Option<Loan>) {
    let key = secret(dir); let mut w = &line; let _ = w.write_all(&[&[key.is_some() as u8][..], &key.unwrap_or_default()].concat()); let (mut webs, mut shelf, mut todo): (Vec<Web>, Shelf, VecDeque<([u64; 4], String)>) = Default::default(); let asking = Arc::new(AtomicBool::new(false)); let (tx, rx) = channel::<([u64; 4], String)>(); let (more, at) = (tx.clone(), dir.to_path_buf()); let Ok(mut r) = line.try_clone() else { return };
    let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(move || { let mut q = [0u8; 32]; while r.read_exact(&mut q).is_ok() { let q = nums(&q); let mut b = vec![]; if q[0] == KEEP { if q[1] > q[2] || q[2] > HEAVY { break; } b.resize(q[2] as usize, 0); if r.read_exact(&mut b).is_err() { break; } let (n, b) = b.split_at(q[1] as usize); let n = String::from_utf8_lossy(n); let ok = crate::kept::ours(&n) && crate::kept::put(&at.join(&*n), (q[3] == 0).then_some(b)); if tx.send(([KEEP, ok as u64, 0, 0], String::new())).is_err() { break; } continue; } if matches!(q[0], STORE | PICK | PRINT | LEND) { if q[2] > TEXT { break; } b.resize(q[2] as usize, 0); if r.read_exact(&mut b).is_err() { break; } } if tx.send((q, String::from_utf8_lossy(&b).into_owned())).is_err() { break; } } let _ = tx.send(([0; 4], String::new())); });
    while let Some(([what, id, n, no], text)) = todo.pop_front().or_else(|| rx.recv().ok()) {
        todo.extend(rx.try_iter()); let say = |l: [u64; 4], t: &[u8], fds: &[RawFd]| put_fds(&line, &[&l.map(u64::to_le_bytes).concat()[..], t].concat(), fds); let gone = |id: u64| todo.iter().any(|t| t.0[0] == KILL && t.0[1] == id);
        let ok = match what {
            0 => break, KEEP => say([KEEP, id, 0, 0], &[], &[]), LEND => { let f = loan.as_ref().and_then(|l| l.open(&text)); say([LEND, f.is_some() as u64, 0, 0], &[], f.as_ref().map(|f| f.as_raw_fd()).as_slice()) }
            BORN => { let b = if gone(id) || webs.len() >= MOST { None } else { born(id) }; match b { Some((k, f)) => { webs.push(k); say([BORN, no, 1, 1], &[], &[f[0].as_raw_fd(), f[1].as_raw_fd()]) } None => say([BORN, no, 0, 0], &[], &[]) } }
            SHEET => { let m = webs.iter().find(|w| w.id == id).filter(|_| n <= 1 << 28).and_then(|w| { let m = super::shared(n as usize)?; let c = w.pass(&m); (c != 0).then_some((m, c)) }); match m { Some((m, c)) => say([SHEET, no, 1, c], &[], &[m.as_raw_fd()]), None => say([SHEET, no, 0, 0], &[], &[]) } }
            KILL => { if let Some(k) = webs.iter().position(|w| w.id == id) { let w = webs.swap_remove(k); let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(move || drop(w)); } true }
            STORE => match shelf.make(id, &text) { Some((f, t)) => say([STORE, id, 1, t.len() as u64], t.as_bytes(), &[f.as_raw_fd()]), None => say([STORE, id, 0, 0], &[], &[]) }, SHELVE => { let t = shelf.keep(id, n == 1).unwrap_or_default(); n != 1 || say([SHELVE, id, 0, t.len() as u64], t.as_bytes(), &[]) } SHOW => { shelf.show(id); true }
            SETUP => { let t = super::setup(id); say([SETUP, 0, 0, t.len() as u64], t.as_bytes(), &[]) }
            PROVE => { let (more, busy) = (more.clone(), asking.clone()); let free = !asking.swap(true, Ordering::SeqCst); let ok = free && super::prove(Box::new(move |y| { busy.store(false, Ordering::SeqCst); let _ = more.send(([SURE, y as u64, 0, 0], String::new())); })); if free && !ok { asking.store(false, Ordering::SeqCst); } ok || say([PROVE, 0, 0, 0], &[], &[]) } SURE => say([PROVE, id, 0, 0], &[], &[]),
            PICK => { let mut l = text.splitn(3, '\n'); let mut arg = || l.next().unwrap_or("").chars().filter(|&c| !crate::save::sly(c)).collect::<String>(); let (many, kinds, who) = (arg() == "1", arg(), arg()); let (more, busy) = (more.clone(), asking.clone()); let free = !asking.swap(true, Ordering::SeqCst); let ok = free && super::choose(many, &kinds, &who, Box::new(move |s| { busy.store(false, Ordering::SeqCst); let _ = more.send(([CHOSE, id, no, 0], s)); })); if free && !ok { asking.store(false, Ordering::SeqCst); } ok || say([PICK, id, 0, 0], &[], &[]) }
            CHOSE => { let to = webs.iter().find(|w| w.id == n); let l = if n == 0 || to.is_some() { open(&text) } else { vec![] }; let own: Vec<RawFd> = if n == 0 { l.iter().take(FEW).map(|f| f.0.as_raw_fd()).collect() } else { vec![] }; let l: Vec<Chosen> = l.iter().enumerate().filter_map(|(k, (f, name, len, date))| { let h = match to { Some(w) => w.pass(f), None => (k < FEW) as u64 }; (h != 0).then(|| (h, name.clone(), *len, *date)) }).collect(); let mut o = vec![]; l.put(&mut o); say([PICK, id, own.len() as u64, o.len() as u64], &o, &own) }   // la web los lee; ni su nombre completo ni nada más
            PRINT => { let w = webs.iter().find(|w| w.id == no); let j = if no == 0 || w.is_some() { super::press::start(text.split('\n').next().unwrap_or("")) } else { None }; match j { Some((p, l)) => { let h = w.map_or(1, |w| w.pass(&p)); let mut o = vec![]; l.put(&mut o); let own: &[RawFd] = if w.is_none() { &[p.as_raw_fd()] } else { &[] }; say([PRINT, id, h, o.len() as u64], &o, own) } None => say([PRINT, id, 0, 0], &[], &[]) } }
            _ => true };
        if !ok { break; }
    }
}

// ---------- la ventana ----------
/// Un extremo de un tubo que todavía no existe: quien lo use espera a que nazca el proceso. Nunca es la ventana, son los hilos que hablan con él.
struct Late(Receiver<File>, Option<File>);
impl Late { fn get(&mut self) -> std::io::Result<&mut File> { if self.1.is_none() { self.1 = self.0.recv().ok(); } self.1.as_mut().ok_or(std::io::ErrorKind::NotFound.into()) } }
impl Read for Late { fn read(&mut self, b: &mut [u8]) -> std::io::Result<usize> { self.get()?.read(b) } }
impl Write for Late { fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.get()?.write(b) } fn flush(&mut self) -> std::io::Result<()> { Ok(()) } }
type Wait = (Sender<File>, Sender<File>);
/// La mano con la que la ventana pide cosas al lanzador. Pide y sigue: con el equipo muy cargado, un proceso puede tardar en nacer.
pub struct Hand { key: Receiver<[u8; 32]>, say: Arc<Mutex<Say>>, sheets: Receiver<(u32, u64, u64)>, files: Receiver<Filed>, /** si se ha podido escribir */ acks: Option<Receiver<bool>>, /** lo prestado */ loans: Option<Receiver<Option<File>>> }
/// Los que nacen se contestan por orden: pedir uno y apuntarse a esperarlo va siempre junto, lo haga el hilo que lo haga.
struct Say { w: UnixStream, births: Sender<Wait> }
impl Say {
    fn say(&mut self, l: [u64; 4], t: &[u8]) -> bool { self.w.write_all(&[&l.map(u64::to_le_bytes).concat()[..], t].concat()).is_ok() }
    fn born(&mut self, id: u64) -> Option<Pipe> { let ((w, wr), (r, rr)) = (channel(), channel()); self.births.send((w, r)).ok()?; self.say([BORN, id, 0, 0], &[]).then(|| (Box::new(Late(rr, None)) as _, Box::new(Late(wr, None)) as _)) }
}
impl Hand {
    pub fn new(line: UnixStream) -> Option<Hand> {
        let mut r = line.try_clone().ok()?; let ((births, wait), (tx, sheets), (keys, key), (shelf, files), (ack, acks), (loan, loans)) = (channel::<Wait>(), channel(), channel(), channel(), channel(), channel());
        std::thread::Builder::new().stack_size(64 << 10).spawn(move || { let mut k = [0; 33]; if r.read_exact(&mut k).is_err() { return; } if k[0] == 1 { let _ = keys.send(k[1..33].try_into().unwrap()); } drop(keys); let (mut b, mut q) = ([0; 32], VecDeque::new()); while get_fds(&r, &mut b, &mut q) {
            let n = nums(&b); let mut t = vec![0; if matches!(n[0], STORE | SHELVE | PICK | PRINT | SETUP) { n[3].min(1 << 20) as usize } else { 0 }]; if r.read_exact(&mut t).is_err() { return; } let mut file = || q.pop_front().map(File::from); let text = || String::from_utf8_lossy(&t).into_owned();
            let f = match n[0] {
                KEEP => { let _ = ack.send(n[1] == 1); continue; } LEND => { let _ = loan.send(if n[1] == 1 { file() } else { None }); continue; }
                BORN => { let Ok((w, r)) = wait.recv() else { return }; if n[2] != 0 && let (Some(a), Some(b)) = (file(), file()) { let _ = (w.send(a), r.send(b)); } continue; }
                SHEET => { if n[2] != 0 && let Some(f) = file() && tx.send((n[1] as u32, raw(f), n[3])).is_err() { return; } wake(); continue; }
                PROVE => Filed::Sure(n[1] == 1), SETUP => Filed::Set(text()), STORE => Filed::Open(n[1] as u32, if n[2] != 0 { file() } else { None }, text()), SHELVE => Filed::Kept(n[1] as u32, (!t.is_empty()).then(text)),
                PRINT => Filed::Paper(n[1] as u32, if n[2] == 1 { file().map_or(0, raw) } else { n[2] }, Vec::get(&mut &t[..]).unwrap_or_default()),
                PICK => { let mut l: Vec<Chosen> = Vec::get(&mut &t[..]).unwrap_or_default(); if n[2] > 0 { for c in &mut l { c.0 = file().map_or(0, raw); } } Filed::Picked(n[1] as u32, l) } _ => continue };
            if shelf.send(f).is_err() { return; } wake();
        } }).ok()?; Some(Hand { key, say: Arc::new(Mutex::new(Say { w: line, births })), sheets, files, acks: Some(acks), loans: Some(loans) })
    }
    /// La mano que escribe en nuestras carpetas, que están en `dir`.
    pub fn scribe(&mut self, dir: &Path) -> crate::kept::Scribe {
        let (l, dir, acks) = (self.say.clone(), dir.to_path_buf(), self.acks.take()); Box::new(move |f, b| {
            let (Some(acks), Ok(n)) = (&acks, f.strip_prefix(&dir)) else { return false }; let n = n.to_string_lossy(); let b2 = b.unwrap_or_default();
            while acks.try_recv().is_ok() {} { let mut l = l.lock().unwrap_or_else(|e| e.into_inner()); if !l.say([KEEP, n.len() as u64, (n.len() + b2.len()) as u64, b.is_none() as u64], n.as_bytes()) || l.w.write_all(b2).is_err() { return false; } } acks.recv_timeout(std::time::Duration::from_secs(10)).unwrap_or(false)
        })
    }
    /// La mano que pide los archivos de este equipo.
    pub fn lender(&mut self) -> crate::net::Lender { let (l, loans) = (self.say.clone(), self.loans.take()); Box::new(move |p| { let loans = loans.as_ref()?; if p.len() as u64 > TEXT { return None; } while loans.try_recv().is_ok() {} l.lock().unwrap_or_else(|e| e.into_inner()).say([LEND, 0, p.len() as u64, 0], p.as_bytes()); loans.recv_timeout(std::time::Duration::from_secs(10)).ok()? }) }
    /// Con qué nace, cada vez que haga falta, uno de los que solo hay uno.
    fn line(&self, id: u64) -> Option<crate::net::Dial> { let l = self.say.clone(); Some(Box::new(move || { let mut l = l.lock().unwrap_or_else(|e| e.into_inner()); l.say([KILL, id, 0, 0], &[]); l.born(id) })) }
    fn say(&self, l: [u64; 4], t: &[u8]) -> bool { self.say.lock().unwrap_or_else(|e| e.into_inner()).say(l, t) }
}
impl crate::app::Nest for Hand {
    fn born(&mut self, id: u32) -> Option<Pipe> { self.say.lock().unwrap_or_else(|e| e.into_inner()).born(id as u64) }
    fn key(&mut self) -> Option<[u8; 32]> { self.key.recv_timeout(std::time::Duration::from_secs(3)).ok() }
    fn sheet(&mut self, id: u32, px: usize, no: u32) { self.say([SHEET, id as u64, px as u64 * 4, no as u64], &[]); }
    fn ready(&mut self) -> Option<(u32, u64, u64)> { self.sheets.try_recv().ok() }
    fn store(&mut self, id: u32, name: &str) -> bool { let b = &name.as_bytes()[..name.floor_char_boundary(TEXT as usize)]; self.say([STORE, id as u64, b.len() as u64, 0], b) }
    fn shelve(&mut self, id: u32, ok: bool) { self.say([SHELVE, id as u64, ok as u64, 0], &[]); }
    fn setup(&mut self, what: u8) { self.say([SETUP, what as u64, 0, 0], &[]); }
    fn prove(&mut self) -> bool { self.say([PROVE, 0, 0, 0], &[]) }
    fn show(&mut self, id: u32) { self.say([SHOW, id as u64, 0, 0], &[]); }
    fn pick(&mut self, no: u32, web: u32, filter: &str, many: bool, who: &str) -> bool { let t = format!("{}\n{filter}\n{}", many as u8, &who[..who.floor_char_boundary(200)]); self.say([PICK, no as u64, t.len() as u64, web as u64], t.as_bytes()) }
    fn print(&mut self, no: u32, web: u32, what: &str, _: &str) -> bool { let t = what[..what.floor_char_boundary(400)].replace('\n', " "); self.say([PRINT, no as u64, t.len() as u64, web as u64], t.as_bytes()) }
    fn filed(&mut self) -> Option<Filed> { self.files.try_recv().ok() }
    fn kill(&mut self, id: u32) { self.say([KILL, id as u64, 0, 0], &[]); }
    fn dial(&mut self) -> Option<crate::net::Dial> { if super::INSIDE { None } else { self.line(RED) } }
    fn home(&mut self) -> Option<crate::net::Dial> { if super::INSIDE { None } else { self.line(CASA) } }
    fn voice(&mut self) -> Option<crate::net::Dial> { if super::INSIDE { None } else { self.line(VOZ) } }
}

// ---------- dentro de cada uno ----------
/// El tubo con el lanzador, y lo que ha llegado por él y todavía no se ha pedido.
static DESK: OnceLock<Mutex<(UnixStream, HashMap<u64, File>)>> = OnceLock::new();
/// Espera por el tubo hasta dar con ese número: 0, la letra que se acaba de pedir.
fn claim(d: &mut (UnixStream, HashMap<u64, File>), n: u64) -> Option<File> { loop { let (mut b, mut q) = ([0; 8], VecDeque::new()); if !get_fds(&d.0, &mut b, &mut q) { return None; } let (k, f) = (u64::from_le_bytes(b), q.pop_front().map(File::from)); if k == n { return f; } if let Some(f) = f { d.1.insert(k, f); } } }
/// Lo que ha prestado el lanzador a este proceso con ese número.
pub fn lent(n: u64) -> Option<File> { let mut d = DESK.get()?.lock().unwrap_or_else(|e| e.into_inner()); match d.1.remove(&n) { Some(f) => Some(f), None => claim(&mut d, n) } }
/// ¿Hay que pedirle las letras al lanzador? Y si es así, esa.
pub fn letter(p: &Path) -> Option<Option<File>> { let mut d = DESK.get()?.lock().unwrap_or_else(|e| e.into_inner()); let b = p.as_os_str().as_encoded_bytes(); let ok = b.len() < 1 << 16 && d.0.write_all(&[&(b.len() as u16).to_le_bytes(), b].concat()).is_ok(); Some(if ok { claim(&mut d, 0) } else { None }) }
/// Si a este proceso lo ha abierto el lanzador, hace lo suyo hasta el final. Sin caja se niega a funcionar.
pub fn role(args: &[String]) -> bool {
    let job = args.get(1).map_or("", |a| a); if !matches!(job, "--web" | "--red" | "--voz") { return false; } let n = |k: usize| args.get(k).and_then(|a| a.parse::<u64>().ok()).and_then(given); let (Some(r), Some(w), Some(d)) = (n(2), n(3), n(4)) else { return true }; let p: Pipe = (Box::new(r), Box::new(w));
    match job {
        "--web" => { let _ = DESK.set(Mutex::new((OwnedFd::from(d).into(), HashMap::new()))); if super::cage(Kind::Web) { join(p); App::new(Path::new(""), false).live(); } }
        "--red" => { super::tls_ready(); OUTER.store(args.get(5).is_some_and(|a| a == "1"), Ordering::Relaxed); if super::cage(Kind::Net) { crate::net::serve(p); } } _ => { super::sound_ready(); if super::cage(Kind::Voice) { crate::sound::serve(p); } }
    } true
}
/// Lo que puede hacer cada uno cuando ya está encerrado: una web, calcular y hablar por sus tubos; la red, además, conectarse; el que suena, llegar al sonido; y la ventana, leer.
#[derive(Clone, Copy, PartialEq, Debug)] #[allow(dead_code)] pub enum Kind { Web, Net, Voice, Window }

/// Lo abierto llega entero y en orden aunque se junten varios, y las letras se piden sin perder lo demás.
#[cfg(test)] #[test] fn de_mano_en_mano() {
    let d = crate::tests::dir("manos"); let _ = std::fs::create_dir_all(&d); let f: Vec<File> = (0..3).map(|k| { let p = d.join(format!("{k}")); std::fs::write(&p, format!("soy {k}")).unwrap(); File::open(p).unwrap() }).collect(); let read = |f: Option<File>| { let mut s = String::new(); use std::io::Seek; let mut f = f.unwrap(); f.rewind().unwrap(); f.read_to_string(&mut s).unwrap(); s };
    let (a, b) = UnixStream::pair().unwrap(); for (k, f) in f.iter().enumerate() { assert!(put_fds(&a, &(k as u64 + 7).to_le_bytes(), &[f.as_raw_fd()])); } assert!(put_fds(&a, &[0; 8], &[])); assert!(put_fds(&a, &[0; 8], &[f[1].as_raw_fd()])); let mut d = (b, HashMap::new()); assert!(claim(&mut d, 0).is_none()); assert_eq!(read(claim(&mut d, 0)), "soy 1"); assert_eq!((d.1.len(), read(d.1.remove(&9)), read(d.1.remove(&7))), (3, "soy 2".into(), "soy 0".into())); drop(a); assert!(claim(&mut d, 5).is_none());
    let (a, b) = UnixStream::pair().unwrap(); put_fds(&a, &[1; 32], &[f[0].as_raw_fd(), f[2].as_raw_fd()]); let (mut x, mut q) = ([0; 32], VecDeque::new()); assert!(get_fds(&b, &mut x, &mut q) && x == [1; 32]); assert_eq!((q.len(), read(q.pop_back().map(File::from))), (2, "soy 2".into()));
}
