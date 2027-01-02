//! Promesas, `async`/`await` y generadores asíncronos.
use super::heap::*;
use super::run::{Cs, Out};
use super::{A, Vm};

/// Qué hacer con el resultado de una reacción: nada, otra promesa, unas funciones `resolve`/`reject` ajenas, o seguir una función parada.
#[derive(Clone, Copy, PartialEq)] pub enum Cap { None, Prom(O), Fns(V, V, V), Co(O) }
pub struct Prom { /** 0 pendiente, 1 cumplida, 2 rechazada */ pub state: u8, pub v: V, reacts: Vec<(V, V, Cap)>, pub handled: bool, /** cambia al resolverse: las funciones viejas dejan de valer */ turn: u32 }
pub enum Job { React { f: V, v: V, ok: bool, cap: Cap }, Resume(O, bool, V), Then(O, V, V), Call(V) }
impl Cap { pub fn each(&self, f: &mut dyn FnMut(V)) { match *self { Cap::Prom(o) | Cap::Co(o) => f(V::Obj(o)), Cap::Fns(a, b, c) => { f(a); f(b); f(c); } Cap::None => {} } } }
impl Prom { pub fn each(&self, f: &mut dyn FnMut(V)) { f(self.v); for r in &self.reacts { f(r.0); f(r.1); r.2.each(f); } } }
impl Job { pub fn each(&self, f: &mut dyn FnMut(V)) { match self { Job::React { f: x, v, cap, .. } => { f(*x); f(*v); cap.each(f); } Job::Resume(o, _, v) => { f(V::Obj(*o)); f(*v); } Job::Then(o, a, b) => { f(V::Obj(*o)); f(*a); f(*b); } Job::Call(v) => f(*v) } } }

