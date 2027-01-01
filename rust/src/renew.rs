//! Cambiarse por una versión nueva. Con cada una se publica un papel firmado que dice qué archivo es el de cada sistema y su huella. La ventana lo baja todo y lo deja en `FILE`, pero quien lo pone es el lanzador, que lo
//! comprueba otra vez él mismo justo antes: que lo ha firmado quien hace Plume, que es para este sistema, que es más nueva que esta y que no le falta ni le sobra un byte. Ni GitHub, ni quien esté en medio, ni una ventana atacada pueden colar otra cosa.
//! La clave es la misma con la que se firma la aplicación de Android (`tools/sign.py`); aquí solo está su mitad pública. Sin ella, esto no existe.
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Cómo se llama este sistema en el papel.
pub const HERE: &str = if cfg!(windows) { "windows-x64" } else if cfg!(target_os = "macos") { "macos" } else if cfg!(target_os = "ios") { "ios" } else if cfg!(target_os = "android") { "android" } else if cfg!(target_arch = "aarch64") { "linux-arm64" } else { "linux-x64" };
pub const SITE: &str = "https://github.com/mrtinotano/Plume/releases"; /** el papel */ pub const PAPER: &str = "update.txt"; /** lo bajado: el papel, con lo que ocupa delante, y el archivo detrás */ pub const FILE: &str = "datos/nueva.dat";
const NOW: &str = env!("CARGO_PKG_VERSION");
/// Lo que trae la versión nueva para este sistema.
#[derive(Clone, Debug, PartialEq)] pub struct News { pub v: String, pub file: String, size: usize, sum: String }

fn hex(s: &str) -> Vec<u8> { s.trim().as_bytes().chunks(2).map_while(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect() }
#[cfg(test)] fn key() -> Vec<u8> { hex(tests::KEY) }
#[cfg(not(test))] fn key() -> Vec<u8> { match crate::plat::lent::lab("NAV_LLAVE") { Some(k) => hex(&k.to_string_lossy()), None => hex(include_str!("datos/firma.txt")) } }
/// ¿Puede cambiarse a sí mismo? Lo que viene de una tienda, no: lo hace ella.
pub fn on() -> bool { std::env::var_os("NAV_TIENDA").is_none() && !key().is_empty() }
/// RSA con SHA-256 (PKCS#1 v1.5). Se compara entero con lo que tiene que salir: sin leer nada de dentro no hay por dónde engañarlo.
fn signed(text: &[u8], sign: &[u8], key: &[u8]) -> bool {
    const HEAD: [u8; 19] = [0x30, 0x31, 0x30, 0x0D, 6, 9, 0x60, 0x86, 0x48, 1, 0x65, 3, 4, 2, 1, 5, 0, 4, 0x20]; if key.len() < 256 || sign.len() != key.len() || sign >= key { return false; }
    let mut want = vec![0xFF; key.len()]; (want[0], want[1]) = (0, 1); let at = key.len() - 52; want[at] = 0; want[at + 1..at + 20].copy_from_slice(&HEAD); want[at + 20..].copy_from_slice(&crate::crypt::hash(256, text)); crate::js::big::power65537(sign, key) == want
}
fn num(v: &str) -> Option<[u32; 3]> { let mut l = v.split('.').map(|n| n.parse().ok()); let r = [l.next()??, l.next()??, l.next()??]; l.next().is_none().then_some(r) }
/// Lee el papel. `Err`: no es de fiar; nada: ya se tiene esa, o no la hay para este sistema.
pub fn read(b: &[u8]) -> Result<Option<News>, ()> { read_by(b, &key(), HERE, NOW) }
fn read_by(b: &[u8], key: &[u8], here: &str, now: &str) -> Result<Option<News>, ()> {
    let b = b.strip_suffix(b"\n").unwrap_or(b); let at = b.iter().rposition(|&c| c == b'\n').ok_or(())? + 1; let (text, sign) = b.split_at(at); let s = |b| std::str::from_utf8(b).map_err(|_| ()); if !signed(text, &hex(s(sign)?), key) { return Err(()); }
    let mut l = s(text)?.lines(); let v = l.next().and_then(|l| l.strip_prefix("plume ")).ok_or(())?; if num(v).ok_or(())? <= num(now).ok_or(())? { return Ok(None); }
    let Some(l) = l.find_map(|l| l.strip_prefix(here)?.strip_prefix(' ')) else { return Ok(None) }; let c: Vec<&str> = l.split(' ').collect(); let &[file, size, sum] = &c[..] else { return Err(()) }; Ok(Some(News { v: v.into(), file: file.into(), size: size.parse().map_err(|_| ())?, sum: sum.into() }))
}
/// Lo que se deja en `FILE`.
pub fn pack(paper: &[u8], file: &[u8]) -> Vec<u8> { [format!("{}\n", paper.len()).as_bytes(), paper, file].concat() }
/// Y al revés: solo si todo cuadra. Da también dónde empieza el archivo.
fn open<'a>(b: &'a [u8], read: &dyn Fn(&[u8]) -> Result<Option<News>, ()>) -> Option<(News, &'a [u8], usize)> {
    let k = b.iter().take(8).position(|&c| c == b'\n')?; let n: usize = std::str::from_utf8(&b[..k]).ok()?.parse().ok()?; let (paper, f) = b[k + 1..].split_at_checked(n)?; let w = read(paper).ok()??;
    (f.len() == w.size && crate::crypt::hash(256, f) == hex(&w.sum)).then_some((w, f, k + 1 + n))
}

