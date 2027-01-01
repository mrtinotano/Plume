//! Datos en bruto: ArrayBuffer, SharedArrayBuffer, las matrices con tipo, DataView y Atomics.
use super::base::{Ns, arg_fn, at, find_n, join_n, last_index, reduce_n, sorted, walk_n, comparer, index_in};
use super::heap::*;
use super::obj::Er;
use super::{A, Vm, num};
use std::ops::{Deref, DerefMut};

/// Un bloque de bytes. `max`: hasta dónde puede crecer, si puede.
#[derive(Default)] pub struct Block { pub b: Vec<u8>, pub max: Option<usize>, pub shared: bool, /** ya se ha entregado a otro */ pub gone: bool }
impl Deref for Block { type Target = Vec<u8>; fn deref(&self) -> &Vec<u8> { &self.b } }
impl DerefMut for Block { fn deref_mut(&mut self) -> &mut Vec<u8> { &mut self.b } }
pub fn block(b: Vec<u8>) -> Kind { Kind::Buf(Box::new(Block { b, ..Default::default() })) }

pub const TYPES: [(&str, u32); 12] = [("Int8Array", 1), ("Uint8Array", 1), ("Uint8ClampedArray", 1), ("Int16Array", 2), ("Uint16Array", 2), ("Int32Array", 4), ("Uint32Array", 4), ("Float32Array", 4), ("Float64Array", 8), ("BigInt64Array", 8), ("BigUint64Array", 8), ("Float16Array", 2)];
/// Los dos que guardan enteros grandes, y el tipo de un `DataView`.
const BIG_I: u8 = 9; const BIG_U: u8 = 10; pub const VIEW: u8 = 12; /** la vista mide lo que mida su bloque */ const AUTO: u32 = u32::MAX;
fn big(ty: u8) -> bool { ty == BIG_I || ty == BIG_U }
fn size(ty: u8) -> usize { TYPES.get(ty as usize).map_or(1, |t| t.1 as usize) }
fn f16_of(h: u16) -> f64 { let (s, e, m) = (if h >> 15 == 1 { -1. } else { 1. }, (h >> 10 & 31) as i32, (h & 1023) as f64); s * match e { 0 => m * 2f64.powi(-24), 31 => if m == 0. { f64::INFINITY } else { f64::NAN }, _ => (1024. + m) * 2f64.powi(e - 25) } }
pub fn to_f16(v: f64) -> u16 { let s = (v.is_sign_negative() as u16) << 15; let a = v.abs(); if v.is_nan() { return 0x7E00; } if a >= 65520. { return s | 0x7C00; } if a < 2f64.powi(-14) { return s | (a * 2f64.powi(24)).round_ties_even() as u16; } let e = ((a.to_bits() >> 52) as i32) - 1023; let m = (a * 2f64.powi(10 - e)).round_ties_even() as u32; s | (((e + 14) as u32) * 1024 + m) as u16 }
fn load(b: &[u8], ty: u8) -> f64 { let g = |n: usize| { let mut x = [0u8; 8]; x[..n].copy_from_slice(&b[..n]); x }; match ty { 0 => b[0] as i8 as f64, 1 | 2 => b[0] as f64, 3 => i16::from_le_bytes([b[0], b[1]]) as f64, 4 => u16::from_le_bytes([b[0], b[1]]) as f64, 5 => u64::from_le_bytes(g(4)) as u32 as i32 as f64, 6 => u64::from_le_bytes(g(4)) as f64, 7 => f32::from_bits(u64::from_le_bytes(g(4)) as u32) as f64, 11 => f16_of(u16::from_le_bytes([b[0], b[1]])), _ => f64::from_le_bytes(g(8)) } }
fn store(b: &mut [u8], ty: u8, v: f64) { let i = num::i32_of(v); match ty { 0 | 1 => b[0] = i as u8, 2 => b[0] = v.clamp(0., 255.).round_ties_even() as u8, 3 | 4 => b[..2].copy_from_slice(&(i as u16).to_le_bytes()), 5 | 6 => b[..4].copy_from_slice(&i.to_le_bytes()), 7 => b[..4].copy_from_slice(&(v as f32).to_le_bytes()), 11 => b[..2].copy_from_slice(&to_f16(v).to_le_bytes()), _ => b[..8].copy_from_slice(&v.to_le_bytes()) } }
/// Un valor de JavaScript en sus bytes, listo para copiar en una lista de ese tipo.
fn cook(vm: &mut Vm, ty: u8, v: V) -> R<[u8; 8]> { let mut r = [0; 8]; if big(ty) { let mut b = vm.to_big(v)?.wrap(64, false).ser(); if !b.is_empty() { b.remove(0); } for (x, y) in r.iter_mut().zip(b) { *x = y; } } else { let n = vm.to_num(v)?; store(&mut r, ty, n); } Ok(r) }
fn raw_val(vm: &mut Vm, ty: u8, b: &[u8]) -> V { if big(ty) { let b = super::big::B::de(&[&[0], &b[..8]].concat()).wrap(64, ty == BIG_I); vm.new_big(&b) } else { V::Num(load(b, ty)) } }

