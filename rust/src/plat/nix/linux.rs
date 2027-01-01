//! Linux: dónde están las cosas, el sonido y el arranque.
use super::desk::{Desk, Ev}; use super::nest::{self, Kind}; use crate::plat::lent;
use crate::app::App;
use std::ffi::{CStr, c_int, c_long, c_void};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};

pub const FONTS: [&[&str]; 6] = [&["Liberation Serif", "Tinos", "Noto Serif", "DejaVu Serif", "FreeSerif", "Times New Roman"], &["Liberation Sans", "Arimo", "Noto Sans", "DejaVu Sans", "FreeSans", "Arial"], &["Liberation Mono", "Cousine", "Noto Sans Mono", "DejaVu Sans Mono", "FreeMono"], &["Adwaita Sans", "Inter", "Cantarell", "Ubuntu Sans", "Ubuntu", "Noto Sans", "Liberation Sans", "DejaVu Sans"], &["Comic Neue", "Comic Relief", "Liberation Sans", "DejaVu Sans"], &["Impact", "Anton", "Liberation Sans Narrow", "DejaVu Sans"]];
pub const EMOJI: &str = "Noto Color Emoji";
/** la red y el sonido, en procesos aparte; y cada web, en uno */ pub const INSIDE: bool = false; pub const ALONE: bool = false;
pub const SPARE: &[(u32, u32, &str)] = &[(0, u32::MAX, "DejaVu Sans"), (0, u32::MAX, "Noto Sans"), (0x3000, 0x9FFF, "Noto Sans CJK JP"), (0xAC00, 0xD7AF, "Noto Sans CJK KR"), (0x3000, 0xFFEF, "Noto Sans CJK SC"), (0x590, 0x5FF, "Noto Sans Hebrew"), (0x600, 0x6FF, "Noto Sans Arabic"), (0x900, 0x97F, "Noto Sans Devanagari"), (0xE00, 0xE7F, "Noto Sans Thai"), (0x3000, 0x9FFF, "WenQuanYi Zen Hei"), (0x3000, 0x9FFF, "Droid Sans Fallback"), (0, u32::MAX, "Noto Sans Symbols"), (0, u32::MAX, "Noto Sans Symbols2"), (0, u32::MAX, "Symbola"), (0, u32::MAX, "FreeSans")];
pub fn font_dirs() -> Vec<PathBuf> { let mut l: Vec<PathBuf> = vec!["/usr/share/fonts".into(), "/usr/local/share/fonts".into(), "/run/host/fonts".into()]; if let Some(h) = std::env::var_os("HOME") { l.push(Path::new(&h).join(".local/share/fonts")); l.push(Path::new(&h).join(".fonts")); } l }
unsafe extern "C" { fn syscall(n: c_long, ...) -> c_long; fn ftruncate(f: c_int, n: i64) -> c_int; #[cfg(not(target_env = "musl"))] fn malloc_trim(n: usize) -> c_int; }
#[cfg(target_arch = "x86_64")] const MEMFD: c_long = 319; #[cfg(target_arch = "aarch64")] const MEMFD: c_long = 279;
/// Memoria para repartir entre procesos. Nadie la puede encoger después: si no, quien la mirara se caería.
pub(super) fn shared(n: usize) -> Option<std::fs::File> { unsafe extern "C" { fn fcntl(f: c_int, c: c_int, ...) -> c_int; } unsafe { let f = syscall(MEMFD, c"plume".as_ptr(), 3u32) as c_int; if f < 0 { return None; } let f: std::fs::File = OwnedFd::from_raw_fd(f).into(); (ftruncate(f.as_raw_fd(), n as i64) == 0 && fcntl(f.as_raw_fd(), 1033, 7 as c_int) == 0).then_some(f) } }
pub fn trim() { #[cfg(not(target_env = "musl"))] unsafe { malloc_trim(0); } }
pub fn private_bytes() -> usize { std::fs::read_to_string("/proc/self/statm").ok().and_then(|s| { let v: Vec<usize> = s.split(' ').filter_map(|n| n.trim().parse().ok()).collect(); Some((v.get(1)? - v.get(2)?) * 4096) }).unwrap_or(0) }
pub(super) use super::ssl::tls; pub(super) fn tls_ready() { super::ssl::ready(); }
/// Ya en el proceso nuevo: que no sobreviva al lanzador.
pub(super) fn tied() { unsafe extern "C" { fn prctl(what: c_int, ...) -> c_int; } unsafe { prctl(1, 9 as c_long, 0 as c_long, 0 as c_long, 0 as c_long); } }
/// Este mismo programa, aunque lo hayan cambiado por otro más nuevo mientras está abierto.
pub(super) fn exe() -> Option<PathBuf> { Some("/proc/self/exe".into()) }
/// Entra en la caja que le toca a cada proceso (ver `cage.rs`).
pub(super) fn cage(k: Kind) -> bool {
    let at = |l: &[&str]| l.iter().map(PathBuf::from).collect::<Vec<_>>(); let under = |k: &str, l: &[&str]| std::env::var_os(k).map_or(vec![], |h| l.iter().map(|d| Path::new(&h).join(d)).collect::<Vec<_>>());
    let mut read = at(&["/etc", "/usr", "/lib", "/lib64", "/run", "/nix", "/gnu", "/var/lib/ca-certificates", "/opt", "/proc/self"]); let mut write = vec![]; match k { Kind::Voice => { read.extend(under("HOME", &[".config/pulse", ".config/pipewire", ".asoundrc", ".pulse-cookie"])); read.extend(at(&["/proc", "/sys/devices/system/cpu"])); write = at(&["/dev/snd", "/dev/shm", "/dev/null"]); write.extend(under("XDG_RUNTIME_DIR", &["."])); } Kind::Net => read.extend(["/etc/resolv.conf", "/etc/hosts", "/etc/nsswitch.conf"].iter().filter_map(|f| std::fs::canonicalize(f).ok())), Kind::Window => { read = super::font_dirs(); read.extend([home(), "/proc/self".into(), "/etc/localtime".into(), "/usr/share/zoneinfo".into()]); } _ => {} }
    super::cage::cage(k, &read, &write)
}

// ---------- sonido ----------
type P = *mut c_void;
#[derive(Clone, Copy)] struct Alsa { open: unsafe extern "C" fn(*mut P, *const std::ffi::c_char, c_int, c_int) -> c_int, set: unsafe extern "C" fn(P, c_int, c_int, u32, u32, c_int, u32) -> c_int, write: unsafe extern "C" fn(P, *const c_void, u64) -> c_long, avail: unsafe extern "C" fn(P) -> c_long, delay: unsafe extern "C" fn(P, *mut c_long) -> c_int, recover: unsafe extern "C" fn(P, c_int, c_int) -> c_int, close: unsafe extern "C" fn(P) -> c_int }
/// El altavoz, por ALSA, que es por donde entran también PulseAudio y PipeWire. Una décima de segundo en cola.
pub struct Speaker { h: P, f: Alsa, sent: u64, rate: u32 }
unsafe impl Send for Speaker {}
fn alsa() -> Option<Alsa> { static A: std::sync::OnceLock<Option<Alsa>> = std::sync::OnceLock::new(); *A.get_or_init(|| { let l = super::library(&[c"libasound.so.2"])?; fn f<F: Copy>(l: P, n: &CStr) -> Option<F> { unsafe { super::entry(l, n) } } Some(Alsa { open: f(l, c"snd_pcm_open")?, set: f(l, c"snd_pcm_set_params")?, write: f(l, c"snd_pcm_writei")?, avail: f(l, c"snd_pcm_avail_update")?, delay: f(l, c"snd_pcm_delay")?, recover: f(l, c"snd_pcm_recover")?, close: f(l, c"snd_pcm_close")? }) }) }
/// Se busca antes de entrar en la caja.
pub(super) fn sound_ready() { alsa(); }
impl Speaker {
    pub fn open(rate: u32) -> Option<Speaker> { let f = alsa()?; let mut h = std::ptr::null_mut(); unsafe { if (f.open)(&mut h, c"default".as_ptr(), 0, 1) < 0 || h.is_null() { return None; } if (f.set)(h, 2, 3, 2, rate, 1, 100_000) < 0 { (f.close)(h); return None; } } Some(Speaker { h, f, sent: 0, rate }) }
    pub fn room(&self) -> bool { let n = unsafe { (self.f.avail)(self.h) }; n < 0 || n as u32 >= self.rate / 50 }
    pub fn put(&mut self, b: &[[i16; 2]]) { let mut at = 0; for _ in 0..20 { if at >= b.len() { break; } let n = unsafe { (self.f.write)(self.h, b[at..].as_ptr() as P, (b.len() - at) as u64) }; if n >= 0 { at += n as usize; } else if n == -11 { std::thread::sleep(std::time::Duration::from_millis(5)); } else if unsafe { (self.f.recover)(self.h, n as c_int, 1) } < 0 { break; } } self.sent += b.len() as u64; }
    /// Muestras que han salido ya.
    pub fn played(&self) -> u64 { let mut d = 0; if unsafe { (self.f.delay)(self.h, &mut d) } < 0 { d = 0; } self.sent.saturating_sub(d.max(0) as u64) }
}
impl Drop for Speaker { fn drop(&mut self) { unsafe { (self.f.close)(self.h); } } }

// ---------- el escritorio ----------
fn run(prog: &str, args: &[&str]) -> Option<std::process::Child> { std::process::Command::new(prog).args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn().ok() }
/// Arranca algo y se olvida, sin dejarlo a medio enterrar.
fn launch(prog: &str, args: &[&str]) { if let Some(mut c) = run(prog, args) { let _ = std::thread::Builder::new().stack_size(64 << 10).spawn(move || c.wait()); } }
fn in_home(d: &str) -> Option<PathBuf> { Some(Path::new(&std::env::var_os("HOME")?).join(d)) }
/// La carpeta Descargas de la persona, se llame como se llame en su idioma.
pub fn folder() -> Option<PathBuf> {
    if let Some(d) = lent::lab("NAV_DESCARGAS") { return Some(d.into()); } let conf = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| in_home(".config"))?; let own = std::fs::read_to_string(conf.join("user-dirs.dirs")).ok().and_then(|t| t.lines().find_map(|l| { let v = l.trim().strip_prefix("XDG_DOWNLOAD_DIR=\"")?.strip_suffix('"')?; match v.strip_prefix("$HOME/") { Some(r) if !r.is_empty() => in_home(r), _ => Some(PathBuf::from(v)).filter(|p| p.is_absolute()) } })); own.or_else(|| in_home("Downloads"))
}
/// En Linux un archivo recién descargado no se puede ejecutar hasta que la persona lo marca: no hace falta más aviso.
pub fn stamp(_: &Path, _: &std::fs::File) {}
pub fn reveal(f: &Path) { let uri = format!("array:string:file://{}", f.to_string_lossy().bytes().map(|b| if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect::<String>()); let ok = run("dbus-send", &["--session", "--print-reply", "--reply-timeout=2000", "--dest=org.freedesktop.FileManager1", "/org/freedesktop/FileManager1", "org.freedesktop.FileManager1.ShowItems", &uri, "string:"]).and_then(|mut c| c.wait().ok()).is_some_and(|s| s.success()); if !ok && let Some(d) = f.parent() { launch("xdg-open", &[&d.to_string_lossy()]); } }
/// Un documento nuestro, con el programa de la persona.
pub(super) fn view(f: &Path) { if lent::lab("NAV_MUDO").is_none() { launch("xdg-open", &[&f.to_string_lossy()]); } }
/// El cuadro de elegir archivos del escritorio. Lo elegido llega luego, separado por ceros. Falso: no hay ninguno.
pub(super) fn choose(many: bool, kinds: &str, who: &str, done: Box<dyn FnOnce(String) + Send>) -> bool {
    if let Some(l) = lent::lab("NAV_ELEGIR") { done(l.to_string_lossy().replace('|', "\0")); return true; } let title = format!("{}{}{who}", crate::say::say("Elegir archivos"), if who.is_empty() { "" } else { ": " }); let kinds = if kinds.chars().all(|c| c.is_ascii_alphanumeric() || "*.;".contains(c)) { kinds.replace(';', " ") } else { String::new() }; let all = crate::say::say("Todos los archivos"); let fine = crate::say::say("Los que valen");
    let mut z = vec!["--file-selection".to_string(), format!("--title={title}"), "--separator=\n".into()]; if many { z.push("--multiple".into()); } if !kinds.is_empty() { z.push(format!("--file-filter={fine} | {kinds}")); } z.push(format!("--file-filter={all} | *")); let mut k = vec!["--title".to_string(), title, "--getopenfilename".into(), ".".into(), if kinds.is_empty() { format!("*|{all}") } else { format!("{kinds}|{fine}\n*|{all}") }]; if many { k.extend(["--multiple".into(), "--separate-output".into()]); }
    let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("KDE")); let mut l = [("zenity", z), ("kdialog", k)]; if kde { l.reverse(); }
    for (p, a) in l { if let Ok(mut c) = std::process::Command::new(p).args(a).stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).spawn() { return std::thread::Builder::new().stack_size(64 << 10).spawn(move || { let mut s = String::new(); if let Some(o) = c.stdout.take() { let _ = std::io::Read::read_to_string(&mut std::io::Read::take(o, 1 << 20), &mut s); } let _ = c.wait(); done(s.trim_end_matches('\n').replace('\n', "\0")); }).is_ok(); } } false
}
/// Que la persona demuestre que el equipo es suyo, con el cuadro de contraseña de su escritorio (el de `pkexec`, que aquí no ejecuta nada). Falso: no lo hay.
pub(super) fn prove(done: Box<dyn FnOnce(bool) + Send>) -> bool { let Some(mut c) = run("pkexec", &["--disable-internal-agent", "/bin/true"]) else { return false }; std::thread::Builder::new().stack_size(64 << 10).spawn(move || done(c.wait().is_ok_and(|s| s.success()))).is_ok() }
const ENTRY: &str = "plume.desktop"; const KINDS: [&str; 5] = ["x-scheme-handler/http", "x-scheme-handler/https", "text/html", "application/xhtml+xml", "application/pdf"];
/// Lo que pide la persona en los ajustes: los mismos números y las mismas respuestas que en Windows. Aquí, apuntarse y el acceso directo son el mismo archivo, el que pone el navegador entre los programas.
pub(super) fn setup(what: u64) -> &'static str {
    let Some(data) = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| in_home(".local/share")) else { return "" }; let (file, pic) = (data.join("applications").join(ENTRY), data.join("icons/hicolor/scalable/apps/plume.svg")); let me = std::env::current_exe().unwrap_or_default().to_string_lossy().into_owned();
    let enlist = || { let _ = std::fs::create_dir_all(file.parent().unwrap()); let _ = std::fs::create_dir_all(pic.parent().unwrap()); let _ = std::fs::write(&pic, include_bytes!("../../datos/pluma.svg")); let q = me.replace('\\', "\\\\").replace('"', "\\\"").replace('`', "\\`").replace('$', "\\$").replace('%', "%%"); std::fs::write(&file, format!("[Desktop Entry]\nType=Application\nName=Plume\nGenericName=Web Browser\nComment={}\nExec=\"{q}\" %u\nIcon=plume\nTerminal=false\nCategories=Network;WebBrowser;\nStartupWMClass=Plume\nMimeType={};\nActions=new;private;\n\n[Desktop Action new]\nName={}\nExec=\"{q}\" --nueva\n\n[Desktop Action private]\nName={}\nExec=\"{q}\" --privada\n", crate::say::say("Navegador propio, rápido y ligero, con bloqueador de anuncios."), KINDS.join(";"), crate::say::say("Ventana nueva"), crate::say::say("Ventana privada"))).is_ok() };
    match what { 1 => if enlist() && lent::lab("NAV_MUDO").is_none() { launch("update-desktop-database", &[&file.parent().unwrap().to_string_lossy()]); for k in &KINDS[..3] { let _ = run("xdg-mime", &["default", ENTRY, k]).and_then(|mut c| c.wait().ok()); } }, 2 => { enlist(); } 3 => if std::fs::read_to_string(&file).is_ok_and(|t| t.contains(&me)) { let _ = (std::fs::remove_file(&file), std::fs::remove_file(&pic)); }, 4 | 5 => launch(&me, &[if what == 5 { "--privada" } else { "--nueva" }]), _ => {} }
    if !file.exists() { return ""; } let ours = std::process::Command::new("xdg-mime").args(["query", "default", KINDS[1]]).stderr(std::process::Stdio::null()).output().is_ok_and(|o| o.stdout.starts_with(ENTRY.as_bytes())); if ours { "1" } else { "0" }
}

