//! Windows: ventana y conexiones seguras (WinHTTP). Es el único sitio con `unsafe`. Las fotos (`pics`) y las letras (`ttf`) son nuestras, menos las de los cuadros en los que se escribe.
#![allow(unsafe_code, clippy::missing_safety_doc)]
use crate::app::{App, Cmd, Cursor, Key, Mods};
use crate::net::{Ask, Heavy, Response, near, norm_path};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::io::Write;
use std::mem::{size_of, transmute, zeroed};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr::{null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
pub mod d3d;
mod nest; mod shelf; mod press; mod deed; mod proof; mod raid; pub use nest::{card, given}; pub use deed::night; pub use shelf::{folder, rename_new, reveal, stamp};

type H = *mut c_void;
type Proc = unsafe extern "system" fn(H, u32, usize, isize) -> isize;
#[repr(C)] #[derive(Clone, Copy, Default)] struct Rect { l: i32, t: i32, r: i32, b: i32 }
#[repr(C)] #[derive(Clone, Copy, Default)] struct Point { x: i32, y: i32 }
#[repr(C)] struct Msg { h: H, m: u32, w: usize, l: isize, time: u32, pt: Point, private: u32 }
#[repr(C)] struct WndClass { style: u32, proc_: Proc, cls: i32, wnd: i32, inst: H, icon: H, cursor: H, brush: H, menu: *const u16, name: *const u16 }
#[repr(C)] struct Paint { dc: H, erase: i32, rc: Rect, restore: i32, inc: i32, reserved: [u8; 32] }
#[repr(C)] struct ScrollInfo { size: u32, mask: u32, min: i32, max: i32, page: u32, pos: i32, track: i32 }
#[repr(C)] struct Track { size: u32, flags: u32, h: H, hover: u32 }
#[repr(C)] struct BmiHeader { size: u32, w: i32, h: i32, planes: u16, bits: u16, comp: u32, img: u32, xp: i32, yp: i32, used: u32, imp: u32, colors: [u32; 1] }
#[repr(C)] struct MemInfo { size: u32, faults: u32, v: [usize; 9] }
/// `WINHTTP_CONNECTION_INFO`: las direcciones de los dos extremos.
#[repr(C)] struct ConnInfo { size: u32, pad: u32, here: [u8; 128], far: [u8; 128] }
/// `STARTUPINFOEXW`, `PROCESS_INFORMATION`, `SECURITY_CAPABILITIES` y `EXPLICIT_ACCESS_W`.
#[repr(C)] struct Start { size: u32, a: H, desk: H, title: H, nums: [u32; 7], flags: u32, show: u16, b: u16, c: H, std: [H; 3], list: *mut usize }
#[repr(C)] struct ProcInfo { p: H, t: H, pid: u32, tid: u32 } #[repr(C)] struct SidAttr { sid: H, attr: u32 } #[repr(C)] struct Caps { sid: H, caps: *const SidAttr, n: u32, r: u32 }
#[repr(C)] struct Grant { access: u32, mode: i32, inherit: u32, multi: H, op: i32, form: i32, kind: i32, who: H }
#[repr(C)] struct Sec { n: u32, sd: H, inherit: i32 }

#[link(name = "user32")] unsafe extern "system" {
    fn CreateCaret(h: H, b: H, w: i32, hh: i32) -> i32; fn DestroyCaret() -> i32; fn SetCaretPos(x: i32, y: i32) -> i32; fn ShowCaret(h: H) -> i32; fn GetKeyboardState(s: *mut u8) -> i32; fn GetKeyboardLayout(t: u32) -> H; fn ToUnicodeEx(vk: u32, sc: u32, st: *const u8, b: *mut u16, n: i32, f: u32, l: H) -> i32; fn GetClipboardData(f: u32) -> H;
    fn OpenClipboard(h: H) -> i32; fn EmptyClipboard() -> i32; fn SetClipboardData(f: u32, m: H) -> H; fn RegisterClipboardFormatW(n: *const u16) -> u32; fn CloseClipboard() -> i32;
    fn FindWindowExW(p: H, after: H, class: *const u16, name: *const u16) -> H; fn GetWindowThreadProcessId(h: H, p: *mut u32) -> u32; fn EnableWindow(h: H, on: i32) -> i32;
    fn RegisterClassW(c: *const WndClass) -> u16; fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: H, menu: H, inst: H, p: H) -> H; fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize; fn CallWindowProcW(p: isize, h: H, m: u32, w: usize, l: isize) -> isize;
    fn DestroyWindow(h: H) -> i32; fn ScreenToClient(h: H, p: *mut Point) -> i32; fn ShowWindow(h: H, n: i32) -> i32; fn MoveWindow(h: H, x: i32, y: i32, w: i32, hh: i32, paint: i32) -> i32; fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, hh: i32, fl: u32) -> i32; fn GetClientRect(h: H, r: *mut Rect) -> i32; fn ClientToScreen(h: H, p: *mut Point) -> i32; fn GetCursorPos(p: *mut Point) -> i32; fn SetCursorPos(x: i32, y: i32) -> i32; fn ClipCursor(r: *const Rect) -> i32; fn GetWindowRect(h: H, r: *mut Rect) -> i32;
    fn InvalidateRect(h: H, r: *const Rect, erase: i32) -> i32; fn UpdateWindow(h: H) -> i32; fn BeginPaint(h: H, p: *mut Paint) -> H; fn EndPaint(h: H, p: *const Paint) -> i32; fn SetWindowTextW(h: H, s: *const u16) -> i32; fn GetWindowTextLengthW(h: H) -> i32; fn GetWindowTextW(h: H, s: *mut u16, n: i32) -> i32;
    fn TranslateMessage(m: *const Msg) -> i32; fn DispatchMessageW(m: *const Msg) -> isize; fn PostMessageW(h: H, m: u32, w: usize, l: isize) -> i32; fn SendMessageW(h: H, m: u32, w: usize, l: isize) -> isize; fn PostQuitMessage(c: i32);
    fn GetDC(h: H) -> H; fn ReleaseDC(h: H, dc: H) -> i32; fn SetFocus(h: H) -> H; fn SetCapture(h: H) -> H; fn ReleaseCapture() -> i32; fn GetFocus() -> H; fn GetForegroundWindow() -> H; fn SetForegroundWindow(h: H) -> i32; fn IsIconic(h: H) -> i32; fn FlashWindow(h: H, on: i32) -> i32; fn PeekMessageW(m: *mut Msg, h: H, a: u32, b: u32, r: u32) -> i32; fn MsgWaitForMultipleObjectsEx(n: u32, h: *const H, ms: u32, mask: u32, fl: u32) -> u32; fn GetKeyState(k: i32) -> i16; fn LoadCursorW(i: H, n: usize) -> H; fn SetCursor(c: H) -> H; fn LoadIconW(i: H, n: usize) -> H; fn TrackMouseEvent(t: *mut Track) -> i32;
    fn SetScrollInfo(h: H, bar: i32, s: *const ScrollInfo, redraw: i32) -> i32; fn GetScrollInfo(h: H, bar: i32, s: *mut ScrollInfo) -> i32; fn CreatePopupMenu() -> H; fn AppendMenuW(m: H, fl: u32, id: usize, s: *const u16) -> i32; fn TrackPopupMenu(m: H, fl: u32, x: i32, y: i32, r: i32, h: H, rc: H) -> i32; fn DestroyMenu(m: H) -> i32; fn AllowSetForegroundWindow(pid: u32) -> i32;
    fn GetDpiForWindow(h: H) -> u32; fn SetProcessDpiAwarenessContext(v: isize) -> i32; fn GetWindowLongPtrW(h: H, i: i32) -> isize; fn GetWindowPlacement(h: H, p: *mut u32) -> i32; fn SetWindowPlacement(h: H, p: *const u32) -> i32; fn MonitorFromWindow(h: H, f: u32) -> H; fn GetMonitorInfoW(m: H, i: *mut i32) -> i32; fn ShowScrollBar(h: H, b: i32, on: i32) -> i32; fn SetWindowLongPtrW(h: H, i: i32, v: isize) -> isize; fn SystemParametersInfoW(a: u32, n: u32, p: *mut i32, f: u32) -> i32;
    fn CreateDesktopW(n: *const u16, d: *const u16, m: H, fl: u32, a: u32, s: *const Sec) -> H; fn CloseDesktop(d: H) -> i32; fn GetProcessWindowStation() -> H; fn CreateWindowStationW(n: *const u16, f: u32, a: u32, s: *const Sec) -> H; fn SetProcessWindowStation(h: H) -> i32; fn GetUserObjectInformationW(h: H, i: i32, b: H, n: u32, got: *mut u32) -> i32;
}
#[link(name = "gdi32")] unsafe extern "system" {
    fn DeleteObject(o: H) -> i32; fn GetStockObject(i: i32) -> H; fn SelectObject(dc: H, o: H) -> H; fn SetBkMode(dc: H, m: i32) -> i32; fn TextOutW(dc: H, x: i32, y: i32, s: *const u16, n: i32) -> i32; fn SetTextColor(dc: H, c: u32) -> u32; fn SetBkColor(dc: H, c: u32) -> u32; fn SetDCBrushColor(dc: H, c: u32) -> u32;
    fn CreateFontW(h: i32, w: i32, e: i32, o: i32, weight: i32, it: u32, un: u32, st: u32, cs: u32, op: u32, cp: u32, q: u32, pf: u32, face: *const u16) -> H; fn SetDIBitsToDevice(dc: H, x: i32, y: i32, w: u32, h: u32, sx: i32, sy: i32, first: u32, n: u32, px: *const u32, b: *const BmiHeader, u: u32) -> i32;
}
#[link(name = "kernel32")] unsafe extern "system" {
    fn GetUserDefaultUILanguage() -> u16; fn GlobalAlloc(f: u32, n: usize) -> H; fn GlobalLock(m: H) -> H; fn GlobalSize(m: H) -> usize; fn GlobalUnlock(m: H) -> i32; fn GlobalFree(m: H) -> H;
    fn SystemTimeToTzSpecificLocalTime(z: H, u: *const [u16; 8], l: *mut [u16; 8]) -> i32;
    fn GetTickCount() -> u32; fn GetModuleHandleW(n: H) -> H; fn GetLastError() -> u32; fn GetCurrentProcess() -> H; fn TerminateProcess(p: H, c: u32) -> i32; fn SetProcessMitigationPolicy(p: i32, b: *const u32, n: usize) -> i32; fn K32GetProcessMemoryInfo(p: H, m: *mut MemInfo, n: u32) -> i32;
    fn GetProcessHeap() -> H; fn HeapCompact(h: H, fl: u32) -> usize; fn HeapSetInformation(h: H, c: i32, p: *const u32, n: usize) -> i32; fn MultiByteToWideChar(cp: u32, fl: u32, s: *const u8, n: i32, w: *mut u16, m: i32) -> i32;
}
#[link(name = "kernel32")] unsafe extern "system" {
    fn LoadLibraryExW(n: *const u16, f: H, fl: u32) -> H; fn GetProcAddress(m: H, n: *const u8) -> H; fn SetDefaultDllDirectories(f: u32) -> i32; fn SetErrorMode(m: u32) -> u32; fn CreateJobObjectW(a: H, n: *const u16) -> H; fn SetInformationJobObject(j: H, c: i32, p: *const c_void, n: u32) -> i32; fn AssignProcessToJobObject(j: H, p: H) -> i32; fn LocalFree(p: H) -> H; fn GetCommandLineW() -> *const u16; fn GetStartupInfoW(s: *mut Start);
    fn InitializeProcThreadAttributeList(l: *mut usize, n: u32, f: u32, sz: *mut usize) -> i32; fn UpdateProcThreadAttribute(l: *mut usize, f: u32, a: usize, v: *const c_void, n: usize, p: H, r: H) -> i32; fn CreateProcessW(app: *const u16, cmd: *mut u16, pa: H, ta: H, inherit: i32, f: u32, env: H, dir: *const u16, s: *const Start, p: *mut ProcInfo) -> i32;
    fn CloseHandle(h: H) -> i32; fn CreatePipe(r: *mut H, w: *mut H, a: *const Sec, n: u32) -> i32; fn DuplicateHandle(p: H, h: H, to: H, o: *mut H, access: u32, inherit: i32, opt: u32) -> i32; fn WaitForSingleObject(h: H, ms: u32) -> u32; fn OpenProcess(a: u32, i: i32, pid: u32) -> H;
    fn CreateFileMappingW(f: H, a: *const Sec, prot: u32, hi: u32, lo: u32, n: *const u16) -> H; fn MapViewOfFile(m: H, a: u32, hi: u32, lo: u32, n: usize) -> H; fn UnmapViewOfFile(p: *const c_void) -> i32;
}
#[link(name = "advapi32")] unsafe extern "system" {
    fn OpenProcessToken(p: H, a: u32, t: *mut H) -> i32; fn GetTokenInformation(t: H, c: i32, b: *mut c_void, n: u32, r: *mut u32) -> i32; fn SetTokenInformation(t: H, c: i32, b: *const c_void, n: u32) -> i32; fn AdjustTokenPrivileges(t: H, all: i32, new: *const u32, n: u32, old: H, r: H) -> i32; fn ConvertStringSidToSidW(s: *const u16, sid: *mut H) -> i32;
    fn GetNamedSecurityInfoW(n: *const u16, ty: i32, what: u32, o: H, g: H, dacl: *mut H, sacl: H, sd: *mut H) -> u32; fn SetNamedSecurityInfoW(n: *const u16, ty: i32, what: u32, o: H, g: H, dacl: H, sacl: H) -> u32; fn SetEntriesInAclW(n: u32, e: *const Grant, old: H, new: *mut H) -> u32;
    fn ConvertStringSecurityDescriptorToSecurityDescriptorW(s: *const u16, rev: u32, sd: *mut H, n: H) -> i32; fn GetSecurityDescriptorSacl(sd: H, has: *mut i32, acl: *mut H, def: *mut i32) -> i32;
}
#[link(name = "bcrypt")] unsafe extern "system" { fn BCryptGenRandom(a: H, b: *mut u8, n: u32, fl: u32) -> i32; fn BCryptGenerateSymmetricKey(a: H, k: *mut H, o: H, on: u32, s: *const u8, n: u32, fl: u32) -> i32; fn BCryptDestroyKey(k: H) -> i32; fn BCryptEncrypt(k: H, i: *const u8, n: u32, a: *const Auth, iv: H, ivn: u32, o: *mut u8, on: u32, got: *mut u32, fl: u32) -> i32; fn BCryptDecrypt(k: H, i: *const u8, n: u32, a: *const Auth, iv: H, ivn: u32, o: *mut u8, on: u32, got: *mut u32, fl: u32) -> i32; }
/// Lo que acompaña a un cifrado AES-GCM: el número de un solo uso, lo que se comprueba sin cifrarlo y el sello.
#[repr(C)] struct Auth { size: u32, ver: u32, nonce: *const u8, nn: u32, aad: *const u8, na: u32, tag: *mut u8, nt: u32, mac: H, nm: u32, sum: u32, data: u64, fl: u32 }
#[link(name = "dwmapi")] unsafe extern "system" { fn DwmSetWindowAttribute(h: H, a: u32, v: *const u32, n: u32) -> i32; }
#[link(name = "winhttp")] unsafe extern "system" {
    fn WinHttpOpen(ua: *const u16, acc: u32, p: H, b: H, fl: u32) -> H; fn WinHttpCloseHandle(h: H) -> i32; fn WinHttpSetOption(h: H, o: u32, v: *const u32, n: u32) -> i32; fn WinHttpSetTimeouts(h: H, a: i32, b: i32, c: i32, d: i32) -> i32; fn WinHttpConnect(s: H, host: *const u16, port: u16, r: u32) -> H;
    fn WinHttpOpenRequest(c: H, verb: *const u16, path: *const u16, ver: H, refr: H, acc: H, fl: u32) -> H; fn WinHttpAddRequestHeaders(r: H, h: *const u16, n: u32, fl: u32) -> i32; fn WinHttpSendRequest(r: H, h: H, hn: u32, b: *const u8, n: u32, t: u32, ctx: usize) -> i32; fn WinHttpReceiveResponse(r: H, x: H) -> i32; fn WinHttpSetStatusCallback(r: H, f: unsafe extern "system" fn(H, usize, u32, H, u32), what: u32, x: usize) -> usize;
    fn WinHttpQueryHeaders(r: H, i: u32, name: H, b: *mut c_void, n: *mut u32, ix: H) -> i32; fn WinHttpQueryOption(r: H, o: u32, b: *mut c_void, n: *mut u32) -> i32; fn WinHttpQueryDataAvailable(r: H, n: *mut u32) -> i32; fn WinHttpReadData(r: H, b: *mut u8, n: u32, got: *mut u32) -> i32;
    fn WinHttpWebSocketCompleteUpgrade(r: H, ctx: usize) -> H; fn WinHttpWebSocketSend(s: H, ty: u32, b: *const u8, n: u32) -> u32; fn WinHttpWebSocketReceive(s: H, b: *mut u8, n: u32, got: *mut u32, ty: *mut u32) -> u32; fn WinHttpWebSocketShutdown(s: H, st: u16, why: *const u8, n: u32) -> u32; fn WinHttpWebSocketClose(s: H, st: u16, why: *const u8, n: u32) -> u32; fn WinHttpWebSocketQueryCloseStatus(s: H, st: *mut u16, why: *mut u8, n: u32, got: *mut u32) -> u32;
}
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().filter(|&c| c != 0).chain([0]).collect() }
fn bgr(c: u32) -> u32 { (c & 0xFF) << 16 | c & 0xFF00 | c >> 16 & 0xFF }

