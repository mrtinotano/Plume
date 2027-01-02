//! Ejecuta lo que ha traducido `comp`. Aquí dentro no hay JavaScript: cuando un programa llama fuera, pide memoria o lleva mucho rato,
//! `fly` sale diciendo por qué, con todo guardado, y luego se sigue donde estaba.
use super::comp::{Hand, Oc, Op};
use super::*;

/// Registros que ve una función, los que hay para todas y llamadas anidadas.
pub const WIN: usize = 1 << 16; pub const LIM: usize = 1 << 20; const DEEP: usize = 60_000;
/// Una llamada en marcha: función, por dónde va y dónde empieza su ventana.
#[derive(Clone, Copy, Debug)] pub struct Fr { pub f: u32, pub pc: u32, pub base: u32 }
pub enum Exit { /** ha terminado: el resultado está en los primeros registros */ Done, /** llama a una función de otro sitio; sus datos están en `at` */ Call(u64, u32), /** quiere más memoria: cuál, cuántas páginas y dónde decir si se la dan */ Grow(u16, u32, u32), Trap(&'static str), Tired, Deep, Bad(String), /** lanza una excepción: tipo y datos */ Throw(u32, u32), Rethrow(u64) }
const OOB: &str = "memory access out of bounds"; const TOB: &str = "table index is out of bounds"; const SIG: &str = "null function or function signature mismatch"; const NAN: &str = "float unrepresentable in integer range";

/// Lo que guarda un registro: los de 32 bits, con la mitad alta a cero.
trait Bits: Copy { fn g(v: u64) -> Self; fn p(self) -> u64; }
impl Bits for u32 { #[inline(always)] fn g(v: u64) -> u32 { v as u32 } #[inline(always)] fn p(self) -> u64 { self as u64 } }
impl Bits for i32 { #[inline(always)] fn g(v: u64) -> i32 { v as i32 } #[inline(always)] fn p(self) -> u64 { self as u32 as u64 } }
impl Bits for u64 { #[inline(always)] fn g(v: u64) -> u64 { v } #[inline(always)] fn p(self) -> u64 { self } }
impl Bits for i64 { #[inline(always)] fn g(v: u64) -> i64 { v as i64 } #[inline(always)] fn p(self) -> u64 { self as u64 } }
impl Bits for f32 { #[inline(always)] fn g(v: u64) -> f32 { f32::from_bits(v as u32) } #[inline(always)] fn p(self) -> u64 { self.to_bits() as u64 } }
impl Bits for f64 { #[inline(always)] fn g(v: u64) -> f64 { f64::from_bits(v) } #[inline(always)] fn p(self) -> u64 { self.to_bits() } }
impl Bits for bool { #[inline(always)] fn g(v: u64) -> bool { v != 0 } #[inline(always)] fn p(self) -> u64 { self as u64 } }

#[inline(always)] fn win(st: &mut [u64], base: usize) -> &mut [u64; WIN] { (&mut st[base..base + WIN]).try_into().unwrap() }
#[inline(always)] fn rd<const N: usize>(m: &[u8], a: usize) -> Option<[u8; N]> { m.get(a..a + N)?.try_into().ok() }
#[inline(always)] fn wr<const N: usize>(m: &mut [u8], a: usize, v: [u8; N]) -> Option<()> { m.get_mut(a..a + N)?.copy_from_slice(&v); Some(()) }
macro_rules! lo_hi { ($min:ident, $max:ident, $t:ty) => {
    #[inline] pub fn $min(a: $t, b: $t) -> $t { if a.is_nan() || b.is_nan() { a + b } else if a == b { <$t>::from_bits(a.to_bits() | b.to_bits()) } else if a < b { a } else { b } }
    #[inline] pub fn $max(a: $t, b: $t) -> $t { if a.is_nan() || b.is_nan() { a + b } else if a == b { <$t>::from_bits(a.to_bits() & b.to_bits()) } else if a > b { a } else { b } }
} }
lo_hi!(min32, max32, f32); lo_hi!(min64, max64, f64);
/// Quién atrapa lo que se ha lanzado en `pc`. Los bloques de dentro van antes.
pub fn catcher(hs: &[Hand], pc: u32, is: impl Fn(u32) -> bool) -> Option<&Hand> { let mut top = u32::MAX; for h in hs { if h.from <= pc && pc < h.to && h.seq <= top { match h.skip { Some(s) => top = s, None if h.tag.is_none_or(&is) => return Some(h), None => {} } } } None }

/// Una memoria de las que no son la primera: su bloque y sus bytes, mientras se usan.
pub type Lot = (O, Vec<u8>);
/// Sigue con la llamada de arriba de `fr` hasta que acabe la número `fr0` o haya que salir. `rest`: las demás memorias. `fuel`: saltos hacia atrás y llamadas antes de tener que mirar el reloj.
pub fn fly(i: &Inst, st: &mut [u64], fr: &mut Vec<Fr>, fr0: usize, mem: &mut [u8], rest: &mut [Lot], h: &mut Heap, mut fuel: u32) -> Exit {
    let m = &*i.m; let Some(&Fr { f, pc, base }) = fr.last() else { return Exit::Done }; let (mut pc, mut base) = (pc as usize, base as usize);
    let Some(b) = m.ready(f) else { return Exit::Bad("no such function".into()) }; let mut code: &[Op] = &b.ops; let mut pool: &[u64] = &b.k; let mut r = win(st, base);
    macro_rules! out { ($e:expr) => {{ if let Some(f) = fr.last_mut() { f.pc = pc as u32; } return $e; }}; }
    macro_rules! trap { ($m:expr) => { out!(Exit::Trap($m)) }; }
    macro_rules! burn { () => { fuel -= 1; if fuel == 0 { out!(Exit::Tired); } }; }
    macro_rules! jump { ($t:expr) => {{ let t = $t as usize; let back = t < pc; pc = t; if back { burn!(); } }}; }
    macro_rules! hop { ($o:expr) => {{ let d = $o.c as i16; pc = (pc as isize + d as isize) as usize; if d < 0 { burn!(); } }}; }
    macro_rules! enter { ($f:expr, $at:expr) => {{
        let (f, nb) = ($f, base + $at as usize); let b = match m.ready(f) { Some(b) => b, None => match m.body(f) { Ok(b) => b, Err(e) => out!(Exit::Bad(e)) } };
        if nb + b.nr as usize > LIM || fr.len() >= DEEP { out!(Exit::Deep); } if let Some(f) = fr.last_mut() { f.pc = pc as u32; } fr.push(Fr { f, pc: 0, base: nb as u32 }); base = nb; code = &b.ops; pool = &b.k; pc = 0; r = win(st, base); for x in &mut r[b.np as usize..b.nl as usize] { *x = 0; } burn!();
    }}; }
    // una llamada a través de una referencia: `$go` la hace si es una función de aquí
    macro_rules! via { ($e:expr, $at:expr, $go:ident) => {{
        let s = code[pc].w(); pc += 1; let (e, at) = ($e, base as u32 + $at as u32); if (e >> 32) as u32 != i.me { out!(Exit::Call(e, at)); } let f = e as u32; if !m.suits(f, s) { trap!(SIG); } if f < m.nimp { out!(Exit::Call(e, at)); } $go!(f, $at);
    }}; }
    // la función nueva se queda con el sitio de la que llama
    macro_rules! swap { ($f:expr, $at:expr) => {{
        let (f, at) = ($f, $at as usize); let b = match m.ready(f) { Some(b) => b, None => match m.body(f) { Ok(b) => b, Err(e) => out!(Exit::Bad(e)) } }; if base + b.nr as usize > LIM { out!(Exit::Deep); }
        r.copy_within(at..at + b.np as usize, 0); if let Some(x) = fr.last_mut() { *x = Fr { f, pc: 0, base: base as u32 }; } code = &b.ops; pool = &b.k; pc = 0; for x in &mut r[b.np as usize..b.nl as usize] { *x = 0; } burn!();
    }}; }
    macro_rules! ret { () => {{ fr.pop(); if fr.len() <= fr0 { return Exit::Done; } let Some(&Fr { f, pc: p, base: b }) = fr.last() else { return Exit::Done }; pc = p as usize; base = b as usize; let Some(b) = m.ready(f) else { return Exit::Done }; code = &b.ops; pool = &b.k; r = win(st, base); }}; }
    loop {
        let o = code[pc]; pc += 1;
        macro_rules! bi { ($t:ty, $a:ident, $b:ident, $e:expr) => {{ let ($a, $b) = (<$t>::g(r[o.b as usize]), <$t>::g(r[o.c as usize])); r[o.a as usize] = ($e).p(); }}; }
        macro_rules! im { ($t:ty, $a:ident, $b:ident, $e:expr) => {{ let ($a, $b) = (<$t>::g(r[o.b as usize]), o.c as i16 as $t); r[o.a as usize] = ($e).p(); }}; }
        macro_rules! un { ($t:ty, $a:ident, $e:expr) => {{ let $a = <$t>::g(r[o.b as usize]); r[o.a as usize] = ($e).p(); }}; }
        macro_rules! jb { ($t:ty, $a:ident, $b:ident, $e:expr) => {{ let ($a, $b) = (<$t>::g(r[o.a as usize]), <$t>::g(r[o.b as usize])); if $e { hop!(o); } }}; }
        macro_rules! ji { ($t:ty, $a:ident, $b:ident, $e:expr) => {{ let ($a, $b) = (<$t>::g(r[o.a as usize]), o.b as i16 as $t); if $e { hop!(o); } }}; }
        macro_rules! ld { ($n:literal, $a:expr, $t:ty, $as:ty) => {{ let a = $a; let Some(v) = rd::<$n>(mem, a) else { trap!(OOB) }; r[o.a as usize] = (<$t>::from_le_bytes(v) as $as).p(); }}; }
        macro_rules! sv { ($a:expr, $v:expr) => {{ let a = $a; if wr(mem, a, $v.to_le_bytes()).is_none() { trap!(OOB); } }}; }
        macro_rules! ea { ($r:expr) => { r[$r as usize] as u32 as usize + o.c as usize }; }
        macro_rules! xa { () => { (r[o.b as usize] as u32).wrapping_add(r[o.c as usize] as u32) as usize }; }
        macro_rules! wa { ($r:expr) => { (r[$r as usize] as u32).wrapping_add(o.c as i16 as u32) as usize }; }
        macro_rules! tr { ($f:ty, $t:ty, $v:ident, $e:expr) => {{ let $v = <$f>::g(r[o.b as usize]) as f64; if $e { r[o.a as usize] = ($v as $t).p(); } else { trap!(NAN); } }}; }
        macro_rules! next { () => {{ let x = code[pc]; pc += 1; x }}; }
        match o.o {
            Oc::Bad => trap!("unreachable"), Oc::Jmp => jump!(o.w()), Oc::Jz => if r[o.a as usize] as u32 == 0 { jump!(o.w()); }, Oc::Jnz => if r[o.a as usize] as u32 != 0 { jump!(o.w()); }, Oc::BrT => { let t = code[pc + (r[o.a as usize] as u32).min(o.w()) as usize].w(); jump!(t); }, Oc::Ret0 => ret!(),
            Oc::Ret1 => { r[0] = r[o.a as usize]; ret!(); }, Oc::RetN => { r.copy_within(o.a as usize..o.a as usize + o.b as usize, 0); ret!(); }, Oc::Call => enter!(o.w(), o.a), Oc::CallI => out!(Exit::Call(i.fref(o.w()), base as u32 + o.a as u32)),
            Oc::CallInd | Oc::TInd => { let e = i.tabs[o.c as usize].el.borrow().get(r[o.a as usize] as u32 as usize).copied(); let Some(e) = e else { trap!(TOB) }; if e == NULL { trap!(SIG); } if o.o == Oc::TInd { via!(e, o.b, swap); } else { via!(e, o.b, enter); } },
            Oc::CallR | Oc::TRef => { let e = r[o.a as usize]; if e == NULL { trap!("dereferencing a null pointer"); } if o.o == Oc::TRef { via!(e, o.b, swap); } else { via!(e, o.b, enter); } }, Oc::TCall => { if o.w() < m.nimp { out!(Exit::Call(i.fref(o.w()), base as u32 + o.a as u32)); } swap!(o.w(), o.a); },
            Oc::Mov => r[o.a as usize] = r[o.b as usize], Oc::K32 => r[o.a as usize] = o.w() as u64, Oc::KP => r[o.a as usize] = pool[o.w() as usize], Oc::Sel => if r[o.b as usize] as u32 == 0 { r[o.a as usize] = r[o.c as usize]; }, Oc::Gget => r[o.a as usize] = i.globs[o.w() as usize].v.get()[0],
            Oc::Gset => i.globs[o.w() as usize].v.set([r[o.a as usize], 0]), Oc::Msize => r[o.a as usize] = (mem.len() / PAGE) as u64, Oc::Mgrow => out!(Exit::Grow(o.c, r[o.b as usize] as u32, base as u32 + o.a as u32)), Oc::Throw => out!(Exit::Throw(o.w(), base as u32 + o.a as u32)),
            Oc::Rethrow => out!(Exit::Rethrow(r[o.a as usize])), Oc::L8u => ld!(1, ea!(o.b), u8, u32), Oc::L8s => ld!(1, ea!(o.b), i8, i32), Oc::L16u => ld!(2, ea!(o.b), u16, u32), Oc::L16s => ld!(2, ea!(o.b), i16, i32), Oc::L32 => ld!(4, ea!(o.b), u32, u32), Oc::L64 => ld!(8, ea!(o.b), u64, u64),
            Oc::X8u => ld!(1, xa!(), u8, u32), Oc::X16u => ld!(2, xa!(), u16, u32), Oc::X32 => ld!(4, xa!(), u32, u32), Oc::X64 => ld!(8, xa!(), u64, u64), Oc::W8u => ld!(1, wa!(o.b), u8, u32), Oc::W32 => ld!(4, wa!(o.b), u32, u32), Oc::W64 => ld!(8, wa!(o.b), u64, u64), Oc::WS32 => sv!(wa!(o.a), (r[o.b as usize] as u32)),
            Oc::WS64 => sv!(wa!(o.a), r[o.b as usize]), Oc::XS32 => sv!((r[o.a as usize] as u32).wrapping_add(r[o.c as usize] as u32) as usize, (r[o.b as usize] as u32)), Oc::XS64 => sv!((r[o.a as usize] as u32).wrapping_add(r[o.c as usize] as u32) as usize, r[o.b as usize]), Oc::K8u => ld!(1, o.w() as usize, u8, u32),
            Oc::K32m => ld!(4, o.w() as usize, u32, u32), Oc::K64m => ld!(8, o.w() as usize, u64, u64), Oc::S8 => sv!(ea!(o.a), (r[o.b as usize] as u8)), Oc::S16 => sv!(ea!(o.a), (r[o.b as usize] as u16)), Oc::S32 => sv!(ea!(o.a), (r[o.b as usize] as u32)), Oc::S64 => sv!(ea!(o.a), r[o.b as usize]),
            Oc::SK8 => sv!(o.w() as usize, (r[o.a as usize] as u8)), Oc::SK32 => sv!(o.w() as usize, (r[o.a as usize] as u32)), Oc::SK64 => sv!(o.w() as usize, r[o.a as usize]), Oc::EqW => bi!(u32, a, b, a == b), Oc::NeW => bi!(u32, a, b, a != b), Oc::LtSW => bi!(i32, a, b, a < b), Oc::LtUW => bi!(u32, a, b, a < b),
            Oc::GtSW => bi!(i32, a, b, a > b), Oc::GtUW => bi!(u32, a, b, a > b), Oc::LeSW => bi!(i32, a, b, a <= b), Oc::LeUW => bi!(u32, a, b, a <= b), Oc::GeSW => bi!(i32, a, b, a >= b), Oc::GeUW => bi!(u32, a, b, a >= b), Oc::EqWI => im!(u32, a, b, a == b), Oc::NeWI => im!(u32, a, b, a != b),
            Oc::LtSWI => im!(i32, a, b, a < b), Oc::LtUWI => im!(u32, a, b, a < b), Oc::GtSWI => im!(i32, a, b, a > b), Oc::GtUWI => im!(u32, a, b, a > b), Oc::LeSWI => im!(i32, a, b, a <= b), Oc::LeUWI => im!(u32, a, b, a <= b), Oc::GeSWI => im!(i32, a, b, a >= b), Oc::GeUWI => im!(u32, a, b, a >= b),
            Oc::EqL => bi!(u64, a, b, a == b), Oc::NeL => bi!(u64, a, b, a != b), Oc::LtSL => bi!(i64, a, b, a < b), Oc::LtUL => bi!(u64, a, b, a < b), Oc::GtSL => bi!(i64, a, b, a > b), Oc::GtUL => bi!(u64, a, b, a > b), Oc::LeSL => bi!(i64, a, b, a <= b), Oc::LeUL => bi!(u64, a, b, a <= b), Oc::GeSL => bi!(i64, a, b, a >= b),
            Oc::GeUL => bi!(u64, a, b, a >= b), Oc::EqLI => im!(u64, a, b, a == b), Oc::NeLI => im!(u64, a, b, a != b), Oc::LtSLI => im!(i64, a, b, a < b), Oc::LtULI => im!(u64, a, b, a < b), Oc::GtSLI => im!(i64, a, b, a > b), Oc::GtULI => im!(u64, a, b, a > b), Oc::LeSLI => im!(i64, a, b, a <= b),
            Oc::LeULI => im!(u64, a, b, a <= b), Oc::GeSLI => im!(i64, a, b, a >= b), Oc::GeULI => im!(u64, a, b, a >= b), Oc::JEqW => jb!(u32, a, b, a == b), Oc::JNeW => jb!(u32, a, b, a != b), Oc::JLtSW => jb!(i32, a, b, a < b), Oc::JLtUW => jb!(u32, a, b, a < b), Oc::JGtSW => jb!(i32, a, b, a > b),
            Oc::JGtUW => jb!(u32, a, b, a > b), Oc::JLeSW => jb!(i32, a, b, a <= b), Oc::JLeUW => jb!(u32, a, b, a <= b), Oc::JGeSW => jb!(i32, a, b, a >= b), Oc::JGeUW => jb!(u32, a, b, a >= b), Oc::JEqWI => ji!(u32, a, b, a == b), Oc::JNeWI => ji!(u32, a, b, a != b), Oc::JLtSWI => ji!(i32, a, b, a < b),
            Oc::JLtUWI => ji!(u32, a, b, a < b), Oc::JGtSWI => ji!(i32, a, b, a > b), Oc::JGtUWI => ji!(u32, a, b, a > b), Oc::JLeSWI => ji!(i32, a, b, a <= b), Oc::JLeUWI => ji!(u32, a, b, a <= b), Oc::JGeSWI => ji!(i32, a, b, a >= b), Oc::JGeUWI => ji!(u32, a, b, a >= b), Oc::JEqL => jb!(u64, a, b, a == b),
            Oc::JNeL => jb!(u64, a, b, a != b), Oc::JLtSL => jb!(i64, a, b, a < b), Oc::JLtUL => jb!(u64, a, b, a < b), Oc::JGtSL => jb!(i64, a, b, a > b), Oc::JGtUL => jb!(u64, a, b, a > b), Oc::JLeSL => jb!(i64, a, b, a <= b), Oc::JLeUL => jb!(u64, a, b, a <= b), Oc::JGeSL => jb!(i64, a, b, a >= b),
            Oc::JGeUL => jb!(u64, a, b, a >= b), Oc::JEqLI => ji!(u64, a, b, a == b), Oc::JNeLI => ji!(u64, a, b, a != b), Oc::JLtSLI => ji!(i64, a, b, a < b), Oc::JLtULI => ji!(u64, a, b, a < b), Oc::JGtSLI => ji!(i64, a, b, a > b), Oc::JGtULI => ji!(u64, a, b, a > b), Oc::JLeSLI => ji!(i64, a, b, a <= b),
            Oc::JLeULI => ji!(u64, a, b, a <= b), Oc::JGeSLI => ji!(i64, a, b, a >= b), Oc::JGeULI => ji!(u64, a, b, a >= b), Oc::EqF => bi!(f32, a, b, a == b), Oc::NeF => bi!(f32, a, b, a != b), Oc::LtF => bi!(f32, a, b, a < b), Oc::LeF => bi!(f32, a, b, a <= b), Oc::EqD => bi!(f64, a, b, a == b),
            Oc::NeD => bi!(f64, a, b, a != b), Oc::LtD => bi!(f64, a, b, a < b), Oc::LeD => bi!(f64, a, b, a <= b), Oc::JEqF => jb!(f32, a, b, a == b), Oc::JNeF => jb!(f32, a, b, a != b), Oc::JLtF => jb!(f32, a, b, a < b), Oc::JLeF => jb!(f32, a, b, a <= b), Oc::JNltF => jb!(f32, a, b, !(a < b)),
            Oc::JNleF => jb!(f32, a, b, !(a <= b)), Oc::JEqD => jb!(f64, a, b, a == b), Oc::JNeD => jb!(f64, a, b, a != b), Oc::JLtD => jb!(f64, a, b, a < b), Oc::JLeD => jb!(f64, a, b, a <= b), Oc::JNltD => jb!(f64, a, b, !(a < b)), Oc::JNleD => jb!(f64, a, b, !(a <= b)), Oc::AddW => bi!(u32, a, b, a.wrapping_add(b)),
            Oc::SubW => bi!(u32, a, b, a.wrapping_sub(b)), Oc::MulW => bi!(u32, a, b, a.wrapping_mul(b)), Oc::AndW => bi!(u32, a, b, a & b), Oc::OrW => bi!(u32, a, b, a | b), Oc::XorW => bi!(u32, a, b, a ^ b), Oc::ShlW => bi!(u32, a, b, a.wrapping_shl(b)), Oc::ShrSW => bi!(i32, a, b, a.wrapping_shr(b as u32)),
            Oc::ShrUW => bi!(u32, a, b, a.wrapping_shr(b)), Oc::AddWI => im!(u32, a, b, a.wrapping_add(b)), Oc::MulWI => im!(u32, a, b, a.wrapping_mul(b)), Oc::AndWI => im!(u32, a, b, a & b), Oc::OrWI => im!(u32, a, b, a | b), Oc::XorWI => im!(u32, a, b, a ^ b), Oc::ShlWI => im!(u32, a, b, a.wrapping_shl(b)),
            Oc::ShrSWI => im!(i32, a, b, a.wrapping_shr(b as u32)), Oc::ShrUWI => im!(u32, a, b, a.wrapping_shr(b)), Oc::AddL => bi!(u64, a, b, a.wrapping_add(b)), Oc::SubL => bi!(u64, a, b, a.wrapping_sub(b)), Oc::MulL => bi!(u64, a, b, a.wrapping_mul(b)), Oc::AndL => bi!(u64, a, b, a & b), Oc::OrL => bi!(u64, a, b, a | b),
            Oc::XorL => bi!(u64, a, b, a ^ b), Oc::ShlL => bi!(u64, a, b, a.wrapping_shl(b as u32)), Oc::ShrSL => bi!(i64, a, b, a.wrapping_shr(b as u32)), Oc::ShrUL => bi!(u64, a, b, a.wrapping_shr(b as u32)), Oc::AddLI => im!(u64, a, b, a.wrapping_add(b)), Oc::MulLI => im!(u64, a, b, a.wrapping_mul(b)),
            Oc::AndLI => im!(u64, a, b, a & b), Oc::OrLI => im!(u64, a, b, a | b), Oc::XorLI => im!(u64, a, b, a ^ b), Oc::ShlLI => im!(u64, a, b, a.wrapping_shl(b as u32)), Oc::ShrSLI => im!(i64, a, b, a.wrapping_shr(b as u32)), Oc::ShrULI => im!(u64, a, b, a.wrapping_shr(b as u32)), Oc::AbsF => un!(u32, a, a & 0x7FFF_FFFF),
            Oc::NegF => un!(u32, a, a ^ 0x8000_0000), Oc::SqrtF => un!(f32, a, a.sqrt()), Oc::AddF => bi!(f32, a, b, a + b), Oc::SubF => bi!(f32, a, b, a - b), Oc::MulF => bi!(f32, a, b, a * b), Oc::DivF => bi!(f32, a, b, a / b), Oc::AbsD => un!(u64, a, a & !(1 << 63)), Oc::NegD => un!(u64, a, a ^ 1 << 63),
            Oc::SqrtD => un!(f64, a, a.sqrt()), Oc::AddD => bi!(f64, a, b, a + b), Oc::SubD => bi!(f64, a, b, a - b), Oc::MulD => bi!(f64, a, b, a * b), Oc::DivD => bi!(f64, a, b, a / b), Oc::Wrap => un!(u64, a, a as u32), Oc::ExtS => un!(i32, a, a as i64), Oc::TWsF => tr!(f32, i32, v, v > -2147483649.0 && v < 2147483648.0),
            Oc::TWsD => tr!(f64, i32, v, v > -2147483649.0 && v < 2147483648.0), Oc::CFsW => un!(i32, a, a as f32), Oc::CFuW => un!(u32, a, a as f32), Oc::CFsL => un!(i64, a, a as f32), Oc::Demo => un!(f64, a, a as f32), Oc::CDsW => un!(i32, a, a as f64), Oc::CDuW => un!(u32, a, a as f64), Oc::CDsL => un!(i64, a, a as f64),
            Oc::Prom => un!(f32, a, a as f64), Oc::E8W => un!(u32, a, a as i8 as i32), Oc::E16W => un!(u32, a, a as i16 as i32), Oc::E8L => un!(u64, a, a as i8 as i64), Oc::E16L => un!(u64, a, a as i16 as i64), Oc::E32L => un!(u64, a, a as i32 as i64),
            Oc::On => { let (x, y) = (next!(), code.get(pc).copied().unwrap_or(o)); let k = i.mix[o.w() as usize] as usize; let m = if k == 0 { &mut *mem } else { &mut rest[k - 1].1[..] }; match cold(i, x, y, r, m, pool, h) { Ok(n) => pc += n as usize & 1, Err(e) => trap!(e) } },
            Oc::McopyX => { let x = next!(); let (d, s, n) = (r[o.a as usize] as u32 as usize, r[o.b as usize] as u32 as usize, r[o.c as usize] as u32 as usize); let (to, from) = (i.mix[x.b as usize] as usize, i.mix[x.c as usize] as usize); if !between(mem, rest, to, from, d, s, n) { trap!(OOB); } },
            _ => match cold(i, o, code.get(pc).copied().unwrap_or(o), r, mem, pool, h) { Ok(n) => { pc += n as usize & 1; if n & 2 != 0 { out!(Exit::Tired); } } Err(e) => trap!(e) },
        }
    }
}
/// Copia de una memoria a otra, a trozos. Falso: se sale.
#[inline(never)] fn between(mem: &mut [u8], rest: &mut [Lot], to: usize, from: usize, d: usize, s: usize, n: usize) -> bool {
    let len = |k: usize| if k == 0 { mem.len() } else { rest[k - 1].1.len() }; if d + n > len(to) || s + n > len(from) { return false; } if to == from { (if to == 0 { mem } else { &mut rest[to - 1].1[..] }).copy_within(s..s + n, d); return true; }
    let mut b = vec![0; n.min(1 << 16)]; let mut i = 0; while i < n { let l = b.len().min(n - i); let b = &mut b[..l]; b.copy_from_slice(&if from == 0 { &*mem } else { &rest[from - 1].1[..] }[s + i..s + i + l]); (if to == 0 { &mut *mem } else { &mut rest[to - 1].1[..] })[d + i..d + i + l].copy_from_slice(b); i += l; } true
}
/// Lo menos usado, fuera del bucle para que lo de siempre vaya más ligero. `x`: la siguiente, por si son sus datos. Devuelve 1 si hay que saltársela, y 2 si además conviene recoger memoria.
#[inline(never)] fn cold(i: &Inst, o: Op, x: Op, r: &mut [u64; WIN], mem: &mut [u8], pool: &[u64], h: &mut Heap) -> Result<u8, &'static str> {
    let m = &*i.m; let mut skip = 0; macro_rules! trap { ($m:expr) => { return Err($m) }; } macro_rules! next { () => {{ skip = 1; x }}; }
    macro_rules! bi { ($t:ty, $a:ident, $b:ident, $e:expr) => {{ let ($a, $b) = (<$t>::g(r[o.b as usize]), <$t>::g(r[o.c as usize])); r[o.a as usize] = ($e).p(); }}; }
    macro_rules! un { ($t:ty, $a:ident, $e:expr) => {{ let $a = <$t>::g(r[o.b as usize]); r[o.a as usize] = ($e).p(); }}; }
    macro_rules! ld { ($n:literal, $a:expr, $t:ty, $as:ty) => {{ let a = $a; let Some(v) = rd::<$n>(mem, a) else { trap!(OOB) }; r[o.a as usize] = (<$t>::from_le_bytes(v) as $as).p(); }}; }
    macro_rules! ea { ($r:expr) => { r[$r as usize] as u32 as usize + o.c as usize }; }
    macro_rules! sv { ($v:expr) => {{ let a = ea!(o.a); if wr(mem, a, $v.to_le_bytes()).is_none() { trap!(OOB); } }}; }
    macro_rules! div { ($t:ty, $a:ident, $b:ident, $e:expr) => {{ let ($a, $b) = (<$t>::g(r[o.b as usize]), <$t>::g(r[o.c as usize])); match $e { Ok(v) => { let v: $t = v; r[o.a as usize] = v.p(); } Err(e) => trap!(e) } }}; }
    macro_rules! tr { ($f:ty, $t:ty, $v:ident, $e:expr) => {{ let $v = <$f>::g(r[o.b as usize]) as f64; if $e { r[o.a as usize] = ($v as $t).p(); } else { trap!(NAN); } }}; }
    macro_rules! three { () => { (r[o.a as usize] as u32, r[o.b as usize] as u32, r[o.c as usize] as u32) }; }
    match o.o {
        Oc::Arg => {}, Oc::Mov2 => { let v = (r[o.b as usize], r[o.b.wrapping_add(1) as usize]); r[o.a as usize] = v.0; r[o.a.wrapping_add(1) as usize] = v.1; }, Oc::Sel2 => if r[o.b as usize] as u32 == 0 { r[o.a as usize] = r[o.c as usize]; r[o.a.wrapping_add(1) as usize] = r[o.c.wrapping_add(1) as usize]; },
        Oc::Gget2 => [r[o.a as usize], r[o.a.wrapping_add(1) as usize]] = i.globs[o.w() as usize].v.get(), Oc::Gset2 => i.globs[o.w() as usize].v.set([r[o.a as usize], r[o.a.wrapping_add(1) as usize]]), Oc::RefF => r[o.a as usize] = i.fref(o.w()),
        Oc::Tget => { let v = i.tabs[o.c as usize].el.borrow().get(r[o.b as usize] as u32 as usize).copied(); let Some(v) = v else { trap!(TOB) }; r[o.a as usize] = v; },
        Oc::Tset => { let v = r[o.b as usize]; let ok = i.tabs[o.c as usize].el.borrow_mut().get_mut(r[o.a as usize] as u32 as usize).map(|x| *x = v); if ok.is_none() { trap!(TOB); } }, Oc::Tsize => r[o.a as usize] = i.tabs[o.b as usize].el.borrow().len() as u64,
        Oc::Tgrow => { let t = next!().b; r[o.a as usize] = i.tabs[t as usize].grow(r[o.c as usize] as u32, r[o.b as usize]).unwrap_or(u32::MAX) as u64; },
        Oc::Tfill => { let t = next!().b; let (d, _, n) = three!(); let v = r[o.b as usize]; let ok = i.tabs[t as usize].el.borrow_mut().get_mut(d as usize..d as usize + n as usize).map(|s| s.fill(v)); if ok.is_none() { trap!(TOB); } },
        Oc::Tcopy => { let x = next!(); let (d, s, n) = three!(); let v = i.tabs[x.c as usize].el.borrow().get(s as usize..s as usize + n as usize).map(|s| s.to_vec()); let ok = v.and_then(|v| i.tabs[x.b as usize].el.borrow_mut().get_mut(d as usize..d as usize + n as usize).map(|t| t.copy_from_slice(&v))); if ok.is_none() { trap!(TOB); } },
        Oc::Tinit => { let x = next!(); let (d, s, n) = three!(); if !init(i, x.b as usize, x.c as usize, d, s, n) { trap!(TOB); } }, Oc::Edrop => i.drop_elem(o.b as usize),
        Oc::Mcopy => { let (d, s, n) = three!(); let (d, s, n) = (d as usize, s as usize, n as usize); if d + n > mem.len() || s + n > mem.len() { trap!(OOB); } mem.copy_within(s..s + n, d); },
        Oc::Mfill => { let (d, v, n) = three!(); let Some(s) = mem.get_mut(d as usize..d as usize + n as usize) else { trap!(OOB) }; s.fill(v as u8); },
        Oc::Minit => { let x = next!().w() as usize; let (d, s, n) = three!(); let (a, e) = if i.gone.borrow().1[x] { (0, 0) } else { m.datas[x].r }; let ok = (s as u64 + n as u64 <= (e - a) as u64).then(|| &m.src[(a + s) as usize..(a + s + n) as usize]).and_then(|v| mem.get_mut(d as usize..d as usize + n as usize).map(|t| t.copy_from_slice(v))); if ok.is_none() { trap!(OOB); } },
        Oc::Ddrop => i.gone.borrow_mut().1[o.b as usize] = true, Oc::Simd => { let x = next!(); if let Err(e) = simd::run(o, x, r, mem, pool) { trap!(e) } }, Oc::Ea => { let k = next!().w(); let v = r[o.b as usize] as u32 as u64 + k as u64; if v > u32::MAX as u64 { trap!(OOB); } r[o.a as usize] = v; },
        Oc::EaL => { let k = next!().w(); r[o.a as usize] = r[o.b as usize].saturating_add(k as u64).min(u32::MAX as u64); },
        // las de siempre, cuando van a otra memoria
        Oc::L8u => ld!(1, ea!(o.b), u8, u32), Oc::L8s => ld!(1, ea!(o.b), i8, i32), Oc::L16u => ld!(2, ea!(o.b), u16, u32), Oc::L16s => ld!(2, ea!(o.b), i16, i32), Oc::L32 => ld!(4, ea!(o.b), u32, u32), Oc::L64 => ld!(8, ea!(o.b), u64, u64), Oc::Msize => r[o.a as usize] = (mem.len() / PAGE) as u64,
        Oc::S8 => sv!((r[o.b as usize] as u8)), Oc::S16 => sv!((r[o.b as usize] as u16)), Oc::S32 => sv!((r[o.b as usize] as u32)), Oc::S64 => sv!(r[o.b as usize]),
        Oc::L8sl => ld!(1, ea!(o.b), i8, i64), Oc::L16sl => ld!(2, ea!(o.b), i16, i64), Oc::L32sl => ld!(4, ea!(o.b), i32, i64), Oc::ClzW => un!(u32, a, a.leading_zeros()), Oc::CtzW => un!(u32, a, a.trailing_zeros()), Oc::PopW => un!(u32, a, a.count_ones()),
        Oc::DivSW => div!(i32, a, b, if b == 0 { Err("divide by zero") } else { a.checked_div(b).ok_or("divide result unrepresentable") }), Oc::DivUW => div!(u32, a, b, a.checked_div(b).ok_or("divide by zero")), Oc::RemSW => div!(i32, a, b, if b == 0 { Err("remainder by zero") } else { Ok(a.wrapping_rem(b)) }),
        Oc::RemUW => div!(u32, a, b, a.checked_rem(b).ok_or("remainder by zero")), Oc::RotlW => bi!(u32, a, b, a.rotate_left(b & 31)), Oc::RotrW => bi!(u32, a, b, a.rotate_right(b & 31)), Oc::ClzL => un!(u64, a, a.leading_zeros()), Oc::CtzL => un!(u64, a, a.trailing_zeros()), Oc::PopL => un!(u64, a, a.count_ones()),
        Oc::DivSL => div!(i64, a, b, if b == 0 { Err("divide by zero") } else { a.checked_div(b).ok_or("divide result unrepresentable") }), Oc::DivUL => div!(u64, a, b, a.checked_div(b).ok_or("divide by zero")), Oc::RemSL => div!(i64, a, b, if b == 0 { Err("remainder by zero") } else { Ok(a.wrapping_rem(b)) }),
        Oc::RemUL => div!(u64, a, b, a.checked_rem(b).ok_or("remainder by zero")), Oc::RotlL => bi!(u64, a, b, a.rotate_left(b as u32 & 63)), Oc::RotrL => bi!(u64, a, b, a.rotate_right(b as u32 & 63)), Oc::CeilF => un!(f32, a, a.ceil()), Oc::FloorF => un!(f32, a, a.floor()), Oc::TruncF => un!(f32, a, a.trunc()),
        Oc::NearF => un!(f32, a, a.round_ties_even()), Oc::MinF => bi!(f32, a, b, min32(a, b)), Oc::MaxF => bi!(f32, a, b, max32(a, b)), Oc::CopyF => bi!(u32, a, b, a & 0x7FFF_FFFF | b & 0x8000_0000), Oc::CeilD => un!(f64, a, a.ceil()), Oc::FloorD => un!(f64, a, a.floor()), Oc::TruncD => un!(f64, a, a.trunc()),
        Oc::NearD => un!(f64, a, a.round_ties_even()), Oc::MinD => bi!(f64, a, b, min64(a, b)), Oc::MaxD => bi!(f64, a, b, max64(a, b)), Oc::CopyD => bi!(u64, a, b, a & !(1 << 63) | b & 1 << 63), Oc::TWuF => tr!(f32, u32, v, v > -1.0 && v < 4294967296.0), Oc::TWuD => tr!(f64, u32, v, v > -1.0 && v < 4294967296.0),
        Oc::TLsF => tr!(f32, i64, v, v >= -9223372036854775808.0 && v < 9223372036854775808.0), Oc::TLuF => tr!(f32, u64, v, v > -1.0 && v < 18446744073709551616.0), Oc::TLsD => tr!(f64, i64, v, v >= -9223372036854775808.0 && v < 9223372036854775808.0), Oc::TLuD => tr!(f64, u64, v, v > -1.0 && v < 18446744073709551616.0),
        Oc::CFuL => un!(u64, a, a as f32), Oc::CDuL => un!(u64, a, a as f64), Oc::QWsF => un!(f32, a, a as i32), Oc::QWuF => un!(f32, a, a as u32), Oc::QWsD => un!(f64, a, a as i32), Oc::QWuD => un!(f64, a, a as u32), Oc::QLsF => un!(f32, a, a as i64), Oc::QLuF => un!(f32, a, a as u64), Oc::QLsD => un!(f64, a, a as i64),
        Oc::QLuD => un!(f64, a, a as u64),
        _ => return gc::run(i, o, x, r, h),
    }
    Ok(skip)
}
/// Copia parte de un contenido inicial a una tabla. Falso: no cabe.
pub fn init(i: &Inst, seg: usize, tab: usize, d: u32, s: u32, n: u32) -> bool { let Some(l) = gc::seg(i, seg, s, n) else { return false }; i.tabs[tab].el.borrow_mut().get_mut(d as usize..d as usize + n as usize).map(|t| t.copy_from_slice(&l)).is_some() }
