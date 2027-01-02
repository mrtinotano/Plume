//! WebAssembly visto desde JavaScript. Una llamada a un programa es una llamada más del intérprete (`run`), con una sola instrucción:
//! se puede parar a medias para no congelar la página, y los programas y JavaScript se llaman entre sí sin gastar pila de Rust.
use super::heap::*;
use super::obj::Er;
use super::run::{Fk, Frame};
use super::{Vm, base, big::B, comp};
use crate::wasm::fly::{self, Exit, Fr, LIM, WIN};
use crate::wasm::{Def, Desc, Glob, Inst, Items, Lim, MEM_MAX, Module, NULL, PAGE, PAGES, T, Tab, Tag, bad, gc, types, width};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub enum W { Mod(Rc<Module>), Inst(Rc<Inst>), /** su ArrayBuffer, hasta cuántas páginas puede crecer y si sus direcciones son de 64 bits */ Mem(O, Option<u64>, bool), Tab(Rc<Tab>), Glob(Rc<Glob>), Tag(Rc<Tag>), /** una excepción: tipo y datos */ Exn(Rc<Tag>, Vec<u64>), /** función de un programa: cuál y su número */ Func(O, u32), /** un registro: un hueco por campo */ St(Rc<Def>, Box<[u64]>), /** una lista: sus elementos, en bytes */ Ar(Rc<Def>, Vec<u8>) }
/// Un programa en marcha: su llamada en `vm.fr`, desde dónde son suyas las llamadas de `fr` y dónde empiezan sus registros.
struct Act { at: usize, i: Rc<Inst>, sig: Rc<Def>, fr0: usize, base: u32, /** hasta dónde usa registros mientras espera a otro */ top: u32, /** espera el resultado de una función de fuera: dónde ponerlo y de qué tipo es */ wait: Option<(u32, Rc<Def>)>, /** es directamente una función de fuera */ out: Option<u32>, /** la ha llamado otro programa: comparten la llamada de `vm.fr` y el resultado se queda donde está */ near: bool }
#[derive(Default)] pub struct State { st: Vec<u64>, fr: Vec<Fr>, acts: Vec<Act>, stub: Option<Rc<comp::Code>>, tmp: Vec<u64>, /** el último fallo grave: los programas no lo pueden atrapar */ trap: V, /** prototipos: Module, Instance, Memory, Table, Global, Tag, Exception, CompileError, LinkError, RuntimeError */ protos: Vec<O>, /** la política de la página no los deja */ pub off: bool }
#[derive(Clone, Copy)] enum Pr { Mod, Inst, Mem, Tab, Glob, Tag, Exn, Compile, Link, Run }
/// Qué hacer tras un rato: hay resultado, hay una función de JavaScript que ejecutar o toca ceder el paso.
pub enum Step { Ret(V), Frame, Yield }
const FUEL: u32 = 20_000;

fn refs(t: T, v: u64, f: &mut dyn FnMut(V)) { if let T::Ref(_, h) = t && v != NULL { f(if h.is_func() { V::Obj(O((v >> 32) as u32)) } else { P::raw(v).v() }) } }
impl W {
    pub fn each(&self, f: &mut dyn FnMut(V)) {
        let tab = |t: &Tab, f: &mut dyn FnMut(V)| { let own = matches!(t.t, T::Ref(_, h) if h.is_func()); let mut last = 0; for &v in t.el.borrow().iter() { if v >> 32 != last { refs(t.t, v, f); if own { last = v >> 32; } } } };
        match self { W::Mod(_) | W::Tag(_) => {} W::Mem(b, ..) => f(V::Obj(*b)), W::Tab(t) => tab(t, f), W::Glob(g) => refs(g.t, g.v.get()[0], f), W::Func(i, _) => f(V::Obj(*i)), W::Exn(t, v) => { let mut at = 0; for t in &t.sig.p { refs(*t, v[at], f); at += t.wide() as usize; } }
            W::St(d, l) => for d in d.f.iter().filter(|d| d.t.is_ref()) { refs(d.t, l[d.at as usize], f); }, W::Ar(d, l) => if d.f[0].t.is_ref() { for c in l.as_chunks::<8>().0 { refs(d.f[0].t, u64::from_le_bytes(*c), f); } },
            W::Inst(i) => { for &v in &i.imps { f(v); } for &m in &i.mems { f(V::Obj(m)); } for (e, l) in i.m.elems.iter().zip(i.vals.borrow().iter()) { for &v in l { refs(e.t, v, f); } } for t in &i.tabs { tab(t, f); } for g in &i.globs { refs(g.t, g.v.get()[0], f); } for &o in i.seen.borrow().values() { f(V::Obj(O(o))); } } }
    }
    pub fn bytes(&self) -> usize { match self { W::Mod(m) => m.bytes(), W::Inst(i) => 200 + if Rc::strong_count(&i.m) == 1 { i.m.bytes() } else { 0 }, W::Tab(t) => t.el.borrow().len() * 8, W::St(_, l) => l.len() * 8 + 48, W::Ar(_, l) => l.len() + 48, _ => 48 } }
}
impl State {
    /// Lo que guardan los registros en uso. No se sabe de qué tipo es cada uno: lo que parezca un objeto se da por bueno.
    pub fn each(&self, h: &mut Heap) { h.mark(self.trap); for &p in &self.protos { h.mark(V::Obj(p)); } for a in &self.acts { h.mark(V::Obj(O(a.i.me))); } let n = self.acts.last().map_or(0, |a| a.top); for &v in &self.st[..(n as usize).min(self.st.len())] { h.mark_maybe(v); } }
    pub fn trim(&mut self) { if self.acts.is_empty() { self.st = vec![]; self.fr = vec![]; } }
}