// ---------- fuentes ----------
/// serif, sans-serif, monospace, interfaz, cursive, fantasy
pub const FONTS: [&[&str]; 6] = [&["Times New Roman"], &["Arial"], &["Consolas", "Courier New"], &["Segoe UI"], &["Comic Sans MS"], &["Impact"]];
/** letras que lleva dentro el navegador: aquí, ninguna */ pub const OWN: &[&str] = &[]; pub const ICONS: &[u8] = b"Segoe MDL2 Assets"; pub const EMOJI: &str = "Segoe UI Emoji";
/// Cada píxel de una pantalla de ordenador son tres luces en fila.
pub const LCD: bool = true;
/// Quién dibuja los signos que no tiene la fuente pedida: de qué signo a cuál, y qué familia.
pub const SPARE: &[(u32, u32, &str)] = &[
    (0x1100, 0x11FF, "Malgun Gothic"), (0x3130, 0x318F, "Malgun Gothic"), (0xAC00, 0xD7FF, "Malgun Gothic"), (0x2E80, 0x9FFF, "Microsoft YaHei"), (0x2E80, 0x9FFF, "Yu Gothic"), (0xF900, 0xFFEF, "Microsoft YaHei"), (0x3400, 0x9FFF, "SimSun"), (0x20000, 0x3FFFF, "SimSun-ExtB"), (0x20000, 0x3FFFF, "MingLiU-ExtB"), (0x20000, 0x3FFFF, "SimSun-ExtG"),
    (0x900, 0xDFF, "Nirmala UI"), (0x1C50, 0x1C7F, "Nirmala UI"), (0xA8E0, 0xA8FF, "Nirmala UI"), (0xABC0, 0xABFF, "Nirmala UI"), (0xE00, 0xEFF, "Leelawadee UI"), (0x1780, 0x1A1F, "Leelawadee UI"), (0xF00, 0xFFF, "Microsoft Himalaya"), (0x1000, 0x109F, "Myanmar Text"), (0xA9E0, 0xAA7F, "Myanmar Text"), (0x7C0, 0x7FF, "Ebrima"), (0x1200, 0x139F, "Ebrima"), (0x2D30, 0x2DDF, "Ebrima"), (0xAB00, 0xAB2F, "Ebrima"), (0x1E900, 0x1E95F, "Ebrima"), (0x13A0, 0x167F, "Gadugi"), (0xAB70, 0xABBF, "Gadugi"),
    (0x1800, 0x18AF, "Mongolian Baiti"), (0xA000, 0xA4CF, "Microsoft Yi Baiti"), (0xA840, 0xA87F, "Microsoft PhagsPa"), (0x1950, 0x197F, "Microsoft Tai Le"), (0x1980, 0x19DF, "Microsoft New Tai Lue"), (0xA980, 0xA9DF, "Javanese Text"), (0, u32::MAX, "Segoe UI"), (0, u32::MAX, "Segoe UI Symbol"), (0, u32::MAX, "Segoe UI Emoji"), (0, u32::MAX, "Segoe UI Historic"), (0, u32::MAX, "Cambria Math"), (0, u32::MAX, "Sans Serif Collection"), (0, u32::MAX, "Microsoft Sans Serif"),
];
// límite: solo las instaladas para todo el equipo; las que alguien instala solo para sí no las puede leer la caja de una web (y así tampoco delatan de quién es el equipo)
pub fn font_dirs() -> Vec<std::path::PathBuf> { vec![std::path::PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts")] }
/// Un archivo entero sin leerlo: Windows trae cada trozo cuando se mira, y si lo usan varios procesos solo está una vez en la memoria. No se suelta nunca: son pocos y siempre los mismos.
pub fn map(p: &std::path::Path) -> Option<&'static [u8]> {
    use std::os::windows::io::AsRawHandle; let f = std::fs::File::open(p).ok()?; let n = usize::try_from(f.metadata().ok()?.len()).ok()?; if n == 0 { return None; }
    unsafe { let m = CreateFileMappingW(f.as_raw_handle() as H, null(), 2, 0, 0, null()); if m.is_null() { return None; } let p = MapViewOfFile(m, 4, 0, 0, n); CloseHandle(m); (!p.is_null()).then(|| std::slice::from_raw_parts(p as *const u8, n)) }
}
/// La fuente de Windows para los cuadros en los que se escribe, que son suyos.
struct Pen(H);
impl Drop for Pen { fn drop(&mut self) { unsafe { DeleteObject(self.0); } } }
fn pen(f: &crate::paint::Font) -> Pen { let (fam, px, w, it) = f.spec; Pen(unsafe { CreateFontW(-px, 0, 0, 0, w as i32, it as u32, 0, 0, 1, 4, 0, 5, 0, wide(&crate::paint::family_name(fam)).as_ptr()) }) }

/// Memoria que comparten dos procesos: la web dibuja en ella y la ventana lo enseña. Lo que cambie a medias solo son colores, así que da igual cuándo.
pub struct Sheet { p: *mut u32, n: usize }
impl Sheet {
    /// `code` es como la conoce este proceso; `n`, cuántos píxeles.
    pub fn open(code: u64, n: usize, write: bool) -> Option<Sheet> { if code == 0 || n == 0 { return None; } let p = unsafe { let p = MapViewOfFile(code as H, if write { 2 } else { 4 }, 0, 0, n * 4); CloseHandle(code as H); p }; (!p.is_null()).then_some(Sheet { p: p as *mut u32, n }) }
    fn fits(&self, at: usize, n: usize) -> bool { at.checked_add(n).is_some_and(|e| e <= self.n) }
    pub fn put(&self, at: usize, px: &[u32]) { if self.fits(at, px.len()) { unsafe { std::ptr::copy_nonoverlapping(px.as_ptr(), self.p.add(at), px.len()); } } }
    pub fn put_bytes(&self, at: usize, b: &[u8]) { if self.fits(at, b.len().div_ceil(4)) { unsafe { std::ptr::copy_nonoverlapping(b.as_ptr(), self.p.add(at) as *mut u8, b.len()); } } }
    pub fn get(&self, at: usize, px: &mut [u32]) { if self.fits(at, px.len()) { unsafe { std::ptr::copy_nonoverlapping(self.p.add(at), px.as_mut_ptr(), px.len()); } } }
    /// Una para las pruebas, en las que los dos lados están en el mismo proceso.
    #[cfg(test)] pub fn pair(n: usize) -> (u64, u64) { unsafe { let m = CreateFileMappingW(usize::MAX as H, null(), 4, 0, n as u32 * 4, null()); let mut o = null_mut(); DuplicateHandle(GetCurrentProcess(), m, GetCurrentProcess(), &mut o, 0, 0, 2); (m as u64, o as u64) } }
}
impl Drop for Sheet { fn drop(&mut self) { unsafe { UnmapViewOfFile(self.p as H); } } }

// ---------- red ----------
struct Net(H);
impl Drop for Net { fn drop(&mut self) { if !self.0.is_null() { unsafe { WinHttpCloseHandle(self.0); } } } }
/// Una petición de Windows en marcha. Cerrarla desde otro hilo despierta al que la esté esperando.
#[derive(Default)] pub struct Cord(AtomicIsize);
impl Cord { fn hold(&self, h: H) -> H { self.0.store(h as isize, Ordering::SeqCst); h } pub fn cut(&self) { let h = self.0.swap(0, Ordering::SeqCst); if h != 0 { unsafe { WinHttpCloseHandle(h as H); } } } }
struct Held<'a>(&'a Cord); impl Drop for Held<'_> { fn drop(&mut self) { self.0.cut(); } }
fn session() -> H {
    static S: OnceLock<usize> = OnceLock::new();
    *S.get_or_init(|| unsafe { let s = WinHttpOpen(wide(crate::net::UA).as_ptr(), 4, null_mut(), null_mut(), 0); WinHttpSetOption(s, 84, &0x2800, 4); WinHttpSetOption(s, 133, &1, 4); WinHttpSetOption(s, 118, &3, 4); WinHttpSetTimeouts(s, 8000, 8000, 15000, 20000); s as usize }) as H
}
/// El altavoz, por `winmm`, que Windows solo carga la primera vez que algo suena. Cinco trocitos en cola: una décima de segundo.
pub struct Speaker { h: H, f: Winmm, heads: Box<[WaveHead; 5]>, bufs: [Vec<[i16; 2]>; 5] }
#[repr(C)] #[derive(Clone, Copy)] struct WaveHead { data: *const c_void, len: u32, got: u32, user: usize, flags: u32, loops: u32, next: H, res: usize }
#[derive(Clone, Copy)] struct Winmm { open: unsafe extern "system" fn(*mut H, u32, *const u16, usize, usize, u32) -> u32, prep: WaveFn, undo: WaveFn, write: WaveFn, reset: unsafe extern "system" fn(H) -> u32, close: unsafe extern "system" fn(H) -> u32, at: unsafe extern "system" fn(H, *mut u32, u32) -> u32 }
type WaveFn = unsafe extern "system" fn(H, *mut WaveHead, u32) -> u32;
impl Speaker {
    pub fn open(rate: u32) -> Option<Speaker> {
        unsafe {
            let m = LoadLibraryExW(wide("winmm.dll").as_ptr(), null_mut(), 0x800); if m.is_null() { return None; } let g = |n: &std::ffi::CStr| Some(GetProcAddress(m, n.as_ptr() as *const u8)).filter(|p| !p.is_null());
            let f = Winmm { open: std::mem::transmute(g(c"waveOutOpen")?), prep: std::mem::transmute(g(c"waveOutPrepareHeader")?), undo: std::mem::transmute(g(c"waveOutUnprepareHeader")?), write: std::mem::transmute(g(c"waveOutWrite")?), reset: std::mem::transmute(g(c"waveOutReset")?), close: std::mem::transmute(g(c"waveOutClose")?), at: std::mem::transmute(g(c"waveOutGetPosition")?) };
            let (r, b) = (rate.to_le_bytes(), (rate * 4).to_le_bytes()); let two = |b: &[u8]| u16::from_le_bytes([b[0], b[1]]); let fmt = [1u16, 2, two(&r), two(&r[2..]), two(&b), two(&b[2..]), 4, 16, 0]; let mut h = null_mut(); let e = (f.open)(&mut h, u32::MAX, fmt.as_ptr(), 0, 0, 0); if e != 0 || h.is_null() { return None; }
            Some(Speaker { h, f, heads: Box::new([WaveHead { data: null(), len: 0, got: 0, user: 0, flags: 1, loops: 0, next: null_mut(), res: 0 }; 5]), bufs: Default::default() })
        }
    }
    fn free(&self) -> Option<usize> { (0..5).find(|&i| unsafe { std::ptr::read_volatile(&raw const self.heads[i].flags) } & 1 != 0) }
    pub fn room(&self) -> bool { self.free().is_some() }
    pub fn put(&mut self, b: &[[i16; 2]]) { let Some(i) = self.free() else { return }; unsafe { let h = &raw mut self.heads[i]; if !(*h).data.is_null() { (self.f.undo)(self.h, h, 48); } self.bufs[i] = b.to_vec(); *h = WaveHead { data: self.bufs[i].as_ptr() as H, len: b.len() as u32 * 4, got: 0, user: 0, flags: 0, loops: 0, next: null_mut(), res: 0 }; if (self.f.prep)(self.h, h, 48) != 0 || (self.f.write)(self.h, h, 48) != 0 { (*h).flags |= 1; } } }
    /// Muestras que han salido ya.
    pub fn played(&self) -> u64 { let mut t = [2u32, 0, 0]; unsafe { (self.f.at)(self.h, t.as_mut_ptr(), 12); } match t[0] { 2 => t[1] as u64, 4 => t[1] as u64 / 4, _ => 0 } }
}
impl Drop for Speaker { fn drop(&mut self) { unsafe { (self.f.reset)(self.h); for h in self.heads.iter_mut().filter(|h| !h.data.is_null()) { (self.f.undo)(self.h, h, 48); } (self.f.close)(self.h); } } }
pub fn http(a: &Ask, r: &mut Response) {
    unsafe {
        let u = a.u; let con = Net(WinHttpConnect(session(), wide(&u.host).as_ptr(), u.port, 0)); if con.0.is_null() { r.error = "Dirección no válida.".into(); return; }
        let own = Cord::default(); let cord = a.cord.unwrap_or(&own); let _held = Held(cord); let rq = cord.hold(WinHttpOpenRequest(con.0, wide(a.method).as_ptr(), wide(&norm_path(&u.path)).as_ptr(), null_mut(), null_mut(), null_mut(), if u.scheme == "https" { 0x80_0000 } else { 0 } | 0x40)); if rq.is_null() { r.error = "No se pudo crear la petición.".into(); return; }
        if WinHttpSetOption(rq, 155, &1, 4) != 0 { WinHttpSetOption(rq, 79, &1, 4); }   // certificados anulados: no se abren (si no hay forma de preguntarlo, se sigue)
        WinHttpSetOption(rq, 63, &7, 4); WinHttpSetOption(rq, 77, &2, 4);   // ni cookies ni redirecciones por su cuenta, ni jamás el usuario y la contraseña de Windows
        if a.flow > 2 { for o in [6, 7] { WinHttpSetOption(rq, o, &170_000, 4); } } if a.flow == 4 { WinHttpSetOption(rq, 133, &0, 4); WinHttpSetOption(rq, 114, null(), 0); }   // hay respuestas que tardan a propósito
        let me = crate::net::ua(&u.host); if me != crate::net::UA { WinHttpAddRequestHeaders(rq, wide(&format!("User-Agent: {me}\r\n")).as_ptr(), u32::MAX, 0xA000_0000); }
        for (k, v) in a.heads { WinHttpAddRequestHeaders(rq, wide(&format!("{k}: {v}\r\n")).as_ptr(), u32::MAX, if k.eq_ignore_ascii_case("user-agent") { 0xA000_0000 } else { 0x2000_0000 }); }
        let see = Watch { cord, home: Cell::new(false) }; let look = a.public || OUTER.load(Ordering::Relaxed); if look && WinHttpSetStatusCallback(rq, connecting, CONNECTING, 0) == usize::MAX { r.error = "No se pudo crear la petición.".into(); return; }
        let n = a.body.len() as u32; if WinHttpSendRequest(rq, null_mut(), 0, if n > 0 { a.body.as_ptr() } else { null() }, n, n, if look { &raw const see as usize } else { 0 }) == 0 || see.home.get() || WinHttpReceiveResponse(rq, null_mut()) == 0 {
            if see.home.get() { r.near = true; return; }
            let h = &u.host; r.error = match GetLastError() { 12007 => format!("No existe el sitio {h} o no hay conexión."), 12002 => "El sitio tarda demasiado en responder.".into(), 12029 => "El sitio rechaza la conexión.".into(), 12030 => format!("La conexión con {h} se ha cortado (el servidor, tu red o tu operador la rechazan)."), 12175 => format!("Conexión no segura: el certificado de {h} no es válido. No se ha cargado la página."), e => format!("Error de red {e}.") }; return;
        }
        let (mut st, mut n) = (0u32, 4); WinHttpQueryHeaders(rq, 19 | 0x2000_0000, null_mut(), &raw mut st as H, &mut n, null_mut()); r.status = st as u16; let text = |b: &[u16]| String::from_utf16_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]);
        n = 0; WinHttpQueryHeaders(rq, 22, null_mut(), null_mut(), &mut n, null_mut()); let mut buf = vec![0u16; n as usize / 2 + 2]; if WinHttpQueryHeaders(rq, 22, null_mut(), buf.as_mut_ptr() as H, &mut n, null_mut()) != 0 { r.heads = text(&buf).split("\r\n").skip(1).filter_map(|l| l.split_once(':')).map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string())).collect(); r.ctype = r.head("content-type").to_ascii_lowercase(); }
        let mut c: ConnInfo = zeroed(); c.size = size_of::<ConnInfo>() as u32; n = c.size; if WinHttpQueryOption(rq, 93, &raw mut c as H, &mut n) != 0 { let b = &c.far; r.near = match b[0] { 2 => near(<[u8; 4]>::try_from(&b[4..8]).unwrap().into()), 23 => near(<[u8; 16]>::try_from(&b[8..24]).unwrap().into()), _ => false }; } let t0 = std::time::Instant::now(); let mut heavy = Heavy::NONE;
        if a.flow == 4 { if r.status == 101 { talk(a, r, cord, rq); } return; }
        let ok = (200..300).contains(&r.status); let slow = |r: &Response| ["text/event-stream", "application/x-ndjson", "application/stream+json", "text/x-component"].iter().any(|t| r.ctype.starts_with(t)) || (r.ctype.starts_with("text/plain") && r.head("transfer-encoding").contains("chunked")); let live = a.flow == 3 && ok && slow(r);
        let mut sink = a.sink.filter(|_| ok && (a.flow == 2 || live || (a.flow == 1 && crate::save::keeps(r)))); if sink.is_some_and(|f| !f(r, vec![])) { return; } if live { WinHttpSetOption(rq, 6, &u32::MAX, 4); } let mut last = t0;
        loop {
            if r.req.dead() { return; } if sink.is_none() && t0.elapsed().as_secs() > 120 { r.error = "El sitio tarda demasiado en enviar la página.".into(); r.body.clear(); return; } let (mut av, mut got) = (0, 0); if WinHttpQueryDataAvailable(rq, &mut av) == 0 { if r.body.is_empty() || sink.is_some() { r.error = "La conexión se cortó.".into(); } break; } if av == 0 { break; }
            let o = r.body.len(); if !heavy.room(o + av as usize) { r.error = "Respuesta demasiado grande.".into(); r.body.clear(); break; } r.body.resize(o + av as usize, 0); let ok = WinHttpReadData(rq, r.body[o..].as_mut_ptr(), av, &mut got) != 0; r.body.truncate(o + if ok { got.min(av) as usize } else { 0 }); if !ok { if sink.is_some() { r.error = "La conexión se cortó.".into(); } break; }
            if a.flow == 3 && ok && sink.is_none() && last.elapsed().as_millis() > 200 { sink = a.sink; if sink.is_some_and(|f| !f(&Response { body: vec![], req: crate::net::Request { alive: r.req.alive.clone(), ..Default::default() }, heads: r.heads.clone(), ctype: r.ctype.clone(), status: r.status, near: r.near, ..Default::default() }, vec![])) { return; } heavy = Heavy::NONE; }   // lo que un script espera y no acaba de llegar, se le va dando
            if let Some(f) = sink { if live || r.body.len() >= crate::net::PIECE || (a.flow == 3 && last.elapsed().as_millis() > 100) { last = std::time::Instant::now(); let b = std::mem::take(&mut r.body); if !f(r, b) { return; } } }
        }
        if let Some(f) = sink { let b = std::mem::take(&mut r.body); if !b.is_empty() && r.error.is_empty() { f(r, b); } }
    }
}
/// Lo que hay que saber mientras se conecta: con qué se corta la petición, y si iba a la red de casa.
struct Watch<'a> { cord: &'a Cord, home: Cell<bool> }
/// Windows avisa de a qué dirección va a conectar justo antes de hacerlo, en el mismo hilo que hace la petición. Si es de la red de casa, se acaba ahí: no le llega ni un byte.
unsafe extern "system" fn connecting(_: H, ctx: usize, what: u32, info: H, n: u32) {
    if what != CONNECTING || ctx == 0 || info.is_null() { return; } let (w, s) = unsafe { (&*(ctx as *const Watch), std::slice::from_raw_parts(info as *const u16, n as usize)) }; let s = String::from_utf16_lossy(&s[..s.iter().position(|&c| c == 0).unwrap_or(s.len())]);
    let s = s.trim_start_matches('[').split([']', '%']).next().unwrap_or(""); if s.parse().map_or(true, near) { w.home.set(true); w.cord.cut(); }
}
const CONNECTING: u32 = 4;
/// Este proceso de la red solo sale a internet: lo que vaya a la de casa se lo deja a otro.
static OUTER: AtomicBool = AtomicBool::new(false);
/// Un WebSocket ya aceptado: lo que llega va a `sink` (con 1 un texto y con 2 unos datos) y lo que se le dice sale en otro hilo. Al acabar quedan en la respuesta el código y el porqué.
unsafe fn talk(a: &Ask, r: &mut Response, cord: &Cord, rq: H) { unsafe {
    WinHttpSetOption(rq, 6, &u32::MAX, 4); let h = WinHttpWebSocketCompleteUpgrade(rq, 0); if h.is_null() { r.error = format!("El sitio no acepta la conexión ({}).", GetLastError()); return; } cord.cut(); cord.hold(h); let Some(sink) = a.sink else { return }; if !sink(r, vec![]) { return; }
    let (hand, shut) = (h as usize, AtomicIsize::new(0)); let say = a.talk.as_ref().map(|t| std::ptr::from_ref(t) as usize); (r.status, r.heads) = (1006, vec![]); let end = AtomicIsize::new(0);
    std::thread::scope(|s| {
        if let Some(t) = say { let (shut, end) = (&shut, &end); s.spawn(move || { let t = &*(t as *const std::sync::mpsc::Receiver<(u8, Vec<u8>)>); let h = hand as H; loop { let (op, b) = match t.recv_timeout(std::time::Duration::from_millis(500)) { Ok(m) => m, Err(std::sync::mpsc::RecvTimeoutError::Timeout) if end.load(Ordering::SeqCst) == 0 => continue, _ => return }; if end.load(Ordering::SeqCst) != 0 { return; }
            if op == 7 { shut.store(1, Ordering::SeqCst); let code = u16::from_le_bytes([b.first().copied().unwrap_or(0), b.get(1).copied().unwrap_or(0)]); let why = b.get(2..).unwrap_or(&[]); WinHttpWebSocketShutdown(h, if code == 0 { 1005 } else { code }, if why.is_empty() { null() } else { why.as_ptr() }, why.len().min(123) as u32); return; }
            if WinHttpWebSocketSend(h, if op == 5 { 2 } else { 0 }, if b.is_empty() { null() } else { b.as_ptr() }, b.len() as u32) != 0 { return; } } }); }
        let (mut b, mut n) = (vec![0u8; 16 << 10], 0usize); loop {
            if r.req.dead() { break; } if n == b.len() { if n >= crate::net::BODY_MAX { r.error = "Mensaje demasiado grande.".into(); break; } b.resize(n * 2, 0); } let (mut got, mut ty) = (0, 0); if WinHttpWebSocketReceive(h, b[n..].as_mut_ptr(), (b.len() - n) as u32, &mut got, &mut ty) != 0 { r.error = "La conexión se cortó.".into(); break; } n += (got as usize).min(b.len() - n);
            match ty { 0 | 2 => { r.status = if ty == 2 { 1 } else { 2 }; let m = b[..n].to_vec(); n = 0; if b.len() > 1 << 20 { b = vec![0; 16 << 10]; } let ok = sink(r, m); r.status = 1006; if !ok { break; } } 4 => { let (mut st, mut why, mut k) = (0u16, [0u8; 123], 0); WinHttpWebSocketQueryCloseStatus(h, &mut st, why.as_mut_ptr(), 123, &mut k); r.status = if st == 0 { 1005 } else { st }; r.body = why[..(k as usize).min(123)].to_vec(); if shut.load(Ordering::SeqCst) == 0 { WinHttpWebSocketClose(h, if matches!(st, 0 | 1005) { 1000 } else { st }, null(), 0); } break; } _ => {} }
        } end.store(1, Ordering::SeqCst); cord.cut();
    });
} }

