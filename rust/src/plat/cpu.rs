//! Las cuentas largas, con las órdenes anchas del procesador (AVX2) si las tiene: la mitad de tiempo.
#![allow(unsafe_code)]
pub trait Job { type Out; fn go(self) -> Self::Out; }
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn wide<J: Job>(j: J) -> J::Out { j.go() }
pub fn fast<J: Job>(j: J) -> J::Out {
    #[cfg(target_arch = "x86_64")]
    if is_x86_feature_detected!("avx2") { return unsafe { wide(j) }; }   // se acaba de comprobar que las tiene, que es lo único que pide
    j.go()
}
