//! Los procesos de las webs y el de la red en Windows. Crearlos es cosa del lanzador: el programa que abre la persona, que se queda fuera de la caja sin hacer
//! nada más que cumplir unas pocas órdenes de la ventana. La ventana, encerrada, no puede crear ninguno; y una web no puede ni pedirlo.
use super::*;
use crate::wire::{Pipe, join};
use std::collections::VecDeque;
use std::fs::File;
use std::io::Read;
use std::sync::{Arc, Mutex, mpsc::{Receiver, Sender, channel}};
use std::os::windows::io::{AsRawHandle, FromRawHandle}; use crate::app::Filed; use crate::wire::{Chosen, Wire};

/// Cada orden son cuatro números: cuál, para qué proceso, cuántos bytes y con qué número. Se contesta a todas menos a la de quitar, por orden, con cuatro: cuál, con qué número, y por
/// dónde se escribe y se lee o cómo conoce cada uno la memoria. La última es el proceso de la tarjeta de una web: la respuesta son tres números que solo valen en ella (los dos tubos van juntos en el primero).
/// Las de los archivos (`shelf.rs`): uno nuevo en Descargas (detrás va su nombre, y el tercer número es lo que ocupa), ya está entero o no (se contesta con cómo se llama al final), y enseñarlo en su carpeta.
const BORN: u64 = 1; const SHEET: u64 = 2; const KILL: u64 = 3; const CARD: u64 = 4; const STORE: u64 = 5; const SHELVE: u64 = 6; const SHOW: u64 = 7; /** preguntar a la persona por archivos: para qué web, y detrás qué se admite, de quién es y si son varios. Se contesta con los que ha elegido, ya abiertos en esa web y solo para leer */ const PICK: u64 = 8; /** imprimir: para qué web, y detrás qué es y de quién. Se contesta con el tubo por el que mandar las hojas, ya abierto en esa web y solo para escribir, y cómo son */ const PRINT: u64 = 9; /** la persona ha elegido impresora, o que no: también se lo dice el lanzador a sí mismo */ const PAPER: u64 = u64::MAX - 1; /** la persona ha terminado; no viene de la ventana, se lo dice el lanzador a sí mismo */ const CHOSE: u64 = u64::MAX; /** apuntarse en Windows o quitarse (ver `deed.rs`). Se contesta con cómo está */ const SETUP: u64 = 10; const TEXT: u64 = 4096; const MOST: usize = 250;
/** lo que la ventana no usa: cambiar de escritorio, la pantalla o los ajustes del equipo, y apagarlo */ pub const WINDOW: u32 = 0xD8;
pub const PIPE: &str = "NAV_TUBO"; const NAME: &str = "navegador.web."; const NET: &str = "navegador.red";
/// Windows no admite una lista vacía si no es nula.
fn some(l: &[SidAttr]) -> *const SidAttr { if l.is_empty() { null() } else { l.as_ptr() } }
pub struct Own(H);
unsafe impl Send for Own {}
impl Drop for Own { fn drop(&mut self) { if !self.0.is_null() { unsafe { CloseHandle(self.0); } } } }
fn file(h: u64) -> File { unsafe { File::from_raw_handle(h as H) } }
/// Un archivo que ha elegido la persona, prestado a este proceso.
pub fn given(h: u64) -> Option<File> { (h != 0).then(|| file(h)) }
/// La ventana del navegador, si es de ese proceso.
fn face(pid: u32) -> H { for class in super::CLASS { let mut w = null_mut(); loop { w = unsafe { FindWindowExW(null_mut(), w, wide(class).as_ptr(), null()) }; let mut p = 0; if w.is_null() { break; } unsafe { GetWindowThreadProcessId(w, &mut p); } if p == pid { return w; } } } null_mut() }
/// Los dos extremos de un tubo: por donde se lee y por donde se escribe.
fn pipe() -> Option<(Own, Own)> { let (mut r, mut w) = (null_mut(), null_mut()); let a = Sec { n: size_of::<Sec>() as u32, sd: null_mut(), inherit: 1 }; (unsafe { CreatePipe(&mut r, &mut w, &a, 1 << 16) } != 0).then_some((Own(r), Own(w))) }
/// Da a otro proceso algo nuestro, con esos permisos (0: los que tiene).
fn lend(h: H, to: H, access: u32) -> u64 { let mut o = null_mut(); unsafe { DuplicateHandle(GetCurrentProcess(), h, to, &mut o, access, 0, if access == 0 { 2 } else { 0 }); } o as u64 }
fn userenv(name: &std::ffi::CStr) -> H { unsafe { GetProcAddress(LoadLibraryExW(wide("userenv.dll").as_ptr(), null_mut(), 0x800), name.as_ptr() as *const u8) } }
/// Da de alta una caja en Windows, y la quita con todo lo que haya guardado dentro.
pub fn enroll(name: &str, caps: &[SidAttr]) -> bool { let f = userenv(c"CreateAppContainerProfile"); if f.is_null() { return false; } let (n, t, mut o) = (wide(name), wide("Plume"), null_mut()); unsafe { let f: unsafe extern "system" fn(*const u16, *const u16, *const u16, *const SidAttr, u32, *mut H) -> i32 = transmute(f); f(n.as_ptr(), t.as_ptr(), t.as_ptr(), some(caps), caps.len() as u32, &mut o) >= 0 } }
fn erase(name: &str) { let f = userenv(c"DeleteAppContainerProfile"); if !f.is_null() { unsafe { let f: unsafe extern "system" fn(*const u16) -> i32 = transmute(f); f(wide(name).as_ptr()); } } }
/// Un corral: lo que haya dentro muere con el lanzador, no puede tener hijos, ni más memoria que `mem` (si no es 0), ni usar esas partes de Windows.
fn pen(mem: u64, ui: u32) -> Own { unsafe { let j = Own(CreateJobObjectW(null_mut(), null())); let mut b = [0u32; 36]; b[4] = 0x2008 | if mem > 0 { 0x100 } else { 0 }; b[10] = 1; (b[28], b[29]) = (mem as u32, (mem >> 32) as u32); SetInformationJobObject(j.0, 9, b.as_ptr() as H, 144); if ui != 0 { SetInformationJobObject(j.0, 4, &raw const ui as H, 4); } j } }
/// Lo que se le permite a un proceso: su caja (ninguna, si es nula), los permisos que tiene en ella, lo que hereda, la memoria y las partes de Windows que no.
pub struct Leash<'a> { pub who: H, pub caps: &'a [SidAttr], pub keep: &'a [H], pub mem: u64, pub ui: u32, /** sin la parte de Windows que dibuja y maneja ventanas: la más vieja, la más grande y por la que se escapan casi todos los ataques */ pub blind: bool }
/// Arranca el navegador otra vez, ya en su caja y en su corral desde el primer instante.
pub fn spawn(cmd: &str, l: &Leash, desk: Option<&[u16]>, env: Option<&[u16]>) -> Option<(ProcInfo, Own)> {
    // si quien nos ha abierto ya tenía un corral, Windows no admite otro con límites de pantalla
    [l.ui, 0].into_iter().find_map(|ui| unsafe {
        let mut n = 0; InitializeProcThreadAttributeList(null_mut(), 5, 0, &mut n); let mut list = vec![0usize; n / 8 + 1]; if InitializeProcThreadAttributeList(list.as_mut_ptr(), 5, 0, &mut n) == 0 { return None; } let mut set = |id: usize, p: H, n: usize| UpdateProcThreadAttribute(list.as_mut_ptr(), 0, id, p, n, null_mut(), null_mut()) != 0;
        let job = pen(l.mem, ui); let c = Caps { sid: l.who, caps: some(l.caps), n: l.caps.len() as u32, r: 0 }; let (less, blind) = (1u32, 1u64 << 28);   // la caja estricta (0x2000F): tampoco llega a los demás programas ni a los servicios que Windows abre a las cajas corrientes
        if !(set(0x20002, l.keep.as_ptr() as H, size_of_val(l.keep)) && set(0x2000D, &raw const job.0 as H, 8) && (!l.blind || set(0x20007, &raw const blind as H, 8)) && (l.who.is_null() || (set(0x20009, &raw const c as H, size_of::<Caps>()) && set(0x2000F, &raw const less as H, 4)))) { return None; }
        let mut s: Start = zeroed(); if let Some(d) = desk { s.desk = d.as_ptr() as H; } else { GetStartupInfoW(&mut s); s.flags &= !0x100; } s.size = size_of::<Start>() as u32; s.list = list.as_mut_ptr(); let mut p: ProcInfo = zeroed(); let (mut cmd, exe) = (wide(cmd), wide(&std::env::current_exe().ok()?.to_string_lossy()));
        if CreateProcessW(exe.as_ptr(), cmd.as_mut_ptr(), null_mut(), null_mut(), 1, 0x80400, env.map_or(null_mut(), |e| e.as_ptr() as H), null(), &s, &mut p) == 0 { return None; } CloseHandle(p.t); Some((p, job))
    })
}