// ---------- varios ----------
pub fn decode(cp: u32, b: &[u8]) -> Option<String> { let n = i32::try_from(b.len()).ok()?; unsafe { let m = MultiByteToWideChar(cp, 0, b.as_ptr(), n, null_mut(), 0); if m <= 0 { return None; } let mut w = vec![0u16; m as usize]; MultiByteToWideChar(cp, 0, b.as_ptr(), n, w.as_mut_ptr(), m); Some(String::from_utf16_lossy(&w)) } }
/// Devuelve al sistema la memoria que Windows guarda por si acaso (3 = HeapOptimizeResources, en todos los montones).
pub fn trim() { unsafe { let v = [1u32, 0]; HeapSetInformation(null_mut(), 3, v.as_ptr(), 8); HeapCompact(GetProcessHeap(), 0); } }
pub fn private_bytes() -> usize { unsafe { let mut m: MemInfo = zeroed(); m.size = size_of::<MemInfo>() as u32; K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m, m.size); m.v[8] } }
/// Azar del sistema, el que sirve para claves.
pub fn random(b: &mut [u8]) { unsafe { assert!(BCryptGenRandom(null_mut(), b.as_mut_ptr(), b.len() as u32, 2) >= 0); } }
/// Cifra o descifra ahí mismo. Falso: no se ha podido o, al descifrar, no es lo que se cifró.
fn gcm(key: &[u8; 32], what: &str, nonce: &[u8], tag: &mut [u8], b: &mut [u8], open: bool) -> bool {
    let (mut k, mut got) = (null_mut(), 0); let Ok(n) = u32::try_from(b.len()) else { return false }; let a = Auth { size: size_of::<Auth>() as u32, ver: 1, nonce: nonce.as_ptr(), nn: nonce.len() as u32, aad: what.as_ptr(), na: what.len() as u32, tag: tag.as_mut_ptr(), nt: tag.len() as u32, mac: null_mut(), nm: 0, sum: 0, data: 0, fl: 0 };
    unsafe { if BCryptGenerateSymmetricKey(0x1E1 as H, &mut k, null_mut(), 0, key.as_ptr(), 32, 0) < 0 { return false; } let p = b.as_mut_ptr(); let ok = if open { BCryptDecrypt(k, p, n, &a, null_mut(), 0, p, n, &mut got, 0) } else { BCryptEncrypt(k, p, n, &a, null_mut(), 0, p, n, &mut got, 0) } >= 0; BCryptDestroyKey(k); ok && got == n }
}
const SEAL: &[u8] = b"NAV1";
/// Cierra unos datos con llave. `what` va comprobado: lo cerrado con un nombre no se abre con otro.
pub fn lock(key: &[u8; 32], what: &str, mut b: Vec<u8>) -> Option<Vec<u8>> { let (mut nonce, mut tag) = ([0; 12], [0; 16]); random(&mut nonce); gcm(key, what, &nonce, &mut tag, &mut b, false).then(|| [SEAL, &nonce, &tag, &b].concat()) }
pub fn unlock(key: &[u8; 32], what: &str, mut b: Vec<u8>) -> Option<Vec<u8>> { let (h, b) = b.split_at_mut_checked(32)?; let (seal, h) = h.split_at_mut(4); let (nonce, tag) = h.split_at_mut(12); (seal == SEAL && gcm(key, what, nonce, tag, b, true)).then(|| b.to_vec()) }
pub fn print(s: &str) { let _ = std::io::stdout().write_all(s.as_bytes()); let _ = std::io::stdout().flush(); }
static MAIN: AtomicIsize = AtomicIsize::new(0);
/// Avisa a la ventana, desde cualquier hilo, de que hay descargas terminadas.
/// Un aviso de que ha llegado algo, y solo uno hasta que se atienda, aunque lleguen miles.
pub fn wake() { let h = MAIN.load(Ordering::Relaxed); if h != 0 && !WOKEN.swap(true, Ordering::SeqCst) { unsafe { PostMessageW(h as H, WM_NET, 0, 0); } } }

