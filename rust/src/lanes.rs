//! Ejecuta los programas de dibujo (`glsl.rs`): cada orden trabaja sobre 64 puntos a la vez, en grupos de 2×2, y así el coste de leerla se reparte.
//! Todo son números de 32 bits; verdadero son 32 unos. Una web no puede salirse de nada: cada índice se recorta y lo que no se ha escrito vale cero.
use crate::texel::Unit;
use std::time::Instant;

pub const W: usize = 64;
pub type L = [u32; W];
#[derive(Clone, Copy, PartialEq, Debug)]
#[rustfmt::skip]
pub enum O {
    // de uno
    Mov, Neg, Abs, Sign, Floor, Ceil, Trunc, Round, Fract, Sqrt, Isqrt, Rcp, Exp2, Log2, Sin, Cos, Asin, Atan, Not, INeg, IAbs, ISign, FtoI, FtoU, ItoF, UtoF, BtoF, BtoI, FtoB, ItoB, Nan, Inf, Dx, Dy,
    // de dos
    Add, Sub, Mul, Div, Min, Max, Mod, Pow, Atan2, Step, Lt, Le, Eq, Ne, IAdd, ISub, IMul, IDiv, IRem, UDiv, URem, Shl, Shr, UShr, And, Or, Xor, AndNot, ILt, ILe, ULt, ULe, IEq, INe, IMin, IMax, UMin, UMax,
    // de tres: `a·b + c`; si `a`, `b`, si no `c`; mezcla
    Mad, Sel, Mix,
    // cambian lo que ya había: donde diga `a`, `b`; quitar `a`; añadir lo de `b` que esté en `a`
    MovM, Drop, Join,
    // el número `x` de los que manda la página; con índice; de una lista de registros; a una lista de registros (índice, dónde, qué)
    Uni, UIdx, Idx, IdxSt,
    // una textura; saltar si nadie cumple `a`; saltar; destino de un salto
    Tex, JNone, Jmp, Label,
}
#[derive(Clone, Copy, Debug)]
pub struct Op { pub o: O, pub d: u32, pub a: u32, pub b: u32, pub c: u32, pub x: u32 }
/// Lo que se le pide a una textura. `dim`: 0 plana, 1 cubo, 2 con fondo, 3 en capas. `kind`: 0 nivel solo, 1 con desvío, 2 nivel dado, 3 con derivadas, 4 punto exacto, 5 medidas.
#[derive(Clone, Debug, Default)]
pub struct Tex { pub s: u32, pub dim: u8, pub kind: u8, pub shadow: bool, pub co: Vec<u32>, pub cmp: u32, pub l: Vec<u32>, pub off: [i32; 3], pub d: [u32; 4] }
/// De dónde se lee con índice en lo que manda la página: principio, paso y cuántos.
#[derive(Clone, Copy, Debug)]
pub struct Arr { pub base: u32, pub step: u32, pub len: u32 }
#[derive(Clone, Default, Debug)]
pub struct Code { pub pre: Vec<Op>, pub ops: Vec<Op>, pub nregs: usize, /** registros que no cambian, y lo que valen */ pub ks: Vec<(u32, u32)>, pub texs: Vec<Tex>, pub tabs: Vec<Box<[u32]>>, pub arrs: Vec<Arr> }

impl O {
    /// Cuántos registros lee, de `a`, `b` y `c`.
    pub fn reads(self) -> usize { use O::*; match self { Uni | Tex | Jmp | Label => 0, Add | Sub | Mul | Div | Min | Max | Mod | Pow | Atan2 | Step | Lt | Le | Eq | Ne | IAdd | ISub | IMul | IDiv | IRem | UDiv | URem | Shl | Shr | UShr | And | Or | Xor | AndNot | ILt | ILe | ULt | ULe | IEq | INe | IMin | IMax | UMin | UMax | MovM | Join => 2, Mad | Sel | Mix | IdxSt => 3, _ => 1 } }
    /// Escribe en `d` sin mirar lo que hubiera.
    pub fn sets(self) -> bool { !matches!(self, O::MovM | O::Drop | O::Join | O::IdxSt | O::Tex | O::JNone | O::Jmp | O::Label) }
    /// Da siempre lo mismo con lo mismo, sin mirar a los puntos de al lado.
    pub fn pure(self) -> bool { self.sets() && !matches!(self, O::Idx) }
}

