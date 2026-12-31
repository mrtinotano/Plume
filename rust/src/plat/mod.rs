//! Lo que cambia de un sistema a otro: ventana, fuentes, imágenes y conexiones seguras.
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;
#[cfg(not(windows))]
mod stub;
#[cfg(not(windows))]
pub use stub::*;
mod cpu;
pub use cpu::*;