fn fail(vm: &mut Vm, k: Pr, m: &str) -> V { let p = vm.w.protos.get(k as usize).copied(); let e = vm.err(Er::Error, m); if let (V::Obj(o), Some(p)) = (e, p) { vm.h.set_proto(o, Some(p)); vm.trace(o); } e }
fn make(vm: &mut Vm, k: Pr, w: W) -> O { let p = vm.w.protos.get(k as usize).copied(); vm.h.alloc(Kind::Wasm(Box::new(w)), p) }
fn kind(vm: &Vm, v: V) -> Option<&W> { let V::Obj(o) = v else { return None }; if let Kind::Wasm(w) = vm.h.k(o) { Some(w) } else { None } }
macro_rules! get { ($vm:expr, $v:expr, $p:pat => $e:expr, $what:literal) => { match kind($vm, $v) { Some($p) => $e, _ => return $vm.te(concat!("Receiver is not a WebAssembly.", $what)) } }; }

// ---------- valores de un lado a otro ----------
fn long(b: &B) -> u64 { b.wrap(64, false).ser().iter().skip(1).take(8).rev().fold(0, |v, &x| v << 8 | x as u64) }
fn fref(i: O, f: u32) -> u64 { (i.0 as u64) << 32 | f as u64 }
fn from_js(vm: &mut Vm, v: V, t: T) -> R<[u64; 2]> {
    Ok([match t {
        T::I32 => match v { V::Num(n) if n as i32 as f64 == n => n as i32 as u32 as u64, _ => vm.to_i32(v)? as u32 as u64 }, T::I64 => long(&vm.to_big(v)?), T::F32 => (vm.to_num(v)? as f32).to_bits() as u64, T::F64 => vm.to_num(v)?.to_bits(),
        T::Ref(null, _) if v == V::Null => if null { NULL } else { return vm.te("type incompatibility when transforming from/to JS") },
        T::Ref(_, h) if h.is_func() => match kind(vm, v) { Some(&W::Func(i, f)) if gc::is(&vm.h, fref(i, f), h) => fref(i, f), _ => return vm.te("WebAssembly objects are opaque: function-typed object must be null (if nullable) or a Wasm function object") },
        T::Ref(_, h) if !h.is_exn() && gc::is(&vm.h, P::new(v).bits(), h) => P::new(v).bits(), _ => return vm.te("type incompatibility when transforming from/to JS") }, 0])
}
fn big(vm: &mut Vm, neg: bool, n: u64) -> V { let mut b = vec![]; if n > 0 { b.push(neg as u8); b.extend(n.to_le_bytes()); } vm.new_big(&B::de(&b)) }
/// Un tamaño, como lo cuenta quien tiene direcciones de 64 bits o de 32.
fn size(vm: &mut Vm, n: usize, wide: bool) -> V { if wide { big(vm, false, n as u64) } else { V::from(n) } }
fn to_js(vm: &mut Vm, v: u64, t: T) -> R { Ok(match t { T::I32 => V::Num(v as i32 as f64), T::F32 => V::Num(f32::from_bits(v as u32) as f64), T::F64 => V::Num(f64::from_bits(v)), T::I64 => big(vm, (v as i64) < 0, (v as i64).unsigned_abs()),
    T::Ref(_, h) if h.is_exn() => return vm.te("type incompatibility when transforming from/to JS"), T::Ref(..) if v == NULL => V::Null, T::Ref(_, h) if h.is_func() => func(vm, v)?, T::Ref(..) => P::raw(v).v(), _ => return vm.te("type incompatibility when transforming from/to JS") }) }
fn inst(vm: &Vm, o: u32) -> Option<&Rc<Inst>> { match kind(vm, V::Obj(O(o))) { Some(W::Inst(i)) => Some(i), _ => None } }
/// La función como objeto de JavaScript, siempre el mismo.
fn func(vm: &mut Vm, r: u64) -> R {
    let (io, f) = ((r >> 32) as u32, r as u32); let Some(i) = inst(vm, io).cloned() else { return vm.te("bad function reference") }; if let Some(&o) = i.seen.borrow().get(&f) { return Ok(V::Obj(O(o))); }
    if f < i.m.nimp { let v = i.imps[f as usize]; if let Some(W::Func(..)) = kind(vm, v) { return Ok(v); } } let p = vm.p.function; let o = vm.h.alloc(Kind::Wasm(Box::new(W::Func(O(io), f))), Some(p));
    let n = vm.new_str(&f.to_string()); vm.h.add(o, k::length, CF, V::from(i.m.sig(f).p.len())); vm.h.add(o, k::name, CF, n); i.seen.borrow_mut().insert(f, o.0); Ok(V::Obj(o))
}

