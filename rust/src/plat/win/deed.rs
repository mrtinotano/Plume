//! Lo que el navegador deja apuntado en Windows, solo cuando la persona lo pide en `about:ajustes`: que sabe abrir webs (para poder elegirlo como predeterminado) y dos accesos directos.
//! Lo hace el lanzador, y siempre para este mismo programa: quien se lo pide no puede decir cuál.
use super::*;
use std::path::{Path, PathBuf};

#[link(name = "user32")] unsafe extern "system" { fn SendMessageTimeoutW(h: H, m: u32, w: usize, l: isize, fl: u32, ms: u32, r: *mut usize) -> isize; }
#[link(name = "kernel32")] unsafe extern "system" { fn QueryFullProcessImageNameW(p: H, fl: u32, b: *mut u16, n: *mut u32) -> i32; }
#[link(name = "advapi32")] unsafe extern "system" {
    fn RegSetKeyValueW(k: H, sub: *const u16, name: *const u16, ty: u32, v: *const u16, n: u32) -> u32; fn RegGetValueW(k: H, sub: *const u16, name: *const u16, fl: u32, ty: *mut u32, v: *mut u16, n: *mut u32) -> u32; fn RegDeleteTreeW(k: H, sub: *const u16) -> u32; fn RegDeleteKeyValueW(k: H, sub: *const u16, name: *const u16) -> u32;
}
/// `HKEY_CURRENT_USER`: solo lo de esta persona.
const MINE: H = -2147483647isize as H; const ID: &str = "PlumeHTML"; const NAME: &str = "Plume";
fn put(at: &str, name: &str, v: &str) -> bool { let v = wide(v); unsafe { RegSetKeyValueW(MINE, wide(at).as_ptr(), wide(name).as_ptr(), 1, v.as_ptr(), v.len() as u32 * 2) == 0 } }
fn get(at: &str, name: &str) -> Option<String> { let mut b = [0u16; 2048]; let mut n = 4096; (unsafe { RegGetValueW(MINE, wide(at).as_ptr(), wide(name).as_ptr(), 2, null_mut(), b.as_mut_ptr(), &mut n) } == 0).then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)])) }
/// ¿Tiene Windows puesto el tema oscuro?
pub fn night() -> bool { let (mut v, mut n) = (1u32, 4); unsafe { RegGetValueW(MINE, wide("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize").as_ptr(), wide("AppsUseLightTheme").as_ptr(), 0x10, null_mut(), &raw mut v as *mut u16, &mut n) == 0 && v == 0 } }