/// Una vista tal como está ahora: su bloque, tipo, dónde empieza y cuántos elementos tiene.
#[derive(Clone, Copy)] struct Seen { buf: O, ty: u8, off: usize, n: usize }
/// `None` si no es una vista, o si su bloque se ha entregado o ha encogido por debajo de ella.
fn seen(vm: &Vm, o: O) -> Option<Seen> { let Kind::Typed { buf, ty, off, len } = *vm.h.k(o) else { return None }; let Kind::Buf(b) = vm.h.k(buf) else { return None }; let (n, off, sz) = (b.len(), off as usize, size(ty)); if b.gone || off > n { return None; } let n = if len == AUTO { (n - off) / sz } else { if off + len as usize * sz > n { return None; } len as usize }; Some(Seen { buf, ty, off, n }) }
/// Cuántos elementos tiene ahora una lista con tipo.
pub fn count(vm: &Vm, o: O) -> usize { seen(vm, o).map_or(0, |s| s.n) }
fn typed(vm: &mut Vm, this: V) -> R<(O, Seen)> { if let V::Obj(o) = this && let Kind::Typed { ty: 0..VIEW, .. } = *vm.h.k(o) { return match seen(vm, o) { Some(s) => Ok((o, s)), None => vm.te("Cannot perform the operation on a detached or out-of-bounds ArrayBuffer") }; } vm.te("this is not a typed array") }
/// ¿Puede cambiar sola de tamaño? Entonces no se deja cerrar.
pub fn stretchy(vm: &Vm, o: O) -> bool { let Kind::Typed { buf, ty: 0..VIEW, len, .. } = *vm.h.k(o) else { return false }; len == AUTO || matches!(vm.h.k(buf), Kind::Buf(b) if b.max.is_some() && !b.shared) }
/// Lo que mira `values()` antes de empezar.
pub fn check(vm: &mut Vm, this: V) -> R<()> { typed(vm, this).map(|_| ()) }
fn kind(vm: &Vm, v: V) -> Option<u8> { if let V::Obj(o) = v && let Kind::Typed { ty: ty @ 0..VIEW, .. } = *vm.h.k(o) { Some(ty) } else { None } }
/// Los bytes de los elementos `s..e`.
fn span(vm: &mut Vm, x: Seen, s: usize, e: usize) -> Option<&mut [u8]> { let sz = size(x.ty); let e = e.min(x.n).max(s); if let Kind::Buf(b) = &mut vm.h.m(x.buf).k { b.get_mut(x.off + s * sz..x.off + e * sz) } else { None } }
/// Bytes de un ArrayBuffer o de una vista suya.
pub fn as_bytes(vm: &Vm, v: V) -> Option<Vec<u8>> { raw(vm, v).map(|b| b.to_vec()) }
fn whole(vm: &Vm, v: V) -> Option<(O, std::ops::Range<usize>)> { let V::Obj(o) = v else { return None }; if let Kind::Buf(b) = vm.h.k(o) { return Some((o, 0..b.len())); } let s = seen(vm, o)?; Some((s.buf, s.off..s.off + s.n * size(s.ty))) }
pub fn raw_mut(vm: &mut Vm, v: V) -> Option<&mut [u8]> { let (o, r) = whole(vm, v)?; if let Kind::Buf(b) = &mut vm.h.m(o).k { b.get_mut(r) } else { None } }
pub fn raw(vm: &Vm, v: V) -> Option<&[u8]> { let (o, r) = whole(vm, v)?; if let Kind::Buf(b) = vm.h.k(o) { b.get(r) } else { None } }
fn make(vm: &mut Vm, ty: u8, n: usize, p: O) -> R<O> { let Some(b) = n.checked_mul(size(ty)).filter(|b| *b < AUTO as usize) else { return vm.rg("Invalid typed array length") }; vm.room_buf(b)?; let bp = vm.p.buf; let buf = vm.h.alloc(block(vec![0; b]), Some(bp)); Ok(vm.h.alloc(Kind::Typed { buf, ty, off: 0, len: n as u32 }, Some(p))) }
/// Una lista nueva de ese tipo con esos bytes.
fn with(vm: &mut Vm, ty: u8, p: O, b: Vec<u8>) -> R<O> { let n = b.len() / size(ty); vm.room_buf(b.len())?; let bp = vm.p.buf; let buf = vm.h.alloc(block(b), Some(bp)); Ok(vm.h.alloc(Kind::Typed { buf, ty, off: 0, len: n as u32 }, Some(p))) }
pub fn bytes(vm: &mut Vm, b: &[u8]) -> V { bytes_of(vm, 1, b) }
/// Lo mismo en una lista de otro tipo.
pub fn bytes_of(vm: &mut Vm, ty: u8, b: &[u8]) -> V { let p = vm.p.typed[ty as usize]; with(vm, ty, p, b[..b.len() / size(ty) * size(ty)].to_vec()).map_or(V::Undef, V::Obj) }
/// Copia de un bloque o de una vista, para `structuredClone`.
pub fn twin(vm: &mut Vm, o: O) -> Option<R> { let b = as_bytes(vm, V::Obj(o))?; Some(if let Kind::Typed { ty, .. } = *vm.h.k(o) { let p = vm.p.typed.get(ty as usize).copied().unwrap_or(vm.p.view); with(vm, ty, p, b).map(V::Obj) } else { let Kind::Buf(x) = vm.h.k(o) else { return None }; let (max, shared, p) = (x.max, x.shared, vm.p.buf); Ok(V::Obj(vm.h.alloc(Kind::Buf(Box::new(Block { b, max, shared, gone: false })), Some(p)))) }) }
/// Entrega los bytes de un bloque: quien los tenía se queda sin nada.
pub fn take(vm: &mut Vm, o: O) -> Option<Vec<u8>> { let big = vm.h.o(o).fl & BIG != 0; let Kind::Buf(x) = &mut vm.h.m(o).k else { return None }; if x.shared || x.gone { return None; } let b = std::mem::take(&mut x.b); x.gone = true; x.max = x.max.map(|_| 0); if big { vm.h.m(o).fl &= !BIG; vm.h.big = vm.h.big.saturating_sub(b.capacity()); } Some(b) }

/// ¿Es un número escrito como nombre de propiedad (`"1.5"`, `"-0"`)? Las listas con tipo no dejan ponerle esos nombres a otra cosa.
pub fn numeric_key(vm: &Vm, k: K) -> bool { if k.idx().is_some() { return true; } let Some(Sr::L(s)) = vm.h.name_of(k) else { return false }; if !matches!(s.first(), Some(b'0'..=b'9' | b'-' | b'I' | b'N')) { return false; } s == b"-0" || num::to_str(num::parse(Sr::L(s)), 10).as_bytes() == s }
impl Vm {
    pub fn typed_get(&mut self, o: O, i: usize) -> Option<V> { let s = seen(self, o)?; if i >= s.n || s.ty >= VIEW { return None; } let Kind::Buf(b) = self.h.k(s.buf) else { return None }; let sz = size(s.ty); let at = s.off + i * sz; if !big(s.ty) { return Some(V::Num(load(&b[at..at + sz], s.ty))); } let b: [u8; 8] = b[at..at + 8].try_into().ok()?; Some(raw_val(self, s.ty, &b)) }
    pub fn typed_set(&mut self, o: O, i: usize, v: V) -> R<()> { let Some(ty) = kind(self, V::Obj(o)) else { return Ok(()) }; let x = cook(self, ty, v)?; if let Some(s) = seen(self, o) && i < s.n && let Some(b) = span(self, s, i, i + 1) { let n = b.len(); b.copy_from_slice(&x[..n]); } Ok(()) }
}