// ---------- llamadas ----------
/// Prepara la llamada a la función `f` que está en `vm.st[i]`, con `n` datos.
pub fn enter(vm: &mut Vm, f: O, at: usize, n: usize) -> R<()> {
    let Some(&W::Func(io, fx)) = kind(vm, V::Obj(f)) else { return vm.te("not a function") }; let Some(i) = inst(vm, io.0).cloned() else { return vm.te("not a function") }; let sig = i.m.sig(fx).clone();
    if vm.fr.len() > 9000 { return vm.rg("Maximum call stack size exceeded"); } if sig.p.iter().chain(&sig.r).any(|t| matches!(t, T::V128) || matches!(t, T::Ref(_, h) if h.is_exn())) { return vm.te("type incompatibility when transforming from/to JS"); }
    let mut l = std::mem::take(&mut vm.w.tmp); l.clear(); for (j, &t) in sig.p.iter().enumerate() { let v = if j < n { vm.st.at(at + 2 + j) } else { V::Undef }; let v = from_js(vm, v, t)?; l.push(v[0]); }
    // Llamadas de antes que ya no están: su tarea se cortó.
    let stub = vm.w.stub.get_or_insert_with(|| comp::stub(comp::Op::Wasm)).clone(); while vm.w.acts.last().is_some_and(|a| vm.fr.get(a.at).is_none_or(|f| !Rc::ptr_eq(&f.code, &stub))) { let a = vm.w.acts.pop(); vm.w.fr.truncate(a.map_or(0, |a| a.fr0)); }
    if vm.w.st.is_empty() { vm.w.st = vec![0; LIM + WIN]; } let base = vm.w.acts.last().map_or(0, |a| a.top); let fr0 = vm.w.fr.len(); let out = fx < i.m.nimp; let mut top = base as usize + l.len().max(sig.r.len());
    if !out { let b = match i.m.body(fx) { Ok(b) => b, Err(e) => return Err(fail(vm, Pr::Compile, &e)) }; top = base as usize + b.nr as usize; if top <= LIM { vm.w.st[base as usize + b.np as usize..base as usize + b.nl as usize].fill(0); vm.w.fr.push(Fr { f: fx, pc: 0, base }); } } if top > LIM { return vm.rg("Maximum call stack size exceeded"); }
    vm.w.st[base as usize..base as usize + l.len()].copy_from_slice(&l); vm.w.tmp = l; vm.st.truncate(at + 2); let me = vm.fr.len(); vm.w.acts.push(Act { at: me, i, sig, fr0, base, top: top as u32, wait: None, out: out.then_some(fx), near: false });
    vm.fr.push(Frame { code: stub, pc: 0, fp: at as u32 + 2, func: f, nt: V::Undef, k: Fk::Plain, room: vm.room }); Ok(())
}
/// Guarda en los registros lo que ha devuelto una función de fuera.
fn land(vm: &mut Vm, at: u32, sig: &Def, v: V) -> R<()> {
    match &sig.r[..] { [] => {} [t] => { let v = from_js(vm, v, *t)?; vm.w.st[at as usize] = v[0]; }
        l => { let v = vm.collect(v)?; if v.len() != l.len() { return vm.te("multi-return length mismatch"); } for (j, (v, t)) in v.into_iter().zip(l).enumerate() { vm.root(v); let x = from_js(vm, v, *t)?; vm.w.st[at as usize + j] = x[0]; } } } Ok(())
}
/// La función de un programa que hay detrás de una referencia, por muchos que la hayan importado. Nada: es de JavaScript.
fn real(vm: &Vm, mut io: u32, mut f: u32) -> Option<(Rc<Inst>, u32)> { loop { let i = inst(vm, io)?; if f >= i.m.nimp { return Some((i.clone(), f)); } let Some(&W::Func(o, x)) = kind(vm, i.imps[f as usize]) else { return None }; (io, f) = (o.0, x); } }
/// Un rato del programa de arriba. Se llama con su llamada en lo alto de `vm.fr`.
pub fn step(vm: &mut Vm) -> R<Step> {
    let Some(a) = vm.w.acts.last_mut() else { return vm.te("no program") }; let (mut i, mut fr0, me) = (a.i.clone(), a.fr0, vm.fr.len() - 1); let wait = a.wait.take(); let mut out = a.out.take();
    let temps = vm.h.temps.len(); if let Some((at, sig)) = wait { let v = vm.st.pop().unwrap_or(V::Undef); land(vm, at, &sig, v)?; if rest(vm)? { return Ok(Step::Yield); } }
    loop {
        vm.h.temps.truncate(temps);
        let e = if let Some(f) = out.take() { Exit::Call(i.fref(f), vm.w.acts.last().map_or(0, |a| a.base)) } else if vm.w.fr.len() <= fr0 { Exit::Done } else {
            let (mut st, mut fr) = (std::mem::take(&mut vm.w.st), std::mem::take(&mut vm.w.fr)); 
            let mut lots: Vec<fly::Lot> = vec![]; let mut first = None; for (k, &m) in i.mems.iter().enumerate() { let b = if let Kind::Wasm(w) = vm.h.k(m) && let W::Mem(b, ..) = **w { b } else { m }; if k == 0 { first = Some((b, vec![])); } else { lots.push((b, vec![])); } } for (b, m) in first.iter_mut().chain(&mut lots) { swap(&mut vm.h, *b, m); }
            let was = std::mem::take(&mut vm.h.native); let e = fly::fly(&i, &mut st, &mut fr, fr0, first.as_mut().map_or(&mut [], |m| &mut m.1[..]), &mut lots, &mut vm.h, FUEL); vm.h.native = was;
            for (b, m) in first.iter_mut().chain(&mut lots) { swap(&mut vm.h, *b, m); } vm.w.st = st; vm.w.fr = fr; if let (Some(f), Exit::Tired | Exit::Grow(..)) = (vm.w.fr.last(), &e) { let top = f.base + i.m.ready(f.f).map_or(0, |b| b.nr as u32); if let Some(a) = vm.w.acts.last_mut() { a.top = top; } } e
        };
        match e {
            Exit::Done => { let Some(a) = vm.w.acts.pop() else { return vm.te("no program") }; let b = a.base as usize; if a.near { let Some(a) = vm.w.acts.last() else { return vm.te("no program") }; (i, fr0) = (a.i.clone(), a.fr0); if rest(vm)? { return Ok(Step::Yield); } continue; } return Ok(Step::Ret(match &a.sig.r[..] { [] => V::Undef, [t] => { let v = vm.w.st[b]; to_js(vm, v, *t)? } l => { let mut r = vec![]; for (j, t) in l.iter().enumerate() { let v = vm.w.st[b + j]; let v = to_js(vm, v, *t)?; vm.root(v); r.push(v); } vm.array(r) } })); }
            Exit::Tired => { vm.ticks = 0; if vm.pause()? { return Ok(Step::Yield); } }
            Exit::Call(r, at) => {
                let (io, fx) = ((r >> 32) as u32, r as u32); let Some(own) = inst(vm, io).cloned() else { return trap(vm, "bad function reference") }; let sig = own.m.sig(fx).clone();
                if io != i.me || fx >= i.m.nimp { let want = vm.w.fr.last().and_then(|f| { let o = i.m.ready(f.f)?.ops.get(f.pc as usize - 1)?; i.m.sigs.get(o.w() as usize) }); if want.is_none_or(|w| !sig.is(w.id)) { return trap(vm, "null function or function signature mismatch"); } }
                if let Some((to, f)) = real(vm, io, fx) {
                    // de otro programa: sus datos ya están donde los espera, y ahí dejará el resultado
                    if vm.w.acts.len() > 9000 { return vm.rg("Maximum call stack size exceeded"); } let b = match to.m.body(f) { Ok(b) => b, Err(e) => return Err(fail(vm, Pr::Compile, &e)) }; let top = at as usize + b.nr as usize; if top > LIM { return vm.rg("Maximum call stack size exceeded"); } vm.w.st[at as usize + b.np as usize..at as usize + b.nl as usize].fill(0);
                    if let Some(a) = vm.w.acts.last_mut() { a.top = at; } fr0 = vm.w.fr.len(); vm.w.fr.push(Fr { f, pc: 0, base: at }); vm.w.acts.push(Act { at: me, i: to.clone(), sig, fr0, base: at, top: top as u32, wait: None, out: None, near: true }); i = to; if rest(vm)? { return Ok(Step::Yield); } continue;
                }
                let f = own.imps.get(fx as usize).copied().unwrap_or(V::Undef);
                let n = sig.p.len(); if let Some(a) = vm.w.acts.last_mut() { a.top = at + width(&sig.p).max(width(&sig.r)) as u32; } vm.st.push(f); vm.st.push(V::Undef); for (j, &t) in sig.p.iter().enumerate() { let v = vm.w.st[at as usize + j]; let v = to_js(vm, v, t)?; vm.st.push(v); }
                if vm.begin(n, V::Undef)? { if let Some(a) = vm.w.acts.iter_mut().rev().find(|a| a.at == me) { a.wait = Some((at, sig)); } return Ok(Step::Frame); } let v = vm.st.pop().unwrap_or(V::Undef); land(vm, at, &sig, v)?; if rest(vm)? { return Ok(Step::Yield); }
            }
            Exit::Grow(k, n, at) => { let r = grow(vm, i.mems[i.mix[k as usize] as usize], n).unwrap_or(u32::MAX); vm.w.st[at as usize] = r as u64; } Exit::Trap(m) => return trap(vm, m), Exit::Deep => return vm.rg("Maximum call stack size exceeded"), Exit::Bad(m) => return trap(vm, &m),
            Exit::Throw(t, at) => { let t = i.tags[t as usize].clone(); let n = width(&t.sig.p); let v = vm.w.st[at as usize..at as usize + n].to_vec(); let o = make(vm, Pr::Exn, W::Exn(t, v)); return Err(V::Obj(o)); } Exit::Rethrow(NULL) => return trap(vm, "rethrowing null value"), Exit::Rethrow(v) => return Err(P::raw(v).v()),
        }
    }
}
/// Tras llamar fuera: ¿toca recoger memoria o ceder el paso?
fn rest(vm: &mut Vm) -> R<bool> { vm.ticks = vm.ticks.saturating_sub(1); if vm.ticks == 0 || vm.h.bytes > vm.h.gc_at { vm.pause() } else { Ok(false) } }
fn trap<X>(vm: &mut Vm, m: &str) -> R<X> { let e = fail(vm, Pr::Run, m); vm.w.trap = e; Err(e) }
/// Saca del montón los bytes de una memoria mientras se usan, o los devuelve.
fn swap(h: &mut Heap, b: O, m: &mut Vec<u8>) { if let Kind::Buf(b) = &mut h.m(b).k { std::mem::swap(&mut b.b, m); } }
/// Algo lanzado ha llegado a la llamada de un programa, la de arriba: ¿lo atrapa?
pub fn catches(vm: &mut Vm, e: V) -> bool {
    let me = vm.fr.len().wrapping_sub(1); while vm.w.acts.last().is_some_and(|a| a.at > me) { vm.w.acts.pop(); } loop { let Some(a) = vm.w.acts.last().filter(|a| a.at == me) else { return false }; let (i, fr0) = (a.i.clone(), a.fr0);
    let ex = match kind(vm, e) { Some(W::Exn(t, v)) => Some((t.clone(), v.clone())), _ => None }; if e != V::Empty && e != vm.w.trap { while vm.w.fr.len() > fr0 {
        let f = *vm.w.fr.last().unwrap(); if let Some(h) = i.m.ready(f.f).and_then(|b| fly::catcher(&b.hs, f.pc.saturating_sub(1), |t| ex.as_ref().is_some_and(|x| Rc::ptr_eq(&x.0, &i.tags[t as usize])))) {
            if let (Some(_), Some(x)) = (h.tag, &ex) { let at = (f.base + h.at as u32) as usize; vm.w.st[at..at + x.1.len()].copy_from_slice(&x.1); } if let Some(x) = h.x { vm.w.st[(f.base + x as u32) as usize] = P::new(e).bits(); }
            let go = h.go; if let Some(f) = vm.w.fr.last_mut() { f.pc = go; } if let Some(a) = vm.w.acts.last_mut() { a.wait = None; } return true;
        } vm.w.fr.pop();
    } } vm.w.fr.truncate(fr0); vm.w.acts.pop(); }
}

