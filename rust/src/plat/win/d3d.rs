//! La tarjeta gráfica, por Direct3D 11. Aquí solo están las llamadas a Windows, con lo que se le pasa ya comprobado: ninguna puede leer ni escribir donde no debe. Qué dibujar lo decide `card.rs`.
use super::*;

/// Un objeto de Windows: se suelta solo.
struct Com(H);
impl Drop for Com { fn drop(&mut self) { if !self.0.is_null() { unsafe { f::<unsafe extern "system" fn(H) -> u32>(self.0, 2)(self.0); } } } }
impl Clone for Com { fn clone(&self) -> Com { if !self.0.is_null() { unsafe { f::<unsafe extern "system" fn(H) -> u32>(self.0, 1)(self.0); } } Com(self.0) } }
/// La función número `i` de un objeto.
unsafe fn f<T: Copy>(o: H, i: usize) -> T { unsafe { let v = *(o as *const *const usize); std::mem::transmute_copy(&*v.add(i)) } }
macro_rules! kinds { ($($(#[$m:meta])* $n:ident)*) => { $($(#[$m])* #[derive(Clone)] pub struct $n(Com); impl PartialEq for $n { fn eq(&self, o: &$n) -> bool { self.0.0 == o.0.0 } })* } }
kinds! { /** una lista de bytes y lo que mide */ Raw Tex /** cómo la ven los programas */ See /** dónde se pinta */ Ink /** profundidad y plantilla */ Deep Vert Frag /** guarda lo que calculan los vértices */ Keep Mix Test Side Samp }
#[repr(C)] struct Init { p: *const u8, row: u32, slice: u32 }
#[repr(C)] struct Mapped { p: *mut u8, row: u32, slice: u32 }
type Make = unsafe extern "system" fn(H, *const c_void, *const Init, *mut H) -> i32; type View = unsafe extern "system" fn(H, H, *const c_void, *mut H) -> i32; type Set = unsafe extern "system" fn(H, *const c_void, *mut H) -> i32;
type MapF = unsafe extern "system" fn(H, H, u32, u32, u32, *mut Mapped) -> i32; type UnmapF = unsafe extern "system" fn(H, H, u32); type Many = unsafe extern "system" fn(H, u32, u32, *const H);
pub struct Dev { ctx: Com, dev: Com, /** una imagen en blanco de cada formato, para copiarla (`Cloth::clean`) */ pub blank: std::cell::RefCell<std::collections::HashMap<(u32, bool), Tex>> }
/// Para qué es una lista de bytes: los vértices y los índices, los números fijos, para traérsela, o como los primeros pero que también se escribe al calcular vértices.
#[derive(Clone, Copy, PartialEq)] pub enum Use { Data, Fixed, Back, Out }
/// De qué clase es una textura: plana, cubo, con fondo o en capas.
#[derive(Clone, Copy, PartialEq, Debug)] pub struct Shape { pub dim: u8, pub w: u32, pub h: u32, pub d: u32, pub levels: u32, pub fmt: u32, pub deep: bool, pub back: bool }
fn got(r: i32, o: H) -> Option<Com> { let c = Com(o); (r >= 0 && !c.0.is_null()).then_some(c) }
impl Dev {
    pub fn open() -> Option<Dev> {
        unsafe {
            let d = GetProcAddress(LoadLibraryExW(wide("d3d11.dll").as_ptr(), null_mut(), 0x800), c"D3D11CreateDevice".as_ptr() as *const u8); if d.is_null() { return None; } let make: unsafe extern "system" fn(H, u32, H, u32, *const u32, u32, u32, *mut H, *mut u32, *mut H) -> i32 = transmute(d);
            let (mut dev, mut got_, mut ctx) = (null_mut(), 0, null_mut()); let debug = if cfg!(test) && std::env::var_os("NAV_CAPA").is_some() { 2 } else { 0 }; let r = make(null_mut(), 1, null_mut(), 1 | debug, [0xB000u32].as_ptr(), 1, 7, &mut dev, &mut got_, &mut ctx); let d = Dev { ctx: Com(ctx), dev: Com(dev), blank: Default::default() }; if r < 0 || d.dev.0.is_null() || d.ctx.0.is_null() { std::mem::forget(d); return None; }
            // Con menos prisa que los demás programas que usan la tarjeta: un juego de la persona va antes.
            let id: [u32; 4] = [0x54EC_77FA, 0x44E6_1377, 0xFD88_328C, 0x4CC8_445F]; let mut x = null_mut(); if f::<unsafe extern "system" fn(H, *const u32, *mut H) -> i32>(d.dev.0, 0)(d.dev.0, id.as_ptr(), &mut x) >= 0 { let x = Com(x); f::<unsafe extern "system" fn(H, i32) -> i32>(x.0, 10)(x.0, -2); } Some(d)
        }
    }
    /// Sigue viva.
    pub fn well(&self) -> bool { unsafe { f::<unsafe extern "system" fn(H) -> i32>(self.dev.0, 39)(self.dev.0) == 0 } }
    // ---------- bytes ----------
    pub fn raw(&self, n: usize, u: Use, b: Option<&[u8]>) -> Option<Raw> {
        let n = n.max(1).next_multiple_of(16); let b = b.filter(|b| !b.is_empty()); let mut full = vec![]; if let Some(b) = b { if b.len() < n { full.reserve_exact(n); full.extend_from_slice(b); full.resize(n, 0); } } else if matches!(u, Use::Data | Use::Out) { full.resize(n, 0); } let p = if full.is_empty() { b.map_or(null(), |b| b.as_ptr()) } else { full.as_ptr() };
        let d: [u32; 6] = match u { Use::Data => [n as u32, 0, 2 | 8, 0, 0x20, 0], Use::Out => [n as u32, 0, 2 | 8 | 16, 0, 0x20, 0], Use::Fixed => [n as u32, 2, 4, 0x1_0000, 0, 0], Use::Back => [n as u32, 3, 0, 0x2_0000, 0, 0] }; let i = Init { p, row: 0, slice: 0 }; let mut o = null_mut(); unsafe { let r = f::<Make>(self.dev.0, 3)(self.dev.0, d.as_ptr() as _, if p.is_null() { null() } else { &i }, &mut o); got(r, o).map(Raw) }
    }
    fn size(b: &Raw) -> usize { let mut d = [0u32; 6]; unsafe { f::<unsafe extern "system" fn(H, *mut u32)>(b.0.0, 10)(b.0.0, d.as_mut_ptr()); } d[0] as usize }
    /// Cambia un trozo. De los números fijos, siempre todo.
    pub fn write(&self, to: &Raw, at: usize, b: &[u8]) {
        let n = Self::size(to); if b.is_empty() || at.checked_add(b.len()).is_none_or(|e| e > n) { return; } let x = [at as u32, 0, 0, (at + b.len()) as u32, 1, 1]; unsafe { f::<unsafe extern "system" fn(H, H, u32, *const u32, *const u8, u32, u32)>(self.ctx.0, 48)(self.ctx.0, to.0.0, 0, x.as_ptr(), b.as_ptr(), 0, 0); }
    }
    pub fn fix(&self, to: &Raw, v: &[u32]) { let n = Self::size(to); let mut m = Mapped { p: null_mut(), row: 0, slice: 0 }; unsafe { if f::<MapF>(self.ctx.0, 14)(self.ctx.0, to.0.0, 0, 4, 0, &mut m) >= 0 { if !m.p.is_null() { std::ptr::copy_nonoverlapping(v.as_ptr() as *const u8, m.p, (v.len() * 4).min(n)); } f::<UnmapF>(self.ctx.0, 15)(self.ctx.0, to.0.0, 0); } } }
    pub fn move_(&self, from: &Raw, a: usize, to: &Raw, b: usize, n: usize) { let fits = |r: &Raw, at: usize| at.checked_add(n).is_some_and(|e| e <= Self::size(r)); if n == 0 || !fits(from, a) || !fits(to, b) || from == to && a < b + n && b < a + n { return; } let x = [a as u32, 0, 0, (a + n) as u32, 1, 1]; unsafe { f::<unsafe extern "system" fn(H, H, u32, u32, u32, u32, H, u32, *const u32)>(self.ctx.0, 46)(self.ctx.0, to.0.0, 0, b as u32, 0, 0, from.0.0, 0, x.as_ptr()); } }
    /// Trae bytes. Espera a que la tarjeta acabe.
    pub fn fetch(&self, from: &Raw, at: usize, n: usize) -> Option<Vec<u8>> { let b = self.raw(n, Use::Back, None)?; self.move_(from, at, &b, 0, n); let mut m = Mapped { p: null_mut(), row: 0, slice: 0 }; unsafe { if f::<MapF>(self.ctx.0, 14)(self.ctx.0, b.0.0, 0, 1, 0, &mut m) < 0 || m.p.is_null() { return None; } let v = std::slice::from_raw_parts(m.p, n).to_vec(); f::<UnmapF>(self.ctx.0, 15)(self.ctx.0, b.0.0, 0); Some(v) } }
    // ---------- texturas ----------
    pub fn tex(&self, s: Shape) -> Option<Tex> {
        let (usage, bind, cpu, misc) = if s.back { (3, 0, 0x2_0000, 0) } else if s.deep { (0, 0x48, 0, 0) } else if (70..=99).contains(&s.fmt) { (0, 8, 0, 0) } else { (0, 0x28, 0, if s.levels > 1 && s.fmt != 3 { 1 } else { 0 }) }; let mut o = null_mut();
        unsafe { let r = if s.dim == 2 { let d = [s.w, s.h, s.d, s.levels, s.fmt, usage, bind, cpu, misc]; f::<Make>(self.dev.0, 6)(self.dev.0, d.as_ptr() as _, null(), &mut o) } else { let n = match s.dim { 1 => 6, 3 => s.d, _ => 1 }; let d = [s.w, s.h, s.levels, n, s.fmt, 1, 0, usage, bind, cpu, misc | if s.dim == 1 && !s.back { 4 } else { 0 }]; f::<Make>(self.dev.0, 5)(self.dev.0, d.as_ptr() as _, null(), &mut o) }; got(r, o).map(Tex) }
    }
    /// La compañera de una textura plana, con cuatro puntos en cada uno: en ella se dibuja, y luego se juntan.
    pub fn tex_soft(&self, s: Shape) -> Option<Tex> { let d = [s.w, s.h, 1, 1, s.fmt, 4, 0, 0, if s.deep { 0x48 } else { 0x20 }, 0, 0]; let mut o = null_mut(); unsafe { let r = f::<Make>(self.dev.0, 5)(self.dev.0, d.as_ptr() as _, null(), &mut o); got(r, o).map(Tex) } }
    pub fn melt(&self, to: &Tex, from: &Tex, fmt: u32) { unsafe { f::<unsafe extern "system" fn(H, H, u32, H, u32, u32)>(self.ctx.0, 57)(self.ctx.0, to.0.0, 0, from.0.0, 0, fmt); } }
    /// Rellena un trozo: `box_` es izquierda, abajo, primera capa, derecha, arriba y última. Los datos van seguidos; `px`, lo que ocupa cada punto o, en las comprimidas, cada bloque; `cell`, los puntos de lado que tiene (1 o 4).
    pub fn paint(&self, t: &Tex, sub: u32, x: [u32; 6], b: &[u8], px: usize, cell: usize) { let (w, h, d) = ((x[3].saturating_sub(x[0]) as usize).div_ceil(cell), (x[4].saturating_sub(x[1]) as usize).div_ceil(cell), x[5].saturating_sub(x[2]) as usize); if w * h * d == 0 || w.checked_mul(h).and_then(|n| n.checked_mul(d)).and_then(|n| n.checked_mul(px)).is_none_or(|n| n > b.len()) { return; } unsafe { f::<unsafe extern "system" fn(H, H, u32, *const u32, *const u8, u32, u32)>(self.ctx.0, 48)(self.ctx.0, t.0.0, sub, x.as_ptr(), b.as_ptr(), (w * px) as u32, (w * h * px) as u32); } }
    pub fn copy(&self, to: &Tex, sub: u32, at: [u32; 3], from: &Tex, fsub: u32, x: Option<[u32; 6]>) { unsafe { f::<unsafe extern "system" fn(H, H, u32, u32, u32, u32, H, u32, *const u32)>(self.ctx.0, 46)(self.ctx.0, to.0.0, sub, at[0], at[1], at[2], from.0.0, fsub, x.as_ref().map_or(null(), |x| x.as_ptr())); } }
    /// Trae una textura plana de las de `back`, por filas de `row` bytes. Espera a que la tarjeta acabe.
    pub fn read(&self, t: &Tex, row: usize, rows: usize, mut to: impl FnMut(usize, &[u8])) -> bool { let mut m = Mapped { p: null_mut(), row: 0, slice: 0 }; unsafe { if f::<MapF>(self.ctx.0, 14)(self.ctx.0, t.0.0, 0, 1, 0, &mut m) < 0 || m.p.is_null() { return false; } if row <= m.row as usize { let mut d = [0u32; 11]; f::<unsafe extern "system" fn(H, *mut u32)>(t.0.0, 10)(t.0.0, d.as_mut_ptr()); for y in 0..rows.min(d[1] as usize) { to(y, std::slice::from_raw_parts(m.p.add(y * m.row as usize), row)); } } f::<UnmapF>(self.ctx.0, 15)(self.ctx.0, t.0.0, 0); true } }
    fn view(&self, i: usize, of: &Com, d: &[u32]) -> Option<Com> { let mut o = null_mut(); unsafe { let r = f::<View>(self.dev.0, i)(self.dev.0, of.0, d.as_ptr() as _, &mut o); got(r, o) } }
    /// `d`: formato, clase y hasta cuatro números más, como los pide Windows.
    pub fn see(&self, t: &Tex, d: [u32; 6]) -> Option<See> { self.view(7, &t.0, &d).map(See) }
    pub fn see_raw(&self, b: &Raw) -> Option<See> { self.view(7, &b.0, &[39, 11, 0, (Self::size(b) / 4) as u32, 1, 0]).map(See) }
    pub fn ink(&self, t: &Tex, d: [u32; 5]) -> Option<Ink> { self.view(9, &t.0, &d).map(Ink) }
    pub fn deep(&self, t: &Tex, d: [u32; 6]) -> Option<Deep> { self.view(10, &t.0, &d).map(Deep) }
    pub fn mips(&self, s: &See) { unsafe { f::<unsafe extern "system" fn(H, H)>(self.ctx.0, 54)(self.ctx.0, s.0.0); } }
    pub fn wipe(&self, i: &Ink, c: [f32; 4]) { unsafe { f::<unsafe extern "system" fn(H, H, *const f32)>(self.ctx.0, 50)(self.ctx.0, i.0.0, c.as_ptr()); } }
    pub fn wipe_deep(&self, d: &Deep, what: u32, z: f32, s: u8) { unsafe { f::<unsafe extern "system" fn(H, H, u32, f32, u8)>(self.ctx.0, 53)(self.ctx.0, d.0.0, what, z, s); } }
    // ---------- programas y ajustes ----------
    fn code(&self, i: usize, b: &[u8]) -> Option<Com> { #[cfg(test)] if let Some(d) = std::env::var_os("NAV_VUELCA") { static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); let _ = std::fs::write(std::path::Path::new(&d).join(format!("{:03}_{}.dxbc", N.fetch_add(1, std::sync::atomic::Ordering::Relaxed), if i == 12 { "v" } else { "p" })), b); } #[cfg(test)] let otro = std::env::var_os("NAV_PON").and_then(|d| std::fs::read(std::path::Path::new(&d).join(if i == 12 { "v.dxbc" } else { "p.dxbc" })).ok()); #[cfg(test)] let b = otro.as_deref().unwrap_or(b); let mut o = null_mut(); unsafe { let r = f::<unsafe extern "system" fn(H, *const u8, usize, H, *mut H) -> i32>(self.dev.0, i)(self.dev.0, b.as_ptr(), b.len(), null_mut(), &mut o); got(r, o) } }
    /// Solo para lo que hace `dxbc.rs`: Windows se fía de ellos más de lo que debe.
    pub fn vert(&self, m: &crate::dxbc::Made) -> Option<Vert> { self.code(12, &m.code).map(Vert) }
    pub fn frag(&self, m: &crate::dxbc::Made) -> Option<Frag> { self.code(15, &m.code).map(Frag) }
    /// Con el mismo programa de los vértices: qué salidas (de cuántos números, y a qué memoria) se guardan, y cuánto ocupa cada vértice en cada una.
    pub fn keep(&self, m: &crate::dxbc::Made, rows: &[(u8, u8)], steps: &[u32]) -> Option<Keep> {
        #[repr(C)] struct Row { stream: u32, name: *const u8, i: u32, from: u8, n: u8, to: u8 } let l: Vec<Row> = rows.iter().enumerate().map(|(i, r)| Row { stream: 0, name: c"TEXCOORD".as_ptr() as *const u8, i: i as u32, from: 0, n: r.1, to: r.0 }).collect(); let mut o = null_mut();
        unsafe { let r = f::<unsafe extern "system" fn(H, *const u8, usize, *const Row, u32, *const u32, u32, u32, H, *mut H) -> i32>(self.dev.0, 14)(self.dev.0, m.code.as_ptr(), m.code.len(), l.as_ptr(), l.len() as u32, steps.as_ptr(), steps.len() as u32, !0, null_mut(), &mut o); got(r, o).map(Keep) }
    }
    /// A partir de ahora se guardan los vértices en esas memorias, desde ese byte; o, sin nada, ya no.
    pub fn set_keep(&self, k: Option<&Keep>, to: &[(Raw, u32)]) { let l: Vec<H> = to.iter().map(|b| b.0.0.0).collect(); let at: Vec<u32> = to.iter().map(|b| b.1).collect(); unsafe { f::<unsafe extern "system" fn(H, H, *const H, u32)>(self.ctx.0, 23)(self.ctx.0, k.map_or(null_mut(), |k| k.0.0), null(), 0); f::<unsafe extern "system" fn(H, u32, *const H, *const u32)>(self.ctx.0, 37)(self.ctx.0, l.len() as u32, if l.is_empty() { null() } else { l.as_ptr() }, if at.is_empty() { null() } else { at.as_ptr() }); } }
    fn made(&self, i: usize, d: &[u32]) -> Option<Com> { let mut o = null_mut(); unsafe { let r = f::<Set>(self.dev.0, i)(self.dev.0, d.as_ptr() as _, &mut o); got(r, o) } }
    pub fn mix(&self, d: &[u32; 66]) -> Option<Mix> { self.made(20, d).map(Mix) } pub fn test(&self, d: &[u32; 13]) -> Option<Test> { self.made(21, d).map(Test) } pub fn side(&self, d: &[u32; 10]) -> Option<Side> { self.made(22, d).map(Side) } pub fn samp(&self, d: &[u32; 13]) -> Option<Samp> { self.made(23, d).map(Samp) }
    // ---------- dibujar ----------
    fn many(&self, i: usize, at: u32, l: &[H]) { unsafe { f::<Many>(self.ctx.0, i)(self.ctx.0, at, l.len() as u32, l.as_ptr()); } }
    pub fn set_see(&self, frag: bool, at: u32, s: Option<&See>) { if at < 128 { self.many(if frag { 8 } else { 25 }, at, &[s.map_or(null_mut(), |s| s.0.0)]); } }
    pub fn set_samp(&self, frag: bool, at: u32, s: Option<&Samp>) { if at < 16 { self.many(if frag { 10 } else { 26 }, at, &[s.map_or(null_mut(), |s| s.0.0)]); } }
    pub fn set_fixed(&self, frag: bool, at: u32, s: Option<&Raw>) { if at < 14 { self.many(if frag { 16 } else { 7 }, at, &[s.map_or(null_mut(), |s| s.0.0)]); } }
    pub fn set_code(&self, v: &Vert, p: Option<&Frag>) { unsafe { let s = |i, o| f::<unsafe extern "system" fn(H, H, *const H, u32)>(self.ctx.0, i)(self.ctx.0, o, null(), 0); s(11, v.0.0); s(9, p.map_or(null_mut(), |p| p.0.0)); } }
    pub fn set_ink(&self, l: &[Option<Ink>; 4], d: Option<&Deep>) { let l: Vec<H> = l.iter().map(|i| i.as_ref().map_or(null_mut(), |i| i.0.0)).collect(); unsafe { f::<unsafe extern "system" fn(H, u32, *const H, H)>(self.ctx.0, 33)(self.ctx.0, 4, l.as_ptr(), d.map_or(null_mut(), |d| d.0.0)); } }
    pub fn set_mix(&self, m: &Mix, c: [f32; 4]) { unsafe { f::<unsafe extern "system" fn(H, H, *const f32, u32)>(self.ctx.0, 35)(self.ctx.0, m.0.0, c.as_ptr(), !0); } }
    pub fn set_test(&self, t: &Test, re: u32) { unsafe { f::<unsafe extern "system" fn(H, H, u32)>(self.ctx.0, 36)(self.ctx.0, t.0.0, re); } }
    pub fn set_side(&self, s: &Side) { unsafe { f::<unsafe extern "system" fn(H, H)>(self.ctx.0, 43)(self.ctx.0, s.0.0); } }
    pub fn set_view(&self, v: [f32; 6], cut: [i32; 4]) { unsafe { f::<unsafe extern "system" fn(H, u32, *const f32)>(self.ctx.0, 44)(self.ctx.0, 1, v.as_ptr()); f::<unsafe extern "system" fn(H, u32, *const i32)>(self.ctx.0, 45)(self.ctx.0, 1, cut.as_ptr()); } }
    pub fn set_index(&self, b: Option<(&Raw, bool, u32)>) { let (h, wide, at) = b.map_or((null_mut(), false, 0), |(b, w, a)| (b.0.0, w, a)); unsafe { f::<unsafe extern "system" fn(H, H, u32, u32)>(self.ctx.0, 19)(self.ctx.0, h, if wide { 42 } else { 57 }, at); } }
    pub fn set_shape(&self, k: u32) { unsafe { f::<unsafe extern "system" fn(H, u32)>(self.ctx.0, 24)(self.ctx.0, k); } }
    pub fn draw(&self, n: u32, times: u32, index: bool) { unsafe { if index { f::<unsafe extern "system" fn(H, u32, u32, u32, i32, u32)>(self.ctx.0, 20)(self.ctx.0, n, times, 0, 0, 0); } else { f::<unsafe extern "system" fn(H, u32, u32, u32, u32)>(self.ctx.0, 21)(self.ctx.0, n, times, 0, 0); } } }
    /// Devuelve a Windows la memoria de paso con la que se han subido las cosas a la tarjeta. No es gratis: solo cuando ya no se sube nada.
    pub fn trim(&self) { let id: [u32; 4] = [0x6007_896C, 0x4AFD_3244, 0xD3A6_18BF, 0x2350_DABE]; let mut x = null_mut(); unsafe { f::<unsafe extern "system" fn(H)>(self.ctx.0, 111)(self.ctx.0); if f::<unsafe extern "system" fn(H, *const u32, *mut H) -> i32>(self.dev.0, 0)(self.dev.0, id.as_ptr(), &mut x) >= 0 { let x = Com(x); f::<unsafe extern "system" fn(H)>(x.0, 17)(x.0); } } }
    pub fn push(&self) { unsafe { f::<unsafe extern "system" fn(H)>(self.ctx.0, 111)(self.ctx.0); } }
    /// Lo que dice la capa de comprobación de Windows (solo en pruebas, con `NAV_CAPA`).
    #[cfg(test)] pub fn gripes(&self) -> Vec<String> {
        unsafe { let guid: [u32; 4] = [0x6543_DBB6, 0x42F5_1B48, 0x7EE9_82AB, 0xF626_43C7]; let mut q = null_mut(); if f::<unsafe extern "system" fn(H, *const u32, *mut H) -> i32>(self.dev.0, 0)(self.dev.0, guid.as_ptr(), &mut q) < 0 { return vec!["sin capa".into()]; } let q = Com(q); let n = f::<unsafe extern "system" fn(H) -> u64>(q.0, 8)(q.0); let mut o = vec![];
            for i in 0..n { let mut z = 0usize; let g = f::<unsafe extern "system" fn(H, u64, *mut u8, *mut usize) -> i32>(q.0, 5); g(q.0, i, null_mut(), &mut z); let mut b = vec![0u64; z / 8 + 1]; if g(q.0, i, b.as_mut_ptr() as _, &mut z) >= 0 { let p = b.as_ptr() as *const u8; let (sev, text, len) = (*(p.add(4) as *const u32), *(p.add(16) as *const *const u8), *(p.add(24) as *const usize)); if sev < 3 || std::env::var_os("NAV_CAPA").is_some_and(|v| v == "2") { o.push(String::from_utf8_lossy(std::slice::from_raw_parts(text, len.saturating_sub(1))).into_owned()); } } } f::<unsafe extern "system" fn(H)>(q.0, 4)(q.0); o }
    }
}
