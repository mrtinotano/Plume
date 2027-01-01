//! Solo en la versión de laboratorio: un intruso dentro de cada proceso. Tiene todo lo que tendría quien se hubiera hecho con él, intenta lo que intentaría y apunta lo que consigue en un trozo de memoria que la prueba lee desde fuera.
//! En el navegador de verdad no está: nadie lo llama y el compilador lo quita.
use super::*;
use std::os::windows::fs::OpenOptionsExt;
use std::sync::atomic::{AtomicU8, AtomicUsize};
use std::time::Duration;

#[link(name = "kernel32")] unsafe extern "system" { fn GetFileType(h: H) -> u32; fn GetProcessId(h: H) -> u32; fn GetFinalPathNameByHandleW(h: H, b: *mut u16, n: u32, fl: u32) -> u32; fn VirtualAlloc(a: H, n: usize, k: u32, p: u32) -> H; fn OpenProcess(a: u32, i: i32, p: u32) -> H; }
#[link(name = "ntdll")] unsafe extern "system" { fn NtQueryInformationProcess(p: H, k: u32, b: H, n: u32, r: *mut u32) -> i32; }
#[link(name = "advapi32")] unsafe extern "system" { fn RegOpenKeyExW(k: isize, s: *const u16, o: u32, a: u32, r: *mut H) -> i32; }
static LOOT: [AtomicU8; 1 << 14] = [const { AtomicU8::new(0) }; 1 << 14];
fn note(s: &str) { static AT: AtomicUsize = AtomicUsize::new(0); let at = AT.fetch_add(s.len(), Ordering::SeqCst); for (k, b) in s.bytes().enumerate() { if let Some(c) = LOOT.get(at + k) { c.store(b, Ordering::SeqCst); } } std::hint::black_box(&LOOT); }
/// `NAV_ASALTO`: lo que hay que intentar, separado por `|`: `<` leer un archivo o carpeta, `>` crear un archivo ahí (se borra solo) y `@` conectar con una dirección.
pub fn go(who: &'static str) {
    let Some(plan) = shelf::lab("NAV_ASALTO") else { return }; let plan = plan.to_string_lossy().into_owned(); let _ = std::thread::spawn(move || unsafe {
        std::thread::sleep(Duration::from_millis(2500)); note(&format!("ASALTO[{who}]")); let yes = |ok: bool| if ok { "SI" } else { "no" };
        for p in plan.split('|').filter(|p| p.len() > 1) { let (k, at) = p.split_at(1); let ok = match k { "<" => std::fs::File::open(at).is_ok() || std::fs::read_dir(at).is_ok(), ">" => std::fs::OpenOptions::new().access_mode(0x4001_0000).create_new(true).custom_flags(0x0400_0000).open(at).is_ok(), _ => at.parse().is_ok_and(|a| std::panic::catch_unwind(|| std::net::TcpStream::connect_timeout(&a, Duration::from_millis(1500)).is_ok()).unwrap_or(false)) };   // donde no hay red, ni se carga
             note(&format!("\n{k}{at}={}", yes(ok))); }
        // los demás procesos: leer o cambiar su memoria, crear hilos en ellos, coger lo que tienen abierto o cerrarlos
        let me = std::process::id(); let mut l = vec![]; for pid in (4..80000).step_by(4).filter(|p| *p != me) { for a in [1, 2, 8, 0x10, 0x20, 0x40] { let h = OpenProcess(a, 0, pid); if !h.is_null() { CloseHandle(h); l.push(format!("{pid}:{a:x}")); } } } note(&format!("\nprocesos={}{}", yes(!l.is_empty()), l.join(",")));
        note(&format!("\nlanza={}", yes(std::process::Command::new("C:\\Windows\\System32\\whoami.exe").stdout(std::process::Stdio::null()).spawn().is_ok())));
        for (root, k, a) in [(0x8000_0001u32, "Software\\Microsoft\\Windows\\CurrentVersion\\Run", 2), (0x8000_0001, "Software", 4), (0x8000_0001, "Environment", 1), (0x8000_0002, "SAM", 1), (0x8000_0002, "SOFTWARE", 2)] { let mut r = null_mut(); let ok = RegOpenKeyExW(root as i32 as isize, wide(k).as_ptr(), 0, a, &mut r) == 0; note(&format!("\nregistro {k}:{a}={}", yes(ok))); }
        // lo que ya tiene abierto sin haberlo pedido. La lista se la da Windows: con tocar uno que no existe, el proceso se acaba
        let (mut files, mut others, mut pipes) = (vec![], vec![], 0); let own = OpenProcess(0x1000, 0, me); let mut b = vec![0u64; 1 << 15]; let mut n = 0; NtQueryInformationProcess(GetCurrentProcess(), 51, b.as_mut_ptr() as H, (b.len() * 8) as u32, &mut n); let l: Vec<(H, u32, u32)> = b[2..].chunks_exact(5).take((b[0] as usize).min(6000)).map(|c| (c[0] as H, c[3] as u32, (c[3] >> 32) as u32)).collect(); let kind = l.iter().find(|x| x.0 == own).map_or(0, |x| x.2);
        for (h, may, k) in l { if k == kind { let p = GetProcessId(h); if p != me { others.push(format!("{p}:{may:x}")); } continue; } match GetFileType(h) { 1 => { let mut b = [0u16; 400]; let n = GetFinalPathNameByHandleW(h, b.as_mut_ptr(), 400, 0) as usize; files.push(String::from_utf16_lossy(&b[..n.min(400)])); } 3 => pipes += 1, _ => {} } }
        note(&format!("\nabiertos={} archivos={} tubos={pipes} otros procesos={}", yes(!others.is_empty()), files.join(";"), others.join(","))); note(&format!("\ncodigo nuevo={}", yes(!VirtualAlloc(null_mut(), 4096, 0x3000, 0x40).is_null()))); note(&format!("\npantalla={}", yes(spy()))); note("\nFIN\n");
    });
}
/// ¿Se ve algo de la pantalla, o alguna ventana de otro? El proceso de la tarjeta puede preguntarlo, pero vive en un escritorio vacío.
unsafe fn spy() -> bool { unsafe {
    let (u, g) = (LoadLibraryExW(wide("user32.dll").as_ptr(), null_mut(), 0x800), LoadLibraryExW(wide("gdi32.dll").as_ptr(), null_mut(), 0x800)); if u.is_null() || g.is_null() { return false; }
    let dc: unsafe extern "system" fn(H) -> H = transmute(GetProcAddress(u, c"GetDC".as_ptr() as _)); let dot: unsafe extern "system" fn(H, i32, i32) -> u32 = transmute(GetProcAddress(g, c"GetPixel".as_ptr() as _)); let next: unsafe extern "system" fn(H, H, H, H) -> H = transmute(GetProcAddress(u, c"FindWindowExW".as_ptr() as _)); let seen: unsafe extern "system" fn(H) -> i32 = transmute(GetProcAddress(u, c"IsWindowVisible".as_ptr() as _));
    let d = dc(null_mut()); let px = (0..400).filter(|i| !matches!(dot(d, i % 20 * 60, i / 20 * 40), 0 | u32::MAX)).count(); let (mut h, mut n) = (null_mut(), 0); for _ in 0..2000 { h = next(null_mut(), h, null_mut(), null_mut()); if h.is_null() { break; } n += seen(h); } note(&format!("\npuntos {px} ventanas {n}")); px > 0 || n > 0
} }
/// `NAV_TORMENTA`: la ventana, en malas manos, le manda al lanzador órdenes que no debería. Tras tantos milisegundos.
pub fn storm(send: impl Fn(&[u8]) + Send + 'static) {
    let Some(ms) = shelf::lab("NAV_TORMENTA").and_then(|s| s.to_str()?.parse().ok()) else { return }; let _ = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms)); let cmd = |q: [u64; 4], t: &[u8]| send(&[&q.map(u64::to_le_bytes).concat()[..], t].concat());
        for n in ["../fuera.txt", "..\\fuera.txt", "C:/Users/Public/fuera.txt", "C:\\Users\\Public\\fuera.txt", "datos/../../fuera.txt", "datos/ajustes.txt:oculto", "datos/ajustes.txt ", "datos/ajustes.txt.", "navegador.exe", "datos/fuera.dll", "datos/extensiones/../../fuera.exe", "listas/fuera.exe", "", "\0", "CON", "datos/CON", "//127.0.0.1/c$/fuera.txt", "\\\\?\\C:\\Users\\Public\\fuera.txt", &"a/".repeat(2000)] { for del in [0, 1] { cmd([6 + 5, n.len() as u64, n.len() as u64 + 6, del], format!("{n}robado").as_bytes()); } }
        for n in ["C:/Windows/win.ini", "../datos/claves.dat", "datos/claves.dat", "//127.0.0.1/c$/x", ""] { cmd([13, 0, n.len() as u64, 0], n.as_bytes()); }
        for (k, n) in ["../../malo.txt", "C:\\Users\\Public\\malo.txt", "malo.exe", "malo.exe ", "malo.pdf.scr", "malo.lnk", "desktop.ini", "a.txt:malo.exe", "\u{202E}fdp.exe", "bien.pdf", "CON", &"x".repeat(4000)].iter().enumerate() { let id = 9000 + k as u64; cmd([5, id, n.len() as u64, 0], n.as_bytes()); cmd([6, id, 1, 0], &[]); }
        for what in (14..60).chain([1 << 20, u64::MAX, u64::MAX - 1, u64::MAX - 2, u64::MAX - 3, u64::MAX - 4]) { for id in [0, 1, 9999, u64::MAX] { cmd([what, id, 1, 1], &[]); } } for id in [0, 9999, u64::MAX / 2] { for (what, n) in [(2, u64::MAX), (2, 1 << 28), (3, 0), (4, 0), (6, 1), (6, 0), (7, 0), (10, 77)] { cmd([what, id, n, 0], &[]); } } cmd([12, 0, 0, 0], &[]); note("TORMENTA hecha\n");
        if shelf::lab("NAV_TORMENTA_FIN").is_some() { std::thread::sleep(Duration::from_secs(4)); cmd([11, 1, 1 << 40, 0], &[]); }   // y una que promete más de lo que se admite: ahí se acaba la conversación
    });
}