// ---------- ventana ----------
static WOKEN: AtomicBool = AtomicBool::new(false); const WM_NET: u32 = 0x8001; const WM_BLUR: u32 = 0x8002; const EM_SETSEL: u32 = 0xB1;
#[derive(Clone, Copy)]
struct Wins { main: H, view: H, addr: H, edit: H, multi: bool, old_addr: isize, old_edit: isize, fg: u32, bg: u32, track: bool, fresh: bool, /** el cursor de escribir en la página */ caret: Option<(i32, i32, i32)>, /** la primera mitad de una letra que llega en dos */ half: u16, /** botón apretado: el ratón es de la página hasta que lo suelte */ held: bool, /** dónde y cuándo se pulsó en la página por última vez */ hit: (i32, i32, u32), /** cuándo se abrió el cuadro de escribir, si el botón se apretó en él, y lo seleccionado */ born: u32, grip: bool, at: (u32, u32), /** la pulsación la mando yo, no la persona */ mine: bool }
thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; static WINS: Cell<Wins> = const { Cell::new(Wins { main: null_mut(), view: null_mut(), addr: null_mut(), edit: null_mut(), multi: false, old_addr: 0, old_edit: 0, fg: 0, bg: 0, track: false, fresh: false, caret: None, half: 0, held: false, hit: (0, 0, 0), born: 0, grip: false, at: (0, 0), mine: false }) }; }
// Las fuentes que usan los dos cuadros de texto, que no pueden desaparecer mientras tanto.
thread_local! { static CUE: RefCell<(u32, Vec<u16>)> = const { RefCell::new((0, vec![])) }; }
/// Escribe en el cuadro vacío lo que la página pone de muestra.
unsafe fn cue(h: H) { unsafe { if GetWindowTextLengthW(h) > 0 { return; } CUE.with_borrow(|(c, s)| { if s.len() < 2 { return; } let dc = GetDC(h); if let Some(f) = HELD.with_borrow(|l| l[1].as_ref().map(|f| f.0)) { let was = SelectObject(dc, f); SetTextColor(dc, *c); SetBkMode(dc, 1); TextOutW(dc, 0, 0, s.as_ptr(), s.len() as i32 - 1); SelectObject(dc, was); } ReleaseDC(h, dc); }); } }
thread_local! { static HELD: RefCell<[Option<Pen>; 2]> = const { RefCell::new([None, None]) }; }
fn wins() -> Wins { WINS.get() }
fn set(f: impl FnOnce(&mut Wins)) { let mut w = WINS.get(); f(&mut w); WINS.set(w); }
/// Usa la aplicación y después, ya sin tenerla prestada, ejecuta lo que haya pedido.
fn act<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    let (r, cmds) = APP.with(|a| { let mut a = a.try_borrow_mut().ok()?; let app = a.as_mut()?; let r = catch_unwind(AssertUnwindSafe(|| { let r = f(app); app.sync(); r })); Some((r.ok(), std::mem::take(&mut app.cmds))) })?;
    for c in cmds { unsafe { exec(c); } } r
}
unsafe fn exec(c: Cmd) {
    unsafe {
        let w = wins();
        match c {
            Cmd::View => { InvalidateRect(w.view, null(), 0); } Cmd::Rows(a, b) => { InvalidateRect(w.view, &Rect { l: 0, t: a, r: 1 << 15, b }, 0); } Cmd::ViewNow => { InvalidateRect(w.view, null(), 0); UpdateWindow(w.view); } Cmd::Chrome => { InvalidateRect(w.main, null(), 0); } Cmd::Bar => place(), Cmd::Full(on, bare) => whole(w.main, w.view, on, bare), Cmd::Tie(on) => tie(w.view, on),
            Cmd::Title(s) => { SetWindowTextW(w.main, wide(&s).as_ptr()); } Cmd::Addr(s) => { let s = if GetFocus() == w.addr { s } else { act(|a| a.addr_fit(&s)).unwrap_or(s) }; SetWindowTextW(w.addr, wide(&s).as_ptr()); } Cmd::FocusAddr => { SetFocus(w.addr); SendMessageW(w.addr, EM_SETSEL, 0, -1); } Cmd::FocusView => { SetFocus(w.view); } Cmd::FocusEdit => if !w.edit.is_null() { SetFocus(w.edit); }
            Cmd::Hand(c) => if w.edit.is_null() { SetFocus(w.view); act(|a| a.stroke(Key::Char(c), Mods { ctrl: true, ..Default::default() }, 0)); if c == 'V' { paste(w.view); } } else { SetFocus(w.edit); match c { 'A' => SendMessageW(w.edit, EM_SETSEL, 0, -1), 'X' => SendMessageW(w.edit, 0x300, 0, 0), 'C' => SendMessageW(w.edit, 0x301, 0, 0), _ => SendMessageW(w.edit, 0x302, 0, 0) }; },
            Cmd::Caret(c) => { set(|w| w.caret = c); if GetFocus() == w.view { blink(); } }
            Cmd::Place(x, y) => { if !w.edit.is_null() { SetWindowPos(w.edit, null_mut(), x, y, 0, 0, 0x15); } } Cmd::Retype(s, (a, b)) => if !w.edit.is_null() {
                let more = |k: u32| if w.multi { s.encode_utf16().take(k as usize).filter(|&c| c == 10).count() as u32 } else { 0 }; let (a, b) = (a.saturating_add(more(a)), b.saturating_add(more(b))); let t = if w.multi { s.replace('\n', "\r\n") } else { s }; if text_of(w.edit) != t { SetWindowTextW(w.edit, wide(&t).as_ptr()); } SendMessageW(w.edit, EM_SETSEL, a as usize, b as isize); SendMessageW(w.edit, 0xB7, 0, 0); let at = picked_in(w.edit); set(|w| w.at = at);
            }
            Cmd::Scroll(h, page, pos) => { SetScrollInfo(w.view, 1, &ScrollInfo { size: 28, mask: 0x1F, min: 0, max: (h - 1).max(0), page: page as u32, pos, track: 0 }, 1); }
            Cmd::Edit(None) => { let e = w.edit; set(|w| w.edit = null_mut()); if !e.is_null() { DestroyWindow(e); } }
            Cmd::Edit(Some(e)) => {
                let e = *e;
                let style = 0x5000_0000 | if e.multi { 0x4 | 0x40 | 0x1000 } else { 0x80 } | if e.password { 0x20 } else { 0 } | if e.lock { 0x800 } else { 0 }; let t = if e.multi { e.text.replace('\n', "\r\n") } else { e.text };
                let h = CreateWindowExW(0, wide("EDIT").as_ptr(), wide(&t).as_ptr(), style, e.x, e.y, e.w, e.h, w.view, null_mut(), null_mut(), null_mut()); if h.is_null() { return; }
                let f = pen(&e.font); SendMessageW(h, 0x30, f.0 as usize, 0); SendMessageW(h, 0xC5, e.max as usize, 0); SendMessageW(h, 0xD3, 3, 0); CUE.set((bgr(e.cue.0), wide(&e.cue.1))); let old = SetWindowLongPtrW(h, -4, edit_proc as *const () as isize); set(|w| { w.edit = h; w.multi = e.multi; w.old_edit = old; w.fg = bgr(e.fg); w.bg = bgr(e.bg); w.born = GetTickCount(); w.at = (u32::MAX, 0); w.grip = false; }); HELD.with_borrow_mut(|h| h[1] = Some(f)); if GetFocus() == w.addr { return; }   // una página no le quita el teclado a quien escribe una dirección
                SendMessageW(h, EM_SETSEL, 0, -1); SetFocus(h); let (x, y, t) = w.hit; let (dx, dy) = (x - e.x, y - e.y); let near = GetTickCount().wrapping_sub(t) < 1500 && dx > -40 && dx < e.w + 40 && dy > -40 && (dy < e.h + 40);
                if near { set(|w| { w.hit.2 = t.wrapping_sub(5000); w.mine = true; }); let l = (dx.clamp(0, e.w - 1) as isize & 0xFFFF) | (dy.clamp(0, e.h - 1) as isize) << 16; let down = w.held && GetKeyState(1) < 0; if down { set(|w| { w.held = false; w.grip = true; }); } SendMessageW(h, 0x201, 1, l); if !down { SendMessageW(h, 0x202, 0, l); } set(|w| w.mine = false); }   // el cursor va donde ha pulsado, y puede seguir arrastrando desde ahí
                told(h);
            }
            Cmd::Menu { items, x, y } => {
                let mut open = vec![CreatePopupMenu()]; let m = open[0];
                for (i, t) in items.iter().enumerate() { open.truncate(t.depth + 1); let up = open[open.len() - 1]; let (kind, id) = if t.sep { (0x800, 0) } else if items.get(i + 1).is_some_and(|n| n.depth > t.depth) { let s = CreatePopupMenu(); open.push(s); (0x10, s as usize) } else { (0, i + 1) }; AppendMenuW(up, kind | if t.on { 8 } else { 0 } | if t.off { 1 } else { 0 }, id, wide(&t.text.replace('&', "&&")).as_ptr()); } let mut p = Point { x, y }; ClientToScreen(w.view, &mut p); let mut r = Rect::default(); GetClientRect(w.view, &mut r); let wide = r.r;   // el del final de la barra, hacia dentro
                let r = TrackPopupMenu(m, 0x100 | if x >= wide { 8 } else { 0 }, p.x, p.y, 0, w.view, null_mut()); DestroyMenu(m); if r > 0 { act(|a| a.menu_pick(r as usize - 1)); }
            }
            Cmd::Shape(c) => if w.track { point(c); }, Cmd::Copy(s) => copy(w.main, &s, false), Cmd::CopySecret(s) => copy(w.main, &s, true), Cmd::Flash => if GetForegroundWindow() != w.main { FlashWindow(w.main, 1); }, Cmd::Quit => { DestroyWindow(w.main); }
        }
    }
}
/// Al portapapeles. `secret`: sin quedarse en su historial ni pasar a otros equipos.
unsafe fn copy(h: H, s: &str, secret: bool) {
    unsafe {
        let t = wide(&s.replace("\r\n", "\n").replace('\n', "\r\n")); if OpenClipboard(h) == 0 { return; } EmptyClipboard(); let m = GlobalAlloc(2, t.len() * 2); if !m.is_null() { let p = GlobalLock(m) as *mut u16; if p.is_null() { GlobalFree(m); } else { std::ptr::copy_nonoverlapping(t.as_ptr(), p, t.len()); GlobalUnlock(m); if SetClipboardData(13, m).is_null() { GlobalFree(m); } } }
        if secret { for n in ["ExcludeClipboardContentFromMonitorProcessing", "CanIncludeInClipboardHistory", "CanUploadToCloudClipboard"] { let m = GlobalAlloc(0x42, 4); if !m.is_null() && SetClipboardData(RegisterClipboardFormatW(wide(n).as_ptr()), m).is_null() { GlobalFree(m); } } } CloseClipboard();
    }
}
/// Pone el cursor de escribir donde toca, o lo quita.
unsafe fn blink() { unsafe { let w = wins(); DestroyCaret(); if let Some((x, y, h)) = w.caret { CreateCaret(w.view, null_mut(), (h / 14).clamp(1, 4), h); SetCaretPos(x, y); ShowCaret(w.view); } } }
/// Pega lo que haya en el portapapeles. Solo se llama cuando la persona lo pide.
unsafe fn paste(h: H) { unsafe { match pasted(h) { Some(s) => { act(|a| a.typed(s, true)); } None => if let Some(b) = snapped(h) { act(|a| a.pasted_pic(b)); } } } }
/// Si es una imagen: el PNG, si lo hay, o lo que da Windows con la cabecera de un BMP delante.
unsafe fn snapped(h: H) -> Option<Vec<u8>> {
    unsafe {
        if OpenClipboard(h) == 0 { return None; } let get = |k: u32| { let m = GetClipboardData(k); let p = if m.is_null() { null_mut() } else { GlobalLock(m) as *const u8 }; if p.is_null() { return None; } let n = GlobalSize(m); let o = (n <= crate::net::BIG_MAX).then(|| std::slice::from_raw_parts(p, n).to_vec()); GlobalUnlock(m); o };
        let r = get(RegisterClipboardFormatW(wide("PNG").as_ptr())).filter(|b| b.starts_with(b"\x89PNG")).or_else(|| { let d = get(8)?; let n = |i: usize| d.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])); let bits = n(14)? & 0xFFFF; let pal = match n(32)? { 0 if bits <= 8 => 1 << bits, k => k.min(256) }; let at = 14 + n(0)? + 4 * pal + if n(0)? == 40 && n(16)? == 3 { 12 } else { 0 }; let mut b = b"BM".to_vec(); b.extend((d.len() as u32 + 14).to_le_bytes()); b.extend([0; 4]); b.extend(at.to_le_bytes()); b.extend(d); Some(b) }); CloseClipboard(); r
    }
}
/// Lo que hay en el portapapeles, si es texto.
unsafe fn pasted(h: H) -> Option<String> {
    unsafe {
        if OpenClipboard(h) == 0 { return None; } let m = GetClipboardData(13); let p = if m.is_null() { null_mut() } else { GlobalLock(m) as *mut u16 }; let mut o = None;
        if !p.is_null() { let l = std::slice::from_raw_parts(p, GlobalSize(m) / 2); let n = l.iter().position(|&c| c == 0).unwrap_or(l.len()); o = Some(String::from_utf16_lossy(&l[..n]).replace("\r\n", "\n")); GlobalUnlock(m); } CloseClipboard(); o
    }
}
/// El signo que da una tecla que no es de las de `key_of`, sin alterar los acentos a medio escribir.
fn sign_of(vk: usize, l: isize) -> Option<Key> {
    let mut st = [0u8; 256]; let mut b = [0u16; 8]; let n = unsafe { GetKeyboardState(st.as_mut_ptr()); ToUnicodeEx(vk as u32, (l >> 16 & 0xFF) as u32, st.as_ptr(), b.as_mut_ptr(), 8, 4, GetKeyboardLayout(0)) };
    if n < 0 { return Some(Key::Sign('\0', vk as u8)); } char::decode_utf16(b[..(n as usize).min(8)].iter().copied()).next()?.ok().filter(|c| !c.is_control()).map(|c| Key::Sign(c, vk as u8))
}
fn point(c: Cursor) { unsafe { SetCursor(LoadCursorW(null_mut(), match c { Cursor::Gone => { SetCursor(null_mut()); return; } Cursor::Text => 32513, Cursor::Hand => 32649, Cursor::Cross => 32515, Cursor::Move => 32646, Cursor::No => 32648, Cursor::Wait => 32514, Cursor::Busy => 32650, Cursor::Help => 32651, Cursor::Wide => 32644, Cursor::Tall => 32645, Cursor::Rise => 32643, Cursor::Fall => 32642, Cursor::Arrow | Cursor::Auto => 32512 })); } }
unsafe fn text_of(h: H) -> String { unsafe { let n = GetWindowTextLengthW(h); let mut b = vec![0u16; n as usize + 1]; let n = GetWindowTextW(h, b.as_mut_ptr(), n + 1); String::from_utf16_lossy(&b[..n as usize]) } }
fn mods() -> Mods { let d = |k| unsafe { GetKeyState(k) < 0 }; Mods { ctrl: d(0x11), alt: d(0x12), shift: d(0x10) } }
/// Una tecla que se aprieta o se suelta: la ve la página.
fn struck(m: u32, w: usize, l: isize) -> Option<Key> { let d = mods(); let odd = d.alt && d.ctrl || (d.shift && !d.ctrl && matches!(w, 0x30..=0x39 | 0xBA..=0xE2)); let k = if odd { sign_of(w, l).or_else(|| key_of(w)) } else { key_of(w).or_else(|| sign_of(w, l)) }?; act(|a| a.stroke(k, d, if m == 0x101 { 2 } else { (l >> 30 & 1) as u8 })); Some(k) }
/// Lo seleccionado en el cuadro de escribir, contando cada fin de línea como una letra.
unsafe fn picked_in(h: H) -> (u32, u32) { unsafe { let (mut a, mut b) = (0u32, 0u32); SendMessageW(h, 0xB0, &raw mut a as usize, &raw mut b as isize); if wins().multi { let t: Vec<u16> = text_of(h).encode_utf16().collect(); let less = |k: u32| k - t.iter().take(k as usize).filter(|&&c| c == 13).count() as u32; (less(a), less(b)) } else { (a, b) } } }
/// Si ha cambiado lo seleccionado, se le dice a la página.
unsafe fn told(h: H) { unsafe { if wins().edit != h { return; } let at = picked_in(h); if at != wins().at { set(|w| w.at = at); act(|a| a.edit_sel(at)); } } }
fn key_of(vk: usize) -> Option<Key> {
    Some(match vk { 0x26 => Key::Up, 0x28 => Key::Down, 0x25 => Key::Left, 0x27 => Key::Right, 0x21 => Key::PageUp, 0x22 => Key::PageDown, 0x24 => Key::Home, 0x23 => Key::End, 0x20 => Key::Space, 0x08 => Key::Back, 0x09 => Key::Tab, 0x72 => Key::F3, 0x73 => Key::F4, 0x74 => Key::F5, 0x75 => Key::F6, 0x7A => Key::F11, 0x7B => Key::F12, 0x0D => Key::Enter, 0x1B => Key::Esc, 0x2E => Key::Del, 0x10 => Key::Shift, 0x11 => Key::Ctrl, 0x6B | 0xBB => Key::Plus, 0x6D | 0xBD => Key::Minus, 0x60 => Key::Char('0'), 0x30..=0x39 | 0x41..=0x5A => Key::Char(vk as u8 as char), _ => return None })
}
fn xy(l: isize) -> (i32, i32) { (l as i16 as i32, (l >> 16) as i16 as i32) }
unsafe fn place() {
    unsafe {
        let w = wins(); let (mut r, mut v) = (Rect::default(), Rect::default()); GetClientRect(w.main, &mut r); let Some(ch) = act(|a| a.chrome_h()) else { return }; ShowWindow(w.addr, if ch > 0 { 5 } else { 0 }); MoveWindow(w.view, 0, ch, r.r, (r.b - ch).max(0), 1); GetClientRect(w.view, &mut v);
        let still = GetFocus() != w.addr; if still { addr_turn(w.addr, true); } if let Some(([x, y, ww, h], f)) = act(|a| { a.resize(r.r, v.r, v.b); a.addr_box() }) { let f = pen(&f); SendMessageW(w.addr, 0x30, f.0 as usize, 0); HELD.with_borrow_mut(|h| h[0] = Some(f)); MoveWindow(w.addr, x, y, ww, h, 1); } if still { addr_turn(w.addr, false); }
    }
}
// Mientras un juego tiene cogido el ratón: dónde se le devuelve tras cada movimiento, y dónde ha quedado.
thread_local! { static TIE: Cell<Option<[i32; 4]>> = const { Cell::new(None) }; }
unsafe fn here() -> (i32, i32) { let mut p = Point { x: 0, y: 0 }; unsafe { GetCursorPos(&mut p); } (p.x, p.y) }
unsafe fn tie(view: H, on: bool) {
    unsafe {
        if !on { if TIE.take().is_some() { ClipCursor(null()); point(Cursor::Arrow); } return; } let (mut r, (x, y)) = (Rect::default(), here()); GetWindowRect(view, &mut r); let (mx, my) = ((r.r - r.l) / 4, (r.b - r.t) / 4);
        let (x, y) = (x.clamp(r.l + mx, r.r - mx), y.clamp(r.t + my, r.b - my)); SetCursorPos(x, y); let p = here(); ClipCursor(&r); point(Cursor::Gone); TIE.set(Some([x, y, p.0, p.1]));
    }
}
unsafe fn tug() { unsafe { let Some([x, y, a, b]) = TIE.get() else { return }; let p = here(); if p == (a, b) { return; } SetCursorPos(x, y); let q = here(); TIE.set(Some([x, y, q.0, q.1])); SetCursor(null_mut()); act(|s| s.shoved(p.0 - a, p.1 - b)); } }
thread_local! { static TRACK: Cell<bool> = const { Cell::new(false) }; }
thread_local! { static BEFORE: Cell<Option<(isize, [u32; 11])>> = const { Cell::new(None) }; }
/// La ventana ocupa toda la pantalla en la que está, o vuelve a como estaba. `bare`: sin barra de desplazamiento.
unsafe fn whole(h: H, view: H, on: bool, bare: bool) {
    unsafe {
        ShowScrollBar(view, 1, !bare as i32); let was = BEFORE.get(); if on && was.is_none() { let mut p = [0u32; 11]; p[0] = 44; GetWindowPlacement(h, p.as_mut_ptr()); let st = GetWindowLongPtrW(h, -16); BEFORE.set(Some((st, p))); let mut m = [0i32; 10]; m[0] = 40; GetMonitorInfoW(MonitorFromWindow(h, 2), m.as_mut_ptr()); SetWindowLongPtrW(h, -16, st & !0xCF_0000); SetWindowPos(h, null_mut(), m[1], m[2], m[3] - m[1], m[4] - m[2], 0x20); }
        else if let (false, Some((st, p))) = (on, was) { BEFORE.set(None); SetWindowLongPtrW(h, -16, st | GetWindowLongPtrW(h, -16) & 0x1000_0000); SetWindowPlacement(h, p.as_ptr()); SetWindowPos(h, null_mut(), 0, 0, 0, 0, 0x27); } place(); act(|a| a.cmds.push(Cmd::View));
    }
}
/// Enseña las primeras `h` filas de un lienzo a la altura `y`.
unsafe fn show(dc: H, c: &crate::paint::Canvas, y: i32, h: i32) { let h = h.min(c.h); let b = BmiHeader { size: 40, w: c.w, h: -h, planes: 1, bits: 32, comp: 0, img: 0, xp: 0, yp: 0, used: 0, imp: 0, colors: [0] }; unsafe { SetDIBitsToDevice(dc, 0, y, c.w as u32, h as u32, 0, 0, 0, h as u32, c.px.as_ptr(), &b, 0); } }
unsafe extern "system" fn main_proc(h: H, m: u32, w: usize, l: isize) -> isize {
    unsafe {
        match m {
            WM_NET => { WOKEN.store(false, Ordering::SeqCst); act(App::on_net); } 0x05 => { if !wins().view.is_null() { act(|a| a.show(w != 1)); if w != 1 { place(); } } } 0x14 => return 1, 0x07 => { SetFocus(wins().view); }
            0x0F => { let mut p: Paint = zeroed(); let dc = BeginPaint(h, &mut p); act(|a| if let Some(c) = a.paint_chrome() { show(dc, c, 0, c.h); }); EndPaint(h, &p); }
            0x20A | 0x20E => return SendMessageW(wins().view, m, w, l), 0x133 => { let dc = w as H; SetTextColor(dc, 0xE6_E6E6); SetBkColor(dc, 0x1F_1C1B); SetDCBrushColor(dc, 0x1F_1C1B); return GetStockObject(18) as isize; }
            0x4A => { if let Some(u) = deed::parcel(l) { act(|a| a.handed(&u)); if IsIconic(h) != 0 { ShowWindow(h, 9); } SetForegroundWindow(h); return 1; } } 0x1A => act(App::retheme).unwrap_or(()), 0x06 => { if w & 0xFFFF != 0 { act(App::back_here); } return DefWindowProcW(h, m, w, l); }
            0x10 => if act(App::stay) != Some(true) { return DefWindowProcW(h, m, w, l); },
            0x24 => { *(l as *mut Point).add(3) = Point { x: 400, y: 260 }; }
            0x2E0 => { act(|a| a.set_dpi((w & 0xFFFF) as f32 / 96.)); let r = *(l as *const Rect); SetWindowPos(h, null_mut(), r.l, r.t, r.r - r.l, r.b - r.t, 0x14); place(); }
            0x201 | 0x207 => { let (x, y) = xy(l); if act(|a| { a.chrome_click(x, y, m == 0x207); a.tab_held() }) == Some(true) { SetCapture(h); } }
            0x202 => { if act(|a| a.tab_held()) == Some(true) { ReleaseCapture(); } act(App::tab_drop); } 0x215 => { act(App::tab_drop); } 0x2A3 => { TRACK.set(false); act(App::bar_leave); }
            0x200 => { if !TRACK.replace(true) && shelf::lab("NAV_RATON").is_none() { TrackMouseEvent(&mut Track { size: size_of::<Track>() as u32, flags: 2, h, hover: 0 }); } let (x, y) = xy(l); act(|a| a.bar_move(x, y)); } 0x205 => { let (x, y) = xy(l); act(|a| a.chrome_menu(x, y)); } 0x02 => PostQuitMessage(0), _ => return DefWindowProcW(h, m, w, l),
        }
        0
    }
}
unsafe extern "system" fn view_proc(h: H, m: u32, w: usize, l: isize) -> isize {
    unsafe {
        match m {
            0x0F => { let mut p: Paint = zeroed(); let dc = BeginPaint(h, &mut p); let on = [p.rc.t, p.rc.b]; act(|a| a.paint_rows(on, &mut |c, y, hh| { show(dc, c, y, hh); })); EndPaint(h, &p); }
            0x14 => return 1, WM_BLUR => { if w == wins().edit as usize && GetFocus() as usize != w { act(App::edit_blur); } }
            0x111 => { let e = wins().edit; if w >> 16 == 0x300 && l == e as isize && !e.is_null() { let s = text_of(e).replace('\r', ""); let at = picked_in(e); set(|w| w.at = at); if s.chars().nth(1).is_none() && CUE.with_borrow(|c| c.1.len() > 1) { InvalidateRect(e, null_mut(), 1); } act(|a| a.edit_put(s, at)); } }   // EN_CHANGE
            0x133 | 0x138 => { let (k, dc) = (wins(), w as H); SetTextColor(dc, k.fg); SetBkColor(dc, k.bg); SetDCBrushColor(dc, k.bg); return GetStockObject(18) as isize; }
            0x20A | 0x20E => { let side = m == 0x20E; let (d, k) = ((w >> 16) as i16 as f32 * if side { -1. } else { 1. }, Mods { ctrl: w & 8 != 0 && !side, shift: w & 4 != 0 || side, alt: false }); let (mut p, mut r) = (Point { x: l as i16 as i32, y: (l >> 16) as i16 as i32 }, Rect::default()); ScreenToClient(h, &mut p); GetClientRect(h, &mut r); let on = p.x >= 0 && p.y >= 0 && p.x < r.r && p.y < r.b; act(|a| { if on { a.mouse_move(p.x, p.y); } a.wheel(d, k); }); }   // puede no haberse movido desde que se abrió la página
            0x115 => {
                let mut s = ScrollInfo { size: 28, mask: 0x1F, min: 0, max: 0, page: 0, pos: 0, track: 0 }; GetScrollInfo(h, 1, &mut s);
                act(|a| { if a.tabs.is_empty() { return; } let (y, pg) = (a.tabs[a.cur].sy, s.page as f32 * 0.9); match w & 0xFFFF { 0 => a.key(Key::Up, Mods::default()), 1 => a.key(Key::Down, Mods::default()), 2 => a.scroll_to(y - pg), 3 => a.scroll_to(y + pg), 4 | 5 => a.scroll_to(s.track as f32), 6 => a.scroll_to(0.), 7 => a.scroll_to(1e9), _ => {} } });
            }
            0x07 => blink(), 0x08 => { DestroyCaret(); if TIE.get().is_some() { act(App::untie); } }
            0x102 => { let c = w as u16; let half = wins().half; set(|w| w.half = 0); let s = match c { 0xD800..=0xDBFF => { set(|w| w.half = c); return 0; } 0xDC00..=0xDFFF => String::from_utf16(&[half, c]).unwrap_or_default(), 0..=0x1F | 0x7F => return 0, _ => String::from_utf16_lossy(&[c]) }; act(|a| a.typed(s, false)); }
            0x100 | 0x101 => { let d = mods(); if let Some(k) = struck(m, w, l) { if m == 0x100 && k == Key::Char('V') && d.ctrl && !d.alt { paste(h); } } }
            0x200 if TIE.get().is_some() => tug(),
            0x200 => {
                if !wins().track { TrackMouseEvent(&mut Track { size: size_of::<Track>() as u32, flags: 2, h, hover: 0 }); set(|w| w.track = true); } let (x, y) = xy(l);
                if let Some(c) = act(|a| a.mouse_move(x, y)) { point(c); }
            }
            0x2A3 => { set(|w| w.track = false); act(App::mouse_leave); } 0x20 if l & 0xFFFF == 1 => return 1, 0x201 | 0x204 | 0x207 => { if m == 0x201 { SetFocus(h); SetCapture(h); set(|w| w.held = true); } let (x, y) = xy(l); set(|w| w.hit = (x, y, GetTickCount())); act(|a| a.press(x, y, match m { 0x201 => 0, 0x207 => 1, _ => 2 }, mods())); }
            0x215 if wins().held => { set(|w| w.held = false); act(|a| a.click(-1, -1, 0, Mods::default())); }   // se lo ha quitado otro programa
            0x202 | 0x205 | 0x208 => { if m == 0x202 && wins().held { set(|w| w.held = false); ReleaseCapture(); } let (x, y) = xy(l); act(|a| a.click(x, y, match m { 0x202 => 0, 0x208 => 1, _ => 2 }, mods())); } 0x20C => { act(|a| a.hist_go(w >> 16 == 1)); return 1; } _ => return DefWindowProcW(h, m, w, l),
        }
        0
    }
}
unsafe extern "system" fn edit_proc(h: H, m: u32, w: usize, l: isize) -> isize {
    unsafe {
        if m == 0x0F { let r = CallWindowProcW(wins().old_edit, h, m, w, l); cue(h); return r; } let mut m = m; if matches!(m, 0x100 | 0x101 | 0x201 | 0x202 | 0x302) && act(|a| a.page_typing()) == Some(true) {
            let k = wins(); let at = || { let mut p = Point { x: l as i16 as i32, y: (l >> 16) as i16 as i32 }; ClientToScreen(h, &mut p); ScreenToClient(k.view, &mut p); (p.x, p.y) };
            match (m, w) {
                (0x100, 0x0D) if !k.multi => { act(App::edit_enter); return 0; } (0x101, 0x0D) if !k.multi => return 0, (_, 0x09) if m < 0x200 => { if m == 0x100 { act(|a| a.stroke(Key::Tab, mods(), (l >> 30 & 1) as u8)); } return 0; }
                (0x100, 0x1B) => { if act(App::offer_esc) != Some(true) { struck(m, w, l); } return 0; } (_, 0x26 | 0x28) if m < 0x200 && !k.multi => { if m == 0x101 || act(|a| a.offer_move(w == 0x28)) != Some(true) { struck(m, w, l); } return 0; }
                (0x100 | 0x101, _) => { struck(m, w, l); } (0x302, _) => paste(h),
                (0x201, _) if !k.mine => { let (x, y) = at(); set(|w| w.grip = true); act(|a| a.press(x, y, 0, mods())); if GetTickCount().wrapping_sub(k.born) < 500 { set(|w| w.born = 0); m = 0x203; } }   // la segunda pulsación de dos seguidas: la primera fue en la página
                (0x202, _) if k.grip && !k.mine => { let (x, y) = at(); set(|w| w.grip = false); let r = CallWindowProcW(k.old_edit, h, m, w, l); told(h); act(|a| a.click(x, y, 0, mods())); return r; }
                _ => {}
            } if wins().edit != h { return 0; }
            let r = CallWindowProcW(k.old_edit, h, m, w, l); told(h); return r;
        }
        let k = wins(); if m == 0x100 && w == 0x0D && !k.multi { act(App::edit_enter); return 0; } if m == 0x100 && w == 0x09 { act(|a| a.stroke(Key::Tab, mods(), (l >> 30 & 1) as u8)); return 0; } if m == 0x102 && w == 9 { return 0; } if m == 0x100 && w == 0x1B { act(App::end_edit); SetFocus(k.view); return 0; } if m == 0x100 && matches!(w, 0x26 | 0x28) && !k.multi && act(|a| a.offer_move(w == 0x28)) == Some(true) { return 0; } if m == 0x102 && (w == 13 || w == 27) && !k.multi { return 0; }
        if m == 0x08 { PostMessageW(k.view, WM_BLUR, h as usize, 0); } CallWindowProcW(k.old_edit, h, m, w, l)
    }
}
/// La dirección, entera mientras tiene el teclado y como quepa cuando no.
unsafe fn addr_turn(h: H, on: bool) { unsafe { let s = text_of(h); if let Some(s) = act(|a| a.addr_turn(&s, on)).flatten() { SetWindowTextW(h, wide(&s).as_ptr()); } } }
unsafe extern "system" fn addr_proc(h: H, m: u32, w: usize, l: isize) -> isize {
    unsafe {
        let k = wins(); if m == 0x100 && w == 0x0D { let s = text_of(h); act(|a| a.go(&s)); return 0; } if m == 0x100 && w == 0x1B { act(|a| { a.tips_shut(); a.show_url(); }); SetFocus(k.view); return 0; } if m == 0x102 && (w < 32 && !matches!(w, 8 | 22 | 24 | 26)) { return if w == 13 || w == 27 { 0 } else { CallWindowProcW(k.old_addr, h, m, w, l) }; } if m == 0x102 { act(|a| a.net.warm()); }
        if m == 0x100 && matches!(w, 0x26 | 0x28) { if let Some(Some(s)) = act(|a| a.tips_move(w == 0x28)) { let s = wide(&s); SetWindowTextW(h, s.as_ptr()); SendMessageW(h, EM_SETSEL, s.len() - 1, s.len() as isize - 1); return 0; } } if m == 0x08 { act(App::addr_blur); } if matches!(m, 0x07 | 0x08) { addr_turn(h, m == 0x07); }
        if m == 0x07 { set(|w| w.fresh = true); } let r = CallWindowProcW(k.old_addr, h, m, w, l); if matches!(m, 0x102 | 0x300 | 0x302..=0x304) || (m == 0x100 && w == 0x2E) { let s = text_of(h); act(|a| a.addr_text(&s)); } if m == 0x202 && k.fresh { set(|w| w.fresh = false); SendMessageW(h, EM_SETSEL, 0, -1); } r
    }
}