// ---------- memoria ----------
fn buf(vm: &Vm, m: O) -> O { if let Some(&W::Mem(b, ..)) = kind(vm, V::Obj(m)) { b } else { m } }
fn memory(vm: &mut Vm, l: Lim) -> R<O> { let n = l.min as usize * PAGE; if l.min > MEM_MAX as u64 || vm.room_buf(n).is_err() { return vm.rg("WebAssembly.Memory(): could not allocate memory"); } let b = block(vm, vec![0; n]); vm.root(V::Obj(b)); Ok(make(vm, Pr::Mem, W::Mem(b, l.max, l.big))) }
fn block(vm: &mut Vm, v: Vec<u8>) -> O { let p = vm.p.buf; let was = vm.h.bytes; let o = vm.h.alloc(super::bytes::block(v), Some(p)); vm.h.bytes = was + 64; o }
/// Hace crecer una memoria. El `ArrayBuffer` de antes se queda vacío, como manda la norma, y las páginas piden el nuevo.
fn grow(vm: &mut Vm, m: O, n: u32) -> Option<u32> {
    let Some(&W::Mem(b, max, _)) = kind(vm, V::Obj(m)) else { return None }; let max = max.unwrap_or(u64::MAX).min(MEM_MAX as u64) as u32; let Kind::Buf(v) = vm.h.k(b) else { return None }; let (len, cap) = (v.len(), v.capacity()); let was = (len / PAGE) as u32; let to = was.checked_add(n)?; if to > max { return None; } let size = to as usize * PAGE;
    let want = if size <= cap { cap } else { (size + if n > 0 { size / 8 } else { 0 }).min(max as usize * PAGE) }; if want > cap && vm.room_buf(want).is_err() { return None; } let Kind::Buf(v) = &mut vm.h.m(b).k else { return None }; let mut v = std::mem::take(&mut v.b);
    if size <= cap { v.resize(size, 0); } else { let mut w = vec![0u8; want]; for (a, b) in w.chunks_mut(4096).zip(v.chunks(4096)) { if b.iter().any(|x| *x != 0) { a[..b.len()].copy_from_slice(b); } } w.truncate(size); v = w; }   // lo que está a cero no se toca: así no gasta memoria de verdad
    if let Kind::Buf(x) = &mut vm.h.m(b).k { x.gone = true; } if vm.h.o(b).fl & BIG != 0 { vm.h.m(b).fl &= !BIG; vm.h.big -= cap; } let new = block(vm, v); if let Kind::Wasm(w) = &mut vm.h.m(m).k && let W::Mem(b, ..) = &mut **w { *b = new; } Some(was)
}