// ---------- el lanzador ----------
/// El número del proceso de la red y el del que suena; los de las webs empiezan en 1 y caben en 32 bits.
const RED: u64 = 0; const VOZ: u64 = 1 << 32;
struct Web { id: u64, p: Own, _job: Own, name: String, /** su proceso de la tarjeta gráfica, si lo ha pedido: uno en toda su vida, y muere con ella */ card: Option<Option<Box<Web>>> }
impl Drop for Web { fn drop(&mut self) { unsafe { TerminateProcess(self.p.0, 0); WaitForSingleObject(self.p.0, 3000); } if !self.name.is_empty() { erase(&self.name); } } }
/// Un escritorio que nadie ve, en una estación de Windows que no es la de la persona: desde él, una web no puede fotografiar la pantalla, oír el teclado, mirar
/// el portapapeles ni encontrar las ventanas de los demás. Con solo otro escritorio no bastaba: el suyo de siempre se podía volver a abrir desde la caja.
fn hide() -> (H, Vec<u16>) {
    unsafe {
        let name = |h: H| { let mut b = [0u16; 128]; let mut n = 0; GetUserObjectInformationW(h, 2, b.as_mut_ptr() as H, 256, &mut n); String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(0)]) };
        // Windows solo da una estación de estas por sesión, y la comparten los programas que la piden: por eso va con sus permisos de siempre, que dejan entrar a las cajas.
        let (home, mut at) = (GetProcessWindowStation(), CreateWindowStationW(null(), 0, 0x37F, null())); if at.is_null() || SetProcessWindowStation(at) == 0 { at = home; }
        let own = format!("navegador_webs_{}", std::process::id()); let mut sd = null_mut(); ConvertStringSecurityDescriptorToSecurityDescriptorW(wide("D:P(A;;GA;;;OW)(A;;GA;;;SY)(A;;0x83;;;S-1-15-2-2)(A;;0x83;;;WD)S:(ML;;NW;;;LW)").as_ptr(), 1, &mut sd, null_mut());
        let a = Sec { n: size_of::<Sec>() as u32, sd, inherit: 0 }; let d = CreateDesktopW(wide(&own).as_ptr(), null(), null_mut(), 0, 0x1000_0000, &a); LocalFree(sd); SetProcessWindowStation(home); (d, wide(&format!("{}\\{own}", name(at))))
    }
}
/// Lo que una web hereda de las variables de entorno: dónde está Windows, las nuestras de pruebas y las tres que Windows cambia por la carpeta de la caja (sin ellas no la crea).
fn environ() -> Vec<u16> { let mut l: Vec<String> = std::env::vars().filter(|(k, _)| (k.starts_with("NAV_") && k != PIPE) || ["SystemRoot", "LOCALAPPDATA", "TEMP", "TMP"].iter().any(|n| k.eq_ignore_ascii_case(n))).map(|(k, v)| format!("{k}={v}")).collect(); l.sort_by_key(|s| s.to_ascii_uppercase()); l.iter().flat_map(|s| wide(s)).chain([0, 0]).collect() }
/// Una web no tiene permiso para nada. El de la red, solo para salir a internet y a la red de casa, y lo que Windows pide para comprobar certificados (el último, para que no tarde 40 ms más con cada uno). `free`: hay que llegar
/// a los programas de este equipo, y desde una caja no se puede; entonces va sin ella, como la ventana. El que suena, solo lo que pide Windows para eso (medido: con uno menos no suena), y siempre en su caja.
fn born(id: u64, desk: &[u16], env: &[u16], main: H, free: bool) -> Option<(Web, [u64; 2])> {
    let (red, voz) = (id == RED, id == VOZ); let caps = if voz { rights(&["REGISTRYREAD", "LPACCOM", "LPACMEDIA"]) } else if red { rights(&["S-1-15-3-1", "S-1-15-3-3", "REGISTRYREAD", "LPACIDENTITYSERVICES", "LPACENTERPRISEPOLICYCHANGENOTIFICATIONS", "LPACAPPEXPERIENCE"]) } else { vec![] }; let open = red && free;
    let mut r = [0u8; 8]; random(&mut r); let name = if open { String::new() } else if red { NET.into() } else { format!("{NAME}{}.{:016x}", std::process::id(), u64::from_le_bytes(r)) }; if !open && !enroll(&name, &caps) && !red { return None; }   // de un solo uso: ni siquiera otra web que abra después este mismo proceso encuentra nada. La de la red es fija y solo suya: Windows guarda en ella qué certificados siguen valiendo, y preguntarlo otra vez son unos 150 ms por sitio
    let ((r1, w1), (r2, w2)) = (pipe()?, pipe()?); let who = if open { null_mut() } else { sid(&named(&name, false)) }; let p = spawn(&format!("navegador {} {} {}", if red { "--red" } else if voz { "--voz" } else { "--web" }, r1.0 as u64, w2.0 as u64), &Leash { who, caps: if open { &[] } else { &caps }, keep: &[r1.0, w2.0], mem: if voz { 256 << 20 } else { 3 << 30 }, ui: 0xFF, blind: true }, Some(desk), Some(env)); unsafe { LocalFree(who); }   // si es nulo, no hace nada
    let name = if red { String::new() } else { name };   // la suya no se borra
    let Some((p, job)) = p else { if !name.is_empty() { erase(&name); } return None }; Some((Web { id, p: Own(p.p), _job: job, name, card: None }, [lend(w1.0, main, 0), lend(r2.0, main, 0)]))
}
/// El proceso de la tarjeta gráfica de una web. Como ella, en una caja de un solo uso, sin internet, sin archivos y sin más hijos; de más, solo lee el registro de Windows, que es donde pone qué tarjeta hay, y conserva la parte
/// de Windows que dibuja, sin la que no se llega a la tarjeta. Los tubos y la memoria van derechos de uno a otro: ni la ventana los ve.
fn deal(web: &mut Web, desk: &[u16], env: &[u16]) -> Option<[u64; 2]> {
    if web.card.is_some() { return None; } web.card = Some(None); let caps = rights(&["REGISTRYREAD"]); let mut r = [0u8; 8]; random(&mut r); let name = format!("{NAME}{}.{:016x}", std::process::id(), u64::from_le_bytes(r)); if !enroll(&name, &caps) { return None; }
    let a = Sec { n: size_of::<Sec>() as u32, sd: null_mut(), inherit: 1 }; let m = Own(unsafe { CreateFileMappingW(usize::MAX as H, &raw const a as _, 4, 0, CANVAS as u32 * 4, null()) }); let made = || { let ((r1, w1), (r2, w2)) = (pipe()?, pipe()?); if m.0.is_null() { return None; } let who = sid(&named(&name, false)); let p = spawn(&format!("navegador --tarjeta {} {} {}", r1.0 as u64, w2.0 as u64, m.0 as u64), &Leash { who, caps: &caps, keep: &[r1.0, w2.0, m.0], mem: 3 << 30, ui: 0xFF, blind: false }, Some(desk), Some(env)); unsafe { LocalFree(who); } Some((p?, w1, r2)) };
    let Some(((p, job), w1, r2)) = made() else { erase(&name); return None }; web.card = Some(Some(Box::new(Web { id: web.id, p: Own(p.p), _job: job, name, card: None }))); let to = web.p.0; Some([lend(w1.0, to, 0) | lend(r2.0, to, 0) << 32, lend(m.0, to, 4)])
}
/// Los puntos que caben en la memoria que comparten una web y su tarjeta: un lienzo de 4K. Uno mayor va por el tubo.
const CANVAS: usize = 3840 * 2160;
/// Memoria nueva para el dibujo de una web: la web escribe en ella; la ventana solo la lee.
fn sheet(p: H, main: H, n: u64) -> [u64; 2] { let m = Own(unsafe { CreateFileMappingW(usize::MAX as H, null(), 4, (n >> 32) as u32, n as u32, null()) }); if m.0.is_null() { return [0; 2]; } [lend(m.0, main, 4), lend(m.0, p, 6)] }
/// Que Windows cierre o abra algo con llave para esta cuenta: ni otra persona de este equipo ni quien se lleve el disco lo puede leer.
fn dpapi(b: &[u8], shut: bool) -> Option<Vec<u8>> {
    #[repr(C)] struct Blob { n: u32, p: *mut u8 } type F = unsafe extern "system" fn(*const Blob, H, H, H, H, u32, *mut Blob) -> i32;
    unsafe { let f = GetProcAddress(LoadLibraryExW(wide("crypt32.dll").as_ptr(), null_mut(), 0x800), if shut { c"CryptProtectData" } else { c"CryptUnprotectData" }.as_ptr() as *const u8); if f.is_null() { return None; } let f: F = transmute(f); let (i, mut o) = (Blob { n: b.len() as u32, p: b.as_ptr() as *mut u8 }, Blob { n: 0, p: null_mut() }); if f(&i, null_mut(), null_mut(), null_mut(), null_mut(), 1, &mut o) == 0 { return None; } let v = std::slice::from_raw_parts(o.p, o.n as usize).to_vec(); LocalFree(o.p as H); Some(v) }
}
/// La llave de lo que se guarda en el disco (ver `kept.rs`). La hace el lanzador la primera vez y la deja junto al navegador, cerrada por Windows y donde la ventana no puede escribir.
pub fn secret(dir: &std::path::Path) -> Option<[u8; 32]> {
    let f = dir.join("llave.bin");
    for k in 0..4 {
        match std::fs::read(&f) {
            Ok(b) if b.is_empty() && k < 3 => {}   // la está haciendo ahora mismo otro que se ha abierto a la vez
            Ok(b) => { if let Some(k) = dpapi(&b, false).and_then(|k| k.try_into().ok()) { return Some(k); } let _ = std::fs::rename(&f, dir.join("llave.anterior.bin")); continue; }   // de otra cuenta o de otro equipo: lo guardado ya no se puede leer
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => { let mut k = [0; 32]; random(&mut k); let b = dpapi(&k, true)?; if File::create_new(&f).is_ok_and(|mut f| f.write_all(&b).is_ok()) { return Some(k); } } Err(_) => {}
        } std::thread::sleep(std::time::Duration::from_millis(40));
    } None
}
/// Abre la ventana en su caja y se queda a sus órdenes hasta que se cierre. Falso: no se ha podido. `out`: la ventana va fuera de la caja; `free`: y la red también. `gift`: el archivo que quiere ver la persona, para prestárselo.
pub fn attend(dir: &std::path::Path, out: bool, free: bool, gift: Option<File>) -> bool {
    let at = dir.to_path_buf(); let key = std::thread::Builder::new().stack_size(256 << 10).spawn(move || secret(&at));   // mientras nace la ventana
    let (Some((r1, w1)), Some((r2, w2))) = (pipe(), pipe()) else { return false }; unsafe { std::env::set_var(PIPE, format!("{},{}", r1.0 as u64, w2.0 as u64)); } let line = unsafe { let mut c = GetCommandLineW(); let mut l = vec![]; while *c != 0 { l.push(*c); c = c.add(1); } String::from_utf16_lossy(&l) };
    let keep = [r1.0, w2.0]; let Some((p, _job)) = (if out { None } else { enclose(dir, &line, &keep) }).or_else(|| spawn(&line, &Leash { who: null_mut(), caps: &[], keep: &keep, mem: 0, ui: WINDOW, blind: false }, None, None)) else { unsafe { std::env::remove_var(PIPE); } return false }; unsafe { AllowSetForegroundWindow(p.pid); } let pid = p.pid; let main = Own(p.p); drop((r1, w2));
    unsafe { let mut m: Msg = zeroed(); PeekMessageW(&mut m, null_mut(), 0, 0, 0); }   // para Windows, esto ya ha arrancado: fuera el reloj de espera
    calm(); let ((d, desk), env) = (hide(), environ()); let (mut r, mut w) = (file(r2.0 as u64), file(w1.0 as u64)); std::mem::forget((r2, w1)); let key = key.ok().and_then(|t| t.join().ok()).flatten(); let _ = w.write_all(&[&[key.is_some() as u8][..], &key.unwrap_or_default(), &gift.map_or(0, |f| lend(f.as_raw_handle() as H, main.0, 0x10_0001)).to_le_bytes()].concat()); let mut webs: Vec<Web> = vec![]; let mut shelf = shelf::Shelf::default(); let mut asking = shelf::Asking::default(); let mut printing = press::Asking::default(); let (tx, rx) = channel::<([u64; 4], String)>(); let more = tx.clone(); let mut todo = VecDeque::new();
    let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(move || { let mut q = [0u8; 32]; while r.read_exact(&mut q).is_ok() { let q: [u64; 4] = std::array::from_fn(|k| u64::from_le_bytes(q[k * 8..][..8].try_into().unwrap())); let mut b = vec![]; if matches!(q[0], STORE | PICK | PRINT) { if q[2] > TEXT { break; } b.resize(q[2] as usize, 0); if r.read_exact(&mut b).is_err() { break; } } if tx.send((q, String::from_utf8_lossy(&b).into_owned())).is_err() { break; } } let _ = tx.send(([0; 4], String::new())); });
    while let Some(([what, id, n, no], text)) = todo.pop_front().or_else(|| rx.recv().ok()) {
        todo.extend(rx.try_iter()); let mut say = |l: [u64; 4], t: &[u8]| w.write_all(&[&l.map(u64::to_le_bytes).concat()[..], t].concat()).is_ok(); let gone = |id: u64| todo.iter().any(|t| t.0[0] == KILL && t.0[1] == id);
        let a = match what {
            0 => break,
            PICK => { if !asking.ask(face(pid), &text, more.clone(), [CHOSE, id, no, 0]) && !say([PICK, id, 0, 0], &[]) { break; } continue; }
            PRINT => { if !printing.ask(face(pid), &text, more.clone(), [PAPER, id, no, 0]) && !say([PRINT, id, 0, 0], &[]) { break; } continue; }
            PAPER => { unsafe { EnableWindow(face(pid), 1); } let to = if n == 0 { main.0 } else { webs.iter().find(|w| w.id == n).map_or(null_mut(), |w| w.p.0) }; let (h, mut o) = (printing.done(&text).filter(|_| !to.is_null()), vec![]); let h = h.map_or(0, |(w, l)| { l.put(&mut o); lend(w.as_raw_handle() as H, to, 0x10_0002) }); if !say([PRINT, id, h, o.len() as u64], &o) { break; } continue; }
            CHOSE => { unsafe { EnableWindow(face(pid), 1); } let to = if n == 0 { main.0 } else { webs.iter().find(|w| w.id == n).map_or(null_mut(), |w| w.p.0) }; let l = if to.is_null() { vec![] } else { shelf::open(&text) }; let l: Vec<Chosen> = l.into_iter().map(|(f, name, len, date)| (lend(f.as_raw_handle() as H, to, 0x10_0001), name, len, date)).filter(|f| f.0 != 0).collect(); let mut o = vec![]; l.put(&mut o); if !say([PICK, id, 0, o.len() as u64], &o) { break; } continue; }   // la web los lee; ni su nombre completo ni nada más
            SETUP => { let t = deed::setup(id); if !say([SETUP, 0, 0, t.len() as u64], t.as_bytes()) { break; } continue; }
            STORE => { let (h, t) = shelf.make(id, &text).map_or((0, String::new()), |(f, t)| (lend(f.as_raw_handle() as H, main.0, 0x10_0002), t)); if !say([STORE, id, h, t.len() as u64], t.as_bytes()) { break; } continue; }   // solo para escribir en ese
            SHELVE => { let t = shelf.keep(id, n == 1).unwrap_or_default(); if n == 1 && !say([SHELVE, id, 0, t.len() as u64], t.as_bytes()) { break; } continue; } SHOW => { shelf.show(id); continue; }
            BORN if gone(id) => [0; 2],   // una página que no para de abrir y quitar marcos deja una cola larga: el que ya sobra no llega ni a nacer
            BORN if webs.len() < MOST => born(id, &desk, &env, main.0, free).map_or([0; 2], |(w, a)| { webs.push(w); a }), CARD => if gone(id) { [0; 2] } else { webs.iter_mut().find(|w| w.id == id).and_then(|w| deal(w, &desk, &env)).unwrap_or([0; 2]) }, SHEET if n <= 1 << 28 => webs.iter().find(|w| w.id == id).map_or([0; 2], |w| sheet(w.p.0, main.0, n)), KILL => { if let Some(k) = webs.iter().position(|w| w.id == id) { let w = webs.swap_remove(k); let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(move || drop(w)); } continue; }   // aparte: una web que ocupa mucho tarda en irse, y la ventana puede estar esperando otra
            _ => [0; 2] };
        if !say([what, no, a[0], a[1]], &[]) { break; }
    }
    drop((webs, asking)); unsafe { WaitForSingleObject(main.0, u32::MAX); drop(shelf); CloseDesktop(d); } sweep(); true   // aunque la ventana ya no pida nada: su corral muere con nosotros
}
/// Quita las cajas que dejara otra vez un lanzador que no pudo despedirse.
fn sweep() {
    let Some(d) = std::env::var_os("LOCALAPPDATA") else { return }; for f in std::fs::read_dir(std::path::Path::new(&d).join("Packages")).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().into_owned(); let Some(pid) = n.strip_prefix(NAME).and_then(|s| s.split('.').next()?.parse::<u32>().ok()) else { continue }; let on = pid != std::process::id() && { let p = Own(unsafe { OpenProcess(0x10_0000, 0, pid) }); !p.0.is_null() && unsafe { WaitForSingleObject(p.0, 0) } == 258 }; if !on { erase(&n); }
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
pub struct Hand { /** la llave de lo guardado: lo primero que manda el lanzador */ key: Receiver<[u8; 32]>, say: Arc<Mutex<Say>>, sheets: Receiver<(u32, u64, u64)>, cards: Receiver<(u32, u64, u64)>, files: Receiver<Filed> }
/// Los que nacen se contestan por orden: pedir uno y apuntarse a esperarlo va siempre junto, lo haga el hilo que lo haga.
struct Say { w: File, births: Sender<Wait> }
impl Say {
    fn say(&mut self, what: u64, id: u64, n: u64, no: u32) -> bool { self.w.write_all(&[what, id, n, no as u64].map(u64::to_le_bytes).concat()).is_ok() }
    fn born(&mut self, id: u64) -> Option<Pipe> { let ((w, wr), (r, rr)) = (channel(), channel()); self.births.send((w, r)).ok()?; self.say(BORN, id, 0, 0).then(|| (Box::new(Late(rr, None)) as _, Box::new(Late(wr, None)) as _)) }
}
impl Hand {
    /// Por dónde se habla con el lanzador, si nos ha abierto él. `open`: lo que ha pedido ver la persona.
    pub fn new(open: Option<&String>) -> Option<Hand> {
        let open = open.cloned();
        let s = std::env::var(PIPE).ok()?; unsafe { std::env::remove_var(PIPE); } let (r, w) = s.split_once(',')?; let (mut r, w) = (file(r.parse().ok()?), file(w.parse().ok()?)); let ((births, wait), (tx, sheets), (deals, cards), (keys, key), (shelf, files)) = (channel::<Wait>(), channel(), channel(), channel(), channel());
        std::thread::Builder::new().stack_size(64 << 10).spawn(move || { let mut k = [0; 41]; if r.read_exact(&mut k).is_err() { return; } let f = u64::from_le_bytes(k[33..].try_into().unwrap()); if let (true, Some(p)) = (f != 0, open) { *crate::net::LENT.lock().unwrap() = Some((p, file(f))); } if k[0] == 1 { let _ = keys.send(k[1..33].try_into().unwrap()); } drop(keys); let mut b = [0; 32]; while r.read_exact(&mut b).is_ok() {
            let n = |k: usize| u64::from_le_bytes(b[k * 8..][..8].try_into().unwrap()); let ok = n(2) != 0 && n(3) != 0;
            if matches!(n(0), STORE | SHELVE | PICK | PRINT | SETUP) { let mut t = vec![0; n(3).min(1 << 20) as usize]; if r.read_exact(&mut t).is_err() { return; } if n(0) == SETUP { let _ = shelf.send(Filed::Set(String::from_utf8_lossy(&t).into_owned())); wake(); continue; } if n(0) == PRINT { let _ = shelf.send(Filed::Paper(n(1) as u32, n(2), Vec::get(&mut &t[..]).unwrap_or_default())); wake(); continue; } if n(0) == PICK { let _ = shelf.send(Filed::Picked(n(1) as u32, Vec::get(&mut &t[..]).unwrap_or_default())); wake(); continue; } let (id, t) = (n(1) as u32, String::from_utf8_lossy(&t).into_owned()); let _ = shelf.send(if n(0) == STORE { Filed::Open(id, (n(2) != 0).then(|| file(n(2))), t) } else { Filed::Kept(id, (!t.is_empty()).then_some(t)) }); wake(); }
            else if n(0) == BORN { let Ok((w, r)) = wait.recv() else { return }; if ok { let _ = (w.send(file(n(2))), r.send(file(n(3)))); } } else if n(0) == CARD { if deals.send((n(1) as u32, n(2), n(3))).is_err() { return; } wake(); } else if ok { if tx.send((n(1) as u32, n(2), n(3))).is_err() { return; } wake(); }
        } }).ok()?; Some(Hand { key, say: Arc::new(Mutex::new(Say { w, births })), sheets, cards, files })
    }
    fn say(&self) -> std::sync::MutexGuard<'_, Say> { self.say.lock().unwrap_or_else(|e| e.into_inner()) }
}
impl crate::app::Nest for Hand {
    fn born(&mut self, id: u32) -> Option<Pipe> { self.say().born(id as u64) }
    fn key(&mut self) -> Option<[u8; 32]> { self.key.recv_timeout(std::time::Duration::from_secs(3)).ok() }
    fn sheet(&mut self, id: u32, px: usize, no: u32) { self.say().say(SHEET, id as u64, px as u64 * 4, no); }
    fn ready(&mut self) -> Option<(u32, u64, u64)> { self.sheets.try_recv().ok() }
    fn card(&mut self, id: u32) -> bool { self.say().say(CARD, id as u64, 0, id) }
    fn store(&mut self, id: u32, name: &str) -> bool { let b = &name.as_bytes()[..name.floor_char_boundary(TEXT as usize)]; self.say().w.write_all(&[&[STORE, id as u64, b.len() as u64, 0].map(u64::to_le_bytes).concat()[..], b].concat()).is_ok() }
    fn shelve(&mut self, id: u32, ok: bool) { self.say().say(SHELVE, id as u64, ok as u64, 0); }
    fn setup(&mut self, what: u8) { if what > 3 { unsafe { AllowSetForegroundWindow(u32::MAX); } } self.say().say(SETUP, what as u64, 0, 0); }
    fn show(&mut self, id: u32) { self.say().say(SHOW, id as u64, 0, 0); }
    fn pick(&mut self, no: u32, web: u32, filter: &str, many: bool, who: &str) -> bool { let t = format!("{}\n{filter}\n{}", many as u8, &who[..who.floor_char_boundary(200)]); self.say().w.write_all(&[&[PICK, no as u64, t.len() as u64, web as u64].map(u64::to_le_bytes).concat()[..], t.as_bytes()].concat()).is_ok() }
    fn print(&mut self, no: u32, web: u32, what: &str, who: &str) -> bool { let cut = |s: &str| s[..s.floor_char_boundary(400)].replace('\n', " "); let t = format!("{}\n{}", cut(what), cut(who)); self.say().w.write_all(&[&[PRINT, no as u64, t.len() as u64, web as u64].map(u64::to_le_bytes).concat()[..], t.as_bytes()].concat()).is_ok() }
    fn filed(&mut self) -> Option<Filed> { self.files.try_recv().ok() }
    fn dealt(&mut self) -> Option<(u32, u64, u64)> { self.cards.try_recv().ok() }
    fn kill(&mut self, id: u32) { self.say().say(KILL, id as u64, 0, 0); }
    fn dial(&mut self) -> Option<crate::net::Dial> { let l = self.say.clone(); Some(Box::new(move || { let mut l = l.lock().unwrap_or_else(|e| e.into_inner()); l.say(KILL, RED, 0, 0); l.born(RED) })) }
    fn voice(&mut self) -> Option<crate::net::Dial> { let l = self.say.clone(); Some(Box::new(move || { let mut l = l.lock().unwrap_or_else(|e| e.into_inner()); l.say(KILL, VOZ, 0, 0); l.born(VOZ) })) }
}

// ---------- la web ----------
/// El proceso de la tarjeta gráfica de esta web: por dónde hablarle, y la memoria en la que deja lo dibujado. En las pruebas es otro hilo.
#[cfg(test)] pub fn card() -> Option<(Pipe, Option<Sheet>)> { let ((r1, w1), (r2, w2)) = (std::io::pipe().ok()?, std::io::pipe().ok()?); let n = 1 << 20; let (a, b) = Sheet::pair(n); std::thread::Builder::new().stack_size(32 << 20).spawn(move || crate::card::serve((Box::new(r1), Box::new(w2)), Sheet::open(a, n, true).map(|s| (s, n)))).ok()?; Some(((Box::new(r2), Box::new(w1)), Sheet::open(b, n, false))) }
#[cfg(not(test))] pub fn card() -> Option<(Pipe, Option<Sheet>)> { let b = crate::wire::link()?.ask(crate::wire::Out::Card(()))?; let n = |k: usize| Some(u64::from_le_bytes(b.get(k * 8..k * 8 + 8)?.try_into().ok()?)); let (p, m) = (n(0)?, n(1)?); let (w, r) = (p & 0xFFFF_FFFF, p >> 32); if w == 0 || r == 0 { return None; } Some(((Box::new(file(r)), Box::new(file(w))), Sheet::open(m, CANVAS, false))) }
/// El proceso de la tarjeta. Fuera de la caja se niega a funcionar.
pub fn tarjeta(args: &[String]) { let n = |k: usize| args.get(k).and_then(|a| a.parse::<u64>().ok()).filter(|&h| h != 0); let (true, Some(r), Some(w), Some(m)) = (boxed(), n(2), n(3), n(4)) else { return }; harden(std::path::Path::new(""), false); crate::card::serve((Box::new(file(r)), Box::new(file(w))), Sheet::open(m, CANVAS, true).map(|s| (s, CANVAS))); }
/// El proceso de una web. Fuera de la caja se niega a funcionar.
pub fn web(args: &[String]) {
    let n = |k: usize| args.get(k).and_then(|a| a.parse::<u64>().ok()).filter(|&h| h != 0); let (true, Some(r), Some(w)) = (boxed(), n(2), n(3)) else { return }; harden(std::path::Path::new(""), false);
    join((Box::new(file(r)), Box::new(file(w)))); App::new(std::path::Path::new(""), false).live();
}
/// El proceso que suena. Fuera de la caja se niega a funcionar.
pub fn voz(args: &[String]) { let n = |k: usize| args.get(k).and_then(|a| a.parse::<u64>().ok()).filter(|&h| h != 0); let (true, Some(r), Some(w)) = (boxed(), n(2), n(3)) else { return }; harden(std::path::Path::new(""), false); crate::sound::serve((Box::new(file(r)), Box::new(file(w)))); }
/// El proceso de la red. Sin caja, solo cuando la ventana tampoco la tiene; aun así, sin poder escribir en ningún sitio, ni crear procesos, ni tocar la pantalla.
pub fn red(args: &[String], dir: &std::path::Path) { let n = |k: usize| args.get(k).and_then(|a| a.parse::<u64>().ok()).filter(|&h| h != 0); let (Some(r), Some(w)) = (n(2), n(3)) else { return }; harden(dir, true); crate::net::serve((Box::new(file(r)), Box::new(file(w)))); }

/// La llave: la misma cada vez, nunca a la vista en el disco, y una nueva si la que hay no es de esta cuenta. Lo cerrado con ella no se abre con otra, con otro nombre ni cambiado.
#[cfg(test)] #[test] fn llave() {
    let d = crate::tests::dir("llave"); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); let k = secret(&d).unwrap(); let b = std::fs::read(d.join("llave.bin")).unwrap(); assert!(secret(&d) == Some(k) && !b.windows(8).any(|w| w == &k[..8])); std::fs::write(d.join("llave.bin"), &b[..b.len() - 9]).unwrap(); let n = secret(&d).unwrap(); assert!(n != k && secret(&d) == Some(n) && d.join("llave.anterior.bin").exists());
    let c = lock(&k, "a", b"hola".to_vec()).unwrap(); assert_ne!(c, lock(&k, "a", b"hola".to_vec()).unwrap()); assert_eq!(unlock(&k, "a", c.clone()).unwrap(), b"hola"); assert!(unlock(&k, "b", c.clone()).is_none() && unlock(&n, "a", c.clone()).is_none()); for i in 0..c.len() { let mut x = c.clone(); x[i] ^= 1; assert!(unlock(&k, "a", x).is_none()); assert!(unlock(&k, "a", c[..i].to_vec()).is_none()); }
}
