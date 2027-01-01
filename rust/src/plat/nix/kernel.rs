//! Lo que Linux y Android hacen igual, porque el núcleo es el mismo.
use std::ffi::{c_int, c_long};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
unsafe extern "C" { fn syscall(n: c_long, ...) -> c_long; fn fcntl(f: c_int, c: c_int, ...) -> c_int; fn prctl(what: c_int, ...) -> c_int; }
/// Memoria para repartir entre procesos. Nadie la puede encoger después: si no, quien la mirara se caería.
pub(in crate::plat) fn shared(n: usize) -> Option<std::fs::File> { let nr: c_long = if cfg!(target_arch = "x86_64") { 319 } else { 279 }; unsafe { let f = syscall(nr, c"plume".as_ptr(), 3 as c_long) as c_int; if f < 0 { return None; } let f: std::fs::File = OwnedFd::from_raw_fd(f).into(); (f.set_len(n as u64).is_ok() && fcntl(f.as_raw_fd(), 1033, 7 as c_int) == 0).then_some(f) } }
pub fn private_bytes() -> usize { std::fs::read_to_string("/proc/self/statm").ok().and_then(|s| { let v: Vec<usize> = s.split(' ').filter_map(|n| n.trim().parse().ok()).collect(); Some((v.get(1)? - v.get(2)?) * 4096) }).unwrap_or(0) }
/// Ya en el proceso nuevo: que no sobreviva al lanzador.
pub(in crate::plat) fn tied() { unsafe { prctl(1, 9 as c_long, 0 as c_long, 0 as c_long, 0 as c_long); } }