// ---------- crear ----------
/// El constructor que toca según `constructor` y `Symbol.species`; `None`, el de siempre.
fn other(vm: &mut Vm, o: O, proto: O, ctor: V, holder: V) -> R<Option<V>> {
    let same = |vm: &Vm, o: O, k: K, v: V| vm.h.own(o, k).is_some_and(|(i, _)| vm.h.o(o).slots.at(i) == v); let (V::Obj(c), V::Obj(h)) = (ctor, holder) else { return Ok(None) }; let spec = vm.p.specs.iter().find(|x| x.0 == h).map_or(V::Undef, |x| x.1);
    if vm.h.proto(o) == Some(proto) && vm.h.o(o).slots.is_empty() && same(vm, proto, k::constructor, ctor) && same(vm, h, k::s_species, spec) && (c == h || vm.h.proto(c) == Some(h) && vm.h.own(c, k::s_species).is_none()) { return Ok(None); }
    let c = vm.geto(o, k::constructor)?; if c == V::Undef { return Ok(None); } if c.obj().is_none() { return vm.te("object.constructor is not an object"); } let s = vm.get(c, k::s_species)?; if s.nullish() || s == ctor { return Ok(None); } if !vm.is_ctor(s) { return vm.te("object.constructor[Symbol.species] is not a constructor"); } Ok(Some(s))
}
/// Hace una lista con `c` y comprueba que lo que devuelve lo sea.
fn built(vm: &mut Vm, c: V, l: &[V], n: Option<usize>) -> R<O> { let r = vm.construct(c, l, c)?; vm.root(r); let (o, s) = typed(vm, r)?; if n.is_some_and(|n| s.n < n) { return vm.te("Derived TypedArray constructor created an array which was too small"); } Ok(o) }
fn like(vm: &mut Vm, o: O, ty: u8, n: usize) -> R<O> { let (p, c, h) = (vm.p.typed[ty as usize], vm.p.typed_c[ty as usize], vm.p.typed_base); let Some(c) = other(vm, o, p, c, h)? else { let r = make(vm, ty, n, p)?; vm.root(V::Obj(r)); return Ok(r) }; let r = built(vm, c, &[V::from(n)], Some(n))?; same_sort(vm, r, ty)?; Ok(r) }
fn same_sort(vm: &mut Vm, r: O, ty: u8) -> R<()> { if kind(vm, V::Obj(r)).is_none_or(|t| big(t) != big(ty)) { return vm.te("Content type of source and derived typed arrays differ"); } Ok(()) }
fn typed_new(vm: &mut Vm, a: A, ty: u8) -> R {
    if vm.nt == V::Undef { return vm.te("Constructor requires 'new'"); } let d = vm.p.typed[ty as usize]; let sz = size(ty); let src = vm.a(a, 0); let V::Obj(b) = src else { let n = vm.to_index(src)?; let p = vm.new_proto(d)?; return make(vm, ty, n, p).map(V::Obj) }; let p = vm.new_proto(d)?;
    if let Kind::Buf(_) = vm.h.k(b) {
        let off = vm.a(a, 1); let off = vm.to_index(off)?; if off % sz != 0 { return vm.rg("start offset is not a multiple of the element size"); } let l = vm.a(a, 2); let len = if l == V::Undef { None } else { Some(vm.to_index(l)?) }; let Kind::Buf(x) = vm.h.k(b) else { unreachable!() }; let (n, gone, grows) = (x.len(), x.gone, x.max.is_some()); if gone { return vm.te("Cannot perform Construct on a detached ArrayBuffer"); }
        let len = match len { None if grows => { if off > n { return vm.rg("Start offset is outside the bounds of the buffer"); } AUTO } None => { if n % sz != 0 { return vm.rg("byte length of typed array should be a multiple of its element size"); } if off > n { return vm.rg("Start offset is outside the bounds of the buffer"); } ((n - off) / sz) as u32 } Some(l) => { if l.saturating_mul(sz).saturating_add(off) > n { return vm.rg("Invalid typed array length"); } l as u32 } }; return Ok(V::Obj(vm.h.alloc(Kind::Typed { buf: b, ty, off: off as u32, len }, Some(p))));
    }
    if let Some(t) = kind(vm, src) {
        let (_, s) = typed(vm, src)?; if t == ty { let b = as_bytes(vm, src).unwrap_or_default(); return with(vm, ty, p, b).map(V::Obj); } let o = make(vm, ty, s.n, p)?; if big(t) != big(ty) { return vm.te("Cannot mix BigInt and other types, use explicit conversions"); } convert(vm, s, 0, s.n, o, 0); return Ok(V::Obj(o));
    }
    let it = vm.get(src, k::s_iterator)?; let l = if !it.nullish() { if !vm.callable(it) { return vm.te("object is not iterable"); } listed(vm, src, it)? } else { let n = vm.geto(b, k::length)?; let n = vm.to_len(n)?; let o = make(vm, ty, n, p)?; for i in 0..n { let v = at(vm, b, i)?; vm.typed_set(o, i, v)?; } return Ok(V::Obj(o)) };
    let o = make(vm, ty, l.len(), p)?; for (i, v) in l.into_iter().enumerate() { vm.typed_set(o, i, v)?; } Ok(V::Obj(o))
}
/// Todo lo que da algo que se recorre con `f`.
fn listed(vm: &mut Vm, v: V, f: V) -> R<Vec<V>> { if let V::Obj(o) = v && vm.plain_iter(o) { return vm.collect(v); } let it = vm.iter_by(v, f)?; vm.root(it); let mut r = vec![]; while let Some(x) = vm.step(it)? { vm.root(x); r.push(x); } Ok(r) }
/// Copia elementos de un tipo a otro, sin pasar por JavaScript.
fn convert(vm: &mut Vm, s: Seen, a: usize, e: usize, to: O, at: usize) { let Some(b) = span(vm, s, a, e).map(|b| b.to_vec()) else { return }; let Some(t) = seen(vm, to) else { return }; let (x, y) = (size(s.ty), size(t.ty)); let n = b.len() / x; if let Some(d) = span(vm, t, at, at + n) { for (b, d) in b.chunks_exact(x).zip(d.chunks_exact_mut(y)) { if big(s.ty) || s.ty == t.ty { d.copy_from_slice(&b[..y]); } else { store(d, t.ty, load(b, s.ty)); } } } }
/// `TypedArray.from` y `of`.
fn from(vm: &mut Vm, this: V, a: A) -> R {
    let (src, f, t) = (vm.a(a, 0), vm.a(a, 1), vm.a(a, 2)); if !vm.is_ctor(this) { return vm.te("this is not a constructor"); } if f != V::Undef { arg_fn(vm, a, 1)?; } let it = vm.get(src, k::s_iterator)?; let (l, n, o) = if !it.nullish() { if !vm.callable(it) { return vm.te("object is not iterable"); } let l = listed(vm, src, it)?; let n = l.len(); (Some(l), n, O(0)) } else { let o = vm.to_obj(src)?; let n = vm.geto(o, k::length)?; (None, vm.to_len(n)?, o) };
    let r = built(vm, this, &[V::from(n)], Some(n))?; for i in 0..n { let v = match &l { Some(l) => l[i], None => at(vm, o, i)? }; let v = if f == V::Undef { v } else { vm.call(f, t, &[v, V::from(i)])? }; vm.set(r, K::of(i), v)?; } Ok(V::Obj(r))
}
const TYPED: Ns = &[("from", 1, from), ("of", 0, |vm, this, a| { let l = vm.args(a); if !vm.is_ctor(this) { return vm.te("this is not a constructor"); } let r = built(vm, this, &[V::from(l.len())], Some(l.len()))?; for (i, v) in l.into_iter().enumerate() { vm.set(r, K::of(i), v)?; } Ok(V::Obj(r)) })];