// ---------- la caja ----------
// Por si una web consiguiera colarse por un fallo: el navegador vive en una caja de Windows (AppContainer), la misma que usan otros navegadores
// para las webs. Desde dentro no se ven los archivos de la persona ni sus otros programas, no se puede arrancar nada ni escribir fuera de sus carpetas.
const BOX: &str = "navegador.propio";
fn sid(s: &str) -> H { let mut p = null_mut(); unsafe { ConvertStringSidToSidW(wide(s).as_ptr(), &mut p); } p }
/// El identificador de una caja sale de su nombre. El del permiso sobre las carpetas (`right`) es otro: si llevaran el de la caja, Windows no dejaría leerlas a un programa de nivel bajo de fuera de ella.
fn box_sid(right: bool) -> String { named(BOX, right) }
fn named(n: &str, right: bool) -> String { let n: Vec<u8> = n.encode_utf16().flat_map(u16::to_le_bytes).collect(); let d = crate::csp::sha256(&n); format!("{}{}", if right { "S-1-15-3-1024" } else { "S-1-15-2" }, d[..if right { 32 } else { 28 }].chunks_exact(4).map(|c| format!("-{}", u32::from_le_bytes(c.try_into().unwrap()))).collect::<String>()) }
fn token(access: u32) -> H { let mut t = null_mut(); unsafe { OpenProcessToken(GetCurrentProcess(), access, &mut t); } t }
/// ¿Estamos dentro?
pub fn boxed() -> bool { static B: OnceLock<bool> = OnceLock::new(); *B.get_or_init(|| { let (mut v, mut n) = (0u32, 0); unsafe { GetTokenInformation(token(8), 29, &raw mut v as H, 4, &mut n) != 0 && v != 0 } }) }
/// Los programas de este equipo no se alcanzan desde aquí: porque estamos dentro, o porque lo está el proceso de la red.
pub fn caged() -> bool { CAGED.load(Ordering::Relaxed) } static CAGED: AtomicBool = AtomicBool::new(false);
/// Servidores y archivos de este equipo: a ellos no se llega desde ninguna caja. Los archivos se los presta el lanzador a la ventana; para los servidores, la red va fuera de la suya (ver `born`).
fn nearby(a: &str) -> bool { let u = if a.contains("://") { a.to_string() } else { format!("http://{a}") }; crate::net::loopback(&crate::net::host(&u)) }
fn homely(a: &str) -> bool { a.starts_with("file:") || std::path::Path::new(a).exists() || nearby(a) }
/// Cuando no se puede crear ningún proceso: las webs no se abren, en vez de ir en el de la ventana.
struct Nobody; impl crate::app::Nest for Nobody { fn born(&mut self, _: u32) -> Option<crate::wire::Pipe> { None } fn sheet(&mut self, _: u32, _: usize, _: u32) {} fn ready(&mut self) -> Option<(u32, u64, u64)> { None } fn kill(&mut self, _: u32) {} fn dial(&mut self) -> Option<crate::net::Dial> { Some(Box::new(|| None)) } }
/// Deja a la caja leer una carpeta nuestra y lo que haya dentro. Escribir, solo el lanzador: si pudiera la ventana, podría cualquier otro programa de los menos fiables.
fn admit(d: &std::path::Path, who: H) {
    let n = wide(&d.to_string_lossy()); let (mut old, mut new, mut sd) = (null_mut(), null_mut(), null_mut());
    unsafe {
        if GetNamedSecurityInfoW(n.as_ptr(), 1, 4, null_mut(), null_mut(), &mut old, null_mut(), &mut sd) != 0 { return; } let g = Grant { access: 0x1200A9, mode: 2, inherit: 3, multi: null_mut(), op: 0, form: 0, kind: 0, who };
        if SetEntriesInAclW(1, &g, old, &mut new) == 0 { SetNamedSecurityInfoW(n.as_ptr(), 1, 4, null_mut(), null_mut(), new, null_mut()); LocalFree(new); } LocalFree(sd);
    }
}
/// ¿Puede escribir ahí lo menos fiable de Windows? Así quedaban nuestras carpetas hasta la 0.3.1.
fn soft(d: &std::path::Path) -> bool { let n = wide(&d.to_string_lossy()); let (mut acl, mut sd) = (null_mut(), null_mut()); unsafe { if GetNamedSecurityInfoW(n.as_ptr(), 1, 0x10, null_mut(), null_mut(), null_mut(), &raw mut acl as H, &mut sd) != 0 { return false; } let a = acl as *const u8; let low = !a.is_null() && *(a.add(4) as *const u16) > 0 && *a.add(8) == 0x11 && *(a.add(8 + 8 + 8) as *const u32) < 0x2000; LocalFree(sd); low } }
/// Que ya no pueda, ni en lo que hay dentro (`ME`, el nivel de los programas corrientes). Solo hace falta una vez.
fn firm(d: &std::path::Path, level: &str) {
    let (mut sd, mut acl, mut a, mut b) = (null_mut(), null_mut(), 0, 0); unsafe { if ConvertStringSecurityDescriptorToSecurityDescriptorW(wide(&format!("S:(ML;OICI;NW;;;{level})")).as_ptr(), 1, &mut sd, null_mut()) == 0 { return; } GetSecurityDescriptorSacl(sd, &mut a, &mut acl, &mut b); }
    let mut todo = vec![d.to_path_buf()]; while let Some(p) = todo.pop() { unsafe { SetNamedSecurityInfoW(wide(&p.to_string_lossy()).as_ptr(), 1, 0x10, null_mut(), null_mut(), null_mut(), acl); } if p.symlink_metadata().is_ok_and(|m| m.is_dir()) { todo.extend(std::fs::read_dir(&p).into_iter().flatten().flatten().map(|f| f.path())); } } unsafe { LocalFree(sd); }
}
/// Las carpetas de la 0.3.1, en las que podía escribir cualquiera: dejan de serlo al abrir la nueva, con lo que tuvieran dentro.
#[cfg(test)] #[test] fn carpetas_firmes() {
    let d = crate::tests::dir("firmes"); let _ = std::fs::remove_dir_all(&d); let (a, f) = (d.join("datos"), d.join("datos/sitios/x.dat")); std::fs::create_dir_all(f.parent().unwrap()).unwrap(); std::fs::write(&f, b"x").unwrap(); firm(&a, "LW"); std::fs::write(a.join("permisos.txt"), format!("{}\n", d.display())).unwrap(); let all = |want: bool| for p in [&a, &a.join("sitios"), &f] { assert_eq!(soft(p), want, "{}", p.display()); }; all(true); prepare(&d); all(false); assert!(d.join("listas").exists() && !soft(&d.join("listas"))); std::fs::write(a.join("sitios/y.dat"), b"y").unwrap(); assert!(!soft(&a.join("sitios/y.dat")));
}
/// Los permisos de las carpetas, solo cuando hacen falta: la primera vez, si el navegador se ha movido o si hay extensiones nuevas.
fn prepare(dir: &std::path::Path) {
    let who = sid(&box_sid(true)); if who.is_null() { return; }
    let (data, ext) = (dir.join("datos"), dir.join("extensiones")); let mut l: Vec<String> = std::fs::read_dir(&ext).into_iter().flatten().flatten().map(|f| f.file_name().to_string_lossy().into_owned()).collect(); l.sort(); let now = format!("{}\n{}", dir.display(), l.join("\n")); let mark = data.join("permisos.txt"); let lists = dir.join("listas");
    let old: Vec<&std::path::PathBuf> = [&data, &lists].into_iter().filter(|d| soft(d)).collect(); for d in &old { firm(d, "ME"); } if old.is_empty() && std::fs::read_to_string(&mark).is_ok_and(|s| s == now) { return; } for d in [&data, &lists, &ext] { let _ = std::fs::create_dir_all(d); admit(d, who); } let _ = std::fs::write(mark, now);
}
/// Los permisos de una caja, por su nombre o por su número.
fn rights(l: &[&str]) -> Vec<SidAttr> { l.iter().map(|n| SidAttr { sid: sid(&if n.starts_with("S-1-") { n.to_string() } else { named(n, true) }), attr: 4 }).collect() }
/// Arranca la ventana dentro de la caja, con sus carpetas y nada más: ni siquiera internet. Nada: este Windows no puede, y sigue sin ella.
fn enclose(dir: &std::path::Path, line: &str, keep: &[H]) -> Option<(ProcInfo, nest::Own)> {
    unsafe {
        SetProcessMitigationPolicy(16, &1, 4); let who = sid(&box_sid(false)); if who.is_null() { return None; } prepare(dir);
        // Sus carpetas y lo justo que pide Windows: leer sus ajustes, el marco de la ventana y los teclados con varias letras por signo.
        let caps = rights(&[&box_sid(true), "REGISTRYREAD", "LPACAPPEXPERIENCE", "LPACIME"]);
        let l = nest::Leash { who, caps: &caps, keep, mem: 0, ui: nest::WINDOW, blind: false }; nest::spawn(line, &l, None, None).or_else(|| if nest::enroll(BOX, &caps) { nest::spawn(line, &l, None, None) } else { None })   // la primera vez hay que darla de alta en Windows
    }
}
/// Sin código hecho en memoria; bibliotecas, solo de Windows y de este equipo; ni ganchos de otros programas, ni fuentes de fuera, ni atajos de carpetas con trampa.
fn calm() { unsafe { HeapSetInformation(null_mut(), 1, null(), 0); SetErrorMode(0x8003); for (id, v) in [(2, 1), (6, 1), (10, 7), (8, 1), (9, 1), (16, 1), (14, 0xE), (3, 3)] { SetProcessMitigationPolicy(id, &v, 4); } } }
/// Cierra lo que el navegador no va a usar nunca. `low`: fuera de la caja, que al menos no pueda escribir en ningún otro sitio.
fn harden(dir: &std::path::Path, low: bool) {
    unsafe {
        calm(); SetProcessMitigationPolicy(13, &1, 4);   // sin procesos hijos
        let j = CreateJobObjectW(null_mut(), null()); let mut b = [0u32; 36]; b[4] = 8; b[10] = 1; SetInformationJobObject(j, 9, b.as_ptr() as H, 144); SetInformationJobObject(j, 4, &raw const *&0xD8u32 as H, 4); AssignProcessToJobObject(j, GetCurrentProcess());   // un solo proceso, y sin tocar los ajustes de Windows ni apagarlo
        let t = token(0x28 | 0x80); let mut b = [0u32; 256]; let mut n = 0; if GetTokenInformation(t, 3, b.as_mut_ptr() as H, 1024, &mut n) != 0 { for k in 0..b[0] as usize { b[3 + k * 3] = if b[1 + k * 3] == 23 { 2 } else { 4 }; } AdjustTokenPrivileges(t, 0, b.as_ptr(), 0, null_mut(), null_mut()); }   // fuera los privilegios de Windows, menos el de pasar por las carpetas
        if low && !boxed() { prepare(dir); let l = SidAttr { sid: sid("S-1-16-4096"), attr: 0x20 }; SetTokenInformation(t, 25, &raw const l as H, size_of::<SidAttr>() as u32); }
    }
}