#[inline(always)] fn f(v: u32) -> f32 { f32::from_bits(v) }
#[inline(always)] fn b(v: bool) -> u32 { (v as u32).wrapping_neg() }
#[inline(always)] fn floor(x: f32) -> f32 { let t = x as i32 as f32; let r = t - ((t > x) as u32 as f32); if x.abs() < 8388608. { r } else { x } }
#[inline(always)] fn round(x: f32) -> f32 { let r = floor(x + 0.5); if r - x == 0.5 && (r as i32) & 1 != 0 { r - 1. } else { r } }
/// 2 elevado a `x`: la parte entera va al exponente y la otra, por un polinomio.
#[inline(always)] fn exp2(x: f32) -> f32 {
    let y = if x > 129. { 129. } else if x < -150. { -150. } else { x }; let n = floor(y + 0.5); let r = y - n; let p = 1.0 + r * (0.693_147_2 + r * (0.240_226_5 + r * (0.055_504_11 + r * (0.009_618_129 + r * (0.001_333_355_8 + r * 0.000_154_035_3)))));
    let n = n as i32; let h = n >> 1; let k = |e: i32| f32::from_bits(((e + 127) << 23) as u32); let v = p * k(h) * k(n - h); if x != x { x } else { v }
}
#[inline(always)] fn log2(x: f32) -> f32 {
    let tiny = x < 1.175_494_4e-38; let y = if tiny { x * 8388608. } else { x }; let i = y.to_bits() as i32; let e = (i - 0x3F35_04F3) >> 23; let m = f32::from_bits((i - (e << 23)) as u32); let e = e as f32 - if tiny { 23. } else { 0. };
    let s = (m - 1.) / (m + 1.); let z = s * s; let p = s * (2.885_390_1 + z * (0.961_796_7 + z * (0.577_078_16 + z * (0.412_198_6 + z * 0.320_598_9)))); let v = e + p; if x > 0. { if x == f32::INFINITY { x } else { v } } else if x == 0. { f32::NEG_INFINITY } else { f32::NAN }
}
/// Seno de `x + q` cuartos de vuelta.
#[inline(always)] fn sin(x: f32, q: i32) -> f32 {
    let n = floor(x * std::f32::consts::FRAC_2_PI + 0.5); let r = ((x - n * 1.570_312_5) - n * 4.837_513e-4) - n * 7.549_79e-8; let q = (n as i32).wrapping_add(q); let z = r * r;
    let s = r + r * z * (-0.166_666_55 + z * (0.008_332_161 + z * -0.000_195_152_96)); let c = 1. - 0.5 * z + z * z * (0.041_666_646 + z * (-0.001_388_731_6 + z * 0.000_024_433_157)); let v = if q & 1 != 0 { c } else { s }; if q & 2 != 0 { -v } else { v }
}
#[inline(always)] fn atan(x: f32) -> f32 {
    let a = x.abs(); let big = a > 1.; let t = if big { 1. / a } else { a }; let mid = t > 0.414_213_57; let u = if mid { (t - 1.) / (t + 1.) } else { t }; let z = u * u; let p = u + u * z * (-0.333_329_5 + z * (0.199_777_1 + z * (-0.138_776_85 + z * 0.080_537_45)));
    let p = if mid { p + std::f32::consts::FRAC_PI_4 } else { p }; let p = if big { std::f32::consts::FRAC_PI_2 - p } else { p }; if x < 0. { -p } else { p }
}
#[inline(always)] fn atan2(y: f32, x: f32) -> f32 { let (ax, ay) = (x.abs(), y.abs()); let sw = ay > ax; let (n, d) = if sw { (ax, ay) } else { (ay, ax) }; let r = atan(if d == 0. { 0. } else { n / d }); let r = if sw { std::f32::consts::FRAC_PI_2 - r } else { r }; let r = if x < 0. { std::f32::consts::PI - r } else { r }; if y < 0. { -r } else { r } }
#[inline(always)] fn asin(x: f32) -> f32 { let a = x.abs(); let big = a > 0.5; let z = if big { (1. - a) * 0.5 } else { a * a }; let s = if big { z.max(0.).sqrt() } else { a }; let p = s + s * z * (0.166_667_52 + z * (0.074_953_01 + z * (0.045_470_026 + z * (0.024_181_311 + z * 0.042_163_2)))); let p = if big { std::f32::consts::FRAC_PI_2 - 2. * p } else { p }; if x < 0. { -p } else { p } }
fn half(v: &[u32], cmp: bool) -> bool { v.iter().any(|&x| (x != 0) == cmp) }