// ---------- métodos ----------
type Step<'a> = &'a mut dyn FnMut(&mut Vm, V, usize, V) -> R<Option<V>>;
fn walk(vm: &mut Vm, this: V, a: A, f: Step) -> R<Option<V>> { let (o, s) = typed(vm, this)?; let cb = arg_fn(vm, a, 0)?; walk_n(vm, o, s.n, cb, vm.a(a, 1), false, true, f) }
fn find(vm: &mut Vm, this: V, a: A, back: bool, ix: bool) -> R { let (o, s) = typed(vm, this)?; find_n(vm, o, s.n, a, back, ix) }
/// Tipo, sin que importe si aún se puede usar: lo que miran `length` y compañía.
fn bare(vm: &mut Vm, this: V) -> R<(O, u8)> { if let (V::Obj(o), Some(t)) = (this, kind(vm, this)) { Ok((o, t)) } else { vm.te("this is not a typed array") } }
pub const TYPED_P: Ns = &[
    ("get length", 0, |vm, this, _| { let o = bare(vm, this)?.0; Ok(V::from(count(vm, o))) }), ("get byteLength", 0, |vm, this, _| { let (o, t) = bare(vm, this)?; Ok(V::from(count(vm, o) * size(t))) }), ("get byteOffset", 0, |vm, this, _| { let o = bare(vm, this)?.0; Ok(V::from(seen(vm, o).map_or(0, |s| s.off))) }), ("get buffer", 0, |vm, this, _| { let o = bare(vm, this)?.0; if let Kind::Typed { buf, .. } = *vm.h.k(o) { Ok(V::Obj(buf)) } else { Ok(V::Undef) } }),
    ("get @toStringTag", 0, |vm, this, _| Ok(match kind(vm, this) { Some(t) => vm.new_str(TYPES[t as usize].0), _ => V::Undef })), ("at", 1, |vm, this, a| { let (o, s) = typed(vm, this)?; let n = s.n as f64; let i = vm.a(a, 0); let i = vm.to_int(i)?; let i = if i < 0. { i + n } else { i }; if i < 0. || i >= n { return Ok(V::Undef); } at(vm, o, i as usize) }),
    ("copyWithin", 2, |vm, this, a| { let (o, x) = typed(vm, this)?; let n = x.n; let (t, s, e) = (vm.a(a, 0), vm.a(a, 1), vm.a(a, 2)); let (t, s, e) = (vm.rel(t, n, 0)?, vm.rel(s, n, 0)?, vm.rel(e, n, n)?); let c = e.saturating_sub(s).min(n - t); if c > 0 { let (_, x) = typed(vm, this)?; let (sz, n) = (size(x.ty), x.n.min(n)); let c = c.min(n.saturating_sub(s)).min(n.saturating_sub(t)); if let Some(b) = span(vm, x, 0, n) && c > 0 { b.copy_within(s * sz..(s + c) * sz, t * sz); } } Ok(V::Obj(o)) }),
    ("fill", 1, |vm, this, a| { let (_, x) = typed(vm, this)?; let n = x.n; let v = vm.a(a, 0); let one = cook(vm, x.ty, v)?; let (s, e) = (vm.a(a, 1), vm.a(a, 2)); let (s, e) = (vm.rel(s, n, 0)?, vm.rel(e, n, n)?); let (_, x) = typed(vm, this)?; if s < e.min(x.n) && let Some(b) = span(vm, x, s, e) { for c in b.chunks_exact_mut(size(x.ty)) { let n = c.len(); c.copy_from_slice(&one[..n]); } } Ok(this) }),
    ("every", 1, |vm, this, a| Ok(walk(vm, this, a, &mut |vm, _, _, r| Ok((!vm.truthy(r)).then_some(V::Bool(false))))?.unwrap_or(V::Bool(true)))), ("some", 1, |vm, this, a| Ok(walk(vm, this, a, &mut |vm, _, _, r| Ok(vm.truthy(r).then_some(V::Bool(true))))?.unwrap_or(V::Bool(false)))), ("forEach", 1, |vm, this, a| { walk(vm, this, a, &mut |_, _, _, _| Ok(None))?; Ok(V::Undef) }),
    ("find", 1, |vm, this, a| find(vm, this, a, false, false)), ("findIndex", 1, |vm, this, a| find(vm, this, a, false, true)), ("findLast", 1, |vm, this, a| find(vm, this, a, true, false)), ("findLastIndex", 1, |vm, this, a| find(vm, this, a, true, true)),
    ("filter", 1, |vm, this, a| { let (o, s) = typed(vm, this)?; let mut l = vec![]; walk(vm, this, a, &mut |vm, v, _, x| { if vm.truthy(x) { vm.root(v); let m = vm.h.temps.len(); vm.h.temps.swap(m - 1, m - 2); l.push(v); } Ok(None) })?; let r = like(vm, o, s.ty, l.len())?; for (i, v) in l.into_iter().enumerate() { vm.set(r, K::of(i), v)?; } Ok(V::Obj(r)) }),
    ("map", 1, |vm, this, a| { let (o, s) = typed(vm, this)?; let cb = arg_fn(vm, a, 0)?; let r = like(vm, o, s.ty, s.n)?; walk_n(vm, o, s.n, cb, vm.a(a, 1), false, true, &mut |vm, _, i, v| { vm.set(r, K::of(i), v)?; Ok(None) })?; Ok(V::Obj(r)) }),
    ("includes", 1, |vm, this, a| { let (o, s) = typed(vm, this)?; Ok(V::Bool(index_in(vm, o, s.n, a, true)?.is_some())) }), ("indexOf", 1, |vm, this, a| { let (o, s) = typed(vm, this)?; Ok(index_in(vm, o, s.n, a, false)?.map_or(V::Num(-1.), V::from)) }), ("lastIndexOf", 1, |vm, this, a| { let (o, s) = typed(vm, this)?; last_index(vm, o, s.n, a) }),
    ("join", 1, |vm, this, a| { let (o, x) = typed(vm, this)?; let s = vm.a(a, 0); let s = if s == V::Undef { vm.h.str(",") } else { vm.to_str(s)? }; join_n(vm, o, x.n, s, false) }), ("toLocaleString", 0, |vm, this, _| { let (o, x) = typed(vm, this)?; let s = vm.h.str(","); join_n(vm, o, x.n, s, true) }), ("reduce", 1, |vm, this, a| { let (o, s) = typed(vm, this)?; reduce_n(vm, o, s.n, a, false) }), ("reduceRight", 1, |vm, this, a| { let (o, s) = typed(vm, this)?; reduce_n(vm, o, s.n, a, true) }),
    ("reverse", 0, |vm, this, _| { let (_, s) = typed(vm, this)?; let sz = size(s.ty); if let Some(b) = span(vm, s, 0, s.n) { b.reverse(); for c in b.chunks_exact_mut(sz) { c.reverse(); } } Ok(this) }), ("toReversed", 0, |vm, this, _| { let (_, s) = typed(vm, this)?; let sz = size(s.ty); let mut b = as_bytes(vm, this).unwrap_or_default(); b.reverse(); for c in b.chunks_exact_mut(sz) { c.reverse(); } let p = vm.p.typed[s.ty as usize]; with(vm, s.ty, p, b).map(V::Obj) }),
    ("set", 1, |vm, this, a| {
        let (o, _) = bare(vm, this)?; let (src, off) = (vm.a(a, 0), vm.a(a, 1)); let off = vm.to_int(off)?; if off < 0. { return vm.rg("offset is out of bounds"); } let (_, me) = typed(vm, this)?;
        if let Some(t) = kind(vm, src) { let (_, s) = typed(vm, src)?; if big(t) != big(me.ty) { return vm.te("Cannot mix BigInt and other types, use explicit conversions"); } if s.n as f64 + off > me.n as f64 { return vm.rg("offset is out of bounds"); } let off = off as usize; if t == me.ty && s.buf == me.buf { let sz = size(t); if let Kind::Buf(b) = &mut vm.h.m(me.buf).k { b.copy_within(s.off..s.off + s.n * sz, me.off + off * sz); } } else { convert(vm, s, 0, s.n, o, off); } return Ok(V::Undef); }
        let s = vm.to_obj(src)?; let n = vm.geto(s, k::length)?; let n = vm.to_len(n)?; if n as f64 + off > me.n as f64 { return vm.rg("offset is out of bounds"); } for i in 0..n { let v = at(vm, s, i)?; vm.typed_set(o, off as usize + i, v)?; } Ok(V::Undef)
    }),
    ("slice", 2, |vm, this, a| {
        let (o, x) = typed(vm, this)?; let (s, e) = (vm.a(a, 0), vm.a(a, 1)); let (s, e) = (vm.rel(s, x.n, 0)?, vm.rel(e, x.n, x.n)?); let c = e.saturating_sub(s); let r = like(vm, o, x.ty, c)?; if c == 0 { return Ok(V::Obj(r)); } let (_, x) = typed(vm, this)?; let e = e.min(x.n); if s >= e { return Ok(V::Obj(r)); } let Some(t) = seen(vm, r) else { return Ok(V::Obj(r)) };
        if t.ty != x.ty { for i in s..e { let v = at(vm, o, i)?; vm.set(r, K::of(i - s), v)?; } return Ok(V::Obj(r)); } let sz = size(x.ty); if t.buf != x.buf { convert(vm, x, s, e, r, 0); } else if let Kind::Buf(b) = &mut vm.h.m(x.buf).k { let (f, to) = (x.off + s * sz, t.off); for i in 0..((e - s) * sz).min(t.n * sz) { b[to + i] = b[f + i]; } } Ok(V::Obj(r))
    }),
    ("sort", 1, |vm, this, a| { let f = comparer(vm, a)?; let (o, s) = typed(vm, this)?; if f == V::Undef { if let Some(b) = span(vm, s, 0, s.n) { order(b, s.ty); } return Ok(this); } let l = every(vm, o, s.n)?; let l = sorted(vm, l, f)?; for (i, v) in l.into_iter().enumerate() { vm.typed_set(o, i, v)?; } Ok(this) }),
    ("toSorted", 1, |vm, this, a| { let f = comparer(vm, a)?; let (o, s) = typed(vm, this)?; let p = vm.p.typed[s.ty as usize]; if f == V::Undef { let mut b = as_bytes(vm, this).unwrap_or_default(); order(&mut b, s.ty); return with(vm, s.ty, p, b).map(V::Obj); } let r = make(vm, s.ty, s.n, p)?; let l = every(vm, o, s.n)?; let l = sorted(vm, l, f)?; for (i, v) in l.into_iter().enumerate() { vm.typed_set(r, i, v)?; } Ok(V::Obj(r)) }),
    ("subarray", 2, |vm, this, a| {
        let (o, ty) = bare(vm, this)?; let n = count(vm, o); let Kind::Typed { buf, off, len, .. } = *vm.h.k(o) else { return Ok(V::Undef) }; let (s, e) = (vm.a(a, 0), vm.a(a, 1)); let s = vm.rel(s, n, 0)?; let auto = len == AUTO && e == V::Undef; let c = if auto { 0 } else { vm.rel(e, n, n)?.saturating_sub(s) }; let at = off as usize + s * size(ty); let (p, c0, h) = (vm.p.typed[ty as usize], vm.p.typed_c[ty as usize], vm.p.typed_base); let other = other(vm, o, p, c0, h)?;
        if other.is_none() && let Some(x) = seen(vm, o) && s + c <= x.n { return Ok(V::Obj(vm.h.alloc(Kind::Typed { buf, ty, off: at as u32, len: if auto { AUTO } else { c as u32 } }, Some(p)))); } let l = [V::Obj(buf), V::from(at), V::from(c)]; let r = built(vm, other.unwrap_or(c0), &l[..if auto { 2 } else { 3 }], None)?; same_sort(vm, r, ty)?; Ok(V::Obj(r))
    }),
    ("with", 2, |vm, this, a| { let (_, s) = typed(vm, this)?; let (i, v) = (vm.a(a, 0), vm.a(a, 1)); let i = vm.to_int(i)?; let i = if i < 0. { i + s.n as f64 } else { i }; let x = cook(vm, s.ty, v)?; let V::Obj(o) = this else { return Ok(V::Undef) }; if !(i >= 0. && i < count(vm, o) as f64) { return vm.rg("Invalid typed array index"); } let sz = size(s.ty); let mut b = as_bytes(vm, this).unwrap_or_default(); b.resize(s.n * sz, 0); let at = i as usize * sz; if at < b.len() { b[at..at + sz].copy_from_slice(&x[..sz]); } let p = vm.p.typed[s.ty as usize]; with(vm, s.ty, p, b).map(V::Obj) }),
];
fn every(vm: &mut Vm, o: O, n: usize) -> R<Vec<V>> { (0..n).map(|i| { let v = at(vm, o, i)?; vm.root(v); Ok(v) }).collect() }
/// De menor a mayor, con -0 antes que 0 y lo que no es un número al final.
fn order(b: &mut [u8], ty: u8) { let sz = size(ty); macro_rules! go { ($t:ty, $c:expr) => {{ let mut l: Vec<$t> = b.chunks_exact(sz).map(|c| <$t>::from_le_bytes(c.try_into().unwrap())).collect(); l.sort_by($c); for (c, v) in b.chunks_exact_mut(sz).zip(l) { c.copy_from_slice(&v.to_le_bytes()); } }}; }
    fn f(a: f64, b: f64) -> std::cmp::Ordering { a.is_nan().cmp(&b.is_nan()).then_with(|| if a.is_nan() { std::cmp::Ordering::Equal } else { a.total_cmp(&b) }) } match ty { 0 => go!(i8, |a, b| a.cmp(b)), 1 | 2 => b.sort_unstable(), 3 => go!(i16, |a, b| a.cmp(b)), 4 => go!(u16, |a, b| a.cmp(b)), 5 => go!(i32, |a, b| a.cmp(b)), 6 => go!(u32, |a, b| a.cmp(b)), 7 => go!(f32, |a, b| f(*a as f64, *b as f64)), 9 => go!(i64, |a, b| a.cmp(b)), 10 => go!(u64, |a, b| a.cmp(b)), 11 => go!(u16, |a, b| f(f16_of(*a), f16_of(*b))), _ => go!(f64, |a, b| f(*a, *b)) } }