/// `base`: `Software`, o en las pruebas una clave aparte.
fn enlist(base: &str, exe: &str) -> bool {
    let (own, class) = (format!("{base}\\Clients\\StartMenuInternet\\{NAME}"), format!("{base}\\Classes\\{ID}")); let (cap, run, icon) = (format!("{own}\\Capabilities"), format!("\"{exe}\""), format!("{exe},0")); let open = format!("{run} \"%1\""); let (about, kind) = (crate::say::say("Navegador propio, rápido y ligero, con bloqueador de anuncios."), crate::say::say("Página web"));
    let mut l = vec![(own.clone(), "", NAME), (format!("{own}\\DefaultIcon"), "", &icon), (format!("{own}\\shell\\open\\command"), "", &run), (cap.clone(), "ApplicationName", NAME), (cap.clone(), "ApplicationDescription", &about), (cap.clone(), "ApplicationIcon", &icon), (format!("{cap}\\StartMenu"), "StartMenuInternet", NAME),
        (class.clone(), "", &kind), (format!("{class}\\DefaultIcon"), "", &icon), (format!("{class}\\Application"), "ApplicationName", NAME), (format!("{class}\\Application"), "ApplicationIcon", &icon), (format!("{class}\\shell\\open\\command"), "", &open)];
    for (k, n) in [("URLAssociations", "http"), ("URLAssociations", "https"), ("FileAssociations", ".htm"), ("FileAssociations", ".html"), ("FileAssociations", ".pdf")] { l.push((format!("{cap}\\{k}"), n, ID)); }
    l.iter().all(|(k, n, v)| put(k, n, v)) && put(&format!("{base}\\RegisteredApplications"), NAME, &cap)
}
fn delist(base: &str) { unsafe { RegDeleteKeyValueW(MINE, wide(&format!("{base}\\RegisteredApplications")).as_ptr(), wide(NAME).as_ptr()); for k in [format!("Clients\\StartMenuInternet\\{NAME}"), format!("Classes\\{ID}")] { RegDeleteTreeW(MINE, wide(&format!("{base}\\{k}")).as_ptr()); } } }
/// `1`: los enlaces se abren aquí. `0`: está apuntado, falta elegirlo. Vacío: ni eso.
fn state(base: &str, exe: &str) -> &'static str {
    if get(&format!("{base}\\Classes\\{ID}\\shell\\open\\command"), "").is_none_or(|c| !c.to_lowercase().starts_with(&format!("\"{}\"", exe.to_lowercase()))) { return ""; }
    let u = "Software\\Microsoft\\Windows\\Shell\\Associations\\UrlAssociations\\https"; if [format!("{u}\\UserChoiceLatest\\ProgId"), format!("{u}\\UserChoice")].iter().find_map(|k| get(k, "ProgId")).is_some_and(|p| p == ID) { "1" } else { "0" }
}
fn exe() -> String { std::env::current_exe().unwrap_or_default().to_string_lossy().trim_start_matches("\\\\?\\").to_string() }
/// Lo que pide la persona en los ajustes. 1: apuntarse y abrir la ventana de Windows donde se elige; 2: accesos directos; 3: quitarlo todo; 4: otra ventana; 5: una privada.
pub fn setup(what: u64) -> &'static str {
    let e = exe(); let quiet = cfg!(test) || shelf::lab("NAV_MUDO").is_some(); match what {
        1 => { if enlist("Software", &e) { news(); if !quiet { let _ = std::process::Command::new(PathBuf::from(std::env::var_os("SystemRoot").unwrap_or("C:\\Windows".into())).join("explorer.exe")).arg(format!("ms-settings:defaultapps?registeredAppUser={NAME}")).spawn(); } } }
        2 => { let _ = std::process::Command::new(&e).arg("--accesos").spawn(); } 4 | 5 => { static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None); let mut l = LAST.lock().unwrap_or_else(|e| e.into_inner()); if l.is_none_or(|t| t.elapsed().as_millis() > 500) { *l = Some(std::time::Instant::now()); let _ = std::process::Command::new(&e).arg(if what == 5 { "--privada" } else { "--nueva" }).env_remove(nest::PIPE).spawn(); } } 3 => { for f in links() { if std::fs::read(&f).is_ok_and(|b| leads(&b, &e)) { for _ in 0..10 { if std::fs::remove_file(&f).is_ok() { break; } std::thread::sleep(std::time::Duration::from_millis(50)); } } } delist("Software"); news(); } _ => {}
    } state("Software", &e)
}
/// Que Windows se entere ya de que algo ha cambiado. Siempre lo último: el escritorio relee entonces sus iconos, y el que esté leyendo no se puede quitar.
fn news() { unsafe { let f = GetProcAddress(LoadLibraryExW(wide("shell32.dll").as_ptr(), null_mut(), 0x800), c"SHChangeNotify".as_ptr() as *const u8); if !f.is_null() { let f: unsafe extern "system" fn(i32, u32, H, H) = transmute(f); f(0x0800_0000, 0, null_mut(), null_mut()); } } }
/// Los del escritorio y el menú Inicio.
fn links() -> Vec<PathBuf> { let l = [(0xB4BF_CC3A, 0xDB2C, 0x424C, [0xB0, 0x29, 0x7F, 0xE9, 0x9A, 0x87, 0xC6, 0x41]), (0xA77F_5D77, 0x2E2B, 0x44C3, [0xA6, 0xA2, 0xAB, 0xA6, 0x01, 0x05, 0x4A, 0x51])]; match shelf::lab("NAV_ACCESOS") { Some(d) => vec![PathBuf::from(d).join("Plume.lnk")], None => l.iter().filter_map(shelf::known).map(|d| d.join("Plume.lnk")).collect() } }
/// ¿Ese acceso directo es de este programa?
fn leads(b: &[u8], exe: &str) -> bool { let w: Vec<u8> = exe.encode_utf16().flat_map(u16::to_le_bytes).collect(); b.windows(w.len()).any(|x| x == w) }
type Guid = (u32, u16, u16, [u8; 8]);
/// `--accesos`: los crea, en un proceso aparte que solo hace eso.
pub fn make_links() {
    let e = exe(); unsafe {
        let ole = LoadLibraryExW(wide("ole32.dll").as_ptr(), null_mut(), 0x800); let (init, new) = (GetProcAddress(ole, c"CoInitializeEx".as_ptr() as *const u8), GetProcAddress(ole, c"CoCreateInstance".as_ptr() as *const u8)); if init.is_null() || new.is_null() { return; }
        let (init, new): (unsafe extern "system" fn(H, u32) -> i32, unsafe extern "system" fn(*const Guid, H, u32, *const Guid, *mut H) -> i32) = (transmute(init), transmute(new)); init(null_mut(), 2); let com = |a, b| -> Guid { (a, b, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]) };
        let slot = |o: H, k: usize| *(*(o as *const *const H)).add(k); type Text = unsafe extern "system" fn(H, *const u16) -> i32;
        for f in links() {
            let (mut l, mut p) = (null_mut(), null_mut()); if new(&com(0x0002_1401, 0), null_mut(), 1, &com(0x0002_14F9, 0), &mut l) < 0 || l.is_null() { return; }
            let text = |k: usize, s: &str| { let g: Text = transmute(slot(l, k)); g(l, wide(s).as_ptr()); }; text(20, &e); text(9, &Path::new(&e).parent().unwrap_or(Path::new("")).to_string_lossy()); text(7, &crate::say::say("Navegar por la web"));
            let icon: unsafe extern "system" fn(H, *const u16, i32) -> i32 = transmute(slot(l, 17)); icon(l, wide(&e).as_ptr(), 0); let ask: unsafe extern "system" fn(H, *const Guid, *mut H) -> i32 = transmute(slot(l, 0));
            if ask(l, &com(0x10B, 0), &mut p) >= 0 && !p.is_null() { let save: unsafe extern "system" fn(H, *const u16, i32) -> i32 = transmute(slot(p, 6)); save(p, wide(&f.to_string_lossy()).as_ptr(), 1); let free: unsafe extern "system" fn(H) -> u32 = transmute(slot(p, 2)); free(p); } let free: unsafe extern "system" fn(H) -> u32 = transmute(slot(l, 2)); free(l);
        }
    }
}
#[repr(C)] struct Parcel { kind: usize, n: u32, p: *const u16 }
const KIND: usize = 0x4E41_5645;
/// Si ya hay una ventana de este mismo programa, le pasa la dirección. Falso: no la hay, o no la ha cogido.
pub fn hand_over(u: &str) -> bool {
    let me = exe().to_lowercase(); let mut h = null_mut(); let class = wide("NavegadorRust"); unsafe { loop {
        h = FindWindowExW(null_mut(), h, class.as_ptr(), null()); if h.is_null() { return false; } let mut pid = 0; GetWindowThreadProcessId(h, &mut pid); let p = OpenProcess(0x1000, 0, pid); let mut b = [0u16; 1024]; let mut n = 1024; let ok = !p.is_null() && QueryFullProcessImageNameW(p, 0, b.as_mut_ptr(), &mut n) != 0; CloseHandle(p); if !ok || String::from_utf16_lossy(&b[..n as usize]).to_lowercase() != me { continue; }
        AllowSetForegroundWindow(pid); let t = wide(u); let c = Parcel { kind: KIND, n: t.len() as u32 * 2, p: t.as_ptr() }; let mut r = 0; if SendMessageTimeoutW(h, 0x4A, 0, &raw const c as isize, 2, 3000, &mut r) != 0 && r == 1 { return true; }
    } }
}
/// Lo que llega por ahí. Lo puede mandar cualquier programa de esta persona, que también podría abrir el navegador con esa dirección: solo valen las de la web.
pub fn parcel(l: isize) -> Option<String> { unsafe { let c = (l as *const Parcel).as_ref()?; if c.kind != KIND || c.p.is_null() || c.n > 1 << 17 || c.n % 2 != 0 { return None; } let t = String::from_utf16(std::slice::from_raw_parts(c.p, c.n as usize / 2)).ok()?; let t = t.trim_end_matches('\0'); (crate::app::web(t) && !t.contains(|c: char| c.is_control())).then(|| t.to_string()) } }

