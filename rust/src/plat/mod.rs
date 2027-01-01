//! Lo que cambia de un sistema a otro: ventana, fuentes, imágenes y conexiones seguras.
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::*;
#[cfg(not(windows))]
mod nix;
#[cfg(not(windows))]
pub use nix::*;
/// Los archivos de la persona.
pub mod lent;
mod cpu;
mod line;
pub use line::print;
pub use cpu::*;