// ---------- ArrayBuffer ----------
fn buffer(vm: &mut Vm, this: V, shared: bool) -> R<O> { if let V::Obj(o) = this && let Kind::Buf(b) = vm.h.k(o) && b.shared == shared { return Ok(o); } vm.te(if shared { "not a SharedArrayBuffer" } else { "not an ArrayBuffer" }) }
fn blk(vm: &Vm, o: O) -> &Block { if let Kind::Buf(b) = vm.h.k(o) { b } else { unreachable!() } }
fn buffer_new(vm: &mut Vm, a: A, shared: bool) -> R {
    if vm.nt == V::Undef { return vm.te("Constructor requires 'new'"); } let n = vm.a(a, 0); let n = vm.to_index(n)?; let max = if let V::Obj(o) = vm.a(a, 1) { let k = vm.h.atom("maxByteLength"); let m = vm.geto(o, k)?; if m == V::Undef { None } else { Some(vm.to_index(m)?) } } else { None }; let d = if shared { vm.p.shared } else { vm.p.buf }; let p = vm.new_proto(d)?;
    if max.is_some_and(|m| n > m) { return vm.rg("Invalid array buffer max length"); } let top = max.unwrap_or(n); if top >= AUTO as usize { return vm.rg("Array buffer allocation failed"); } vm.room_buf(top)?; Ok(V::Obj(vm.h.alloc(Kind::Buf(Box::new(Block { b: vec![0; n], max, shared, gone: false })), Some(p))))
}
fn cut(vm: &mut Vm, this: V, a: A, shared: bool) -> R {
    let o = buffer(vm, this, shared)?; if blk(vm, o).gone { return vm.te("Cannot perform ArrayBuffer.prototype.slice on a detached ArrayBuffer"); } let n = blk(vm, o).len(); let (s, e) = (vm.a(a, 0), vm.a(a, 1)); let (s, e) = (vm.rel(s, n, 0)?, vm.rel(e, n, n)?); let c = e.saturating_sub(s); let (p, ctor) = if shared { (vm.p.shared, vm.p.buf_c[1]) } else { (vm.p.buf, vm.p.buf_c[0]) };
    let Some(k) = other(vm, o, p, ctor, ctor)? else { vm.room_buf(c)?; let b = blk(vm, o).get(s..s + c).map_or(vec![], |b| b.to_vec()); return Ok(V::Obj(vm.h.alloc(Kind::Buf(Box::new(Block { b, max: None, shared, gone: false })), Some(p)))) };
    let r = vm.construct(k, &[V::from(c)], k)?; vm.root(r); let r = buffer(vm, r, shared)?; if blk(vm, r).gone || r == o || blk(vm, r).len() < c || blk(vm, o).gone { return vm.te("Species constructor returned an unusable buffer"); } let b = { let x = blk(vm, o); let e = (s + c).min(x.len()); x.get(s..e).map_or(vec![], |b| b.to_vec()) }; if let Kind::Buf(x) = &mut vm.h.m(r).k { x[..b.len()].copy_from_slice(&b); } Ok(V::Obj(r))
}
fn transfer(vm: &mut Vm, this: V, a: A, keep: bool) -> R { let o = buffer(vm, this, false)?; let n = vm.a(a, 0); let n = if n == V::Undef { blk(vm, o).len() } else { vm.to_index(n)? }; if blk(vm, o).gone { return vm.te("Cannot perform ArrayBuffer.prototype.transfer on a detached ArrayBuffer"); } let max = blk(vm, o).max.filter(|_| keep); if max.is_some_and(|m| n > m) { return vm.rg("Invalid array buffer length"); } let was = blk(vm, o).len(); vm.room_buf(n.saturating_sub(was))?; let mut b = take(vm, o).unwrap_or_default(); b.resize(n, 0); let p = vm.p.buf; Ok(V::Obj(vm.h.alloc(Kind::Buf(Box::new(Block { b, max, shared: false, gone: false })), Some(p)))) }
fn resize(vm: &mut Vm, this: V, a: A, shared: bool) -> R { let o = buffer(vm, this, shared)?; if blk(vm, o).max.is_none() { return vm.te("Method called on incompatible receiver: the buffer is not resizable"); } let n = vm.a(a, 0); let n = vm.to_index(n)?; if blk(vm, o).gone { return vm.te("Cannot perform ArrayBuffer.prototype.resize on a detached ArrayBuffer"); } let x = blk(vm, o); let was = x.len(); if x.max.is_some_and(|m| n > m) || shared && n < was { return vm.rg("Invalid length parameter"); } vm.room_buf(n.saturating_sub(was))?; if let Kind::Buf(x) = &mut vm.h.m(o).k { x.resize(n, 0); } vm.h.bytes += n.saturating_sub(was).min(8 << 20); Ok(V::Undef) }
const BUF_P: Ns = &[
    ("get byteLength", 0, |vm, this, _| { let o = buffer(vm, this, false)?; Ok(V::from(blk(vm, o).len())) }), ("get maxByteLength", 0, |vm, this, _| { let o = buffer(vm, this, false)?; let b = blk(vm, o); Ok(V::from(b.max.unwrap_or(b.len()))) }), ("get resizable", 0, |vm, this, _| { let o = buffer(vm, this, false)?; Ok(V::Bool(blk(vm, o).max.is_some())) }), ("get detached", 0, |vm, this, _| { let o = buffer(vm, this, false)?; Ok(V::Bool(blk(vm, o).gone)) }),
    ("slice", 2, |vm, this, a| cut(vm, this, a, false)), ("resize", 1, |vm, this, a| resize(vm, this, a, false)), ("transfer", 0, |vm, this, a| transfer(vm, this, a, true)), ("transferToFixedLength", 0, |vm, this, a| transfer(vm, this, a, false)),
];
const SHARED_P: Ns = &[("get byteLength", 0, |vm, this, _| { let o = buffer(vm, this, true)?; Ok(V::from(blk(vm, o).len())) }), ("get maxByteLength", 0, |vm, this, _| { let o = buffer(vm, this, true)?; let b = blk(vm, o); Ok(V::from(b.max.unwrap_or(b.len()))) }), ("get growable", 0, |vm, this, _| { let o = buffer(vm, this, true)?; Ok(V::Bool(blk(vm, o).max.is_some())) }), ("slice", 2, |vm, this, a| cut(vm, this, a, true)), ("grow", 1, |vm, this, a| resize(vm, this, a, true))];