// ---------- arrancar un programa ----------
fn start(vm: &mut Vm, m: Rc<Module>, l: Vec<V>) -> R {
    let (mut imps, mut tabs, mut globs, mut tags, mut mems) = (vec![], vec![], vec![], vec![], vec![]); let gl = vm.w.protos.get(Pr::Link as usize).is_some();
    for (n, ((a, b, d), v)) in m.imports.iter().zip(l).enumerate() {
        let fits = |have: Lim, want: Lim| have.big == want.big && have.min >= want.min && want.max.is_none_or(|w| have.max.is_some_and(|h| h <= w)); let short = |v: &str| format!("WebAssembly.Instance(): Import #{n} \"{a}\" \"{b}\": {v}"); let mut err = String::new();
        match (*d, kind(vm, v)) {
            (Desc::Func(t), Some(&W::Func(i, f))) => { if !inst(vm, i.0).is_some_and(|i| i.m.sig(f).is(m.sigs[t as usize].id)) { err = short("imported function does not match the expected type"); } imps.push(v); } (Desc::Func(_), _) => { if !vm.callable(v) { err = short("function import requires a callable"); } imps.push(v); }
            (Desc::Tab(t, l), Some(W::Tab(x))) => { if x.t != t || !fits(Lim { min: x.el.borrow().len() as u64, max: x.max, big: x.big }, l) { err = short("table import has an incompatible type or size"); } tabs.push(x.clone()); } (Desc::Tab(..), _) => err = short("table import requires a WebAssembly.Table"),
            (Desc::Mem(l), Some(&W::Mem(b, max, big))) => { let now = base::raw(vm, V::Obj(b)).map_or(0, |b| b.len() / PAGE) as u64; if !fits(Lim { min: now, max, big }, l) { err = short(&format!("memory import has {now} pages which is smaller than the declared initial of {}, or an incompatible maximum", l.min)); } mems.extend(v.obj()); } (Desc::Mem(_), _) => err = short("memory import must be a WebAssembly.Memory object"),
            (Desc::Glob(t, m), Some(W::Glob(g))) => { if g.m != m || if m { g.t != t } else { !g.t.fits(t) } { err = short("imported global does not match the expected type or mutability"); } globs.push(g.clone()); }
            (Desc::Glob(t, m), _) => { let ok = match (t, v) { (T::I32 | T::F32 | T::F64, V::Num(_)) | (T::I64, V::Big(_)) => true, (T::Ref(_, h), _) => !h.is_exn() && from_js(vm, v, t).is_ok(), _ => false }; if m || !ok { err = short(if m { "imported mutable global must be a WebAssembly.Global object" } else { "global import must be a number, valid Wasm reference, or WebAssembly.Global object" }); } else { let v = from_js(vm, v, t)?; globs.push(Rc::new(Glob { t, m, v: Cell::new(v) })); } }
            (Desc::Tag(t), Some(W::Tag(x))) => { if x.sig.id != m.sigs[t as usize].id { err = short("imported tag does not match the expected type"); } tags.push(x.clone()); } (Desc::Tag(_), _) => err = short("tag import requires a WebAssembly.Tag"),
        } if !err.is_empty() { return Err(if gl { fail(vm, Pr::Link, &err) } else { vm.err(Er::Type, &err) }); }
    }
    let me = make(vm, Pr::Inst, W::Mod(m.clone())); vm.root(V::Obj(me)); let fref = |f: u32| (me.0 as u64) << 32 | f as u64;   // el objeto antes que el programa: las funciones se señalan con su número
    let sum = |vm: &mut Vm, e: &[_], globs: &[Rc<Glob>]| match gc::eval(&mut vm.h, &m, e, globs, &fref) { Ok(v) => { if let V::Obj(_) = P::raw(v[0]).v() { vm.root(P::raw(v[0]).v()); } Ok(v) } Err(e) => Err(fail(vm, Pr::Run, &format!("WebAssembly.Instance(): {e}"))) };
    for (g, e) in m.globs[globs.len()..].iter().zip(&m.ginit) { let v = sum(vm, e, &globs)?; globs.push(Rc::new(Glob { t: g.0, m: g.1, v: Cell::new(v) })); }
    for (t, l, e) in &m.tabs[m.ntab as usize..] { let v = match e { Some(e) => sum(vm, e, &globs)?[0], None => NULL }; let Some(t) = Tab::new(*t, *l, v) else { return vm.rg("WebAssembly.Instance(): Out of memory: Cannot allocate Wasm memory for new instance") }; tabs.push(t); } for &t in &m.tags[m.ntag as usize..] { tags.push(Rc::new(Tag { sig: m.sigs[t as usize].clone() })); }
    for &l in &m.mems[m.nmem as usize..] { mems.push(memory(vm, l)?); } let all = mems.clone(); let mut mix = vec![]; mems.clear(); for m in &all { let k = mems.iter().position(|x| x == m); mix.push(k.unwrap_or(mems.len()) as u16); if k.is_none() { mems.push(*m); } }
    let mut vals = vec![]; for e in &m.elems { let mut l = vec![]; if let Items::Exprs(x) = &e.items { for e in x { l.push(sum(vm, e, &globs)?[0]); } } vals.push(l); }
    let gone = RefCell::new((vec![false; m.elems.len()], vec![false; m.datas.len()])); let i = Rc::new(Inst { m: m.clone(), me: me.0, mems, mix, tabs, globs, tags, imps, gone, vals: RefCell::new(vals), seen: Default::default() }); if let Kind::Wasm(w) = &mut vm.h.m(me).k { **w = W::Inst(i.clone()); } let spot = |v: [u64; 2], big: bool| if big { u32::try_from(v[0]).unwrap_or(u32::MAX) } else { v[0] as u32 };
    for (n, e) in m.elems.iter().enumerate() { if let Some((t, at)) = &e.at { let at = spot(sum(vm, at, &i.globs)?, i.tabs[*t as usize].big); if !fly::init(&i, n, *t as usize, at, 0, e.items.len() as u32) { return Err(fail(vm, Pr::Run, "WebAssembly.Instance(): table initializer is out of bounds")); } } if e.at.is_some() || e.declared { i.drop_elem(n); } }
    for (n, d) in m.datas.iter().enumerate() { let Some((k, at)) = &d.at else { continue }; let at = spot(sum(vm, at, &i.globs)?, m.mems[*k as usize].big) as usize; let s = &m.src[d.r.0 as usize..d.r.1 as usize]; let b = buf(vm, all[*k as usize]); let ok = if let Kind::Buf(b) = &mut vm.h.m(b).k { b.get_mut(at..at + s.len()) } else { None }.map(|t| t.copy_from_slice(s)); if ok.is_none() { return Err(fail(vm, Pr::Run, &format!("WebAssembly.Instance(): data segment {n} is out of bounds"))); } i.gone.borrow_mut().1[n] = true; }
    // lo que exporta: nombres y valores seguidos; al final, la función de arranque
    let mut r = vec![V::Obj(me)]; let mut made: Vec<(u8, u32, V)> = vec![]; for (n, k, x) in &m.exports {
        let s = vm.new_str(n); let v = if *k == 0 { func(vm, fref(*x))? } else if *k == 2 { V::Obj(all[*x as usize]) } else if let Some(o) = made.iter().find(|o| (o.0, o.1) == (*k, *x)) { o.2 } else {
            let v = match k { 1 => { let t = i.tabs[*x as usize].clone(); shared(vm, |w| matches!(w, W::Tab(o) if Rc::ptr_eq(o, &t)), &m, *k, *x).unwrap_or_else(|| make(vm, Pr::Tab, W::Tab(t))) } 3 => { let g = i.globs[*x as usize].clone(); shared(vm, |w| matches!(w, W::Glob(o) if Rc::ptr_eq(o, &g)), &m, *k, *x).unwrap_or_else(|| make(vm, Pr::Glob, W::Glob(g))) } _ => { let t = i.tags[*x as usize].clone(); shared(vm, |w| matches!(w, W::Tag(o) if Rc::ptr_eq(o, &t)), &m, *k, *x).unwrap_or_else(|| make(vm, Pr::Tag, W::Tag(t))) } };
            made.push((*k, *x, V::Obj(v))); V::Obj(v) }; r.push(s); r.push(v); }
    let f = match m.start { Some(f) => func(vm, fref(f))?, None => V::Undef }; r.push(f); Ok(vm.array(r))
}
/// Si lo que se exporta vino de fuera, el mismo objeto que se dio.
fn shared(vm: &Vm, is: impl Fn(&W) -> bool, m: &Module, k: u8, x: u32) -> Option<O> { let n = match k { 1 => m.ntab as usize, 3 => m.globs.len() - m.ginit.len(), _ => m.ntag as usize }; if x as usize >= n { return None; } vm.h.objs.iter().position(|o| matches!(&o.k, Kind::Wasm(w) if is(w))).map(|i| O(i as u32)) }