impl Vm {
    pub fn new_promise(&mut self) -> O { let p = self.p.promise; self.promise_with(p) }
    fn promise_with(&mut self, p: O) -> O { self.h.alloc(Kind::Promise(Box::new(Prom { state: 0, v: V::Undef, reacts: vec![], handled: false, turn: 0 })), Some(p)) }
    fn prom(&mut self, p: O) -> Option<&mut Prom> { if let Kind::Promise(x) = &mut self.h.m(p).k { Some(x) } else { None } }
    fn settle(&mut self, p: O, v: V, state: u8) { let Some(x) = self.prom(p) else { return }; if x.state != 0 { return; } x.state = state; x.v = v; x.turn += 1; let (l, handled) = (std::mem::take(&mut x.reacts), x.handled); if state == 2 && !handled { self.unhandled.push(p); } for (a, b, cap) in l { self.react(a, b, cap, state, v); } }
    fn react(&mut self, a: V, b: V, cap: Cap, state: u8, v: V) { self.micro.push_back(if let Cap::Co(c) = cap { Job::Resume(c, state == 1, v) } else { Job::React { f: if state == 1 { a } else { b }, v, ok: state == 1, cap } }); }
    pub fn reject(&mut self, p: O, e: V) { self.settle(p, e, 2); }
    pub fn resolve(&mut self, p: O, v: V) {
        if let Some(x) = self.prom(p) { x.turn += 1; } let V::Obj(o) = v else { return self.settle(p, v, 1) }; if o == p { let e = self.err(super::obj::Er::Type, "Chaining cycle detected for promise"); return self.reject(p, e); }
        match self.geto(o, k::then) { Err(e) => self.reject(p, e), Ok(t) if self.callable(t) => self.micro.push_back(Job::Then(p, v, t)), _ => self.settle(p, v, 1) }
    }
    /// Funciones `resolve` y `reject` de una promesa: solo vale la primera llamada.
    fn resolvers(&mut self, p: O) -> (V, V) { let turn = V::Num(self.prom(p).map_or(0, |x| x.turn) as f64); (self.data(res_fn, vec![V::Obj(p), turn, V::Bool(true)]), self.data(res_fn, vec![V::Obj(p), turn, V::Bool(false)])) }
    pub fn then(&mut self, p: O, a: V, b: V, cap: Cap) { let Some(x) = self.prom(p) else { return }; x.handled = true; let (state, v) = (x.state, x.v); if state == 0 { x.reacts.push((a, b, cap)); } else { self.react(a, b, cap, state, v); } }
    pub fn await_on(&mut self, v: V, co: O) -> R<()> { let V::Obj(o) = v else { self.micro.push_back(Job::Resume(co, true, v)); return Ok(()) }; let p = if matches!(self.h.k(o), Kind::Promise(_)) && self.geto(o, k::constructor)? == self.p.promise_c { o } else { let p = self.new_promise(); self.resolve(p, v); p }; self.then(p, V::Undef, V::Undef, Cap::Co(co)); Ok(()) }
    /// Capacidad de promesa para un constructor cualquiera.
    fn cap(&mut self, c: V) -> R<(V, Cap)> {
        if c == self.p.promise_c { let p = self.new_promise(); return Ok((V::Obj(p), Cap::Prom(p))); } let hold = self.array(vec![V::Undef, V::Undef]); let ex = self.data_n(2, |vm, _, a| { let h = vm.slot(0); let V::Obj(h) = h else { return Ok(V::Undef) }; let (x, y) = (vm.a(a, 0), vm.a(a, 1)); if vm.arr(h).iter().any(|v| *v != V::Undef) { return vm.te("Promise executor has already been invoked"); } if let Kind::Array(v) = &mut vm.h.m(h).k { v.set(0, x); v.set(1, y); } Ok(V::Undef) }, vec![hold]);
        let p = self.construct(c, &[ex], c)?; let V::Obj(h) = hold else { return self.te("promise") }; let (a, b) = (self.arr(h)[0], self.arr(h)[1]); if !self.callable(a) || !self.callable(b) { return self.te("Promise resolve or reject function is not callable"); } Ok((p, Cap::Fns(p, a, b)))
    }
    /// Entrega un resultado. Solo puede fallar con las funciones de una página.
    pub fn cap_done(&mut self, c: Cap, r: R) -> R<()> { match (c, r) { (Cap::Prom(p), Ok(v)) => self.resolve(p, v), (Cap::Prom(p), Err(e)) => self.reject(p, e), (Cap::Fns(_, a, _), Ok(v)) => { self.call(a, V::Undef, &[v])?; } (Cap::Fns(_, _, b), Err(e)) => { self.call(b, V::Undef, &[e])?; } (_, Err(e)) => self.uncaught(e), _ => {} } Ok(()) }
    pub fn promise_resolve(&mut self, c: V, v: V) -> R { if let V::Obj(o) = v { if matches!(self.h.k(o), Kind::Promise(_)) { let k = self.geto(o, k::constructor)?; if k == c { return Ok(v); } } } let (p, cap) = self.cap(c)?; self.root(p); self.cap_done(cap, Ok(v))?; Ok(p) }
    /// Empieza un trabajo; el que pueda pararse a medias se deja montado para `run`.
    pub fn start_job(&mut self, j: Job) {
        match j {
            Job::React { f, v, ok, cap } => if self.callable(f) { self.cont = cap; self.start(f, V::Undef, &[v]); } else { self.native_top(|vm| { let _ = vm.cap_done(cap, if ok { Ok(v) } else { Err(v) }); }) },
            Job::Resume(co, ok, v) => { let Kind::Co(_) = self.h.k(co) else { return }; if self.agen_owner(co) { self.native_top(|vm| { let r = vm.resume(co, if ok { 0 } else { 2 }, v); vm.agen_after(co, r); vm.agen_run(co); }); return; } self.cont = Cap::None; let r = self.wake(co, if ok { 0 } else { 2 }, v); match r { Ok(()) => self.go(), Err(e) => { let r = self.fail(0, e); self.landed(r); } } }
            Job::Then(p, v, t) => { let (a, b) = self.resolvers(p); self.native_top(|vm| { vm.root(a); vm.root(b); if let Err(e) = vm.call(t, v, &[a, b]) { let _ = vm.call(b, V::Undef, &[e]); } }) }
            Job::Call(f) => { self.cont = Cap::None; self.start(f, V::Undef, &[]) }
        }
    }