// ---------- DataView ----------
fn view_new(vm: &mut Vm, _: V, a: A) -> R {
    if vm.nt == V::Undef { return vm.te("Constructor DataView requires 'new'"); } let V::Obj(b) = vm.a(a, 0) else { return vm.te("First argument to DataView constructor must be an ArrayBuffer") }; let Kind::Buf(_) = vm.h.k(b) else { return vm.te("First argument to DataView constructor must be an ArrayBuffer") }; let off = vm.a(a, 1); let off = vm.to_index(off)?;
    let fits = |vm: &mut Vm, l: Option<usize>| -> R<u32> { let x = blk(vm, b); let (n, gone, grows) = (x.len(), x.gone, x.max.is_some()); if gone { return vm.te("Cannot perform DataView constructor on a detached ArrayBuffer"); } if off > n { return vm.rg(format!("Start offset {off} is outside the bounds of the buffer")); } match l { Some(l) if off.saturating_add(l) > n => vm.rg(format!("Invalid DataView length {l}")), Some(l) => Ok(l as u32), None if grows => Ok(AUTO), None => Ok((n - off) as u32) } };
    fits(vm, Some(0))?; let l = vm.a(a, 2); let l = if l == V::Undef { None } else { Some(vm.to_index(l)?) }; fits(vm, l)?; let d = vm.p.view; let p = vm.new_proto(d)?; let len = fits(vm, l)?; Ok(V::Obj(vm.h.alloc(Kind::Typed { buf: b, ty: VIEW, off: off as u32, len }, Some(p))))
}
fn viewed(vm: &mut Vm, this: V) -> R<O> { if let V::Obj(o) = this && let Kind::Typed { ty: VIEW, .. } = *vm.h.k(o) { Ok(o) } else { vm.te("not a DataView") } }
fn in_view(vm: &mut Vm, o: O) -> R<Seen> { match seen(vm, o) { Some(s) => Ok(s), None => vm.te("Cannot perform the operation on a detached or out-of-bounds DataView") } }
/// `magic` lleva el nombre del método, y de ahí salen el tipo y si lee o escribe.
fn view(vm: &mut Vm, this: V, a: A) -> R {
    let name = vm.h.ktext(vm.magic); let o = viewed(vm, this)?; let (get, t) = (name.starts_with("get"), &name[3..]); let Some(ty) = TYPES.iter().position(|x| x.0.strip_suffix("Array") == Some(t)) else { return Ok(V::Undef) }; let ty = ty as u8; let n = size(ty); let i = vm.a(a, 0); let i = vm.to_index(i)?; let v = vm.a(a, 1); let x = if get { [0; 8] } else { cook(vm, ty, v)? }; let le = vm.a(a, if get { 1 } else { 2 }); let le = vm.truthy(le);
    let s = in_view(vm, o)?; if i.saturating_add(n) > s.n { return vm.rg("Offset is outside the bounds of the DataView"); } let Some(b) = span(vm, s, i, i + n) else { return Ok(V::Undef) }; if get { let mut t = [0; 8]; t[..n].copy_from_slice(b); if !le { t[..n].reverse(); } return Ok(raw_val(vm, ty, &t)); } b.copy_from_slice(&x[..n]); if !le { b.reverse(); } Ok(V::Undef)
}