#[cfg(test)] #[test] fn apuntarse() {
    let b = format!("Software\\NavegadorPrueba{}", std::process::id()); let e = "C:\\Una carpeta\\navegador.exe"; assert_eq!(state(&b, e), ""); assert!(enlist(&b, e)); assert_ne!(state(&b, e), ""); assert_eq!(state(&b, "C:\\otro.exe"), ""); assert_eq!(get(&format!("{b}\\Classes\\{ID}\\shell\\open\\command"), "").unwrap(), "\"C:\\Una carpeta\\navegador.exe\" \"%1\""); let c = get(&format!("{b}\\RegisteredApplications"), NAME).unwrap(); assert_eq!(get(&format!("{c}\\URLAssociations"), "https").unwrap(), ID);
    delist(&b); assert_eq!((state(&b, e), get(&c, "ApplicationName"), get(&format!("{b}\\RegisteredApplications"), NAME)), ("", None, None)); unsafe { RegDeleteTreeW(MINE, wide(&b).as_ptr()); }
    let go = |kind, s: &str| { let t = wide(s); let c = Parcel { kind, n: t.len() as u32 * 2, p: t.as_ptr() }; parcel(&raw const c as isize) }; assert_eq!(go(KIND, "https://uno.example/a?b=ñ").unwrap(), "https://uno.example/a?b=ñ"); for (k, s) in [(1, "https://uno.example"), (KIND, "file:///C:/a.html"), (KIND, "about:datos?borrar"), (KIND, "javascript:1"), (KIND, "--web 1 2")] { assert!(go(k, s).is_none(), "{s}"); } assert!(parcel(0).is_none());
}