// ---------- arranque ----------
/// Donde se guarda lo de la persona: la carpeta que Linux tiene para eso o, si `datos` está junto al programa, allí mismo.
fn home() -> PathBuf { let exe = std::env::current_exe().unwrap_or_default(); let by = exe.parent().unwrap_or(Path::new(".")); if by.join("datos").is_dir() { return by.into(); } std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| in_home(".local/share")).map_or_else(|| by.into(), |d| d.join("plume")) }
pub fn main() {
    let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect(); let shot = args.len() > 3 && args[1] == "--shot"; if !shot && !lent::LAB { std::panic::set_hook(Box::new(|_| {})); }
    if let Ok(l) = std::env::var("NAV_IDIOMA") { crate::say::set(&l); } if nest::role(&args) { std::process::exit(0); }
    let dir = home(); let marks = args.iter().skip(1).take_while(|a| matches!(&a[..], "--local" | "--privada" | "--nueva")).count(); let marked = |m: &str| args[1..1 + marks].iter().any(|a| a == m); let open = args.get(1 + marks).cloned(); let line = std::env::var(nest::PIPE).ok().and_then(|n| n.parse().ok()).and_then(crate::plat::given);
    if shot { crate::say::set("es"); let n = |i: usize, d: i32| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(d); let mut a = App::new(&dir, true); a.set_size(n(4, 1280), n(5, 900)); a.net_near(); std::process::exit(a.shot(&args[2], &args[3], n(6, 0) as f32)); }
    let Some(line) = line else {   // el que abre la persona es el lanzador
        let tongue = std::fs::read_to_string(dir.join("datos/ajustes.txt")).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("idioma=")).map(String::from)); crate::say::set(&tongue.unwrap_or_else(|| crate::say::of_name(&["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())).unwrap_or_default()).into()));
        if marks == 0 && let Some(u) = open.as_deref().filter(|u| crate::app::web(u)) && super::x11::hand_over(u) { return; } let _ = std::fs::create_dir_all(&dir); unsafe { std::env::set_var("NAV_IDIOMA", crate::say::code()); } let Ok((a, b)) = std::os::unix::net::UnixStream::pair() else { return };
        let mut c = std::process::Command::new("/proc/self/exe"); c.args(&args[1..]).env(nest::PIPE, b.as_raw_fd().to_string()); nest::hatch(&mut c, vec![b.as_raw_fd()], 0); let Ok(mut c) = c.spawn() else { return }; drop((b, c.stdin.take())); nest::attend(&dir, a, open.as_deref().and_then(lent::Loan::new)); std::process::exit(c.wait().ok().and_then(|s| s.code()).unwrap_or(1));
    };
    unsafe { std::env::remove_var(nest::PIPE); } let Some(mut x) = super::x11::X::open(!marked("--privada")) else { eprintln!("Plume: no display (DISPLAY is not set, or it refuses the connection)."); std::process::exit(1) }; let Some(mut hand) = nest::Hand::new(OwnedFd::from(line).into()) else { return };
    crate::kept::by(hand.scribe(&dir)); *crate::net::LENDER.lock().unwrap() = Some(hand.lender()); let bell = super::bell(); let safe = cage(Kind::Window);   // el timbre, antes: desde dentro ya no se crea nada
    crate::paint::keep_index(&dir); let mut app = App::new(&dir, false); if marked("--privada") { app.go_private(); } app.split_by(Box::new(hand));
    x.show(); let (w, h, dpi, fd) = (x.w, x.h, x.dpi, x.fd()); let x = std::rc::Rc::new(std::cell::RefCell::new(x)); let mut d = Desk::new(app, Box::new(super::x11::View(x.clone())), lent::lab("NAV_DEDOS").is_some()); let mut down = false;
    d.on(Ev::Size(w, h, dpi)); d.act(|a| a.begin(open.as_deref())); if !safe { d.act(App::loose); } d.run(); d.act(App::warm); let ring = bell.as_ref().map_or(-1, |b| b.as_raw_fd()); let mut next = Some(std::time::Duration::ZERO);
    while !d.gone && !x.borrow().dead_line {
        let on = super::wait(&[fd, ring], if x.borrow().evs.is_empty() { next } else { Some(std::time::Duration::ZERO) }); let mut evs = vec![]; { let mut x = x.borrow_mut(); for b in x.take() { x.heard(&b, &mut evs); } } for mut e in evs { if d.touch { e = match e { Ev::Down(x, y, 0, _) => { down = true; Ev::Touch(0, 0, x, y) } Ev::Move(x, y) if down => Ev::Touch(1, 0, x, y), Ev::Up(x, y, 0, _) => { down = false; Ev::Touch(2, 0, x, y) } e => e }; } d.on(e); if d.gone { break; } }   // en las pruebas, el ratón hace de dedo
        if on[1] && bell.as_ref().is_some_and(super::rung) { d.on(Ev::Net); } next = d.run();
    }
    d.act(App::bye); std::process::exit(0);
}