// ---------- Atomics ----------
// límite: cada trabajador tiene su memoria, así que nadie más puede estar tocando estos bytes; `wait` no se puede usar y `notify` no despierta a nadie
fn atom(vm: &mut Vm, a: A, wait: bool) -> R<(O, u8, usize)> { let v = vm.a(a, 0); let (o, s) = typed(vm, v)?; if if wait { s.ty != 5 && s.ty != BIG_I } else { matches!(s.ty, 2 | 7 | 8 | 11) } { return vm.te("[object Array] is not an integer typed array"); } let i = vm.a(a, 1); let i = vm.to_index(i)?; if i >= s.n { return vm.rg("Invalid atomic access index"); } Ok((o, s.ty, i)) }
fn whole_of(vm: &mut Vm, ty: u8, v: V) -> R { if big(ty) { let b = vm.to_big(v)?; Ok(vm.new_big(&b)) } else { Ok(V::Num(vm.to_int(v)? + 0.)) } }
fn atomic(vm: &mut Vm, a: A, f: fn(u64, u64) -> u64) -> R { let (_, ty, i) = atom(vm, a, false)?; let v = vm.a(a, 2); let v = whole_of(vm, ty, v)?; let x = u64::from_le_bytes(cook(vm, ty, v)?); let t = vm.a(a, 0); let (_, s) = typed(vm, t)?; let Some(b) = span(vm, s, i, i + 1).filter(|b| !b.is_empty()) else { return Ok(V::Undef) }; let n = b.len(); let mut old = [0; 8]; old[..n].copy_from_slice(b); let r = f(u64::from_le_bytes(old), x).to_le_bytes(); b.copy_from_slice(&r[..n]); Ok(raw_val(vm, ty, &old)) }
const ATOMICS: Ns = &[
    ("add", 3, |vm, _, a| atomic(vm, a, u64::wrapping_add)), ("and", 3, |vm, _, a| atomic(vm, a, |x, y| x & y)), ("exchange", 3, |vm, _, a| atomic(vm, a, |_, y| y)), ("or", 3, |vm, _, a| atomic(vm, a, |x, y| x | y)), ("sub", 3, |vm, _, a| atomic(vm, a, u64::wrapping_sub)), ("xor", 3, |vm, _, a| atomic(vm, a, |x, y| x ^ y)),
    ("compareExchange", 4, |vm, _, a| { let (_, ty, i) = atom(vm, a, false)?; let (x, y) = (vm.a(a, 2), vm.a(a, 3)); let x = whole_of(vm, ty, x)?; let y = whole_of(vm, ty, y)?; let (x, y) = (cook(vm, ty, x)?, cook(vm, ty, y)?); let t = vm.a(a, 0); let (_, s) = typed(vm, t)?; let Some(b) = span(vm, s, i, i + 1).filter(|b| !b.is_empty()) else { return Ok(V::Undef) }; let n = b.len(); let mut old = [0; 8]; old[..n].copy_from_slice(b); if old[..n] == x[..n] { b.copy_from_slice(&y[..n]); } Ok(raw_val(vm, ty, &old)) }),
    ("isLockFree", 1, |vm, _, a| { let n = vm.a(a, 0); let n = vm.to_int(n)?; Ok(V::Bool([1., 2., 4., 8.].contains(&n))) }), ("load", 2, |vm, _, a| { let (o, _, i) = atom(vm, a, false)?; let t = vm.a(a, 0); typed(vm, t)?; at(vm, o, i) }), ("store", 3, |vm, _, a| { let (o, ty, i) = atom(vm, a, false)?; let v = vm.a(a, 2); let v = whole_of(vm, ty, v)?; let t = vm.a(a, 0); typed(vm, t)?; vm.typed_set(o, i, v)?; Ok(v) }),
    ("notify", 3, |vm, _, a| { atom(vm, a, true)?; let c = vm.a(a, 2); if c != V::Undef { vm.to_int(c)?; } Ok(V::Num(0.)) }), ("wait", 4, |vm, _, a| { waited(vm, a)?; vm.te("Atomics.wait cannot be called in this context") }), ("pause", 0, |vm, _, a| { let n = vm.a(a, 0); if n != V::Undef && !matches!(n, V::Num(n) if n.fract() == 0.) { return vm.te("Atomics.pause requires an integer"); } Ok(V::Undef) }),
    ("waitAsync", 4, |vm, _, a| { let (o, i, x, t) = waited(vm, a)?; let now = at(vm, o, i)?; let (asy, v) = if !vm.same(now, x) { (false, vm.new_str("not-equal")) } else if t <= 0. { (false, vm.new_str("timed-out")) } else { let p = vm.new_promise(); (true, V::Obj(p)) }; let r = vm.obj(); let (ak, asy) = (vm.h.atom("async"), V::Bool(asy)); vm.field(r, ak, asy); vm.field(r, k::value, v); Ok(V::Obj(r)) }),
];
/// Lo que comprueban `wait` y `waitAsync`: lista, sitio, valor esperado y cuánto esperar.
fn waited(vm: &mut Vm, a: A) -> R<(O, usize, V, f64)> { let v = vm.a(a, 0); let (o, s) = typed(vm, v)?; if s.ty != 5 && s.ty != BIG_I { return vm.te("[object Array] is not an int32 or BigInt64 typed array"); } if !blk(vm, s.buf).shared { return vm.te("[object Int32Array] is not a shared typed array"); } let (_, _, i) = atom(vm, a, true)?; let x = vm.a(a, 2); let x = if s.ty == 5 { V::Num(vm.to_i32(x)? as f64) } else { let b = vm.to_big(x)?.wrap(64, true); vm.new_big(&b) }; let t = vm.a(a, 3); let t = vm.to_num(t)?; Ok((o, i, x, if t.is_nan() { f64::INFINITY } else { t.max(0.) })) }

// ---------- base64 y hexadecimal ----------
/// Opciones de base64: si usa el alfabeto de las direcciones, qué hacer con el último trozo y si quita los `=`.
fn b64_opts(vm: &mut Vm, v: V, read: bool) -> R<(bool, u8, bool)> {
    let (mut url, mut last, mut bare) = (false, 0, false); if v == V::Undef { return Ok((url, last, bare)); } if v.obj().is_none() { return vm.te("options must be an object"); } let x = vm.method_get(v, "alphabet")?; if x != V::Undef { url = match x { V::Str(s) if vm.h.text(s) == "base64" => false, V::Str(s) if vm.h.text(s) == "base64url" => true, _ => return vm.te("expected alphabet to be either \"base64\" or \"base64url\"") }; }
    if read { let x = vm.method_get(v, "lastChunkHandling")?; if x != V::Undef { last = match x { V::Str(s) => match &vm.h.text(s)[..] { "loose" => 0, "strict" => 1, "stop-before-partial" => 2, _ => return vm.te("expected lastChunkHandling to be either \"loose\", \"strict\", or \"stop-before-partial\"") }, _ => return vm.te("expected lastChunkHandling to be a string") }; } } else { let x = vm.method_get(v, "omitPadding")?; bare = vm.truthy(x); } Ok((url, last, bare))
}
/// Lee base64: cuántas letras ha leído y qué bytes ha sacado; `false` si se ha encontrado con algo mal. `max`: cuántos bytes caben.
fn from64(s: &[u16], url: bool, last: u8, max: usize) -> (usize, Vec<u8>, bool) {
    let (mut out, mut read, mut i, mut ch, mut c) = (vec![], 0, 0, [0u8; 4], 0); if max == 0 { return (0, out, true); } let val = |x: u16| Some(match char::from_u32(x as u32)? { a @ 'A'..='Z' => a as u8 - 65, a @ 'a'..='z' => a as u8 - 71, a @ '0'..='9' => a as u8 + 4, '+' if !url => 62, '/' if !url => 63, '-' if url => 62, '_' if url => 63, _ => return None }); let skip = |mut i: usize| { while matches!(s.get(i), Some(9 | 10 | 12 | 13 | 32)) { i += 1; } i };
    let tail = |ch: &[u8; 4], c: usize, strict: bool| -> Option<Vec<u8>> { if c == 2 { if strict && ch[1] & 15 != 0 { return None; } Some(vec![ch[0] << 2 | ch[1] >> 4]) } else { if strict && ch[2] & 3 != 0 { return None; } Some(vec![ch[0] << 2 | ch[1] >> 4, ch[1] << 4 | ch[2] >> 2]) } };
    loop {
        i = skip(i); let Some(&x) = s.get(i) else { if c > 0 { if last == 2 { return (read, out, true); } if last == 1 || c == 1 { return (read, out, false); } out.extend(tail(&ch, c, false).unwrap()); } return (s.len(), out, true) };
        if x == 61 { if c < 2 { return (read, out, false); } i = skip(i + 1); if c == 2 { let Some(&y) = s.get(i) else { return (read, out, last == 2) }; if y != 61 { return (read, out, false); } i = skip(i + 1); } if i < s.len() { return (read, out, false); } return match tail(&ch, c, last == 1) { Some(t) => { out.extend(t); (s.len(), out, true) } None => (read, out, false) }; }
        let Some(v) = val(x) else { return (read, out, false) }; let room = max - out.len(); if (room == 1 && c == 2) || (room == 2 && c == 3) { return (read, out, true); } ch[c] = v; c += 1; i += 1; if c == 4 { out.extend([ch[0] << 2 | ch[1] >> 4, ch[1] << 4 | ch[2] >> 2, ch[2] << 6 | ch[3]]); c = 0; read = i; if out.len() == max { return (read, out, true); } }
    }
}
fn from_hex(s: &[u16], max: usize) -> (usize, Vec<u8>, bool) { let (mut out, mut i) = (vec![], 0); if s.len() % 2 != 0 { return (0, out, false); } let d = |x: u16| char::from_u32(x as u32).and_then(|c| c.to_digit(16)); while i < s.len() && out.len() < max { let (Some(a), Some(b)) = (d(s[i]), d(s[i + 1])) else { return (i, out, false) }; out.push((a * 16 + b) as u8); i += 2; } (i, out, true) }
fn text_arg(vm: &mut Vm, a: A) -> R<Vec<u16>> { let V::Str(s) = vm.a(a, 0) else { return vm.te("expected input to be a string") }; Ok(vm.h.fsr(s).iter().collect()) }
fn bad<T>(vm: &mut Vm) -> R<T> { Err(vm.err(Er::Syntax, "The string to be decoded is not correctly encoded.")) }
fn u8s(vm: &mut Vm, this: V) -> R<O> { if kind(vm, this) == Some(1) { Ok(this.obj().unwrap()) } else { vm.te("this is not a Uint8Array") } }
/// `hex` o base64 dentro de la lista que ya hay: `{ read, written }`.
fn fill_from(vm: &mut Vm, this: V, a: A, hex: bool) -> R { let o = u8s(vm, this)?; let t = text_arg(vm, a)?; let v = vm.a(a, 1); let (url, last, _) = if hex { (false, 0, false) } else { b64_opts(vm, v, true)? }; typed(vm, this)?; let max = count(vm, o); let (read, b, ok) = if hex { from_hex(&t, max) } else { from64(&t, url, last, max) }; if let Some(s) = seen(vm, o) && let Some(d) = span(vm, s, 0, b.len()) { d.copy_from_slice(&b); } if !ok { return bad(vm); } let r = vm.obj(); let (rk, wk) = (vm.h.atom("read"), vm.h.atom("written")); vm.field(r, rk, V::from(read)); vm.field(r, wk, V::from(b.len())); Ok(V::Obj(r)) }
const U8: Ns = &[("fromBase64", 1, |vm, _, a| { let t = text_arg(vm, a)?; let v = vm.a(a, 1); let (url, last, _) = b64_opts(vm, v, true)?; let (_, b, ok) = from64(&t, url, last, usize::MAX); if !ok { return bad(vm); } Ok(bytes(vm, &b)) }), ("fromHex", 1, |vm, _, a| { let t = text_arg(vm, a)?; let (_, b, ok) = from_hex(&t, usize::MAX); if !ok { return bad(vm); } Ok(bytes(vm, &b)) })];
const U8_P: Ns = &[
    ("toBase64", 0, |vm, this, a| { u8s(vm, this)?; let v = vm.a(a, 0); let (url, _, bare) = b64_opts(vm, v, false)?; typed(vm, this)?; let b = as_bytes(vm, this).unwrap_or_default(); let abc: &[u8] = if url { b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_" } else { b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/" }; let mut r = Vec::with_capacity(b.len() * 4 / 3 + 4); for c in b.chunks(3) { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; for j in 0..4 { if j <= c.len() { r.push(abc[(n >> (18 - 6 * j) & 63) as usize]); } else if !bare { r.push(b'='); } } } Ok(V::Str(vm.h.lat(&r))) }),
    ("toHex", 0, |vm, this, _| { u8s(vm, this)?; typed(vm, this)?; let b = as_bytes(vm, this).unwrap_or_default(); let s: Vec<u8> = b.iter().flat_map(|b| [b"0123456789abcdef"[(b >> 4) as usize], b"0123456789abcdef"[(b & 15) as usize]]).collect(); Ok(V::Str(vm.h.lat(&s))) }), ("setFromBase64", 1, |vm, this, a| fill_from(vm, this, a, false)), ("setFromHex", 1, |vm, this, a| fill_from(vm, this, a, true)),
];

