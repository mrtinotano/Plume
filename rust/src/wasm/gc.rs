//! Registros, listas y enteros de 31 bits de WebAssembly. Viven en el mismo montón que los objetos de JavaScript y los recoge la
//! misma limpieza. Por dentro, una referencia es un valor de JavaScript en 8 bytes (`P`): un entero de 31 bits es un número corriente.
use super::comp::{Oc, Op};
use super::fly::WIN;
use super::types::{Def, H, T};
use super::{Ce, Glob, Inst, Items, Module, NULL};
use crate::js::heap::{Heap, Kind, O, P, V};
use crate::js::wasm::W;
use std::rc::Rc;

const NIL: &str = "dereferencing a null pointer"; const AOB: &str = "array element access out of bounds"; const BIG: &str = "requested new array is too large";

fn obj(h: &Heap, v: u64) -> Option<&W> { if let V::Obj(o) = P::raw(v).v() && let Kind::Wasm(w) = h.k(o) { Some(w) } else { None } }
fn obj_mut(h: &mut Heap, v: u64) -> Option<&mut W> { if let V::Obj(o) = P::raw(v).v() && let Kind::Wasm(w) = &mut h.m(o).k { Some(w) } else { None } }
/// El entero de 31 bits que hay en una referencia, si lo es.
fn small(v: u64) -> Option<i32> { let V::Num(n) = P::raw(v).v() else { return None }; let i = n as i32; ((i as f64).to_bits() == v && (-1 << 30..1 << 30).contains(&i)).then_some(i) }
fn i31(x: u32) -> u64 { (((x << 1) as i32 >> 1) as f64).to_bits() }
/// ¿Apunta a algo de ese tipo? Las nulas se miran antes.
pub fn is(h: &Heap, v: u64, t: H) -> bool {
    match t {
        H::Func | H::Ext | H::Any | H::Exn => true, H::NoFunc | H::NoExt | H::NoExn | H::None | H::Bot => false, H::I31 => small(v).is_some(), H::Eq => small(v).is_some() || matches!(obj(h, v), Some(W::St(..) | W::Ar(..))), H::Struct => matches!(obj(h, v), Some(W::St(..))), H::Array => matches!(obj(h, v), Some(W::Ar(..))),
        H::S(id) | H::A(id) => matches!(obj(h, v), Some(W::St(d, _) | W::Ar(d, _)) if d.is(id)), H::F(id) => matches!(h.k(O((v >> 32) as u32)), Kind::Wasm(w) if matches!(&**w, W::Inst(i) if i.m.sig(v as u32).is(id))),
    }
}
fn keep(h: &mut Heap, w: W) -> u64 { h.bytes += w.bytes(); let o = h.alloc(Kind::Wasm(Box::new(w)), None); P::new(V::Obj(o)).bits() }
fn record(h: &mut Heap, d: &Rc<Def>, mut l: Vec<u64>) -> u64 { for f in d.f.iter().filter(|f| f.pack > 0) { l[f.at as usize] &= if f.pack == 1 { 0xFF } else { 0xFFFF }; } keep(h, W::St(d.clone(), l.into())) }
/// Con lo que empieza cada campo.
fn zeros(d: &Def) -> Vec<u64> { let mut l = vec![0; d.slots as usize]; for f in d.f.iter().filter(|f| f.t.is_ref()) { l[f.at as usize] = NULL; } l }
/// Cuántos bytes ocupan `n` elementos, si caben.
fn room(h: &Heap, d: &Def, n: usize) -> Result<usize, &'static str> { n.checked_mul(d.size()).filter(|&b| b <= (h.max / 2).min(1 << 30)).ok_or(BIG) }
fn list(h: &mut Heap, d: &Rc<Def>, n: usize, v: [u64; 2]) -> Result<u64, &'static str> { let size = room(h, d, n)?; let mut b = vec![0; size]; if v != [0, 0] { fill(&mut b, d.size(), v); } Ok(keep(h, W::Ar(d.clone(), b))) }
fn blank(d: &Def) -> [u64; 2] { [if d.f[0].t.is_ref() { NULL } else { 0 }, 0] }
fn bytes(v: [u64; 2]) -> [u8; 16] { (v[0] as u128 | (v[1] as u128) << 64).to_le_bytes() }
fn fill(b: &mut [u8], s: usize, v: [u64; 2]) { let v = bytes(v); for c in b.chunks_exact_mut(s) { c.copy_from_slice(&v[..s]); } }
/// El trozo de una lista que va de `i` a `i + n`.
fn part(b: &[u8], s: usize, i: u32, n: u32) -> Option<&[u8]> { b.get(i as usize * s..(i as usize + n as usize) * s) }
fn part_mut(b: &mut [u8], s: usize, i: u32, n: u32) -> Option<&mut [u8]> { b.get_mut(i as usize * s..(i as usize + n as usize) * s) }
/// Lo que pone un contenido inicial de tabla desde `s`.
pub fn seg(i: &Inst, x: usize, s: u32, n: u32) -> Option<Vec<u64>> {
    let (s, e) = (s as usize, s as usize + n as usize); if i.gone.borrow().0[x] { return (e == 0).then(Vec::new); }
    match &i.m.elems[x].items { Items::Funcs(l) => Some(l.get(s..e)?.iter().map(|&f| i.fref(f)).collect()), Items::Exprs(_) => Some(i.vals.borrow().get(x)?.get(s..e)?.to_vec()) }
}
/// Hace una cuenta de arranque.
pub fn eval(h: &mut Heap, m: &Module, e: &[Ce], globs: &[Rc<Glob>], fref: &dyn Fn(u32) -> u64) -> Result<[u64; 2], &'static str> {
    if let [Ce::K(k)] = e { return Ok(*k); } let mut st: Vec<[u64; 2]> = vec![];
    for c in e { let mut pop = || st.pop().unwrap_or_default(); let v = match *c {
        Ce::K(k) => k, Ce::Glob(i) => globs[i as usize].v.get(), Ce::Func(f) => [fref(f), 0], Ce::I31 => [i31(pop()[0] as u32), 0],
        Ce::Do(k, big) => { let (b, a) = (pop()[0], pop()[0]); let v = match k { 0 => a.wrapping_add(b), 1 => a.wrapping_sub(b), _ => a.wrapping_mul(b) }; [if big { v } else { v as u32 as u64 }, 0] }
        Ce::New(t) => { let d = &m.sigs[t as usize]; let at = st.len().saturating_sub(d.f.len()); let mut l = vec![]; for (f, v) in d.f.iter().zip(st.split_off(at)) { l.push(v[0]); if f.t == T::V128 { l.push(v[1]); } } l.resize(d.slots as usize, 0); [record(h, d, l), 0] } Ce::NewD(t) => { let d = &m.sigs[t as usize]; [record(h, d, zeros(d)), 0] }
        Ce::Fill(t) => { let (n, v) = (pop()[0], pop()); [list(h, &m.sigs[t as usize], n as u32 as usize, v)?, 0] } Ce::FillD(t) => { let n = pop()[0]; let d = &m.sigs[t as usize]; [list(h, d, n as u32 as usize, blank(d))?, 0] }
        Ce::Fixed(t, n) => { let d = &m.sigs[t as usize]; let s = d.size(); let at = st.len().saturating_sub(n as usize); let b: Vec<u8> = st.split_off(at).into_iter().flat_map(|v| bytes(v).into_iter().take(s)).collect(); [keep(h, W::Ar(d.clone(), b)), 0] }
    }; st.push(v); }
    Ok(st.pop().unwrap_or_default())
}

