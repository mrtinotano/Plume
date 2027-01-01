//! El programa que arranca cada proceso aparte. No hace nada suyo: todo está en la biblioteca del navegador, que así solo va una vez en la aplicación.
#![no_std]
#![no_main]
unsafe extern "C" { fn plume_nido(n: i32, v: *const *const u8) -> i32; }
#[unsafe(no_mangle)] extern "C" fn main(n: i32, v: *const *const u8) -> i32 { unsafe { plume_nido(n, v) } }
#[panic_handler] fn no(_: &core::panic::PanicInfo) -> ! { loop {} }