impl Vm {
    /// Lee `v.nombre`.
    pub fn method_get(&mut self, v: V, name: &str) -> R { let k = self.h.atom(name); self.get(v, k) }
    fn specified(&mut self, c: O) { self.species(c); let s = self.h.own(c, k::s_species).map_or(V::Undef, |(i, _)| self.h.o(c).slots.at(i)); self.p.specs.push((c, s)); }
    pub fn init_bytes(&mut self) {
        let (c, p) = self.class("ArrayBuffer", 1, |vm, _, a| buffer_new(vm, a, false), None); self.p.buf = p; self.tag(p, "ArrayBuffer"); self.defs(c, &[("isView", 1, |vm, _, a| Ok(V::Bool(matches!(vm.a(a, 0), V::Obj(o) if matches!(vm.h.k(o), Kind::Typed { .. })))))]); self.defs(p, BUF_P); self.specified(c);
        let (s, p) = self.class("SharedArrayBuffer", 1, |vm, _, a| buffer_new(vm, a, true), None); self.p.shared = p; self.tag(p, "SharedArrayBuffer"); self.defs(p, SHARED_P); self.specified(s); self.p.buf_c = [V::Obj(c), V::Obj(s)];
        let tp = self.h.alloc(Kind::Plain, Some(self.p.object)); let ta = self.func("TypedArray", 0, |vm, _, _| vm.te("Abstract class TypedArray not directly constructable"), true, NOK); self.h.add(ta, k::prototype, 0, V::Obj(tp)); self.h.add(tp, k::constructor, WC, V::Obj(ta)); self.defs(ta, TYPED); self.specified(ta); self.p.typed_base = V::Obj(ta);
        let own = |vm: &mut Vm, n: &str| { let k = vm.h.atom(n); let p = vm.p.array; vm.h.own(p, k).map_or(V::Undef, |(i, _)| vm.h.o(p).slots.at(i)) }; self.defs(tp, TYPED_P); self.defs(tp, &[("keys", 0, |vm, this, _| walker(vm, this, 0)), ("values", 0, |vm, this, _| walker(vm, this, 1)), ("entries", 0, |vm, this, _| walker(vm, this, 2))]); let s = own(self, "toString"); self.h.put(tp, k::toString, s, WC); let vk = self.h.atom("values"); if let Some((i, _)) = self.h.own(tp, vk) { let v = self.h.o(tp).slots.at(i); self.h.put(tp, k::s_iterator, v, WC); }
        const NEW: [Nf; 12] = [|vm, _, a| typed_new(vm, a, 0), |vm, _, a| typed_new(vm, a, 1), |vm, _, a| typed_new(vm, a, 2), |vm, _, a| typed_new(vm, a, 3), |vm, _, a| typed_new(vm, a, 4), |vm, _, a| typed_new(vm, a, 5), |vm, _, a| typed_new(vm, a, 6), |vm, _, a| typed_new(vm, a, 7), |vm, _, a| typed_new(vm, a, 8), |vm, _, a| typed_new(vm, a, 9), |vm, _, a| typed_new(vm, a, 10), |vm, _, a| typed_new(vm, a, 11)];
        let bk = self.h.atom("BYTES_PER_ELEMENT"); for (i, (n, sz)) in TYPES.iter().enumerate() { let (c, p) = self.class(n, 3, NEW[i], Some(tp)); self.h.set_proto(c, Some(ta)); self.p.typed.push(p); self.p.typed_c.push(V::Obj(c)); self.h.put(c, bk, V::from(*sz as usize), 0); self.h.put(p, bk, V::from(*sz as usize), 0); if i == 1 { self.defs(c, U8); self.defs(p, U8_P); } }
        let (_, p) = self.class("DataView", 1, view_new, None); self.p.view = p; self.tag(p, "DataView"); for (n, _) in TYPES { if n == "Uint8ClampedArray" { continue; } let t = n.trim_end_matches("Array"); self.defs(p, &[(&format!("get{t}"), 1, view), (&format!("set{t}"), 2, view)]); }
        self.defs(p, &[("get buffer", 0, |vm, this, _| { let o = viewed(vm, this)?; if let Kind::Typed { buf, .. } = *vm.h.k(o) { Ok(V::Obj(buf)) } else { Ok(V::Undef) } }), ("get byteOffset", 0, |vm, this, _| { let o = viewed(vm, this)?; Ok(V::from(in_view(vm, o)?.off)) }), ("get byteLength", 0, |vm, this, _| { let o = viewed(vm, this)?; Ok(V::from(in_view(vm, o)?.n)) })]);
        let a = self.obj(); self.defs(a, ATOMICS); self.tag(a, "Atomics"); self.global("Atomics", V::Obj(a));
    }
}
fn walker(vm: &mut Vm, this: V, m: u8) -> R { let (o, _) = typed(vm, this)?; let p = vm.p.arr_iter; Ok(V::Obj(vm.h.alloc(Kind::Iter(Box::new(Iter::Arr(o, 0, m))), Some(p)))) }