// ---------- lo que usa `pagina.js` ----------
fn ty(vm: &mut Vm, v: V) -> R<T> { let s = vm.text(v)?; Ok(match &s[..] { "i32" => T::I32, "i64" => T::I64, "f32" => T::F32, "f64" => T::F64, "v128" => T::V128, "anyfunc" => T::FUNC, s => match types::named(s) { Some(t) => t, None => return vm.te(format!("'{s}' is not a WebAssembly type")) } }) }
/// Un número entero de 32 bits sin signo, o un error.
fn num(vm: &mut Vm, v: V, what: &str) -> R<u32> { let n = vm.to_num(v)?; if !n.is_finite() || n.trunc() < 0. || n > u32::MAX as f64 { return vm.te(format!("{what} must be convertible to a valid number")); } Ok(n as u32) }
/// Un sitio o una cantidad, de 32 bits o de 64 (que vienen como `BigInt`).
fn place(vm: &mut Vm, v: V, big: bool, what: &str) -> R<u64> { if !big { return Ok(num(vm, v, what)? as u64); } let b = vm.to_big(v)?; let n = long(&b); if b.wrap(64, false).ser() != b.ser() { return vm.te(format!("{what} must be convertible to a valid number")); } Ok(n) }
/// La medida de una tabla o memoria nueva: lo mínimo, lo máximo y de cuántos bits son sus direcciones, desde el dato `i`. `top`: lo más que se admite de cada clase.
fn lim(vm: &mut Vm, a: super::A, i: usize, top: [u64; 2]) -> R<Lim> {
    let (x, y, z) = (vm.a(a, i), vm.a(a, i + 1), vm.a(a, i + 2)); let big = z != V::Undef && match &vm.text(z)?[..] { "i32" => false, "i64" => true, s => return vm.te(format!("Property 'address' must be 'i32' or 'i64', not '{s}'")) }; if x == V::Undef { return vm.te("Property 'initial' is required"); }
    let min = place(vm, x, big, "Property 'initial'")?; let max = if y == V::Undef { None } else { Some(place(vm, y, big, "Property 'maximum'")?) }; let t = top[big as usize]; if min > t || max.is_some_and(|m| m < min || m > t) { return vm.rg("WebAssembly limits are out of range"); } Ok(Lim { min, max, big })
}
fn read(vm: &mut Vm, v: V, all: bool) -> R<Result<Module, String>> { let Some(b) = base::raw(vm, v) else { return vm.te("Argument 0 must be a buffer source") }; if b.is_empty() { return Ok(bad("BufferSource argument is empty")); } let b: Rc<[u8]> = b.into(); let all = all || b.len() < 1 << 17; Ok(Module::new(b, all)) }
/// Rellena lo que falte de un valor inicial: `undefined` es cero o nulo.
fn first(vm: &mut Vm, v: V, t: T) -> R<[u64; 2]> { if v == V::Undef { return Ok(match t { T::EXT => [P::new(v).bits(), 0], T::Ref(true, _) => [NULL, 0], T::Ref(..) => return vm.te("a non-nullable reference needs a value"), _ => [0, 0] }); } from_js(vm, v, t) }

