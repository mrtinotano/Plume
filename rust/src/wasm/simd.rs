//! Las cuentas con 128 bits repartidos en casillas (`v128`). El número de cada una es el de la norma; `form` dice qué lleva y `run` la hace.
use super::T;
use super::comp::Op;
use super::fly::{WIN, max32, max64, min32, min64};

/// Qué recibe y qué deja una instrucción.
pub enum Form { /** lee de memoria: alineación máxima */ Load(u32), Store(u32), /** lee o escribe una sola casilla */ LoadLane(u32), StoreLane(u32), Const, Shuffle, Splat(T), /** saca una casilla: cuántas hay */ Take(T, u8), Put(T, u8), One, /** deja un número */ Test, Shift, Two, Three }
pub fn form(o: u32) -> Option<Form> {
    Some(match o {
        0 => Form::Load(4), 1..=6 | 10 | 93 => Form::Load(3), 7 => Form::Load(0), 8 => Form::Load(1), 9 | 92 => Form::Load(2), 11 => Form::Store(4), 12 => Form::Const, 13 => Form::Shuffle, 84..=87 => Form::LoadLane(o - 84), 88..=91 => Form::StoreLane(o - 88),
        15..=17 => Form::Splat(T::I32), 18 => Form::Splat(T::I64), 19 => Form::Splat(T::F32), 20 => Form::Splat(T::F64), 21 | 22 => Form::Take(T::I32, 16), 23 => Form::Put(T::I32, 16), 24 | 25 => Form::Take(T::I32, 8), 26 => Form::Put(T::I32, 8), 27 => Form::Take(T::I32, 4), 28 => Form::Put(T::I32, 4),
        29 => Form::Take(T::I64, 2), 30 => Form::Put(T::I64, 2), 31 => Form::Take(T::F32, 4), 32 => Form::Put(T::F32, 4), 33 => Form::Take(T::F64, 2), 34 => Form::Put(T::F64, 2), 82 => Form::Three, 83 | 99 | 100 | 131 | 132 | 163 | 164 | 195 | 196 => Form::Test, 107..=109 | 139..=141 | 171..=173 | 203..=205 => Form::Shift,
        77 | 94..=98 | 103..=106 | 116 | 117 | 122 | 124..=129 | 135..=138 | 148 | 160 | 161 | 167..=170 | 192 | 193 | 199..=202 | 224 | 225 | 227 | 236 | 237 | 239 | 248..=255 => Form::One,
        154 | 162 | 165 | 166 | 175 | 176 | 178..=180 | 187 | 194 | 197 | 198 | 207 | 208 | 210..=212 | 226 | 238 | 276.. => return None, 257..=260 => Form::One, 261..=268 | 275 => Form::Three, _ => Form::Two,
    })
}