    // ---------- generadores asíncronos ----------
    fn agen_owner(&self, co: O) -> bool { matches!(self.h.k(co), Kind::Co(c) if c.asy) }
    fn agen_next(&mut self, this: V, mode: u8, v: V) -> R {
        let p = self.new_promise(); let V::Obj(g) = this else { return self.agen_bad(p) }; let Kind::Co(c) = &mut self.h.m(g).k else { return self.agen_bad(p) }; if !c.asy { return self.agen_bad(p); }
        c.q.push_back((mode, v, p)); if !matches!(c.state, Cs::Running | Cs::Waiting | Cs::Drain) { self.agen_run(g); } Ok(V::Obj(p))
    }
    fn agen_bad(&mut self, p: O) -> R { let e = self.err(super::obj::Er::Type, "next method called on incompatible receiver"); self.reject(p, e); Ok(V::Obj(p)) }
    fn agen_pop(&mut self, g: O) -> Option<O> { if let Kind::Co(c) = &mut self.h.m(g).k { c.q.pop_front().map(|q| q.2) } else { None } }
    fn agen_state(&mut self, g: O, s: Cs) { if let Kind::Co(c) = &mut self.h.m(g).k { c.state = s; } }
    fn agen_run(&mut self, g: O) {
        loop {
            let Kind::Co(c) = &mut self.h.m(g).k else { return }; if matches!(c.state, Cs::Running | Cs::Waiting | Cs::Drain) { return; } let Some(&(mode, v, p)) = c.q.front() else { return };
            if c.state == Cs::Start && mode != 0 { c.state = Cs::Done; c.fr = None; c.stack = Vals::default(); }
            if c.state == Cs::Done {
                match mode { 0 => { c.q.pop_front(); let r = self.iter_res(V::Undef, true); self.resolve(p, r); } 2 => { c.q.pop_front(); self.reject(p, v); }
                    // un `return` espera su valor; los que haya detrás, a él
                    _ => { c.state = Cs::Drain; let pc = self.p.promise_c; match self.promise_resolve(pc, v) { Ok(V::Obj(q)) => { let f = self.data(agen_end, vec![V::Obj(g), V::Bool(true)]); let n = self.data(agen_end, vec![V::Obj(g), V::Bool(false)]); self.then(q, f, n, Cap::None); return; } Ok(_) => return, Err(e) => { self.agen_state(g, Cs::Done); self.agen_pop(g); self.reject(p, e); } } } } continue;
            }
            let r = self.resume(g, mode, v); self.agen_after(g, r);
        }
    }
    fn agen_after(&mut self, g: O, r: R<(V, Out)>) {
        match r { Ok((_, Out::Await)) => {} Ok((v, o)) => { if let Some(p) = self.agen_pop(g) { let r = self.iter_res(v, o == Out::Ret); self.resolve(p, r); } } Err(e) => { self.agen_state(g, Cs::Done); if let Some(p) = self.agen_pop(g) { self.reject(p, e); } } }
    }
    pub fn async_iter(&mut self, v: V) -> R {
        let f = self.get(v, k::s_asyncIterator)?; if !f.nullish() { let i = self.call(f, v, &[])?; let V::Obj(_) = i else { return self.te("Result of the Symbol.asyncIterator method is not an object") }; self.root(i); let n = self.get(i, k::next)?; return Ok(self.it(Iter::Gen(i, n, false))); }
        let f = self.get(v, k::s_iterator)?; if !self.callable(f) { let s = self.show(v); return self.te(format!("{} is not async iterable", if s.len() > 60 { "object" } else { &s })); } let i = self.call(f, v, &[])?; let V::Obj(_) = i else { return self.te("Result of the Symbol.iterator method is not an object") }; self.root(i); let n = self.get(i, k::next)?; Ok(self.it(Iter::Async(i, n)))
    }
    pub fn next_async(&mut self, it: V) -> R { let V::Obj(o) = it else { return Ok(V::Undef) }; let Kind::Iter(b) = self.h.k(o) else { return Ok(V::Undef) }; match **b { Iter::Gen(g, n, _) => self.call(n, g, &[]), Iter::Async(g, n) => self.from_sync(g, n, 0, None), _ => Ok(V::Undef) } }
    /// Una petición a un iterador corriente desde uno asíncrono: 0 `next`, 1 `return`, 2 `throw`. Da siempre una promesa.
    pub fn from_sync(&mut self, g: V, n: V, mode: u8, v: Option<V>) -> R {
        let p = self.new_promise(); self.root(V::Obj(p)); let r = self.sync_step(p, g, n, mode, v); match r { Ok(()) => {} Err(V::Empty) => return Err(V::Empty), Err(e) => self.reject(p, e) } Ok(V::Obj(p))
    }
    fn sync_step(&mut self, p: O, g: V, n: V, mode: u8, v: Option<V>) -> R<()> {
        let f = match mode { 0 => n, 1 => self.get(g, k::return_)?, _ => self.get(g, k::throw)? }; let it = self.it(Iter::Gen(g, n, false)); self.root(it);
        if mode > 0 && f.nullish() { if mode == 1 { let r = self.iter_res(v.unwrap_or(V::Undef), true); self.resolve(p, r); return Ok(()); } self.iter_close(it, false)?; return self.te("The iterator does not provide a 'throw' method"); }
        let r = self.call(f, g, v.as_slice())?; if r.obj().is_none() { return self.te("Iterator result is not an object"); } self.root(r); let d = self.get(r, k::done)?; let d = self.truthy(d); let x = self.get(r, k::value)?; let close = !d && mode != 1;
        let c = self.p.promise_c; let q = match self.promise_resolve(c, x) { Ok(q) => q, Err(e) => { if close && e != V::Empty { self.root(e); self.iter_close(it, true)?; } return Err(e); } }; let V::Obj(q) = q else { return Ok(()) };
        let ok = self.data(|vm, _, a| { let v = vm.a(a, 0); let d = vm.slot(0) == V::Bool(true); Ok(vm.iter_res(v, d)) }, vec![V::Bool(d)]); let no = if close { self.data(|vm, _, a| { let it = vm.slot(0); vm.iter_close(it, true)?; Err(vm.a(a, 0)) }, vec![it]) } else { V::Undef }; self.then(q, ok, no, Cap::Prom(p)); Ok(())
    }

