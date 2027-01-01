//! Enteros sin límite (BigInt). Se guardan como un texto más del montón: signo y bytes de menor a mayor; el cero, vacío.
use super::{comp::Op, heap::*, num, obj::Er, A, R, V, Vm};
use std::cmp::Ordering;

#[derive(Clone, PartialEq, Debug)] pub struct B { neg: bool, m: Vec<u32> }
/// Más de un millón de bits no lo necesita ninguna página y sí dejaría colgado el motor.
const MAX: usize = 1 << 15;
const HUGE: &str = "Maximum BigInt size exceeded";
type E<T> = Result<T, &'static str>;

fn trim(m: &mut Vec<u32>) { while m.last() == Some(&0) { m.pop(); } }
fn cmp(a: &[u32], b: &[u32]) -> Ordering { a.len().cmp(&b.len()).then_with(|| a.iter().rev().cmp(b.iter().rev())) }
fn plus(a: &[u32], b: &[u32]) -> Vec<u32> { let (a, b) = if a.len() < b.len() { (b, a) } else { (a, b) }; let mut c = 0; let mut r: Vec<u32> = a.iter().enumerate().map(|(i, &x)| { c += x as u64 + b.get(i).copied().unwrap_or(0) as u64; let v = c as u32; c >>= 32; v }).collect(); if c > 0 { r.push(1); } r }
/// `a - b`, con `a >= b`.
fn minus(a: &[u32], b: &[u32]) -> Vec<u32> { let mut c = 0i64; let mut r: Vec<u32> = a.iter().enumerate().map(|(i, &x)| { c += x as i64 - b.get(i).copied().unwrap_or(0) as i64; let v = c as u32; c >>= 32; v }).collect(); trim(&mut r); r }
/// Divide `m` entre un número pequeño y devuelve el resto.
fn small(m: &mut Vec<u32>, d: u32) -> u32 { let mut r = 0u64; for x in m.iter_mut().rev() { r = r << 32 | *x as u64; *x = (r / d as u64) as u32; r %= d as u64; } trim(m); r as u32 }
fn bits(m: &[u32]) -> usize { m.last().map_or(0, |x| m.len() * 32 - x.leading_zeros() as usize) }
fn left(m: &[u32], n: usize) -> Vec<u32> { if m.is_empty() { return vec![]; } let (w, s) = (n / 32, n % 32); let mut r = vec![0; w]; let mut c = 0u64; for &x in m { c |= (x as u64) << s; r.push(c as u32); c >>= 32; } r.push(c as u32); trim(&mut r); r }
fn right(m: &[u32], n: usize) -> Vec<u32> { let (w, s) = (n / 32, n % 32); let m = m.get(w..).unwrap_or(&[]); let mut r: Vec<u32> = (0..m.len()).map(|i| ((m[i] as u64 | (m.get(i + 1).copied().unwrap_or(0) as u64) << 32) >> s) as u32).collect(); trim(&mut r); r }
/// Cociente y resto (algoritmo D de Knuth).
fn divide(a: &[u32], b: &[u32]) -> (Vec<u32>, Vec<u32>) {
    if cmp(a, b) == Ordering::Less { return (vec![], a.to_vec()); } if b.len() == 1 { let mut q = a.to_vec(); let r = small(&mut q, b[0]); return (q, if r > 0 { vec![r] } else { vec![] }); }
    let s = b[b.len() - 1].leading_zeros() as usize; let v = left(b, s); let mut u = left(a, s); u.resize(a.len() + 1, 0); let n = v.len(); let mut q = vec![0u32; u.len() - n]; let (v1, v2) = (v[n - 1] as u64, v[n - 2] as u64);
    for j in (0..q.len()).rev() {
        let t = (u[j + n] as u64) << 32 | u[j + n - 1] as u64; let (mut qh, mut rh) = (t / v1, t % v1); while qh >> 32 != 0 || qh * v2 > (rh << 32 | u[j + n - 2] as u64) { qh -= 1; rh += v1; if rh >> 32 != 0 { break; } }
        let (mut c, mut k) = (0i64, 0u64); for i in 0..n { k += qh * v[i] as u64; c += u[i + j] as i64 - (k as u32) as i64; u[i + j] = c as u32; c >>= 32; k >>= 32; } c += u[j + n] as i64 - k as i64; u[j + n] = c as u32;
        if c < 0 { qh -= 1; let mut c = 0u64; for i in 0..n { c += u[i + j] as u64 + v[i] as u64; u[i + j] = c as u32; c >>= 32; } u[j + n] = u[j + n].wrapping_add(c as u32); } q[j] = qh as u32;
    }
    trim(&mut q); trim(&mut u); (q, right(&u, s))
}
/// `b` elevado a 65537, módulo `n`, todo con el byte mayor delante: la cuenta con la que se comprueba una firma RSA.
pub fn power65537(b: &[u8], n: &[u8]) -> Vec<u8> {
    let de = |b: &[u8]| { let mut m: Vec<u32> = b.rchunks(4).map(|c| c.iter().fold(0, |v, &x| v << 8 | x as u32)).collect(); trim(&mut m); m }; let n_ = de(n); if n_.is_empty() { return vec![]; } let by = |a: &[u32], b: &[u32]| divide(&B { neg: false, m: a.to_vec() }.mul(&B { neg: false, m: b.to_vec() }).map_or(vec![], |r| r.m), &n_).1; let b = de(b);
    let mut r = b.clone(); for _ in 0..16 { r = by(&r, &r); } r = by(&r, &b); r.resize(n.len().div_ceil(4), 0); let o: Vec<u8> = r.iter().rev().flat_map(|x| x.to_be_bytes()).collect(); o[o.len() - n.len()..].to_vec()
}
impl B {
    fn new(neg: bool, mut m: Vec<u32>) -> B { trim(&mut m); B { neg: neg && !m.is_empty(), m } }
    pub fn de(b: &[u8]) -> B { let Some((s, m)) = b.split_first() else { return B { neg: false, m: vec![] } }; B { neg: *s == 1, m: m.chunks(4).map(|c| c.iter().rev().fold(0, |v, &x| v << 8 | x as u32)).collect() } }
    pub fn ser(&self) -> Vec<u8> { if self.m.is_empty() { return vec![]; } let mut r = vec![self.neg as u8]; r.extend(self.m.iter().flat_map(|x| x.to_le_bytes())); while r.last() == Some(&0) { r.pop(); } r }
    fn add(&self, o: &B, flip: bool) -> B { let on = o.neg != flip; if self.neg == on { return B::new(self.neg, plus(&self.m, &o.m)); } match cmp(&self.m, &o.m) { Ordering::Less => B::new(on, minus(&o.m, &self.m)), _ => B::new(self.neg, minus(&self.m, &o.m)) } }
    fn mul(&self, o: &B) -> E<B> { let (a, b) = (&self.m, &o.m); if a.len() + b.len() > MAX { return Err(HUGE); } let mut r = vec![0u32; a.len() + b.len()]; for (i, &x) in a.iter().enumerate() { let mut c = 0u64; for (j, &y) in b.iter().enumerate() { c += x as u64 * y as u64 + r[i + j] as u64; r[i + j] = c as u32; c >>= 32; } r[i + b.len()] = c as u32; } Ok(B::new(self.neg != o.neg, r)) }
    fn pow(&self, o: &B) -> E<B> { if o.neg { return Err("Exponent must be non-negative"); } let one = B { neg: false, m: vec![1] }; if o.m.is_empty() { return Ok(one); } if self.m.is_empty() || self.m == [1] { return Ok(B::new(self.neg && o.m[0] & 1 == 1, self.m.clone())); } if o.m.len() > 1 || o.m[0] as usize > MAX * 32 { return Err(HUGE); } let (mut r, mut b, mut e) = (one, self.clone(), o.m[0]); loop { if e & 1 == 1 { r = r.mul(&b)?; } e >>= 1; if e == 0 { return Ok(r); } b = b.mul(&b)?; } }
    fn shift(&self, o: &B, l: bool) -> E<B> { let n = if o.m.len() > 1 { usize::MAX } else { o.m.first().copied().unwrap_or(0) as usize }; if l != o.neg { if self.m.is_empty() { return Ok(self.clone()); } if n > MAX * 32 { return Err(HUGE); } return Ok(B::new(self.neg, left(&self.m, n))); } let m = right(&self.m, n); Ok(if self.neg && (0..bits(&self.m).min(n)).any(|i| self.m[i / 32] >> (i % 32) & 1 == 1) { B::new(true, plus(&m, &[1])) } else { B::new(self.neg, m) }) }
    /// Complemento a dos con `n` palabras.
    fn two(&self, n: usize) -> Vec<u32> { let mut r = self.m.clone(); r.resize(n, 0); if self.neg { let mut c = 1u64; for x in r.iter_mut() { c += !*x as u64; *x = c as u32; c >>= 32; } } r }
    fn bitwise(&self, o: &B, f: fn(u32, u32) -> u32) -> B { let n = self.m.len().max(o.m.len()) + 1; let r: Vec<u32> = self.two(n).into_iter().zip(o.two(n)).map(|(a, b)| f(a, b)).collect(); if r[n - 1] >> 31 == 1 { B::new(true, B { neg: true, m: r }.two(n)) } else { B::new(false, r) } }
    pub fn wrap(&self, n: usize, signed: bool) -> B { if n == 0 { return B::new(false, vec![]); } let k = (self.m.len() + 1).max(n / 32 + 1); if k > MAX { return self.clone(); } let mut r = self.two(k); r.truncate(n.div_ceil(32)); if n % 32 != 0 { if let Some(x) = r.last_mut() { *x &= (1 << (n % 32)) - 1; } } let r = B::new(false, r); if signed && bits(&r.m) == n { r.add(&B { neg: true, m: left(&[1], n) }, false) } else { r } }
    pub fn neg(&self) -> B { B::new(!self.neg, self.m.clone()) }
    pub fn step(&self, up: bool) -> B { self.add(&B { neg: !up, m: vec![1] }, false) }
    pub fn not(&self) -> B { self.neg().step(false) }
    pub fn f64(&self) -> f64 { let n = bits(&self.m); if n > 1024 { return if self.neg { f64::NEG_INFINITY } else { f64::INFINITY }; } let s = n.saturating_sub(64); let t = right(&self.m, s); let mut v = t.first().copied().unwrap_or(0) as u64 | (t.get(1).copied().unwrap_or(0) as u64) << 32; if (0..s).any(|i| self.m[i / 32] >> (i % 32) & 1 == 1) { v |= 1; } let r = v as f64 * 2f64.powi(s as i32); if self.neg { -r } else { r } }
    /// De un número entero y finito.
    pub fn of(v: f64) -> B { let (b, neg) = (v.abs().to_bits(), v < 0.); let e = (b >> 52) as i32 - 1075; if v.abs() < 1. { return B::new(false, vec![]); } let m = b & (1 << 52) - 1 | 1 << 52; B::new(neg, if e >= 0 { left(&[m as u32, (m >> 32) as u32], e as usize) } else { let m = m >> -e; vec![m as u32, (m >> 32) as u32] }) }
    pub fn parse(s: &str) -> Option<B> {
        let s = s.trim_matches(|c: char| c.is_whitespace() || c == '\u{FEFF}'); if s.is_empty() { return Some(B::new(false, vec![])); } let (neg, d, radix) = if let Some(d) = s.strip_prefix("0x").or(s.strip_prefix("0X")) { (false, d, 16) } else if let Some(d) = s.strip_prefix("0o").or(s.strip_prefix("0O")) { (false, d, 8) } else if let Some(d) = s.strip_prefix("0b").or(s.strip_prefix("0B")) { (false, d, 2) } else { (s.starts_with('-'), s.strip_prefix(['-', '+']).unwrap_or(s), 10) };
        if d.is_empty() || d.len() > 320_000 { return None; } let mut m: Vec<u32> = vec![]; for c in d.bytes() { let mut k = (c as char).to_digit(radix)? as u64; for x in m.iter_mut() { k += *x as u64 * radix as u64; *x = k as u32; k >>= 32; } if k > 0 { m.push(k as u32); } } Some(B::new(neg, m))
    }
    pub fn text(&self, radix: u32) -> String { if self.m.is_empty() { return "0".into(); } let (mut m, mut r) = (self.m.clone(), vec![]); let (mut p, mut n) = (radix, 1); while let Some(q) = p.checked_mul(radix) { p = q; n += 1; } while !m.is_empty() { let mut x = small(&mut m, p); for _ in 0..n { if m.is_empty() && x == 0 { break; } r.push(char::from_digit(x % radix, radix).unwrap()); x /= radix; } } if self.neg { r.push('-'); } r.iter().rev().collect() }
    fn ord(&self, o: &B) -> Ordering { match (self.neg, o.neg) { (false, true) => Ordering::Greater, (true, false) => Ordering::Less, (n, _) => { let c = cmp(&self.m, &o.m); if n { c.reverse() } else { c } } } }
    /// Compara con un número normal; `None` si no es un número.
    fn vs(&self, v: f64) -> Option<Ordering> { if v.is_nan() { None } else if v.is_infinite() { Some(if v > 0. { Ordering::Less } else { Ordering::Greater }) } else { Some(self.ord(&B::of(v.trunc())).then(0f64.partial_cmp(&v.fract()).unwrap())) } }
}
fn op(a: &B, b: &B, o: Op) -> E<B> {
    Ok(match o {
        Op::Add => a.add(b, false), Op::Sub_ => a.add(b, true), Op::Mul => a.mul(b)?, Op::Exp => a.pow(b)?, Op::Shl => a.shift(b, true)?, Op::Shr => a.shift(b, false)?, Op::And => a.bitwise(b, |x, y| x & y), Op::Or => a.bitwise(b, |x, y| x | y), Op::Xor => a.bitwise(b, |x, y| x ^ y),
        Op::Div | Op::Mod => { if b.m.is_empty() { return Err("Division by zero"); } let (q, r) = divide(&a.m, &b.m); if matches!(o, Op::Div) { B::new(a.neg != b.neg, q) } else { B::new(a.neg, r) } }
        _ => return Err(""),
    })
}
impl Vm {
    pub fn big(&self, s: S) -> B { B::de(&self.h.sr(s).iter().map(|c| c as u8).collect::<Vec<_>>()) }
    pub fn new_big(&mut self, b: &B) -> V { V::Big(self.h.lat(&b.ser())) }
    /// Número o BigInt a partir de cualquier valor.
    pub fn numeric(&mut self, v: V) -> R { let v = self.to_prim(v, 1)?; Ok(if let V::Big(_) = v { v } else { V::Num(self.to_num(v)?) }) }
    /// Las dos partes de una operación que no son dos números: o sale el resultado, o los dos números.
    #[cold] pub fn mixed(&mut self, x: V, y: V, o: Op) -> R<Result<V, (f64, f64)>> {
        self.native_top(|vm| {
            let a = vm.numeric(x)?; let b = vm.numeric(y)?;
            Ok(match (a, b) {
                (V::Num(a), V::Num(b)) => Err((a, b)),
                (V::Big(a), V::Big(b)) => { let (a, b) = (vm.big(a), vm.big(b)); let cost = a.m.len() * b.m.len() / 64; vm.ticks = vm.ticks.saturating_sub(cost as u32).max(1); match op(&a, &b, o) { Ok(r) => Ok(vm.new_big(&r)), Err("") => return vm.te("BigInts have no unsigned right shift, use >> instead"), Err(e) => return vm.rg(e) } }
                _ => return vm.te("Cannot mix BigInt and other types, use explicit conversions"),
            })
        })
    }
    /// Compara cuando al menos uno es BigInt; `None` si el otro no es un número.
    pub fn big_ord(&mut self, a: V, b: V) -> R<Option<Ordering>> {
        Ok(match (a, b) { (V::Big(x), V::Big(y)) => Some(self.big(x).ord(&self.big(y))), (V::Big(x), V::Str(s)) => { let t = self.h.text(s); B::parse(&t).map(|y| self.big(x).ord(&y)) } (V::Big(x), _) => { let n = self.to_num(b)?; self.big(x).vs(n) } (_, V::Big(_)) => self.big_ord(b, a)?.map(Ordering::reverse), _ => None })
    }
    pub fn to_big(&mut self, v: V) -> R<B> { let v = self.to_prim(v, 1)?; Ok(match v { V::Big(s) => self.big(s), V::Bool(b) => B::of(b as u8 as f64), V::Str(s) => { let t = self.h.text(s); match B::parse(&t) { Some(b) => b, None => return Err(self.err(Er::Syntax, &format!("Cannot convert {t} to a BigInt"))) } } _ => { let t = self.show(v); return self.te(&format!("Cannot convert {t} to a BigInt")); } }) }
    pub fn init_big(&mut self) {
        let (c, p) = self.class("BigInt", 1, |vm, _, a| { if vm.nt != V::Undef { return vm.te("BigInt is not a constructor"); } let v = vm.a(a, 0); let v = vm.to_prim(v, 1)?; let b = if let V::Num(n) = v { if !n.is_finite() || n.fract() != 0. { let t = num::to_str(n, 10); return vm.rg(&format!("The number {t} cannot be converted to a BigInt because it is not an integer")); } B::of(n) } else { vm.to_big(v)? }; Ok(vm.new_big(&b)) }, None); self.p.bigint = p; self.tag(p, "BigInt");
        fn me(vm: &mut Vm, this: V) -> R { match this { V::Big(_) => return Ok(this), V::Obj(o) => if let Kind::Prim(v @ V::Big(_)) = *vm.h.k(o) { return Ok(v); }, _ => {} } vm.te("BigInt method called on incompatible receiver") }
        fn text(vm: &mut Vm, this: V, a: A) -> R { let V::Big(s) = me(vm, this)? else { return Ok(V::Undef) }; let r = vm.a(a, 0); let r = if r == V::Undef { 10. } else { vm.to_num(r)? }; if !(2. ..37.).contains(&r) { return vm.rg("toString() radix must be between 2 and 36"); } let t = vm.big(s).text(r as u32); Ok(vm.new_str(&t)) }
        self.defs(p, &[("toString", 0, text), ("toLocaleString", 0, |vm, this, a| { let V::Str(s) = text(vm, this, A { n: 0, ..a })? else { return Ok(V::Undef) }; let t = vm.h.text(s); let (g, d) = t.split_at(t.starts_with('-') as usize); let mut o = String::from(g); for (i, c) in d.chars().enumerate() { if i > 0 && d.len() > 4 && (d.len() - i) % 3 == 0 { o.push('.'); } o.push(c); } Ok(vm.new_str(&o)) }), ("valueOf", 0, |vm, this, _| me(vm, this))]);
        fn wrap(vm: &mut Vm, a: A, s: bool) -> R { let n = vm.a(a, 0); let n = vm.to_num(n)?; let n = if n.is_nan() { 0. } else { n.trunc() }; if !(0. ..9007199254740992.).contains(&n) { return vm.rg("Invalid value: not (convertible to) a safe integer"); } let v = vm.a(a, 1); let b = vm.to_big(v)?; if n as usize > MAX * 32 { if !s && b.neg { return vm.rg(HUGE); } return Ok(vm.new_big(&b)); } let b = b.wrap(n as usize, s); Ok(vm.new_big(&b)) }
        self.defs(c, &[("asIntN", 2, |vm, _, a| wrap(vm, a, true)), ("asUintN", 2, |vm, _, a| wrap(vm, a, false))]);
    }
}
