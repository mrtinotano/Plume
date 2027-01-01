//! La caja en Linux y Android: el propio núcleo del sistema deja de atender a este proceso todo lo que no esté en una lista corta. No hay vuelta atrás, y quien entre
//! por un fallo de la web se encuentra dentro de ella. Una web ni abre archivos, ni se conecta, ni crea procesos, ni puede hacer código en memoria.
use super::nest::Kind;
use super::{c_int, c_void};
use std::ffi::c_long;
use std::path::PathBuf;

unsafe extern "C" { fn prctl(what: c_int, ...) -> c_int; fn syscall(n: c_long, ...) -> c_long; fn open(p: *const std::ffi::c_char, f: c_int, ...) -> c_int; fn close(f: c_int) -> c_int; }
enum Rule { Yes, /** ese argumento, con esa máscara, es uno de esos */ If(u8, u32, Vec<u32>), /** no, con ese error */ No(u32) }
use Rule::{If, No, Yes};
/// Cómo se llama a cada cosa en los dos procesadores (-1: no existe).
const fn nr(x86: i32, arm: i32) -> i32 { if cfg!(target_arch = "x86_64") { x86 } else { arm } }
const AUDIT: u32 = if cfg!(target_arch = "x86_64") { 0xC000_003E } else { 0xC000_00B7 };
fn rules(k: Kind) -> Vec<(i32, Rule)> {
    let mut l: Vec<(i32, Rule)> = [(202, 98), (0, 63), (1, 64), (7, -1), (271, 73), (47, 212), (46, 211), (45, 207), (44, 206), (19, 65), (20, 66), (228, 113), (11, 215), (12, 214), (25, 216), (28, 233), (3, 57), (8, 62), (17, 67), (18, 68), (35, 101), (230, 115), (229, 114), (96, 169), (13, 134), (14, 135), (15, 139), (131, 132), (39, 172), (186, 178), (60, 93), (231, 94), (273, 99), (334, 293), (24, 124), (204, 123), (318, 278), (48, 210), (324, 283), (219, 128), (63, 160), (102, 174), (107, 175), (104, 176), (108, 177), (99, 179), (32, 23)].iter().map(|&(a, b)| (nr(a, b), Yes)).collect();
    // memoria: nunca que se pueda ejecutar, salvo las bibliotecas que cargan al usarlas la red y el sonido, y esas no se pueden escribir
    let libs = matches!(k, Kind::Net | Kind::Voice); for (a, b) in [(9, 222), (10, 226)] { l.push((nr(a, b), if libs { If(2, 6, vec![0, 2, 4]) } else { If(2, 4, vec![0]) })); }
    l.push((nr(56, 220), If(0, 0x1_0000, vec![0x1_0000]))); l.push((435, No(38)));   // hilos sí, procesos no; lo nuevo para crearlos «no existe», y así se usa lo de siempre
    l.push((nr(157, 167), If(0, !0, vec![15, 0x5356_4D41]))); l.push((nr(72, 25), If(1, !0, vec![1, 2, 3, 4, 1030]))); l.push((nr(234, 131), If(0, !0, vec![std::process::id()])));   // el nombre de un hilo; lo suyo de cada tubo; y pararse a sí mismo
    if k == Kind::Web { return l; }   // ni siquiera `fstat`: cada glibc usa una llamada distinta, y así falla igual en todos los Linux, también donde se prueba
    for (a, b) in [(5, 80), (262, 79), (332, 291), (4, -1), (6, -1), (21, -1), (269, 48), (439, 439), (89, -1), (267, 78), (217, 61), (79, 17), (137, 43), (138, 44), (16, 29)] { l.push((nr(a, b), Yes)); }
    let write = 0x40_0000 | 0x40 | 0x200 | 0x400; let ways = if k == Kind::Voice { vec![0, 2] } else { vec![0] }; l.push((nr(257, 56), If(2, write | 3, ways.clone()))); l.push((nr(2, -1), If(1, write | 3, ways)));   // leer archivos; escribir o crearlos, no
    for (a, b) in [(302, 261), (97, 163)] { l.push((nr(a, b), Yes)); } if k == Kind::Window { l.push((nr(73, 32), Yes)); return l; }   // y marcar el archivo que dice qué ventana guarda las pestañas
    for (a, b) in [(42, 203), (49, 200), (51, 204), (52, 205), (55, 209), (54, 208), (299, 243), (307, 269), (290, 19), (291, 20), (233, 21), (232, -1), (281, 22), (293, 59)] { l.push((nr(a, b), Yes)); }
    l.push((nr(41, 198), If(0, !0, if k == Kind::Net { vec![2, 10, 16] } else { vec![1] })));   // la red, solo internet; el sonido, solo los programas de este equipo
    if k == Kind::Voice { for (a, b) in [(319, 279), (77, 46), (283, 85), (286, 86), (292, 24), (314, 274), (315, 275), (143, 121), (144, 119), (145, 120), (203, 122), (53, 199), (253, -1), (294, 26), (254, 27), (255, 28), (141, 140), (30, 196), (31, 195), (29, 194), (67, 197)] { l.push((nr(a, b), Yes)); } }
    l
}
#[repr(C)] struct Op { code: u16, yes: u8, no: u8, k: u32 }
#[repr(C)] struct Prog { n: u16, l: *const Op }
fn build(l: &[(i32, Rule)]) -> Vec<Op> {
    let op = |code, yes, no, k| Op { code, yes, no, k }; const LD: u16 = 0x20; const IS: u16 = 0x15; const RET: u16 = 6; const OK: u32 = 0x7FFF_0000; const ERR: u32 = 0x5_0000; let mut o = vec![op(LD, 0, 0, 4), op(IS, 1, 0, AUDIT), op(RET, 0, 0, 0x8000_0000), op(LD, 0, 0, 0)]; if cfg!(target_arch = "x86_64") { o.extend([op(0x35, 0, 1, 0x4000_0000), op(RET, 0, 0, ERR | 1)]); }
    for (n, r) in l { if *n < 0 { continue; } let n = *n as u32; match r { Yes => o.extend([op(IS, 0, 1, n), op(RET, 0, 0, OK)]), No(e) => o.extend([op(IS, 0, 1, n), op(RET, 0, 0, ERR | e)]), If(a, mask, v) => { let c = v.len() as u8; o.extend([op(IS, 0, c + 4, n), op(LD, 0, 0, 16 + *a as u32 * 8), op(0x54, 0, 0, *mask)]); for (i, v) in v.iter().enumerate() { o.push(op(IS, c - i as u8, 0, *v)); } o.extend([op(RET, 0, 0, ERR | 1), op(RET, 0, 0, OK)]); } } }
    o.push(op(RET, 0, 0, ERR | 1)); o
}
/// Además, si el núcleo es nuevo, los archivos: de todo el disco, solo se pueden leer esas carpetas, y usar los dispositivos de esas otras.
fn fence(read: &[PathBuf], write: &[PathBuf]) -> bool {
    unsafe {
        let all: u64 = 0x1FFF; let set = syscall(444, &all as *const u64, 8usize, 0u32); if set < 0 { return false; } let set = set as c_int; #[repr(C, packed)] struct Rule { may: u64, at: c_int }
        for (l, may) in [(read, 0xCu64), (write, 0xE)] { for p in l { let Ok(c) = std::ffi::CString::new(p.as_os_str().as_encoded_bytes()) else { continue }; let f = open(c.as_ptr(), 0x20_0000 | 0x8_0000); if f < 0 { continue; } let r = Rule { may: if p.is_dir() { may } else { may & !8 }, at: f }; syscall(445, set as c_long, 1 as c_long, &r as *const Rule, 0 as c_long); close(f); } }
        let ok = syscall(446, set as c_long, 0 as c_long) == 0; close(set); ok
    }
}
/// Entra en la caja. Se llama antes de crear ningún hilo. Falso: no se ha podido, y hay que irse.
pub fn cage(k: Kind, read: &[PathBuf], write: &[PathBuf]) -> bool {
    unsafe {
        prctl(4, 0 as c_long, 0 as c_long, 0 as c_long, 0 as c_long); if prctl(38, 1 as c_long, 0 as c_long, 0 as c_long, 0 as c_long) != 0 { return false; } if k != Kind::Web { fence(read, write); }   // que ningún otro programa de la persona le mire la memoria; y sin más permisos, pase lo que pase
        let l = build(&rules(k)); let p = Prog { n: l.len() as u16, l: l.as_ptr() }; let ok = syscall(nr(317, 277) as c_long, 1 as c_long, if crate::plat::lent::LAB { 3 } else { 1 } as c_long, &p as *const Prog as *const c_void) == 0; super::BOXED.store(ok, std::sync::atomic::Ordering::Relaxed); ok
    }
}
/// El filtro, probado por una máquina como la del núcleo: lo que deja y lo que no.
#[cfg(test)] #[test] fn filtro() {
    let run = |l: &[Op], n: i32, args: [u32; 6]| { let (mut a, mut i) = (0u32, 0); loop { let o = &l[i]; i += 1; match o.code { 0x20 => a = match o.k { 0 => n as u32, 4 => AUDIT, k => args[(k as usize - 16) / 8] }, 0x15 => i += if a == o.k { o.yes } else { o.no } as usize, 0x35 => i += if a >= o.k { o.yes } else { o.no } as usize, 0x54 => a &= o.k, 6 => return o.k == 0x7FFF_0000, _ => panic!() } } };
    let z = [0; 6]; let at = |i: usize, v: u32| { let mut a = z; a[i] = v; a }; let all = [Kind::Web, Kind::Net, Kind::Voice, Kind::Window].map(|k| build(&rules(k))); let can = |n: i32, a: [u32; 6]| -> Vec<bool> { all.iter().map(|l| run(l, n, a)).collect() }; const NO: [bool; 4] = [false; 4]; const SI: [bool; 4] = [true; 4];
    assert_eq!(can(nr(0, 63), z), SI); for n in [nr(59, 221), nr(322, 281), nr(101, 117), nr(62, 129), nr(87, 35), nr(82, 38), nr(310, 270), nr(165, 40), nr(321, 280), 425, 272, nr(105, 146)] { assert_eq!(can(n, z), NO, "{n}"); }   // ejecutar, mirar a otros, matar, borrar, mover, montar…
    assert_eq!((can(nr(56, 220), at(0, 0x1_0F00)), can(nr(56, 220), at(0, 17)), can(435, z)), (SI.into(), NO.into(), NO.into())); assert_eq!((can(nr(9, 222), at(2, 3)), can(nr(9, 222), at(2, 5)), can(nr(9, 222), at(2, 7))), (SI.into(), vec![false, true, true, false], NO.into()));
    assert_eq!((can(nr(257, 56), at(2, 0x8_0000)), can(nr(257, 56), at(2, 2)), can(nr(257, 56), at(2, 0x41))), (vec![false, true, true, true], vec![false, false, true, false], NO.into())); assert_eq!((can(nr(41, 198), at(0, 2)), can(nr(41, 198), at(0, 1))), (vec![false, true, false, false], vec![false, false, true, false])); assert_eq!(can(0x4000_0000, z), NO);
}