/// La clase de la ventana. Las privadas van aparte: a ellas no llegan los enlaces de otros programas.
const CLASS: [&str; 2] = ["NavegadorRust", "NavegadorRustPrivada"];
pub fn main() {
    unsafe { SetDefaultDllDirectories(0x800); }   // lo primero: las bibliotecas que se cargan al usarlas (las de `/DELAYLOAD`), solo de la carpeta de Windows
    let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect(); let exe = std::env::current_exe().unwrap_or_default(); let dir = exe.parent().unwrap_or(std::path::Path::new("."));
    let shot = args.len() > 3 && args[1] == "--shot"; let marks = args.iter().skip(1).take_while(|a| matches!(&a[..], "--local" | "--privada" | "--nueva")).count(); let marked = |m: &str| args[1..1 + marks].iter().any(|a| a == m); let (local, private) = (marked("--local"), marked("--privada")); let open = args.get(1 + marks); if !shot { std::panic::set_hook(Box::new(|_| {})); }
    // Las variables de entorno pueden llevar claves de otros programas: solo quedan las de Windows que hacen falta.
    for (k, _) in std::env::vars_os() { let n = k.to_string_lossy().to_ascii_uppercase(); if !n.starts_with("NAV_") && !["SYSTEMROOT", "WINDIR", "SYSTEMDRIVE", "TEMP", "TMP", "USERPROFILE", "LOCALAPPDATA", "APPDATA", "PROGRAMDATA", "PUBLIC"].contains(&&*n) { unsafe { std::env::remove_var(k); } } }
    let job = args.get(1).map_or("", |a| a);
    // El idioma: el que ha elegido la persona o, si no, el de Windows. Lo averigua el lanzador; los demás lo heredan de él.
    let tongue = if boxed() || job.starts_with("--") && !matches!(job, "--privada" | "--nueva" | "--local" | "--accesos" | "--shot") || std::env::var_os(nest::PIPE).is_some() { std::env::var("NAV_IDIOMA").ok() } else { std::fs::read_to_string(dir.join("datos/ajustes.txt")).ok().and_then(|t| t.lines().find_map(|l| l.strip_prefix("idioma=")).map(String::from)) }; crate::say::set(&tongue.unwrap_or_else(|| crate::say::of_windows(unsafe { GetUserDefaultUILanguage() }).into())); unsafe { std::env::set_var("NAV_IDIOMA", crate::say::code()); }
    if job == "--elegir" { return shelf::choose(&args); } if job == "--imprimir" { return press::print(&args); } if job == "--confirmar" { return proof::prove(&args); } if job == "--guardar" { return shelf::allow(&args); } if job == "--accesos" { return deed::make_links(); } if matches!(job, "--web" | "--red" | "--voz" | "--tarjeta") { match job { "--web" => nest::web(&args), "--tarjeta" => nest::tarjeta(&args), "--voz" => nest::voz(&args), _ => nest::red(&args, dir) } unsafe { TerminateProcess(GetCurrentProcess(), 0); } }
    // El que abre la persona es el lanzador. La ventana y las webs, cada una en su caja, siempre.
    if !shot && marks == 0 && std::env::var_os(nest::PIPE).is_none() && open.is_some_and(|u| crate::app::web(u) && !homely(u) && deed::hand_over(u)) { return; }   // ya hay una ventana: se abre allí
    let free = local || open.is_some_and(|a| nearby(a)); let mut hand = nest::Hand::new(); if hand.is_none() && !boxed() && !shot && nest::attend(dir, free, open.and_then(|a| crate::plat::lent::Loan::new(a))) { return; } CAGED.store(!shot && !free, Ordering::Relaxed); harden(dir, !shot); if shelf::LAB && !shot { raid::go("ventana"); } if let Some(h) = &mut hand { crate::kept::by(h.scribe(dir)); *crate::net::LENDER.lock().unwrap() = Some(h.lender()); } crate::paint::keep_index(dir);
    unsafe {
        SetProcessDpiAwarenessContext(-4);
        if shot {
            let n = |i: usize, d: i32| args.get(i).and_then(|a| a.parse().ok()).unwrap_or(d); let mut a = App::new(dir, true); a.set_size(n(4, 1280), n(5, 900)); a.net_near(); let r = catch_unwind(AssertUnwindSafe(|| a.shot(&args[2], &args[3], n(6, 0) as f32))).unwrap_or(2); TerminateProcess(GetCurrentProcess(), r as u32);
        }
        let inst = GetModuleHandleW(null_mut()); let (cm, cv) = (wide(CLASS[private as usize]), wide("NavegadorRustVista")); let class = |proc_, name| WndClass { style: 0, proc_, cls: 0, wnd: 0, inst, icon: { let i = LoadIconW(inst, 1); if i.is_null() { LoadIconW(null_mut(), 32512) } else { i } }, cursor: LoadCursorW(null_mut(), 32512), brush: null_mut(), menu: null(), name };
        RegisterClassW(&class(main_proc, cm.as_ptr())); RegisterClassW(&class(view_proc, cv.as_ptr())); let mut app = App::new(dir, false); if private { app.go_private(); } match hand { Some(h) => app.split_by(Box::new(h)), None => app.split_by(Box::new(Nobody)) } APP.set(Some(app)); const DEF: i32 = i32::MIN;
        let main = CreateWindowExW(0, cm.as_ptr(), wide("Plume").as_ptr(), 0x02CF_0000, DEF, DEF, DEF, DEF, null_mut(), null_mut(), inst, null_mut()); let dpi = GetDpiForWindow(main).max(96) as f32 / 96.; act(|a| a.set_dpi(dpi)); let mut moves = 1; SystemParametersInfoW(0x1042, 0, &mut moves, 0); crate::css::CALM.store(moves == 0, std::sync::atomic::Ordering::Relaxed); DwmSetWindowAttribute(main, 20, &1, 4); DwmSetWindowAttribute(main, 35, if private { &0x40_212D } else { &0x1F_1C1B }, 4);
        let view = CreateWindowExW(0, cv.as_ptr(), null(), 0x5220_0000, 0, 0, 100, 100, main, null_mut(), inst, null_mut()); let addr = CreateWindowExW(0, wide("EDIT").as_ptr(), null(), 0x5000_0080, 0, 0, 10, 10, main, null_mut(), inst, null_mut());
        let old = SetWindowLongPtrW(addr, -4, addr_proc as *const () as isize); dusk(view); set(|w| { w.main = main; w.view = view; w.addr = addr; w.old_addr = old; }); MAIN.store(main as isize, Ordering::Relaxed);
        place(); act(|a| a.begin(open.map(|u| &u[..]))); if !boxed() { act(App::loose); } ShowWindow(main, 10); UpdateWindow(main); UpdateWindow(view); act(App::warm); let mut m: Msg = zeroed();
        // Primero lo que haga la persona; el JavaScript, a ratos cortos entre medias. Sin nada que hacer, el proceso duerme.
        'todo: loop {
            // Lo que llega de las webs, solo si no espera nada más: una que no pare de hablar no deja a la persona sin ratón ni teclado.
            while PeekMessageW(&mut m, null_mut(), 0, WM_NET - 1, 1) != 0 || PeekMessageW(&mut m, null_mut(), WM_NET, 0xFFFF, 1) != 0 { if m.m == 0x12 { break 'todo; } if m.m == WM_NET { DispatchMessageW(&m); break; } if matches!(m.m, 0x100 | 0x104) { if let Some(k) = key_of(m.w) { if act(|a| a.shortcut(k, mods())) == Some(true) { continue; } } } TranslateMessage(&m); DispatchMessageW(&m); }
            let ms = act(App::run).flatten().map_or(u32::MAX, |d| d.as_micros().div_ceil(1000).min(1 << 30) as u32); if ms > 0 { MsgWaitForMultipleObjectsEx(0, null(), ms, 0x1DFF, 4); }
        }
        act(App::bye); TerminateProcess(GetCurrentProcess(), 0);   // cierre inmediato: lo que guardan las extensiones ya está en el disco y las descargas en curso no deben retrasarlo
    }
}
/// La barra de desplazamiento y los menús, oscuros como la barra de direcciones cuando Windows lo está.
// límite: el número 135 de `uxtheme` no está documentado (lo usan el Explorador y muchos programas); si un día falta, se quedan claros.
fn dusk(view: H) {
    unsafe { let l = LoadLibraryExW(wide("uxtheme.dll").as_ptr(), null_mut(), 0x800); if l.is_null() { return; } let (mode, theme) = (GetProcAddress(l, 135 as *const u8), GetProcAddress(l, c"SetWindowTheme".as_ptr() as *const u8)); if mode.is_null() || theme.is_null() { return; }
        let (mode, theme): (unsafe extern "system" fn(i32) -> i32, unsafe extern "system" fn(H, *const u16, *const u16) -> i32) = (transmute(mode), transmute(theme)); mode(1); theme(view, wide("DarkMode_Explorer").as_ptr(), null()); }
}
/// Fecha universal (año, mes, día de la semana, día, hora, minuto, segundo, milésima) en la hora local de ese día.
pub fn to_local(u: [u16; 8]) -> [u16; 8] { let mut l = u; if unsafe { SystemTimeToTzSpecificLocalTime(null_mut(), &u, &mut l) } == 0 { u } else { l } }