/// Lo que hace falta para ejecutar: lo que manda la página y las texturas puestas; y hasta cuándo se puede estar.
pub struct Env<'a> { pub uni: &'a [u32], pub units: &'a [Option<std::sync::Arc<Unit>>], pub until: Instant }

/// Prepara los registros: lo que no cambia en todo el dibujo se calcula una sola vez.
pub fn setup(c: &Code, r: &mut Vec<L>, e: &Env) { if r.len() < c.nregs + 1 { r.resize(c.nregs + 1, [0; W]); } for &(i, v) in &c.ks { r[i as usize] = [v; W]; } run(c, &c.pre, r, e); }

/// Falso: ha tardado demasiado y se ha dejado a medias.
#[inline(always)]
pub fn go(c: &Code, ops: &[Op], r: &mut [L], e: &Env) -> bool {
    let (mut pc, mut spin) = (0, 0u32);
    while let Some(op) = ops.get(pc) {
        pc += 1; let d = op.d as usize;
        macro_rules! un { ($x:ident => $e:expr) => {{ let (l, m, h) = cut(r, d); let a = at(l, h, d, op.a); for i in 0..W { let $x = a[i]; m[i] = $e; } }} }
        macro_rules! two { ($x:ident, $y:ident => $e:expr) => {{ let (l, m, h) = cut(r, d); let (a, b) = (at(l, h, d, op.a), at(l, h, d, op.b)); for i in 0..W { let ($x, $y) = (a[i], b[i]); m[i] = $e; } }} }
        macro_rules! tri { ($x:ident, $y:ident, $z:ident => $e:expr) => {{ let (l, m, h) = cut(r, d); let (a, b, c) = (at(l, h, d, op.a), at(l, h, d, op.b), at(l, h, d, op.c)); for i in 0..W { let ($x, $y, $z) = (a[i], b[i], c[i]); m[i] = $e; } }} }
        macro_rules! fu { ($x:ident => $e:expr) => { un!(v => { let $x = f(v); ($e).to_bits() }) } }
        macro_rules! ff { ($x:ident, $y:ident => $e:expr) => { two!(v, w => { let ($x, $y) = (f(v), f(w)); ($e).to_bits() }) } }
        macro_rules! fc { ($x:ident, $y:ident => $e:expr) => { two!(v, w => { let ($x, $y) = (f(v), f(w)); b($e) }) } }
        macro_rules! ii { ($x:ident, $y:ident => $e:expr) => { two!(v, w => { let ($x, $y) = (v as i32, w as i32); ($e) as u32 }) } }
        match op.o {
            O::Mov => { let v = r[op.a as usize]; r[d] = v; }
            O::Neg => un!(x => x ^ 0x8000_0000), O::Abs => un!(x => x & 0x7FFF_FFFF), O::Sign => fu!(x => if x > 0. { 1f32 } else if x < 0. { -1. } else { 0. }), O::Floor => fu!(x => floor(x)), O::Ceil => fu!(x => -floor(-x)),
            O::Trunc => fu!(x => if x.abs() < 8388608. { x as i32 as f32 } else { x }), O::Round => fu!(x => round(x)), O::Fract => fu!(x => x - floor(x)), O::Sqrt => fu!(x => x.sqrt()), O::Isqrt => fu!(x => 1. / x.sqrt()), O::Rcp => fu!(x => 1. / x),
            O::Exp2 => fu!(x => exp2(x)), O::Log2 => fu!(x => log2(x)), O::Sin => fu!(x => sin(x, 0)), O::Cos => fu!(x => sin(x, 1)), O::Asin => fu!(x => asin(x)), O::Atan => fu!(x => atan(x)),
            O::Not => un!(x => !x), O::INeg => un!(x => x.wrapping_neg()), O::IAbs => un!(x => (x as i32).wrapping_abs() as u32), O::ISign => un!(x => (x as i32).signum() as u32), O::FtoI => un!(x => f(x) as i32 as u32), O::FtoU => un!(x => { let v = f(x); if v < 0. { v as i32 as u32 } else { v as u32 } }), O::ItoF => un!(x => (x as i32 as f32).to_bits()), O::UtoF => un!(x => (x as f32).to_bits()),
            O::BtoF => un!(x => x & 0x3F80_0000), O::BtoI => un!(x => x & 1), O::FtoB => un!(x => b(f(x) != 0.)), O::ItoB => un!(x => b(x != 0)), O::Nan => un!(x => b(f(x) != f(x))), O::Inf => un!(x => b(x & 0x7FFF_FFFF == 0x7F80_0000)),
            // En cada grupo de 2×2, la diferencia con el de al lado o con el de abajo.
            O::Dx => { let (l, m, h) = cut(r, d); let a = at(l, h, d, op.a); for q in 0..W / 4 { let g = |i: usize| f(a[q * 4 + i]); let (u, v) = ((g(1) - g(0)).to_bits(), (g(3) - g(2)).to_bits()); m[q * 4..][..4].copy_from_slice(&[u, u, v, v]); } }
            O::Dy => { let (l, m, h) = cut(r, d); let a = at(l, h, d, op.a); for q in 0..W / 4 { let g = |i: usize| f(a[q * 4 + i]); let (u, v) = ((g(2) - g(0)).to_bits(), (g(3) - g(1)).to_bits()); m[q * 4..][..4].copy_from_slice(&[u, v, u, v]); } }
            O::Add => ff!(x, y => x + y), O::Sub => ff!(x, y => x - y), O::Mul => ff!(x, y => x * y), O::Div => ff!(x, y => x / y), O::Min => ff!(x, y => if y < x { y } else { x }), O::Max => ff!(x, y => if x < y { y } else { x }), O::Mod => ff!(x, y => x - y * floor(x / y)),
            O::Pow => ff!(x, y => if x > 0. { exp2(y * log2(x)) } else if y == 0. { 1. } else { 0. }), O::Atan2 => ff!(y, x => atan2(y, x)), O::Step => ff!(e, x => if x < e { 0f32 } else { 1. }),
            O::Lt => fc!(x, y => x < y), O::Le => fc!(x, y => x <= y), O::Eq => fc!(x, y => x == y), O::Ne => fc!(x, y => x != y),
            O::IAdd => two!(x, y => x.wrapping_add(y)), O::ISub => two!(x, y => x.wrapping_sub(y)), O::IMul => two!(x, y => x.wrapping_mul(y)), O::IDiv => ii!(x, y => if y == 0 { 0 } else { x.wrapping_div(y) }), O::IRem => ii!(x, y => if y == 0 { 0 } else { x.wrapping_rem(y) }),
            O::UDiv => two!(x, y => x.checked_div(y).unwrap_or(0)), O::URem => two!(x, y => x.checked_rem(y).unwrap_or(0)), O::Shl => two!(x, y => x.wrapping_shl(y)), O::Shr => ii!(x, y => x.wrapping_shr(y as u32)), O::UShr => two!(x, y => x.wrapping_shr(y)),
            O::And => two!(x, y => x & y), O::Or => two!(x, y => x | y), O::Xor => two!(x, y => x ^ y), O::AndNot => two!(x, y => x & !y), O::ILt => ii!(x, y => b(x < y)), O::ILe => ii!(x, y => b(x <= y)), O::ULt => two!(x, y => b(x < y)), O::ULe => two!(x, y => b(x <= y)), O::IEq => two!(x, y => b(x == y)), O::INe => two!(x, y => b(x != y)),
            O::IMin => ii!(x, y => x.min(y)), O::IMax => ii!(x, y => x.max(y)), O::UMin => two!(x, y => x.min(y)), O::UMax => two!(x, y => x.max(y)),
            O::Mad => tri!(x, y, z => (f(x) * f(y) + f(z)).to_bits()), O::Sel => tri!(m, x, y => x & m | y & !m), O::Mix => tri!(x, y, t => (f(x) + (f(y) - f(x)) * f(t)).to_bits()),
            O::MovM => { let (l, m, h) = cut(r, d); let (a, b) = (at(l, h, d, op.a), at(l, h, d, op.b)); for i in 0..W { m[i] = b[i] & a[i] | m[i] & !a[i]; } }
            O::Drop => { let (l, m, h) = cut(r, d); let a = at(l, h, d, op.a); for i in 0..W { m[i] &= !a[i]; } }
            O::Join => { let (l, m, h) = cut(r, d); let (a, b) = (at(l, h, d, op.a), at(l, h, d, op.b)); for i in 0..W { m[i] |= a[i] & b[i]; } }
            O::Uni => r[d] = [e.uni.get(op.x as usize).copied().unwrap_or(0); W],
            O::UIdx => { let t = c.arrs[op.x as usize]; let (l, m, h) = cut(r, d); let a = at(l, h, d, op.a); for i in 0..W { m[i] = e.uni.get((t.base + a[i].min(t.len - 1) * t.step) as usize).copied().unwrap_or(0); } }
            O::Idx => { let t = &c.tabs[op.x as usize]; let mut o = [0; W]; for i in 0..W { o[i] = r[t[(r[op.a as usize][i] as usize).min(t.len() - 1)] as usize][i]; } r[d] = o; }
            O::IdxSt => { let t = &c.tabs[op.x as usize]; for i in 0..W { if r[op.b as usize][i] != 0 { let (k, v) = ((r[op.a as usize][i] as usize).min(t.len() - 1), r[op.c as usize][i]); r[t[k] as usize][i] = v; } } }
            O::Tex => crate::texel::sample(&c.texs[op.x as usize], r, e.units),
            O::JNone => if !half(&r[op.a as usize], true) { pc = op.x as usize; }
            O::Jmp => { pc = op.x as usize; spin += 1; if spin & 255 == 0 && Instant::now() > e.until { return false; } }
            O::Label => {}
        }
    }
    true
}
pub fn run(c: &Code, ops: &[Op], r: &mut [L], e: &Env) -> bool { crate::plat::fast(Run(c, ops, r, e)) }
struct Run<'a>(&'a Code, &'a [Op], &'a mut [L], &'a Env<'a>);
impl crate::plat::Job for Run<'_> { type Out = bool; #[inline(always)] fn go(self) -> bool { go(self.0, self.1, self.2, self.3) } }
#[inline(always)] fn cut(r: &mut [L], d: usize) -> (&[L], &mut L, &[L]) { let (l, h) = r.split_at_mut(d); let (m, h) = h.split_first_mut().unwrap(); (l, m, h) }
/// El registro `i`, que nunca es el que se está escribiendo.
#[inline(always)] fn at<'a>(l: &'a [L], h: &'a [L], d: usize, i: u32) -> &'a L { let i = i as usize; if i < d { &l[i] } else { &h[i - d - 1] } }