pub const NATIVE: &[(&str, u8, Nf)] = &[
    ("wasm", 1, |vm, _, a| { let l = vm.a(a, 0); let l = vm.list(l)?; vm.w.protos = l.iter().filter_map(|v| v.obj()).collect(); Ok(V::Undef) }),
    ("wtest", 1, |vm, _, a| { let v = vm.a(a, 0); let small = base::raw(vm, v).is_some_and(|b| b.len() < 4 << 20); let r = read(vm, v, small)?; Ok(V::Bool(r.is_ok())) }),
    ("wmod", 2, |vm, _, a| { let (v, w) = (vm.a(a, 0), vm.a(a, 1)); let w = vm.text(w)?; if vm.w.off { return Err(fail(vm, Pr::Compile, &format!("WebAssembly.{w}(): Refused to compile or instantiate WebAssembly module because 'unsafe-eval' is not an allowed source of script in the following Content Security Policy directive"))); } match read(vm, v, false)? { Ok(m) => { vm.h.bytes += m.src.len().min(8 << 20); Ok(V::Obj(make(vm, Pr::Mod, W::Mod(Rc::new(m))))) } Err(e) => Err(fail(vm, Pr::Compile, &format!("WebAssembly.{w}(): {e}"))) } }),
    ("wlist", 2, |vm, _, a| { let v = vm.a(a, 0); let m = get!(vm, v, W::Mod(m) => m.clone(), "Module"); let mut r = vec![]; if vm.truthy(vm.a(a, 1)) { for (a, b, d) in &m.imports { for s in [a, b, d.name()] { r.push(vm.new_str(s)); } } } else { for (n, k, _) in &m.exports { r.push(vm.new_str(n)); r.push(vm.new_str(["function", "table", "memory", "global", "tag"][*k as usize])); } } Ok(vm.array(r)) }),
    ("wsrc", 1, |vm, _, a| { let v = vm.a(a, 0); let Some(W::Mod(m)) = kind(vm, v) else { return Ok(V::Undef) }; let m = m.clone(); Ok(base::bytes(vm, &m.src)) }),
    ("wextra", 2, |vm, _, a| { let (v, n) = (vm.a(a, 0), vm.a(a, 1)); let n = vm.text(n)?; let m = get!(vm, v, W::Mod(m) => m.clone(), "Module"); let mut r = vec![]; for (_, a, b) in m.customs.iter().filter(|c| c.0 == n) { let p = vm.p.buf; r.push(V::Obj(vm.h.alloc(super::bytes::block(m.src[*a as usize..*b as usize].to_vec()), Some(p)))); } Ok(vm.array(r)) }),
    ("winst", 2, |vm, _, a| { let (v, l) = (vm.a(a, 0), vm.a(a, 1)); let m = get!(vm, v, W::Mod(m) => m.clone(), "Module"); let l = vm.list(l)?; start(vm, m, l) }),
    ("wmem", 2, |vm, _, a| { let l = lim(vm, a, 0, PAGES)?; Ok(V::Obj(memory(vm, l)?)) }), ("wbuf", 1, |vm, _, a| { let v = vm.a(a, 0); Ok(V::Obj(get!(vm, v, W::Mem(b, ..) => *b, "Memory"))) }),
    ("wgrow", 2, |vm, _, a| { let (v, n) = (vm.a(a, 0), vm.a(a, 1)); let big = get!(vm, v, W::Mem(.., big) => *big, "Memory"); let n = place(vm, n, big, "Argument 0")?; let Some(o) = v.obj() else { return Ok(V::Undef) }; match grow(vm, o, n.min(u32::MAX as u64) as u32) { Some(n) => Ok(size(vm, n as usize, big)), None => vm.rg("WebAssembly.Memory.grow(): Maximum memory size exceeded") } }),
    ("wtab", 4, |vm, _, a| { let t = vm.a(a, 0); let t = ty(vm, t)?; if !t.is_ref() { return vm.te("WebAssembly.Table(): Descriptor property 'element' must be a WebAssembly reference type"); } let l = lim(vm, a, 1, [u32::MAX as u64, u64::MAX])?; let v = vm.a(a, 4); let v = first(vm, v, t)?[0]; let Some(t) = Tab::new(t, l, v) else { return vm.rg("WebAssembly.Table(): could not allocate table") }; Ok(V::Obj(make(vm, Pr::Tab, W::Tab(t)))) }),
    ("wtlen", 1, |vm, _, a| { let v = vm.a(a, 0); let (n, big) = get!(vm, v, W::Tab(t) => (t.el.borrow().len(), t.big), "Table"); Ok(size(vm, n, big)) }),
    ("wtget", 2, |vm, _, a| { let (v, n) = (vm.a(a, 0), vm.a(a, 1)); let t = get!(vm, v, W::Tab(t) => t.clone(), "Table"); let n = place(vm, n, t.big, "Argument 0")?.min(u32::MAX as u64) as u32; let v = t.el.borrow().get(n as usize).copied(); match v { Some(v) => to_js(vm, v, t.t), None => vm.rg(format!("WebAssembly.Table.get(): invalid address {n} in {} table of size {}", t.t.name(), t.el.borrow().len())) } }),
    ("wtset", 4, |vm, _, a| { let (v, n, x) = (vm.a(a, 0), vm.a(a, 1), vm.a(a, 2)); let t = get!(vm, v, W::Tab(t) => t.clone(), "Table"); let n = place(vm, n, t.big, "Argument 0")?.min(u32::MAX as u64) as u32; let x = if vm.truthy(vm.a(a, 3)) { from_js(vm, x, t.t)? } else { first(vm, x, t.t)? }[0]; let ok = t.el.borrow_mut().get_mut(n as usize).map(|e| *e = x); if ok.is_none() { return vm.rg(format!("WebAssembly.Table.set(): invalid address {n} in {} table of size {}", t.t.name(), t.el.borrow().len())); } Ok(V::Undef) }),
    ("wtgrow", 3, |vm, _, a| { let (v, n, x) = (vm.a(a, 0), vm.a(a, 1), vm.a(a, 2)); let t = get!(vm, v, W::Tab(t) => t.clone(), "Table"); let n = place(vm, n, t.big, "Argument 0")?.min(u32::MAX as u64) as u32; let x = first(vm, x, t.t)?[0]; match t.grow(n, x) { Some(n) => Ok(size(vm, n as usize, t.big)), None => vm.rg(format!("WebAssembly.Table.grow(): failed to grow table by {n}")) } }),
    ("wglob", 3, |vm, _, a| { let (t, m, v) = (vm.a(a, 0), vm.a(a, 1), vm.a(a, 2)); let t = ty(vm, t)?; if t == T::V128 { return vm.te("WebAssembly.Global(): type v128 is not allowed here"); } let m = vm.truthy(m); let v = first(vm, v, t)?; Ok(V::Obj(make(vm, Pr::Glob, W::Glob(Rc::new(Glob { t, m, v: Cell::new(v) }))))) }),
    ("wgget", 1, |vm, _, a| { let v = vm.a(a, 0); let g = get!(vm, v, W::Glob(g) => g.clone(), "Global"); to_js(vm, g.v.get()[0], g.t) }), ("wgset", 2, |vm, _, a| { let (v, x) = (vm.a(a, 0), vm.a(a, 1)); let g = get!(vm, v, W::Glob(g) => g.clone(), "Global"); if !g.m { return vm.te("set WebAssembly.Global.value: Can't set the value of an immutable global."); } let x = from_js(vm, x, g.t)?; g.v.set(x); Ok(V::Undef) }),
    ("wtag", 1, |vm, _, a| { let l = vm.a(a, 0); let l = vm.list(l)?; let mut p = vec![]; for v in l { p.push(ty(vm, v)?); } match types::func(p, vec![]) { Ok(sig) => Ok(V::Obj(make(vm, Pr::Tag, W::Tag(Rc::new(Tag { sig }))))), Err(e) => vm.rg(e) } }),
    ("wexn", 2, |vm, _, a| { let (t, l) = (vm.a(a, 0), vm.a(a, 1)); let t = get!(vm, t, W::Tag(t) => t.clone(), "Tag"); let l = vm.list(l)?; if l.len() != t.sig.p.len() { return vm.te("Number of exception values does not match signature length"); } let mut r = vec![]; for (v, &t) in l.into_iter().zip(&t.sig.p) { r.push(from_js(vm, v, t)?[0]); } Ok(V::Obj(make(vm, Pr::Exn, W::Exn(t, r)))) }),
    ("wis", 2, |vm, _, a| { let (e, t) = (vm.a(a, 0), vm.a(a, 1)); let t = get!(vm, t, W::Tag(t) => t.clone(), "Tag"); Ok(V::Bool(get!(vm, e, W::Exn(x, _) => Rc::ptr_eq(x, &t), "Exception"))) }),
    ("wpart", 3, |vm, _, a| { let (e, t, n) = (vm.a(a, 0), vm.a(a, 1), vm.a(a, 2)); let t = get!(vm, t, W::Tag(t) => t.clone(), "Tag"); let n = num(vm, n, "Index")? as usize; let v = get!(vm, e, W::Exn(x, v) => Rc::ptr_eq(x, &t).then(|| t.sig.p.get(n).map(|_| v[width(&t.sig.p[..n])])), "Exception"); match v { None => vm.te("First argument does not match the exception tag"), Some(None) => vm.rg("Index out of range"), Some(Some(v)) => to_js(vm, v, t.sig.p[n]) } }),
];
