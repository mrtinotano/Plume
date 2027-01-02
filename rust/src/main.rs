//! Plume, un navegador propio: motor HTML/CSS, bloqueador de anuncios y extensiones, sin dependencias.
#![cfg_attr(not(test), windows_subsystem = "windows")]
#![deny(unsafe_code)]
#![cfg_attr(not(windows), allow(dead_code))]   // sin ventana, nadie ejecuta las órdenes de la interfaz
// Las tablas de propiedades y las órdenes van en líneas largas a propósito: una por concepto.
#![allow(clippy::too_many_arguments, clippy::type_complexity, clippy::manual_range_contains, clippy::needless_range_loop, clippy::collapsible_if, clippy::collapsible_else_if, clippy::should_implement_trait, clippy::wrong_self_convention, clippy::suspicious_else_formatting, clippy::precedence)]
mod adblock;
mod app;
mod board;
mod charset;
mod cookies;
mod crypt;
mod csp;
mod css;
mod dial;
mod dxbc;
mod ext;
mod html;
mod js;
mod kept;
mod lanes;
mod marks;
mod layout;
mod moves;
mod net;
mod norm;
mod page;
mod save;
mod say;
mod paint;
mod paper;
mod pdf;
mod pics;
mod plat;
mod shade;
mod shape;
mod brotli;
mod brick;
mod card;
mod check;
mod reel;
mod renew;
mod dates;
mod gl;
mod glsl;
mod grad;
mod h264;
mod aac;
mod media;
mod mix; mod mp3;
mod mp4;
mod sound;
mod svg;
mod texel;
mod tone;
mod vorbis;
mod wasm;
mod woff;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_gl;
#[cfg(all(test, windows))]
mod tests_card;
mod ttf;
mod url;
mod util;
mod veil;
mod webp;
mod wire;
mod xml;

fn main() { plat::main(); }