// ---------- en el lanzador ----------
/// Mientras haya una ventana de este programa, su lanzador tiene cogido este archivo a medias con los de las demás. Solo se cambia quien lo puede coger entero: los procesos de las webs se abren del mismo archivo, y si cambiara debajo se mezclarían dos versiones.
static USING: Mutex<Option<std::fs::File>> = Mutex::new(None);
/// Al acabar, que se abra otra vez.
static AGAIN: AtomicBool = AtomicBool::new(false);
/// El programa: su archivo o, en el Mac, su carpeta `.app`.
fn me() -> Option<PathBuf> { let e = std::env::current_exe().ok()?; if cfg!(target_os = "macos") { e.ancestors().nth(3).filter(|a| a.extension().is_some_and(|x| x == "app")).map(Into::into) } else { Some(e) } }
/// El nombre que lleva al lado mientras se cambia.
fn side(f: &Path, what: &str) -> PathBuf { f.with_file_name(format!("{}.{what}", f.file_name().unwrap_or_default().to_string_lossy())) }
/// Lo primero que hace el lanzador. Falso: otro lo estaba cambiando ahora mismo, y este ya es el viejo.
pub fn start(dir: &Path) -> bool {
    let d = dir.join("datos"); let _ = std::fs::create_dir_all(&d); let Ok(f) = std::fs::OpenOptions::new().read(true).append(true).create(true).open(d.join("uso")) else { return true }; let free = !matches!(f.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock)); if !free { let _ = f.lock_shared(); }
    *USING.lock().unwrap_or_else(|e| e.into_inner()) = Some(f); free
}
/// ¿No hay más ventanas que esta? Si es que sí, ya no se puede abrir ninguna hasta que acabe.
fn alone() -> bool { let l = USING.lock().unwrap_or_else(|e| e.into_inner()); let Some(f) = &*l else { return false }; let _ = f.unlock(); f.try_lock().is_ok() || { let _ = f.lock_shared(); false } }
pub const BAD: u64 = 0; pub const GOOD: u64 = 1; pub const OTHERS: u64 = 2; pub const GO: u64 = 3; pub const FIXED: u64 = 4;
/// Lo que pregunta la ventana: si lo que ha dejado vale y, con `leave`, si puede cerrarse ya para que se ponga. `FIXED`: aquí no se puede escribir.
pub fn ask(dir: &Path, leave: bool) -> u64 {
    if leave { if !alone() { return OTHERS; } AGAIN.store(true, Ordering::Relaxed); return GO; } if !std::fs::read(dir.join(FILE)).is_ok_and(|b| open(&b, &read).is_some()) { return BAD; }
    let Some(t) = me().filter(|_| cfg!(not(target_os = "android"))).map(|m| side(&m, "prueba")) else { return if cfg!(target_os = "android") { GOOD } else { FIXED } }; let ok = std::fs::write(&t, b"").is_ok(); let _ = std::fs::remove_file(t); if ok { GOOD } else { FIXED }
}
/// Dónde empieza el archivo dentro de lo bajado: en Android lo pone el sistema.
#[cfg(target_os = "android")] pub fn inner(dir: &Path) -> Option<usize> { open(&std::fs::read(dir.join(FILE)).ok()?, &read).map(|o| o.2) }
/// Lo último: la ventana ya no está. Si hay una versión nueva esperando y nadie más usa esta, se pone; y se abre otra vez si lo ha pedido la persona.
pub fn finish(dir: &Path) {
    let Some(me) = me() else { return }; let old = side(&me, "anterior"); let _ = if old.is_dir() { std::fs::remove_dir_all(&old) } else { std::fs::remove_file(&old) }; let f = dir.join(FILE);
    if f.exists() && alone() { if let Some(l) = std::fs::read(&f).ok().and_then(|b| crate::ext::unpack(open(&b, &read)?.1)) { swap(&me, l); } let _ = std::fs::remove_file(&f); }
    *USING.lock().unwrap_or_else(|e| e.into_inner()) = None; if AGAIN.load(Ordering::Relaxed) { again(&me); }
}
/// Abre el programa que haya ahora en ese sitio.
pub fn again(me: &Path) { use std::process::Command; let _ = if cfg!(target_os = "macos") { Command::new("/usr/bin/open").arg("-n").arg(me).spawn() } else { Command::new(me).env_remove("NAV_TUBO").spawn() }; }
/// Si empezó mientras se cambiaba: que siga el nuevo, con lo mismo que le pidieron a este.
pub fn redo() { if let Some(m) = me() { if cfg!(target_os = "macos") { again(&m); } else { let _ = std::process::Command::new(m).args(std::env::args_os().skip(1)).spawn(); } } }
fn write(f: &Path, b: &[u8]) -> bool { let _ = f.parent().map(std::fs::create_dir_all); std::fs::write(f, b).is_ok() && { #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(f, std::fs::Permissions::from_mode(0o755)); } true } }
fn mv(a: &Path, b: &Path) -> bool { for _ in 0..20 { if std::fs::rename(a, b).is_ok() { return true; } std::thread::sleep(Duration::from_millis(50)); } false }   // el antivirus puede tenerlo cogido un momento
/// Cambia el programa por el de `l`, que es lo que trae el zip. O se pone el nuevo o se queda el de antes: el viejo solo se aparta cuando el otro ya está escrito, y vuelve a su sitio si algo falla.
fn swap(me: &Path, l: Vec<(String, Vec<u8>)>) -> bool {
    let (new, old) = (side(me, "nuevo"), side(me, "anterior")); let l: Vec<(&str, &Vec<u8>)> = l.iter().filter_map(|(n, b)| Some((n.split_once('/')?.1, b))).filter(|f| !f.0.is_empty() && !f.0.ends_with('/')).collect();
    let put = || { let ok = mv(me, &old) && (mv(&new, me) || { mv(&old, me); false }); if !ok { let _ = if new.is_dir() { std::fs::remove_dir_all(&new) } else { std::fs::remove_file(&new) }; } ok };
    if cfg!(target_os = "macos") { let _ = std::fs::remove_dir_all(&new); return l.iter().any(|f| f.0 == "Contents/MacOS/Plume") && l.iter().all(|(n, b)| write(&new.join(n), b)) && put(); }
    let (Some(dir), Some((_, exe))) = (me.parent(), l.iter().find(|f| matches!(f.0, "Plume.exe" | "plume"))) else { return false }; if !write(&new, exe) || !put() { return false; }
    // lo demás que trae, en Windows: las listas y las extensiones. Las que la persona ha quitado no vuelven
    // límite: si había puesto al día las listas después de salir esta versión, vuelven a las de ella hasta la próxima vez que lo haga
    for (n, b) in l { let p: Vec<&str> = n.split('/').collect(); if matches!(p[0], "Plume.exe" | "plume" | "datos") || p[0] == "extensiones" && !p.get(1).is_some_and(|e| dir.join("extensiones").join(e).is_dir()) { continue; } let f = dir.join(n); if write(&side(&f, "nuevo"), b) && !mv(&side(&f, "nuevo"), &f) { let _ = std::fs::remove_file(side(&f, "nuevo")); } } true
}

#[cfg(test)] pub mod tests {
    use super::*;
    /// Una clave solo para probar, y un papel firmado con ella por `tools/sign.py`.
    pub const KEY: &str = include_str!("datos/prueba_firma.txt"); pub const PAPER: &[u8] = include_bytes!("datos/prueba_papel.txt");
    fn by(b: &[u8]) -> Result<Option<News>, ()> { read_by(b, &hex(KEY), "linux-x64", "0.4.0") }
    /// Solo vale lo firmado, entero y más nuevo.
    #[test] fn papel_firmado() {
        let w = by(PAPER).unwrap().unwrap(); assert_eq!((&w.v[..], &w.file[..], w.size), ("9.1.0", "update-linux-x64.zip", 4)); let k = hex(KEY); let r = |here: &str, now: &str| read_by(PAPER, &k, here, now); assert!(r("macos", "9.0.99").unwrap().is_some()); for (h, n) in [("linux-x64", "9.1.0"), ("linux-x64", "10.0.0"), ("linux", "0.1.0"), ("amiga", "0.1.0")] { assert_eq!(r(h, n), Ok(None), "{h} {n}"); }
        for i in (0..PAPER.len() - 1).step_by(7) { let mut x = PAPER.to_vec(); x[i] ^= 1; assert!(by(&x).is_err(), "{i}"); } for b in [&b""[..], b"\n", b"plume 9.9.9\n", b"plume 9.9.9\n00\n"] { assert!(by(b).is_err()); } let mut o = k.clone(); o[0] ^= 0x40; assert!(read_by(PAPER, &o, "linux-x64", "0.4.0").is_err() && read_by(PAPER, &[], "linux-x64", "0.4.0").is_err());
        let p = pack(PAPER, b"hola"); let (_, f, at) = open(&p, &by).unwrap(); assert_eq!((f, &p[at..]), (&b"hola"[..], &b"hola"[..])); for b in [pack(PAPER, b"holo"), pack(PAPER, b"hola "), pack(PAPER, b""), p[1..].to_vec(), p[..40].to_vec(), b"999\nx".to_vec(), vec![]] { assert!(open(&b, &by).is_none()); }
        assert!(num("1.2").is_none() && num("1.2.3.4").is_none() && num("1.2.x").is_none() && num("0.10.0") > num("0.9.9"));
    }
    /// Se pone el nuevo y se aparta el viejo; lo que es de la persona no se toca.
    #[test] fn cambio_de_version() {
        let d = crate::tests::dir("cambio"); let _ = std::fs::remove_dir_all(&d); let rd = |f: &str| std::fs::read_to_string(d.join(f)).unwrap_or("-".into()); let mk = |f: &str, t: &str| { let f = d.join(f); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(f, t).unwrap(); }; let z = |l: &[(&str, &str)]| l.iter().map(|(a, b)| (a.to_string(), b.as_bytes().to_vec())).collect::<Vec<_>>();
        if cfg!(target_os = "macos") { mk("Plume.app/Contents/MacOS/Plume", "1"); mk("Plume.app/Contents/sobra", "x"); assert!(!swap(&d.join("Plume.app"), z(&[("Plume.app/Contents/x", "2")])) && rd("Plume.app/Contents/MacOS/Plume") == "1"); assert!(swap(&d.join("Plume.app"), z(&[("Plume.app/Contents/MacOS/", ""), ("Plume.app/Contents/MacOS/Plume", "2")]))); assert_eq!((rd("Plume.app/Contents/MacOS/Plume"), rd("Plume.app/Contents/sobra"), rd("Plume.app.anterior/Contents/MacOS/Plume")), ("2".into(), "-".into(), "1".into())); return; }
        for (f, t) in [("mio.exe", "1"), ("datos/ajustes.txt", "mío"), ("extensiones/uno/a.js", "1"), ("listas/l.txt", "1")] { mk(f, t); } let me = d.join("mio.exe"); assert!(!swap(&me, z(&[("Plume/otro", "2")])) && rd("mio.exe") == "1");
        assert!(swap(&me, z(&[("Plume/", ""), ("Plume/Plume.exe", "2"), ("Plume/datos/ajustes.txt", "no"), ("Plume/extensiones/uno/a.js", "2"), ("Plume/extensiones/dos/a.js", "2"), ("Plume/listas/l.txt", "2"), ("Plume/LICENSE", "2")])));
        for (f, t) in [("mio.exe", "2"), ("mio.exe.anterior", "1"), ("Plume.exe", "-"), ("datos/ajustes.txt", "mío"), ("extensiones/uno/a.js", "2"), ("extensiones/dos/a.js", "-"), ("listas/l.txt", "2"), ("LICENSE", "2"), ("listas/l.txt.nuevo", "-"), ("mio.exe.nuevo", "-")] { assert_eq!(rd(f), t, "{f}"); }
    }
    /// Con otra ventana abierta no se cambia nada.
    #[test] fn nadie_mas() {
        let d = crate::tests::dir("nadie"); let _ = std::fs::remove_dir_all(&d); assert!(start(&d)); let o = std::fs::File::open(d.join("datos/uso")).unwrap(); o.lock_shared().unwrap(); assert!(!alone()); assert_eq!(ask(&d, true), OTHERS); o.unlock().unwrap(); assert!(alone()); assert!(matches!(o.try_lock_shared(), Err(std::fs::TryLockError::WouldBlock))); assert_eq!(ask(&d, false), BAD); *USING.lock().unwrap() = None; assert!(o.try_lock_shared().is_ok());
    }
}
