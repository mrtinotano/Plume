//! Que la persona que está delante demuestre que es la dueña de la cuenta de Windows: con la cara, la huella o el PIN (Windows Hello) o, si no los usa, con su contraseña.
//! Lo pregunta Windows en un cuadro suyo: aquí solo llega si sí o si no. Y en otro proceso, que solo hace eso.
use super::*;

type Get = *const *const H;
/// Una función de Windows que se busca al usarla.
fn get(d: &str, n: &std::ffi::CStr) -> Option<H> { let f = unsafe { GetProcAddress(LoadLibraryExW(wide(d).as_ptr(), null_mut(), 0x800), n.as_ptr() as *const u8) }; (!f.is_null()).then_some(f) }
/// La función número `n` de un objeto de Windows.
unsafe fn slot(o: H, n: usize) -> H { unsafe { *(*(o as Get)).add(n) } }
unsafe fn free(o: H) { unsafe { let f: unsafe extern "system" fn(H) -> u32 = transmute(slot(o, 2)); f(o); } }
unsafe fn hstring(s: &str) -> Option<H> { unsafe { let f: unsafe extern "system" fn(*const u16, u32, *mut H) -> i32 = transmute(get("combase.dll", c"WindowsCreateString")?); let (w, mut h) = (wide(s), null_mut()); (f(w.as_ptr(), w.len() as u32 - 1, &mut h) >= 0).then_some(h) } }
/// Quien pregunta en Windows Hello: `IUserConsentVerifierInterop`, que deja decir delante de qué ventana.
unsafe fn asker() -> Option<H> {
    let id: [u8; 16] = [0xC3, 0x50, 0xE0, 0x39, 0x74, 0x4E, 0x1A, 0x44, 0x8D, 0xC0, 0xB8, 0x11, 0x04, 0xDF, 0x94, 0x9C];
    unsafe { let init: unsafe extern "system" fn(u32) -> i32 = transmute(get("combase.dll", c"RoInitialize")?); init(0); let f: unsafe extern "system" fn(H, *const u8, *mut H) -> i32 = transmute(get("combase.dll", c"RoGetActivationFactory")?); let mut o = null_mut(); (f(hstring("Windows.Security.Credentials.UI.UserConsentVerifier")?, id.as_ptr(), &mut o) >= 0 && !o.is_null()).then_some(o) }
}
/// Nada: este equipo o esta cuenta no usan Windows Hello.
unsafe fn hello(w: H, why: &str) -> Option<bool> {
    const RESULT: [u8; 16] = [0xFD, 0x6F, 0x59, 0xFD, 0x18, 0x23, 0x8F, 0x55, 0x9D, 0xBE, 0xD2, 0x1D, 0xF4, 0x37, 0x64, 0xA5]; const INFO: [u8; 16] = [0x36, 0, 0, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
    unsafe {
        let a = asker()?; let ask: unsafe extern "system" fn(H, H, H, *const u8, *mut H) -> i32 = transmute(slot(a, 6)); let mut op = null_mut(); if ask(a, w, hstring(why)?, RESULT.as_ptr(), &mut op) < 0 || op.is_null() { return None; }
        let find: unsafe extern "system" fn(H, *const u8, *mut H) -> i32 = transmute(slot(op, 0)); let mut info = null_mut(); if find(op, INFO.as_ptr(), &mut info) < 0 { return None; } let state: unsafe extern "system" fn(H, *mut i32) -> i32 = transmute(slot(info, 7)); let mut s = 0;
        while state(info, &mut s) >= 0 && s == 0 { let mut m: Msg = zeroed(); while PeekMessageW(&mut m, null_mut(), 0, 0, 1) != 0 { TranslateMessage(&m); DispatchMessageW(&m); } std::thread::sleep(std::time::Duration::from_millis(30)); }
        let end: unsafe extern "system" fn(H, *mut i32) -> i32 = transmute(slot(op, 8)); let mut r = -1; let got = s == 1 && end(op, &mut r) >= 0; free(info); free(op); free(a); if got && matches!(r, 1..=3) { None } else { Some(got && r == 0) }   // 1 a 3: no hay con qué, no está puesto o no se deja
    }
}
/// De quién es esa credencial, como la escribe Windows por dentro.
unsafe fn owner(t: H) -> Option<Vec<u8>> { unsafe { let mut b = [0u64; 32]; let mut n = 0; if GetTokenInformation(t, 1, b.as_mut_ptr() as H, 256, &mut n) == 0 { return None; } let s = b[0] as *const u8; Some(std::slice::from_raw_parts(s, 8 + 4 * *s.add(1) as usize).to_vec()) } }
/// La contraseña de la cuenta, escrita en el cuadro seguro de Windows. Aquí está lo justo para preguntarle a Windows si es esa, y se borra.
unsafe fn typed(w: H, why: &str) -> Option<bool> {
    #[repr(C)] struct Info { n: u32, own: H, text: *const u16, cap: *const u16, pic: H }
    type Ask = unsafe extern "system" fn(*const Info, u32, *mut u32, H, u32, *mut H, *mut u32, *mut i32, u32) -> u32; type Open = unsafe extern "system" fn(u32, H, u32, *mut u16, *mut u32, *mut u16, *mut u32, *mut u16, *mut u32) -> i32; type Enter = unsafe extern "system" fn(*const u16, *const u16, *const u16, u32, u32, *mut H) -> i32;
    unsafe {
        let (ask, open, enter, free): (Ask, Open, Enter, unsafe extern "system" fn(H)) = (transmute(get("credui.dll", c"CredUIPromptForWindowsCredentialsW")?), transmute(get("credui.dll", c"CredUnPackAuthenticationBufferW")?), transmute(get("advapi32.dll", c"LogonUserW")?), transmute(get("ole32.dll", c"CoTaskMemFree")?)); let (text, cap, mut bad) = (wide(why), wide("Plume"), 0);
        for _ in 0..3 {
            let i = Info { n: size_of::<Info>() as u32, own: w, text: text.as_ptr(), cap: cap.as_ptr(), pic: null_mut() }; let (mut kind, mut b, mut n) = (0, null_mut(), 0); if ask(&i, bad, &mut kind, null_mut(), 0, &mut b, &mut n, null_mut(), 0x200) != 0 { return Some(false); }   // solo la de esta cuenta
            let (mut u, mut d, mut p) = ([0u16; 600], [0u16; 600], [0u16; 600]); let (mut nu, mut nd, mut np) = (600, 600, 600); let ok = open(1, b, n, u.as_mut_ptr(), &mut nu, d.as_mut_ptr(), &mut nd, p.as_mut_ptr(), &mut np) != 0; wash(std::slice::from_raw_parts_mut(b as *mut u8, n as usize)); free(b); if !ok { return Some(false); }
            let mut t = null_mut(); let ok = enter(u.as_ptr(), if d[0] == 0 { null() } else { d.as_ptr() }, p.as_ptr(), 2, 0, &mut t) != 0; bad = GetLastError(); let none = p[0] == 0; wash(&mut p); if ok { let same = owner(t).is_some() && owner(t) == owner(token(8)); CloseHandle(t); return Some(same); } if none && bad == 1327 { return Some(true); }   // una cuenta sin contraseña: Windows dice que acierta, pero que así no se entra
        } Some(false)
    }
}
fn wash<T: Default + Copy>(b: &mut [T]) { for x in b { unsafe { std::ptr::write_volatile(x, T::default()); } } }
/// `--confirmar`: pregunta delante de la ventana del navegador, y escribe un 1 si es quien tiene que ser.
pub fn prove(args: &[String]) {
    let own = args.get(2).and_then(|a| a.parse::<usize>().ok()).unwrap_or(0) as H; if let Some(l) = shelf::lab("NAV_CONFIRMA") { print!("{}", l.to_string_lossy()); return; }   // las pruebas: sin cuadro
    let why = crate::say::say("Confirma que eres tú para ver una contraseña guardada."); let ok = unsafe {
        SetProcessDpiAwarenessContext(-4); let mut r = [0i32; 4]; GetWindowRect(own, r.as_mut_ptr() as _); let w = CreateWindowExW(0x80, wide("Static").as_ptr(), wide("Plume").as_ptr(), 0x9000_0000, (r[0] + r[2]) / 2, (r[1] + r[3]) / 2, 1, 1, own, null_mut(), null_mut(), null_mut()); SetForegroundWindow(w);   // Windows lo pone delante de una ventana de quien pregunta, no de otro
        hello(w, &why).or_else(|| typed(w, &why)) };
    if ok == Some(true) { print!("1"); }
}
/// Lo que se puede comprobar sin enseñar nada: que Windows conoce a quien pregunta, y de quién es la cuenta.
#[cfg(test)] #[test] fn sin_preguntar() { unsafe { let a = asker().expect("Windows no tiene Hello"); free(a); let o = owner(token(8)).unwrap(); assert!(o[0] == 1 && o[1] >= 2 && o.len() == 8 + 4 * o[1] as usize); for f in [c"CredUIPromptForWindowsCredentialsW", c"CredUnPackAuthenticationBufferW"] { assert!(get("credui.dll", f).is_some()); } } }