    /// Una promesa de lo que dé `r` cuando llegue, pasado por `f`.
    pub fn promised(&mut self, r: R, f: Nf) -> R {
        let p = self.new_promise(); let c = self.p.promise_c; let f = self.data(f, vec![]); match r.and_then(|v| self.promise_resolve(c, v)) { Ok(V::Obj(q)) => self.then(q, f, V::Undef, Cap::Prom(p)), Ok(_) => {} Err(V::Empty) => return Err(V::Empty), Err(e) => self.reject(p, e) } Ok(V::Obj(p))
    }

    // ---------- lo que ve la página ----------
    pub fn init_promise(&mut self) {
        let (c, p) = self.class("Promise", 1, |vm, _, a| {
            if vm.nt == V::Undef { return vm.te("Promise constructor cannot be invoked without 'new'"); } let ex = vm.a(a, 0); if !vm.callable(ex) { let s = vm.show(ex); return vm.te(format!("Promise resolver {s} is not a function")); }
            let d = vm.p.promise; let pr = vm.new_proto(d)?; let p = vm.promise_with(pr); let (x, y) = vm.resolvers(p); if let Err(e) = vm.call(ex, V::Undef, &[x, y]) { if e == V::Empty { return Err(e); } vm.call(y, V::Undef, &[e])?; } Ok(V::Obj(p))
        }, None); self.p.promise = p; self.p.promise_c = V::Obj(c); self.species(c);
        self.defs(p, &[("then", 2, |vm, this, a| {
            let V::Obj(p) = this else { return vm.te("Promise.prototype.then called on incompatible receiver") }; if !matches!(vm.h.k(p), Kind::Promise(_)) { return vm.te("Promise.prototype.then called on incompatible receiver"); }
            let c = vm.species_of(p, vm.p.promise_c)?; let (r, cap) = vm.cap(c)?; let (x, y) = (vm.a(a, 0), vm.a(a, 1)); vm.then(p, x, y, cap); Ok(r) }),
            ("catch", 1, |vm, this, a| { let f = vm.a(a, 0); vm.method(this, "then", &[V::Undef, f]) }),
            ("finally", 1, |vm, this, a| { let V::Obj(o) = this else { return vm.te("Promise.prototype.finally called on a non-object") }; let c = vm.species_of(o, vm.p.promise_c)?; let f = vm.a(a, 0); if !vm.callable(f) { return vm.method(this, "then", &[f, f]); } let x = vm.data(fin_fn, vec![f, V::Bool(true), c]); let y = vm.data(fin_fn, vec![f, V::Bool(false), c]); vm.method(this, "then", &[x, y]) })]); self.tag(p, "Promise");
        self.defs(c, &[("resolve", 1, |vm, this, a| { if this.obj().is_none() { return vm.te("PromiseResolve called on non-object"); } let v = vm.a(a, 0); vm.promise_resolve(this, v) }), ("reject", 1, |vm, this, a| { let v = vm.a(a, 0); let (p, cap) = vm.cap(this)?; vm.cap_done(cap, Err(v))?; Ok(p) }), ("withResolvers", 0, |vm, this, _| { let (p, cap) = vm.cap(this)?; let (x, y) = match cap { Cap::Prom(p) => vm.resolvers(p), Cap::Fns(_, a, b) => (a, b), _ => (V::Undef, V::Undef) }; let o = vm.obj(); vm.field(o, k::promise, p); vm.field(o, k::resolve, x); vm.field(o, k::reject, y); Ok(V::Obj(o)) }),
            ("all", 1, |vm, this, a| combine(vm, this, a, 0)), ("allSettled", 1, |vm, this, a| combine(vm, this, a, 1)), ("any", 1, |vm, this, a| combine(vm, this, a, 2)), ("race", 1, |vm, this, a| combine(vm, this, a, 3)), ("allKeyed", 1, |vm, this, a| combine(vm, this, a, 4)), ("allSettledKeyed", 1, |vm, this, a| combine(vm, this, a, 5)), ("try", 1, |vm, this, a| { let f = vm.a(a, 0); let l = vm.args(a); if this.obj().is_none() { return vm.te("Promise.try called on non-object"); } match vm.call(f, V::Undef, l.get(1..).unwrap_or(&[])) { Ok(v) => vm.promise_resolve(this, v), Err(V::Empty) => Err(V::Empty), Err(e) => { vm.root(e); let (p, cap) = vm.cap(this)?; vm.cap_done(cap, Err(e))?; Ok(p) } } })]);
        let ag = self.p.agen; self.defs(ag, &[("next", 1, |vm, this, a| { let v = vm.a(a, 0); vm.agen_next(this, 0, v) }), ("return", 1, |vm, this, a| { let v = vm.a(a, 0); vm.agen_next(this, 1, v) }), ("throw", 1, |vm, this, a| { let v = vm.a(a, 0); vm.agen_next(this, 2, v) })]); self.tag(ag, "AsyncGenerator");
    }
}
/// Termina la espera del valor de un `return` a un generador asíncrono que ya había acabado.
fn agen_end(vm: &mut Vm, _: V, a: A) -> R { let (V::Obj(g), ok) = (vm.slot(0), vm.slot(1) == V::Bool(true)) else { return Ok(V::Undef) }; let v = vm.a(a, 0); vm.agen_state(g, Cs::Done); if let Some(p) = vm.agen_pop(g) { if ok { let r = vm.iter_res(v, true); vm.resolve(p, r); } else { vm.reject(p, v); } } vm.agen_run(g); Ok(V::Undef) }
fn res_fn(vm: &mut Vm, _: V, a: A) -> R { let (p, t, ok) = (vm.slot(0), vm.slot(1), vm.slot(2)); let V::Obj(p) = p else { return Ok(V::Undef) }; let v = vm.a(a, 0); if vm.prom(p).is_none_or(|x| V::Num(x.turn as f64) != t) { return Ok(V::Undef); } if ok == V::Bool(true) { vm.resolve(p, v); } else { if let Some(x) = vm.prom(p) { x.turn += 1; } vm.reject(p, v); } Ok(V::Undef) }
fn fin_fn(vm: &mut Vm, _: V, a: A) -> R { let (f, ok) = (vm.slot(0), vm.slot(1)); let v = vm.a(a, 0); let r = vm.call(f, V::Undef, &[])?; let c = vm.slot(2); let p = vm.promise_resolve(c, r)?; let g = vm.data_n(0, |vm, _, _| { let v = vm.slot(0); if vm.slot(1) == V::Bool(true) { Ok(v) } else { Err(v) } }, vec![v, ok]); vm.method(p, "then", &[g]) }
/// all, allSettled, any, race, allKeyed y allSettledKeyed. El estado compartido va en un array: [valores, cuántos faltan, resolve, reject, claves].
fn combine(vm: &mut Vm, c: V, a: A, mode: u8) -> R {
    let (p, cap) = vm.cap(c)?; let list = vm.a(a, 0); let keyed = mode > 3; let mode = match mode { 4 => 0, 5 => 1, m => m };
    let r = (|| -> R<()> {
        let (res, rej) = match cap { Cap::Prom(p) => vm.resolvers(p), Cap::Fns(_, a, b) => (a, b), _ => (V::Undef, V::Undef) }; let vals = vm.array(vec![]); let names = if keyed { vm.array(vec![]) } else { V::Undef }; let st = vm.array(vec![vals, V::Num(1.), res, rej, names]); let f = vm.get(c, k::resolve)?; if !vm.callable(f) { return vm.te("Promise resolve or reject function is not callable"); } let mut i = 0usize;
        let mut one = |vm: &mut Vm, x: V| -> R<bool> {
            if mode != 3 { if let V::Obj(v) = vals && let Kind::Array(v) = &mut vm.h.m(v).k { v.push(V::Undef); } } let q = vm.call(f, c, &[x])?; if mode == 3 { vm.method(q, "then", &[res, rej])?; return Ok(true); }
            let ix = V::from(i); i += 1; let once = vm.array(vec![V::Bool(false)]); bump(vm, st, 1.); let way = |vm: &mut Vm, m: f64| vm.data(one_fn, vec![st, ix, V::Num(m), once]); let ok = if mode == 2 { res } else { way(vm, if mode == 1 { 1. } else { 0. }) }; let ko = match mode { 0 => rej, 1 => way(vm, 2.), _ => way(vm, 3.) }; vm.method(q, "then", &[ok, ko])?; Ok(true)
        };
        if keyed { let V::Obj(o) = list else { return vm.te("Promise.allKeyed called on a non-object") }; for k in vm.keys(o)? { if !matches!(vm.own(o, k)?, Some((_, fl)) if fl & E != 0) { continue; } let x = vm.geto(o, k)?; if let V::Obj(n) = names { let n1 = if vm.h.is_sym(k) { V::Sym(k) } else { V::Str(vm.h.kstr(k)) }; if let Kind::Array(v) = &mut vm.h.m(n).k { v.push(n1); } } one(vm, x)?; } } else { vm.each(list, &mut one)?; }
        if mode != 3 { finish(vm, st, mode == 2)?; } Ok(())
    })(); if let Err(e) = r { if e == V::Empty { return Err(e); } vm.cap_done(cap, Err(e))?; } Ok(p)
}
fn bump(vm: &mut Vm, st: V, d: f64) -> f64 { let V::Obj(s) = st else { return 0. }; if let Kind::Array(v) = &mut vm.h.m(s).k { if let V::Num(n) = v.at(1) { v.set(1, V::Num(n + d)); return n + d; } } 0. }
fn finish(vm: &mut Vm, st: V, any: bool) -> R<()> { if bump(vm, st, -1.) != 0. { return Ok(()); } let V::Obj(s) = st else { return Ok(()) }; let v = vm.arr(s).to_vec(); if any { let e = vm.err(super::obj::Er::Error, "All promises were rejected"); if let V::Obj(o) = e { let p = vm.p.aggregate; vm.h.set_proto(o, Some(p)); vm.h.put(o, k::errors, v[0], WC); } vm.call(v[3], V::Undef, &[e])?; } else { let r = if let V::Obj(n) = v[4] { let o = vm.h.alloc(Kind::Plain, None); vm.root(V::Obj(o)); let (n, V::Obj(l)) = (vm.arr(n).to_vec(), v[0]) else { return Ok(()) }; let l = vm.arr(l).to_vec(); for (k, x) in n.into_iter().zip(l) { let k = vm.to_key(k)?; vm.field(o, k, x); } V::Obj(o) } else { v[0] }; vm.call(v[2], V::Undef, &[r])?; } Ok(()) }
fn one_fn(vm: &mut Vm, _: V, a: A) -> R {
    let (st, i, m, once) = (vm.slot(0), vm.slot(1), vm.slot(2), vm.slot(3)); if let V::Obj(o) = once && let Kind::Array(v) = &mut vm.h.m(o).k { if v.at(0) == V::Bool(true) { return Ok(V::Undef); } v.set(0, V::Bool(true)); } let mut v = vm.a(a, 0); let (V::Obj(s), V::Num(i), V::Num(m)) = (st, i, m) else { return Ok(V::Undef) };
    if m == 1. || m == 2. { let o = vm.obj(); let t = vm.new_str(if m == 1. { "fulfilled" } else { "rejected" }); vm.field(o, k::status, t); vm.field(o, if m == 1. { k::value } else { k::reason }, v); v = V::Obj(o); } if let V::Obj(l) = vm.arr(s)[0] { if let Kind::Array(x) = &mut vm.h.m(l).k { x.set(i as usize, v); } } finish(vm, st, m == 3.)?; Ok(V::Undef)
}