/// Una casilla: sus bits dentro de los 128.
trait Lane: Copy { const B: usize; fn cut(v: u128) -> Self; fn raw(self) -> u128; }
macro_rules! lane { ($($t:ty: $b:literal),*) => { $(impl Lane for $t { const B: usize = $b; #[inline(always)] fn cut(v: u128) -> $t { v as $t } #[inline(always)] fn raw(self) -> u128 { self as u128 & (u128::MAX >> (128 - $b)) } })* } }
lane!(u8: 8, i8: 8, u16: 16, i16: 16, u32: 32, i32: 32, u64: 64, i64: 64);
impl Lane for f32 { const B: usize = 32; #[inline(always)] fn cut(v: u128) -> f32 { f32::from_bits(v as u32) } #[inline(always)] fn raw(self) -> u128 { self.to_bits() as u128 } }
impl Lane for f64 { const B: usize = 64; #[inline(always)] fn cut(v: u128) -> f64 { f64::from_bits(v as u64) } #[inline(always)] fn raw(self) -> u128 { self.to_bits() as u128 } }

#[inline(always)] fn at<L: Lane>(v: u128, i: usize) -> L { L::cut(v >> (i * L::B)) }
/// Junta `n` casillas.
#[inline(always)] fn pack<L: Lane>(n: usize, f: impl Fn(usize) -> L) -> u128 { (0..n).fold(0, |v, i| v | f(i).raw() << (i * L::B)) }
#[inline(always)] fn one<L: Lane, M: Lane>(a: u128, f: impl Fn(L) -> M) -> u128 { pack(128 / L::B, |i| f(at(a, i))) }
#[inline(always)] fn two<L: Lane>(a: u128, b: u128, f: impl Fn(L, L) -> L) -> u128 { pack(128 / L::B, |i| f(at(a, i), at(b, i))) }
#[inline(always)] fn cmp<L: Lane>(a: u128, b: u128, f: impl Fn(L, L) -> bool) -> u128 { (0..128 / L::B).fold(0, |v, i| if f(at(a, i), at(b, i)) { v | (u128::MAX >> (128 - L::B)) << (i * L::B) } else { v }) }
/// Las casillas de abajo o de arriba, al doble de tamaño.
#[inline(always)] fn wide<L: Lane, M: Lane>(a: u128, high: bool, f: impl Fn(L) -> M) -> u128 { let n = 128 / M::B; pack(n, |i| f(at(a, i + if high { n } else { 0 }))) }
#[inline(always)] fn wide2<L: Lane, M: Lane>(a: u128, b: u128, high: bool, f: impl Fn(L, L) -> M) -> u128 { let n = 128 / M::B; pack(n, |i| { let j = i + if high { n } else { 0 }; f(at(a, j), at(b, j)) }) }
#[inline(always)] fn pairs<L: Lane, M: Lane>(a: u128, f: impl Fn(L, L) -> M) -> u128 { pack(128 / M::B, |i| f(at(a, i * 2), at(a, i * 2 + 1))) }
#[inline(always)] fn narrow<L: Lane, M: Lane>(a: u128, b: u128, f: impl Fn(L) -> M) -> u128 { let n = 128 / L::B; pack(n * 2, |i| f(if i < n { at(a, i) } else { at(b, i - n) })) }
#[inline(always)] fn all<L: Lane>(a: u128) -> u128 { (0..128 / L::B).all(|i| at::<L>(a, i).raw() != 0) as u128 }
#[inline(always)] fn mask<L: Lane>(a: u128) -> u128 { (0..128 / L::B).fold(0, |v, i| v | (a >> (i * L::B + L::B - 1) & 1) << i) }
fn put<L: Lane>(a: u128, i: usize, x: u64) -> u128 { let s = i * L::B; a & !((u128::MAX >> (128 - L::B)) << s) | L::cut(x as u128).raw() << s }

/// Las comparaciones de enteros van seguidas: igual, distinto, menor, mayor, menor o igual y mayor o igual, con signo y sin él.
fn ints<S: Lane + PartialOrd, U: Lane + PartialOrd>(k: u32, a: u128, b: u128) -> u128 { match k { 0 => cmp::<U>(a, b, |a, b| a == b), 1 => cmp::<U>(a, b, |a, b| a != b), 2 => cmp::<S>(a, b, |a, b| a < b), 3 => cmp::<U>(a, b, |a, b| a < b), 4 => cmp::<S>(a, b, |a, b| a > b), 5 => cmp::<U>(a, b, |a, b| a > b), 6 => cmp::<S>(a, b, |a, b| a <= b), 7 => cmp::<U>(a, b, |a, b| a <= b), 8 => cmp::<S>(a, b, |a, b| a >= b), _ => cmp::<U>(a, b, |a, b| a >= b) } }
fn reals<L: Lane + PartialOrd>(k: u32, a: u128, b: u128) -> u128 { match k { 0 => cmp::<L>(a, b, |a, b| a == b), 1 => cmp::<L>(a, b, |a, b| a != b), 2 => cmp::<L>(a, b, |a, b| a < b), 3 => cmp::<L>(a, b, |a, b| a > b), 4 => cmp::<L>(a, b, |a, b| a <= b), _ => cmp::<L>(a, b, |a, b| a >= b) } }

/// Hace una. `o` lleva destino y dos registros (o registro y desplazamiento, si va a memoria); `x`, cuál es, otro registro y la casilla.
#[inline(never)] pub fn run(o: Op, x: Op, r: &mut [u64; WIN], mem: &mut [u8], pool: &[u64]) -> Result<(), &'static str> {
    const OOB: &str = "memory access out of bounds"; let g = |r: &[u64; WIN], i: u16| r[i as usize] as u128 | (r[i.wrapping_add(1) as usize] as u128) << 64; let k = match x.a as u32 { 256 => 14, 257 => 248, 258 => 249, 259 => 252, 260 => 253, 265..=268 => 82, 269 => 232, 270 => 233, 271 => 244, 272 => 245, 273 => 130, k => k }; let lane = x.c as usize;
    let addr = r[o.b as usize] as u32 as usize + o.c as usize; let rd = |mem: &[u8], n: usize| -> Result<u128, &'static str> { let s = mem.get(addr..addr + n).ok_or(OOB)?; let mut b = [0; 16]; b[..n].copy_from_slice(s); Ok(u128::from_le_bytes(b)) };
    let v = match k {
        0 => rd(mem, 16)?, 1 => wide(rd(mem, 8)?, false, |x: i8| x as i16), 2 => wide(rd(mem, 8)?, false, |x: u8| x as u16), 3 => wide(rd(mem, 8)?, false, |x: i16| x as i32), 4 => wide(rd(mem, 8)?, false, |x: u16| x as u32), 5 => wide(rd(mem, 8)?, false, |x: i32| x as i64), 6 => wide(rd(mem, 8)?, false, |x: u32| x as u64),
        7 => { let v = rd(mem, 1)? as u8; pack(16, |_| v) } 8 => { let v = rd(mem, 2)? as u16; pack(8, |_| v) } 9 => { let v = rd(mem, 4)? as u32; pack(4, |_| v) } 10 => { let v = rd(mem, 8)? as u64; pack(2, |_| v) } 92 => rd(mem, 4)?, 93 => rd(mem, 8)?,
        11 => { let v = g(r, o.a).to_le_bytes(); mem.get_mut(addr..addr + 16).ok_or(OOB)?.copy_from_slice(&v); return Ok(()); }
        84..=87 => { let n = 1 << (k - 84); let v = rd(mem, n)? as u64; let a = g(r, x.b); match n { 1 => put::<u8>(a, lane, v), 2 => put::<u16>(a, lane, v), 4 => put::<u32>(a, lane, v), _ => put::<u64>(a, lane, v) } }
        88..=91 => { let n = 1 << (k - 88); let v = (g(r, x.b) >> (lane * n * 8)).to_le_bytes(); mem.get_mut(addr..addr + n).ok_or(OOB)?.copy_from_slice(&v[..n]); return Ok(()); }
        15..=20 => { let v = r[o.b as usize]; match k { 15 => pack(16, |_| v as u8), 16 => pack(8, |_| v as u16), 17 | 19 => pack(4, |_| v as u32), _ => pack(2, |_| v) } }
        23 => put::<u8>(g(r, o.b), lane, r[o.c as usize]), 26 => put::<u16>(g(r, o.b), lane, r[o.c as usize]), 28 | 32 => put::<u32>(g(r, o.b), lane, r[o.c as usize]), 30 | 34 => put::<u64>(g(r, o.b), lane, r[o.c as usize]),
        // las que dejan un solo registro
        21 | 22 | 24 | 25 | 27 | 29 | 31 | 33 | 83 | 99 | 100 | 131 | 132 | 163 | 164 | 195 | 196 => {
            let a = g(r, o.b); r[o.a as usize] = match k { 21 => at::<i8>(a, lane) as i32 as u32 as u64, 22 => at::<u8>(a, lane) as u64, 24 => at::<i16>(a, lane) as i32 as u32 as u64, 25 => at::<u16>(a, lane) as u64, 27 | 31 => at::<u32>(a, lane) as u64, 29 | 33 => at::<u64>(a, lane),
                83 => (a != 0) as u64, 99 => all::<u8>(a) as u64, 131 => all::<u16>(a) as u64, 163 => all::<u32>(a) as u64, 195 => all::<u64>(a) as u64, 100 => mask::<u8>(a) as u64, 132 => mask::<u16>(a) as u64, 164 => mask::<u32>(a) as u64, _ => mask::<u64>(a) as u64 }; return Ok(());
        }
        107..=109 | 139..=141 | 171..=173 | 203..=205 => {
            let (a, n) = (g(r, o.b), r[o.c as usize] as u32); match k { 107 => one(a, |x: u8| x.wrapping_shl(n)), 108 => one(a, |x: i8| x.wrapping_shr(n)), 109 => one(a, |x: u8| x.wrapping_shr(n)), 139 => one(a, |x: u16| x.wrapping_shl(n)), 140 => one(a, |x: i16| x.wrapping_shr(n)), 141 => one(a, |x: u16| x.wrapping_shr(n)),
                171 => one(a, |x: u32| x.wrapping_shl(n)), 172 => one(a, |x: i32| x.wrapping_shr(n)), 173 => one(a, |x: u32| x.wrapping_shr(n)), 203 => one(a, |x: u64| x.wrapping_shl(n)), 204 => one(a, |x: i64| x.wrapping_shr(n)), _ => one(a, |x: u64| x.wrapping_shr(n)) }
        }
        _ => {
            let (a, b) = (g(r, o.b), g(r, o.c));
            match k {
                13 => { let w = x.w() as usize; let l = pool[w] as u128 | (pool[w + 1] as u128) << 64; pack(16, |i| { let j = at::<u8>(l, i) as usize; if j < 16 { at::<u8>(a, j) } else { at(b, j - 16) } }) } 14 => pack(16, |i| { let j = at::<u8>(b, i) as usize; if j < 16 { at::<u8>(a, j) } else { 0 } }),
                35..=44 => ints::<i8, u8>(k - 35, a, b), 45..=54 => ints::<i16, u16>(k - 45, a, b), 55..=64 => ints::<i32, u32>(k - 55, a, b), 65..=70 => reals::<f32>(k - 65, a, b), 71..=76 => reals::<f64>(k - 71, a, b), 214..=219 => ints::<i64, u64>([0, 1, 2, 4, 6, 8][k as usize - 214], a, b),
                77 => !a, 78 => a & b, 79 => a & !b, 80 => a | b, 81 => a ^ b, 82 => { let c = g(r, x.b); a & c | b & !c }
                94 => pack(2, |i| at::<f64>(a, i) as f32), 95 => wide(a, false, |x: f32| x as f64),
                96 => one(a, |x: i8| x.wrapping_abs()), 97 => one(a, |x: i8| x.wrapping_neg()), 98 => one(a, |x: u8| x.count_ones() as u8), 101 => narrow(a, b, |x: i16| x.clamp(-128, 127) as i8), 102 => narrow(a, b, |x: i16| x.clamp(0, 255) as u8),
                103 => one(a, |x: f32| x.ceil()), 104 => one(a, |x: f32| x.floor()), 105 => one(a, |x: f32| x.trunc()), 106 => one(a, |x: f32| x.round_ties_even()), 116 => one(a, |x: f64| x.ceil()), 117 => one(a, |x: f64| x.floor()), 122 => one(a, |x: f64| x.trunc()), 148 => one(a, |x: f64| x.round_ties_even()),
                110 => two(a, b, u8::wrapping_add), 111 => two(a, b, i8::saturating_add), 112 => two(a, b, u8::saturating_add), 113 => two(a, b, u8::wrapping_sub), 114 => two(a, b, i8::saturating_sub), 115 => two(a, b, u8::saturating_sub),
                118 => two(a, b, i8::min), 119 => two(a, b, u8::min), 120 => two(a, b, i8::max), 121 => two(a, b, u8::max), 123 => two(a, b, |x: u8, y| ((x as u16 + y as u16 + 1) >> 1) as u8),
                124 => pairs(a, |x: i8, y| x as i16 + y as i16), 125 => pairs(a, |x: u8, y| x as u16 + y as u16), 126 => pairs(a, |x: i16, y| x as i32 + y as i32), 127 => pairs(a, |x: u16, y| x as u32 + y as u32),
                128 => one(a, |x: i16| x.wrapping_abs()), 129 => one(a, |x: i16| x.wrapping_neg()), 130 => two(a, b, |x: i16, y| ((x as i32 * y as i32 + 0x4000) >> 15).min(32767) as i16), 133 => narrow(a, b, |x: i32| x.clamp(-32768, 32767) as i16), 134 => narrow(a, b, |x: i32| x.clamp(0, 65535) as u16),
                135 | 136 => wide(a, k == 136, |x: i8| x as i16), 137 | 138 => wide(a, k == 138, |x: u8| x as u16), 167 | 168 => wide(a, k == 168, |x: i16| x as i32), 169 | 170 => wide(a, k == 170, |x: u16| x as u32), 199 | 200 => wide(a, k == 200, |x: i32| x as i64), 201 | 202 => wide(a, k == 202, |x: u32| x as u64),
                142 => two(a, b, u16::wrapping_add), 143 => two(a, b, i16::saturating_add), 144 => two(a, b, u16::saturating_add), 145 => two(a, b, u16::wrapping_sub), 146 => two(a, b, i16::saturating_sub), 147 => two(a, b, u16::saturating_sub), 149 => two(a, b, u16::wrapping_mul),
                150 => two(a, b, i16::min), 151 => two(a, b, u16::min), 152 => two(a, b, i16::max), 153 => two(a, b, u16::max), 155 => two(a, b, |x: u16, y| ((x as u32 + y as u32 + 1) >> 1) as u16),
                156 | 157 => wide2(a, b, k == 157, |x: i8, y| x as i16 * y as i16), 158 | 159 => wide2(a, b, k == 159, |x: u8, y| x as u16 * y as u16), 188 | 189 => wide2(a, b, k == 189, |x: i16, y| x as i32 * y as i32), 190 | 191 => wide2(a, b, k == 191, |x: u16, y| x as u32 * y as u32),
                220 | 221 => wide2(a, b, k == 221, |x: i32, y| x as i64 * y as i64), 222 | 223 => wide2(a, b, k == 223, |x: u32, y| x as u64 * y as u64),
                160 => one(a, |x: i32| x.wrapping_abs()), 161 => one(a, |x: i32| x.wrapping_neg()), 174 => two(a, b, u32::wrapping_add), 177 => two(a, b, u32::wrapping_sub), 181 => two(a, b, u32::wrapping_mul), 182 => two(a, b, i32::min), 183 => two(a, b, u32::min), 184 => two(a, b, i32::max), 185 => two(a, b, u32::max),
                186 => pack(4, |i| { let m = |j| at::<i16>(a, j) as i32 * at::<i16>(b, j) as i32; m(i * 2).wrapping_add(m(i * 2 + 1)) }),
                192 => one(a, |x: i64| x.wrapping_abs()), 193 => one(a, |x: i64| x.wrapping_neg()), 206 => two(a, b, u64::wrapping_add), 209 => two(a, b, u64::wrapping_sub), 213 => two(a, b, u64::wrapping_mul),
                224 => one(a, |x: u32| x & 0x7FFF_FFFF), 225 => one(a, |x: u32| x ^ 0x8000_0000), 227 => one(a, |x: f32| x.sqrt()), 228 => two(a, b, |x: f32, y| x + y), 229 => two(a, b, |x: f32, y| x - y), 230 => two(a, b, |x: f32, y| x * y), 231 => two(a, b, |x: f32, y| x / y),
                232 => two(a, b, min32), 233 => two(a, b, max32), 234 => two(a, b, |x: f32, y| if y < x { y } else { x }), 235 => two(a, b, |x: f32, y| if x < y { y } else { x }),
                236 => one(a, |x: u64| x & !(1 << 63)), 237 => one(a, |x: u64| x ^ 1 << 63), 239 => one(a, |x: f64| x.sqrt()), 240 => two(a, b, |x: f64, y| x + y), 241 => two(a, b, |x: f64, y| x - y), 242 => two(a, b, |x: f64, y| x * y), 243 => two(a, b, |x: f64, y| x / y),
                244 => two(a, b, min64), 245 => two(a, b, max64), 246 => two(a, b, |x: f64, y| if y < x { y } else { x }), 247 => two(a, b, |x: f64, y| if x < y { y } else { x }),
                248 => one(a, |x: f32| x as i32), 249 => one(a, |x: f32| x as u32), 250 => one(a, |x: i32| x as f32), 251 => one(a, |x: u32| x as f32), 252 => pack(2, |i| at::<f64>(a, i) as i32), 253 => pack(2, |i| at::<f64>(a, i) as u32), 254 => wide(a, false, |x: i32| x as f64), 255 => wide(a, false, |x: u32| x as f64),
                // las «relajadas»: la norma deja elegir entre varias respuestas y aquí sale siempre la misma
                261 | 262 => { let c = g(r, x.b); let s = if k == 262 { -1f32 } else { 1. }; pack(4, |i| at::<f32>(a, i) * s * at::<f32>(b, i) + at::<f32>(c, i)) } 263 | 264 => { let c = g(r, x.b); let s = if k == 264 { -1f64 } else { 1. }; pack(2, |i| at::<f64>(a, i) * s * at::<f64>(b, i) + at::<f64>(c, i)) }
                274 | 275 => { let m = |j| at::<i8>(a, j) as i32 * at::<i8>(b, j) as i32; let two = |i: usize| m(i * 2) + m(i * 2 + 1); if k == 274 { pack(8, |i| two(i) as i16) } else { let c = g(r, x.b); pack(4, |i| (two(i * 2) + two(i * 2 + 1)).wrapping_add(at::<i32>(c, i))) } }
                _ => return Err("invalid vector instruction"),
            }
        }
    };
    r[o.a as usize] = v as u64; r[o.a.wrapping_add(1) as usize] = (v >> 64) as u64; Ok(())
}