/// Hace una instrucción de estas. Devuelve 1 si hay que saltarse la siguiente, que eran sus datos, y 2 si conviene recoger memoria.
#[inline(never)] pub fn run(i: &Inst, o: Op, x: Op, r: &mut [u64; WIN], h: &mut Heap) -> Result<u8, &'static str> {
    let (a, b, c) = (o.a as usize, o.b as usize, o.c as usize); let sig = |t: u32| &i.m.sigs[t as usize]; let word = |r: &[u64; WIN], a: u16| r[a as usize] as u32; let pair = |r: &[u64; WIN], a: u16| [r[a as usize], r[a.wrapping_add(1) as usize]]; let made = |h: &Heap| if h.bytes > h.gc_at { 2 } else { 0 };
    match o.o {
        Oc::New => { let d = sig(o.w()); let l = r[a..a + d.slots as usize].to_vec(); r[a] = record(h, d, l); return Ok(made(h)); } Oc::NewD => { let d = sig(o.w()); r[a] = record(h, d, zeros(d)); return Ok(made(h)); }
        Oc::Sget | Oc::Sget2 => { let Some(W::St(_, l)) = obj(h, r[b]) else { return Err(NIL) }; r[a] = *l.get(c).ok_or(NIL)?; if o.o == Oc::Sget2 { r[a + 1] = *l.get(c + 1).ok_or(NIL)?; } }
        Oc::Sset | Oc::Sset2 | Oc::Sset8 | Oc::Sset16 => { let v = pair(r, o.b); let Some(W::St(_, l)) = obj_mut(h, r[a]) else { return Err(NIL) }; *l.get_mut(c).ok_or(NIL)? = match o.o { Oc::Sset8 => v[0] & 0xFF, Oc::Sset16 => v[0] & 0xFFFF, _ => v[0] }; if o.o == Oc::Sset2 { *l.get_mut(c + 1).ok_or(NIL)? = v[1]; } }
        Oc::Anew => { let (d, n) = (sig(x.w()), word(r, o.c) as usize); let v = if x.a == 1 { blank(d) } else { pair(r, o.b) }; r[a] = list(h, d, n, v)?; return Ok(1 | made(h)); }
        Oc::AnewF => { let d = sig(x.w()); let (s, w) = (d.size(), d.f[0].t.wide() as usize); let l: Vec<u8> = (0..o.w() as usize).flat_map(|k| bytes(pair(r, (a + k * w) as u16)).into_iter().take(s)).collect(); r[a] = keep(h, W::Ar(d.clone(), l)); return Ok(1 | made(h)); }
        Oc::AnewX => { let (d, s, n) = (sig(x.w()), word(r, o.b), word(r, o.c)); room(h, d, n as usize)?; let l = part_of(i, d, x.a as usize, s, n)?; r[a] = keep(h, W::Ar(d.clone(), l)); return Ok(1 | made(h)); }
        Oc::Aget => { let k = word(r, o.c); let Some(W::Ar(d, l)) = obj(h, r[b]) else { return Err(NIL) }; let s = d.size(); let v = part(l, s, k, 1).ok_or(AOB)?; let mut w = [0; 16]; w[..s].copy_from_slice(v); let w = u128::from_le_bytes(w); r[a] = w as u64; if s == 16 { r[a + 1] = (w >> 64) as u64; } }
        Oc::Aset => { let (k, v) = (word(r, o.b), pair(r, o.c)); let Some(W::Ar(d, l)) = obj_mut(h, r[a]) else { return Err(NIL) }; let s = d.size(); fill(part_mut(l, s, k, 1).ok_or(AOB)?, s, v); }
        Oc::Alen => { let Some(W::Ar(d, l)) = obj(h, r[b]) else { return Err(NIL) }; r[a] = (l.len() / d.size()) as u64; }
        Oc::Afill => { let (k, v, n) = (word(r, o.b), pair(r, o.c), word(r, x.a)); let Some(W::Ar(d, l)) = obj_mut(h, r[a]) else { return Err(NIL) }; let s = d.size(); fill(part_mut(l, s, k, n).ok_or(AOB)?, s, v); return Ok(1); }
        Oc::Acopy => {
            let (k, from, j, n) = (word(r, o.b), r[c], word(r, x.a), word(r, x.b)); if !matches!(obj(h, r[a]), Some(W::Ar(..))) { return Err(NIL); } let Some(W::Ar(d, l)) = obj(h, from) else { return Err(NIL) }; let s = d.size(); let v = part(l, s, j, n).ok_or(AOB)?;
            if from == r[a] { let Some(W::Ar(_, l)) = obj_mut(h, from) else { return Err(NIL) }; part(l, s, k, n).ok_or(AOB)?; l.copy_within(j as usize * s..(j as usize + n as usize) * s, k as usize * s); } else { let v = v.to_vec(); let Some(W::Ar(_, l)) = obj_mut(h, r[a]) else { return Err(NIL) }; part_mut(l, s, k, n).ok_or(AOB)?.copy_from_slice(&v); } return Ok(1);
        }
        Oc::Ainit => { let (k, j, n) = (word(r, o.b), word(r, o.c), word(r, x.a)); let Some(W::Ar(d, l)) = obj(h, r[a]) else { return Err(NIL) }; let s = d.size(); part(l, s, k, n).ok_or(AOB)?; let v = part_of(i, &d.clone(), x.b as usize, j, n)?; if let Some(W::Ar(_, l)) = obj_mut(h, r[a]) { part_mut(l, s, k, n).ok_or(AOB)?.copy_from_slice(&v); } return Ok(1); }
        Oc::Test | Oc::Cast => { let v = r[if o.o == Oc::Test { b } else { a }]; let ok = if v == NULL { x.a & 1 != 0 } else { is(h, v, H::unpack((x.a >> 1) as u8, x.w())) }; if o.o == Oc::Test { r[a] = ok as u64; } else if !ok { return Err("illegal cast"); } return Ok(1); }
        Oc::I31 => r[a] = i31(r[b] as u32), Oc::I31s => r[a] = small(r[b]).ok_or(NIL)? as u32 as u64, Oc::I31u => r[a] = (small(r[b]).ok_or(NIL)? as u32 & 0x7FFF_FFFF) as u64, Oc::Solid => if r[a] == NULL { return Err(NIL); },
        _ => return Err("invalid instruction"),
    } Ok(0)
}
/// Los bytes de `n` elementos sacados de un contenido inicial: de datos, o de referencias si la lista es de ellas.
fn part_of(i: &Inst, d: &Def, x: usize, s: u32, n: u32) -> Result<Vec<u8>, &'static str> {
    if d.f[0].t.is_ref() { return Ok(seg(i, x, s, n).ok_or("element segment out of bounds")?.into_iter().flat_map(u64::to_le_bytes).collect()); }
    let (a, e) = if i.gone.borrow().1[x] { (0, 0) } else { i.m.datas[x].r }; let from = s as usize; Ok(i.m.src[a as usize..e as usize].get(from..from + n as usize * d.size()).ok_or("data segment out of bounds")?.to_vec())
}
