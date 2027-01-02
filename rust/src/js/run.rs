//! El intérprete. Las llamadas entre funciones de JavaScript no usan la pila de Rust: una recursión infinita da un
//! error normal, y una tarea larga puede pararse a medias y seguir luego sin congelar la ventana.
use super::comp::{self, Code, Ic, Op};
use super::heap::*;
use super::obj::{Desc, Er, IC_ACC};
use super::parse::{ARROW, ASYNC, CTOR, DERIVED, GEN, NAMED, STRICT, Up, here, LINKED};
use super::{A, Vm, num};
use std::collections::VecDeque;
use std::rc::Rc;

/// Tipo de llamada: normal, con `new`, asíncrona (su promesa y, si ya esperó algo, dónde se guardó) o generador.
#[derive(Clone, Copy)] pub enum Fk { Plain, New, Async(O, u32), Gen(O) }
pub struct Frame { pub code: Rc<Code>, pub pc: u32, pub fp: u32, pub func: O, pub nt: V, pub k: Fk, /** en qué habitación se ejecuta */ pub room: u32 }
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Cs { Start, Paused, Waiting, Running, Done, /** asíncrono terminado que espera el valor de un `return` */ Drain }
/// Función parada a medias: su llamada y su trozo de pila.
pub struct Co { pub fr: Option<Frame>, pub stack: Vals, pub state: Cs, /** es de un generador asíncrono */ pub asy: bool, /** peticiones pendientes de un generador asíncrono */ pub q: VecDeque<(u8, V, O)> }
/// Qué hacer tras una operación: seguir, entrar en otra función o volver.
enum Go { Next(usize), Frame, Done(Option<V>) }
impl Co { pub fn each(&self, f: &mut dyn FnMut(V)) { for v in self.stack.iter() { f(v); } if let Some(r) = &self.fr { r.each(f); } for q in &self.q { f(q.1); f(V::Obj(q.2)); } } }
impl Frame { pub fn each(&self, f: &mut dyn FnMut(V)) { f(V::Obj(self.func)); f(self.nt); match self.k { Fk::Async(p, c) => { f(V::Obj(p)); if c != NIL { f(V::Obj(O(c))); } } Fk::Gen(g) => f(V::Obj(g)), _ => {} } } }
/// Por qué se ha parado `run`.
#[derive(Clone, Copy, PartialEq)] pub enum Out { Ret, Yield, Await, /** un `yield*`: lo que sale es el resultado entero del iterador de dentro */ Raw }
const LEX: u32 = NIL - 1;

impl Vm {
    // ---------- llamadas ----------
    pub fn call(&mut self, f: V, this: V, args: &[V]) -> R { self.st.push(f); self.st.push(this); self.st.extend(args.iter().copied()); self.invoke(args.len(), V::Undef) }
    pub fn construct(&mut self, f: V, args: &[V], nt: V) -> R { if !self.is_ctor(f) { let s = self.show(f); return self.te(format!("{s} is not a constructor")); } self.st.push(f); self.st.push(V::Empty); self.st.extend(args.iter().copied()); self.invoke(args.len(), nt) }
    /// Llama desde Rust a lo que hay en la pila (función, `this`, argumentos).
    pub fn invoke(&mut self, n: usize, nt: V) -> R {
        let bottom = self.st.len() - n - 2; let (nat, room) = (self.h.native, self.room);
        let r = if here() < self.lim { self.rg("Maximum call stack size exceeded") } else {
            let base = self.fr.len(); self.h.native = false; self.depth += 1; let r = match self.begin(n, nt) { Ok(true) => self.run(base).map(|v| v.unwrap_or(V::Undef)), Ok(false) => Ok(self.st.pop().unwrap_or(V::Undef)), Err(e) => Err(e) }; self.depth -= 1; r
        };
        self.st.truncate(bottom); self.go_room(room); self.h.native = nat; if nat { let (Ok(v) | Err(v)) = r; self.h.temps.push(v); } r
    }
    fn not_fn<T>(&mut self, i: usize) -> R<T> {
        // El nombre se saca del texto de la página: «a.b is not a function»
        let what = self.fr.last().and_then(|f| { let c = &f.code; let j = c.pos.partition_point(|p| p.0 < f.pc); let p = c.pos.get(j.wrapping_sub(1))?.1 as usize; let Kind::Func(fu) = self.h.k(f.func) else { return None }; let s = &fu.s.src; let ok = |c: u8| c.is_ascii_alphanumeric() || b"_$.".contains(&c) || c >= 0x80; let mut a = p.min(s.len()); while a > 0 && p - a < 60 && ok(s[a - 1]) { a -= 1; } let b = (p..s.len().min(p + 60)).find(|&i| !ok(s[i])).unwrap_or(s.len().min(p + 60)); let t = String::from_utf8_lossy(&s[a..b]).into_owned(); (!t.is_empty()).then_some(t) });
        let what = match what { Some(w) => w, None => { let v = self.st.at(i); self.show(v) } }; self.te(format!("{what} is not a function"))
    }
    fn compile(&mut self, f: O) -> R<Rc<Code>> {
        let Kind::Func(fu) = self.h.k(f) else { return self.te("not a function") }; let (s, id) = (fu.s.clone(), fu.id); let n = std::mem::replace(&mut self.h.native, false); let r = comp::func(&mut self.h, &s, id, self.lim); self.h.native = n;
        match r { Ok(c) => { if let Kind::Func(fu) = &mut self.h.m(f).k { fu.code = Some(c.clone()); } Ok(c) } Err((m, p)) => Err(self.syntax(&s, &m, p)) }
    }
    pub fn syntax(&mut self, s: &super::parse::Script, m: &str, p: u32) -> V { if p == NIL { return self.err(Er::Range, m); } let (l, c) = s.line_col(p); let e = self.err(Er::Syntax, m); if let V::Obj(o) = e { let t = self.new_str(&format!("SyntaxError: {m}\n    at {}:{l}:{c}", s.url)); if let Kind::Error(x) = &mut self.h.m(o).k { *x = t; } } e }
    /// Prepara la llamada que hay en la pila. Devuelve `true` si queda una función de JavaScript por ejecutar; si no, deja el resultado.
    pub fn begin(&mut self, mut n: usize, mut nt: V) -> R<bool> {
        loop {
            let i = self.st.len() - n - 2; let V::Obj(f) = self.st.at(i) else { return self.not_fn(i) };
            match &self.h.o(f).k {
                Kind::Func(fu) => { let c = match &fu.code { Some(c) => c.clone(), None => self.compile(f)? }; return self.enter(f, c, n, nt).map(|_| true); }
                Kind::Native { f: nf, magic, .. } => { let (nf, magic) = (*nf, *magic); let ctor = self.h.o(f).fl & NEWS != 0;
                    // `f.call(…)` y `f.apply(…)` llaman a `f` en su sitio, sin anidar otra vuelta del intérprete: así lo de dentro puede esperar y no gasta pila
                    if nt == V::Undef && (magic == k::call || magic == k::apply) && let t = self.st.at(i + 1) && self.callable(t) {
                        if magic == k::call { self.st.set(i, t); if n == 0 { self.st.set(i + 1, V::Undef); } else { self.st.splice(i + 1, i + 2, &[]); n -= 1; } continue; }
                        let l = if n > 1 { self.st.at(i + 3) } else { V::Undef }; let l = match l { V::Obj(o) => if let Kind::Array(a) = self.h.k(o) { Some(a.iter().map(|v| v.or_undef()).collect()) } else { None }, v if v.nullish() => Some(vec![]), _ => None };
                        if let Some(l) = l { let th = if n > 0 { self.st.at(i + 2) } else { V::Undef }; self.st.set(i, t); self.st.set(i + 1, th); self.st.truncate(i + 2); n = l.len(); self.st.extend(l); continue; }
                    } if nt != V::Undef && !ctor { return self.te("not a constructor"); } self.native(nf, f, magic, i, n, nt)?; return Ok(false); }
                Kind::Data(d) => { let nf = d.0; self.native(nf, f, NOK, i, n, V::Undef)?; return Ok(false); }
                Kind::Bound(b) => { let (t, this, pre) = (b.0, b.1, b.2.clone()); self.st.set(i, t); if nt == V::Undef { self.st.set(i + 1, this); } else if nt == V::Obj(f) { nt = t; } n += pre.len(); self.st.splice(i + 2, i + 2, &pre); }
                Kind::Proxy(t, h) => {
                    let (t, h) = (t.v(), h.v()); if !self.callable(t) { return self.not_fn(i); } let tr = self.trap(h, if nt == V::Undef { k::apply } else { k::construct })?; if tr == V::Undef { self.st.set(i, t); if nt == V::Obj(f) { nt = t; } continue; }
                    let args = self.st.tail(i + 2); let this = self.st.at(i + 1); let a = self.array(args); self.st.push(a); let r = if nt == V::Undef { self.call(tr, h, &[t, this, a])? } else { let r = self.call(tr, h, &[t, a, nt])?; if r.obj().is_none() { return self.te("proxy [[Construct]] must return an object"); } r }; self.st.truncate(i); self.st.push(r); return Ok(false);
                }
                Kind::Wasm(w) if matches!(**w, super::wasm::W::Func(..)) => { if nt != V::Undef { return self.te("not a constructor"); } return super::wasm::enter(self, f, i, n).map(|_| true); }
                _ => return self.not_fn(i),
            }
        }
    }
    fn native(&mut self, nf: Nf, f: O, magic: K, i: usize, n: usize, nt: V) -> R<()> {
        let save = (self.callee, self.magic, self.nt, self.h.native, self.h.temps.len()); self.callee = f; self.magic = magic; self.nt = nt; self.h.native = true; let this = self.st.at(i + 1);
        let at = super::tic().then(std::time::Instant::now); let r = nf(self, this, A { b: i as u32 + 2, n: n as u32 }); if let Some(t) = at.filter(|t| t.elapsed().as_millis() > 100) { let n = if let Kind::Native { name, .. } = self.h.k(f) { self.h.ktext(*name) } else { String::new() }; eprintln!("propia {n} {:?} {}", t.elapsed(), self.place().replace('\n', " ")); } (self.callee, self.magic, self.nt, self.h.native) = (save.0, save.1, save.2, save.3); self.h.temps.truncate(save.4); let v = r?; self.st.truncate(i); self.st.push(v); Ok(())
    }
    fn enter(&mut self, f: O, code: Rc<Code>, n: usize, nt: V) -> R<()> {
        let mut room = self.room; if !self.rooms.is_empty() && let Kind::Func(fu) = self.h.k(f) && let r = fu.s.room.get() && r != super::rooms::ANY { room = r; self.go_room(r); }
        let fp = self.st.len() - n; if self.fr.len() > 9000 || self.st.len() > 1_500_000 { return self.rg("Maximum call stack size exceeded"); } let fl = code.fl; let mut k = Fk::Plain;
        if nt != V::Undef {
            if fl & (ARROW | ASYNC | GEN) != 0 { return self.te("not a constructor"); } k = Fk::New;
            let this = if fl & DERIVED != 0 { V::Empty } else { self.ripen(f); let p = match (nt == V::Obj(f)).then(|| self.h.own(f, k::prototype)).flatten() { Some((i, _)) => self.h.o(f).slots.at(i), None => self.get(nt, k::prototype)? }; let p = match p { V::Obj(p) => p, _ => { self.alive(nt)?; self.p.object } }; V::Obj(self.h.alloc(Kind::Plain, Some(p))) }; self.st.set(fp - 1, this);
        } else if fl & CTOR != 0 { let Kind::Func(fu) = self.h.k(f) else { return Ok(()) }; let nm = fu.s.fns.borrow()[code.id as usize].name; let nm = self.h.ktext(nm); return self.te(format!("Class constructor {nm} cannot be invoked without 'new'")); }
        else if fl & (STRICT | ARROW) == 0 { match self.st.at(fp - 1) { V::Obj(_) => {} V::Undef | V::Null | V::Empty => self.st.set(fp - 1, V::Obj(self.gl)), v => { let o = self.to_obj(v)?; self.st.set(fp - 1, V::Obj(o)); } } }
        let extra = if code.rest != NIL || code.args != NIL { Some((self.st.tail(fp.saturating_add(code.rest as usize)), if code.args != NIL { self.st.tail(fp) } else { vec![] })) } else { None };
        self.st.resize(fp + (code.npar as usize).min(n), V::Undef); self.st.resize(fp + code.nloc as usize, V::Undef);
        if let Some((r, a)) = extra {
            if code.rest != NIL { self.h.bytes += r.len() * 16; let r = self.array(r); self.st.set(fp + code.rest as usize, r); }
            if code.args != NIL { let o = self.h.alloc(Kind::Args(Box::default()), Some(self.p.object)); let n = a.len(); for (i, v) in a.into_iter().enumerate() { self.h.add(o, K::of(i), WEC, v); } self.h.add(o, k::length, WC, V::from(n)); let it = self.p.arr_values; self.h.add(o, k::s_iterator, WC, it); if fl & LINKED != 0 { self.h.add(o, k::callee, WC, V::Obj(f)); } else { let t = self.p.thrower; self.h.add(o, k::callee, ACC, t); } self.st.set(fp + code.args as usize, V::Obj(o)); }
        }
        if fl & (ASYNC | GEN) == ASYNC { k = Fk::Async(self.new_promise(), NIL); } self.fr.push(Frame { code, pc: 0, fp: fp as u32, func: f, nt, k, room }); Ok(())
    }

    /// Enlaza `arguments` con las cajas de los parámetros que han llegado.
    fn link_args(&mut self, fp: usize) { let c = self.fr.last().unwrap().code.clone(); let a = self.st.at(fp + c.args as usize); let a = if let V::Cell(x) = a { self.h.cv(x) } else { a }; let V::Obj(o) = a else { return }; let n = self.h.own(o, k::length).map_or(0, |(i, _)| if let V::Num(n) = self.h.o(o).slots.at(i) { n as usize } else { 0 }); let l: Vec<Option<C>> = (0..n.min(c.npar as usize)).map(|i| if let V::Cell(x) = self.st.at(fp + i) { Some(x) } else { None }).collect(); self.h.m(o).k = Kind::Args(l.into()); }

    /// Lo mismo desde una función del sistema que da muchas vueltas, pero sin recoger memoria: puede tener cosas a medias.
    #[inline] pub fn tick(&mut self) -> R<()> { if self.ticks > 1 { self.ticks -= 1; return Ok(()); } self.ticks = 3000; if self.h.bytes > self.h.max.saturating_mul(2) { self.fatal = "ha usado demasiada memoria"; return Err(V::Empty); } if std::time::Instant::now() > self.stop_at { self.fatal = "ha tardado demasiado"; self.at = self.place(); return Err(V::Empty); } Ok(()) }
    /// Punto seguro: aquí se recoge memoria y se miran los límites. Dice si hay que ceder el paso.
    #[cold] pub(super) fn pause(&mut self) -> R<bool> {
        if self.h.bytes > self.h.gc_at { if super::tic() { eprintln!("recoge {} de {}, faltan {}", self.h.bytes, self.h.gc_at, self.ticks); } self.gc(); if self.h.bytes > self.h.max { self.fatal = "ha usado demasiada memoria"; return Err(V::Empty); } }
        if self.ticks == 0 { self.ticks = 3000; let now = std::time::Instant::now(); if option_env!("NAV_LAB").is_some() && std::env::var_os("NAV_TIC").is_some() { eprintln!("tic {}", self.place().replace('\n', " ")); } if now > self.stop_at { self.fatal = "ha tardado demasiado"; self.at = self.place(); return Err(V::Empty); } if self.depth == 0 && now > self.slice { return Ok(true); } } Ok(false)
    }
    /// Ejecuta hasta que terminan las llamadas por encima de `base`. `None`: se ha parado a medias para ceder el paso.
    pub fn run(&mut self, base: usize) -> R<Option<V>> {
        loop {
            let e = match self.exec(base) { Ok(r) => return Ok(r), Err(e) => e };
            loop {
                if self.fr.len() <= base { return Err(e); } if self.caught(e) { break; } let f = self.fr.last_mut().unwrap(); let pc = f.pc.saturating_sub(1);
                if e != V::Empty { if let Some(h) = f.code.hs.iter().find(|h| h.0 <= pc && pc < h.1) { f.pc = h.2; let n = (f.fp + f.code.nloc) as usize; self.st.truncate(n); self.st.push(e); break; } }
                let f = self.fr.pop().unwrap(); self.st.truncate(f.fp as usize - 2);
                match f.k { Fk::Async(p, _) if e != V::Empty => { self.reject(p, e); self.out = Out::Ret; if self.fr.len() == base { return Ok(Some(V::Obj(p))); } self.st.push(V::Obj(p)); break; } Fk::Gen(g) => if let Kind::Co(c) = &mut self.h.m(g).k { c.state = Cs::Done; }, _ => {} }
            }
        }
    }
    /// Si la llamada de arriba es de un programa de WebAssembly, ¿lo atrapa él?
    fn caught(&mut self, e: V) -> bool { let f = self.fr.last().unwrap(); if !matches!(f.code.ops[..], [Op::Wasm]) { return false; } let n = f.fp as usize; let r = super::wasm::catches(self, e); if r { self.st.truncate(n); } r }
    /// Guarda la llamada actual y su trozo de pila en `co`.
    fn park(&mut self, co: O, state: Cs) { let Some(f) = self.fr.pop() else { return }; let at = f.fp as usize - 2; let stack = self.st.split_off(at); self.h.bytes += stack.len() * 16 + 100; if let Kind::Co(c) = &mut self.h.m(co).k { c.stack = stack; c.fr = Some(f); c.state = state; } }
    /// Vuelve a poner en marcha algo parado: 0 sigue con `v`, 1 `return v`, 2 lanza `v`. Hay que llamar después a `run`.
    pub fn wake(&mut self, co: O, mode: u8, v: V) -> R<()> {
        let Kind::Co(c) = &mut self.h.m(co).k else { return Ok(()) }; let (Some(mut f), stack, was) = (c.fr.take(), std::mem::take(&mut c.stack), c.state) else { return Ok(()) }; c.state = Cs::Running; f.fp = self.st.len() as u32 + 2; let at = f.pc as usize; let prev = f.code.ops[at.saturating_sub(1)]; let del = matches!(f.code.ops.get(at), Some(Op::YieldS(_))); self.st.append(&stack); self.fr.push(f);
        if was == Cs::Start { return Ok(()); } if del { self.st.push(v); self.st.push(V::from(mode as i32)); return Ok(()); } if matches!(prev, Op::YieldD | Op::AwaitD) { self.st.push(v); self.st.push(V::from(if mode == 0 && matches!(prev, Op::AwaitD) { 1 } else { mode as i32 })); return Ok(()); } if mode == 2 { return Err(v); } self.st.push(v); if matches!(prev, Op::Yield) { self.st.push(V::Bool(mode == 1)); } Ok(())
    }
    /// Despierta `co` y ejecuta hasta la siguiente parada.
    pub fn resume(&mut self, co: O, mode: u8, v: V) -> R<(V, Out)> {
        if here() < self.lim { return self.rg("Maximum call stack size exceeded"); } let (base, bottom, nat, room) = (self.fr.len(), self.st.len(), std::mem::replace(&mut self.h.native, false), self.room); self.depth += 1; self.out = Out::Ret;
        let r = match self.wake(co, mode, v) { Ok(()) => self.run(base), Err(e) => self.fail(base, e) }; self.depth -= 1; self.go_room(room); self.h.native = nat; self.st.truncate(bottom); let out = self.out; let r = r.map(|v| v.unwrap_or(V::Undef)); if nat { let (Ok(v) | Err(v)) = r; self.h.temps.push(v); } if out == Out::Ret { if let Kind::Co(c) = &mut self.h.m(co).k { c.state = Cs::Done; } } Ok((r?, out))
    }
    /// Lanza `e` dentro de la llamada de arriba.
    pub fn fail(&mut self, base: usize, e: V) -> R<Option<V>> {
        loop {
            if self.fr.len() <= base { return Err(e); } if self.caught(e) { return self.run(base); } let f = self.fr.last_mut().unwrap(); let pc = f.pc.saturating_sub(1); if let Some(h) = f.code.hs.iter().find(|h| h.0 <= pc && pc < h.1) { f.pc = h.2; let n = (f.fp + f.code.nloc) as usize; self.st.truncate(n); self.st.push(e); return self.run(base); }
            let f = self.fr.pop().unwrap(); self.st.truncate(f.fp as usize - 2); match f.k { Fk::Async(p, _) => { self.reject(p, e); self.out = Out::Ret; return Ok(Some(V::Obj(p))); } Fk::Gen(g) => if let Kind::Co(c) = &mut self.h.m(g).k { c.state = Cs::Done; }, _ => {} }
        }
    }

    // ---------- iteradores ----------
    /// ¿Array normal cuyo recorrido nadie ha cambiado?
    pub fn plain_iter(&self, o: O) -> bool { matches!(self.h.k(o), Kind::Array(_)) && self.h.proto(o) == Some(self.p.array) && self.h.o(o).slots.is_empty() && self.h.own(self.p.array, k::s_iterator).is_some_and(|(i, _)| self.h.o(self.p.array).slots.at(i) == self.p.arr_values) && self.h.own(self.p.its[0], k::next).is_some_and(|(i, _)| self.h.o(self.p.its[0]).slots.at(i) == self.p.nexts[0]) }
    /// Qué iterador del sistema es: su sitio en `Protos::its`.
    pub fn it_kind(&self, o: O) -> Option<usize> { let Kind::Iter(b) = self.h.k(o) else { return None }; Some(match &**b { Iter::Arr(..) => 0, Iter::Str(..) => 1, Iter::Tab(t, ..) => 2 + matches!(self.h.k(*t), Kind::Set(_)) as usize, Iter::Re(..) => 4, Iter::Help { .. } => 5, Iter::Gen(..) => 6, _ => return None }) }
    pub fn it(&mut self, i: Iter) -> V { V::Obj(self.h.alloc(Kind::Iter(Box::new(i)), None)) }
    pub fn iter(&mut self, v: V) -> R {
        if let V::Obj(o) = v { if self.plain_iter(o) { return Ok(self.it(Iter::Arr(o, 0, 1))); } } let f = self.get(v, k::s_iterator)?; if !self.callable(f) { let s = self.show(v); return self.te(format!("{} is not iterable", if s.len() > 60 { "object" } else { &s })); }
        self.iter_by(v, f)
    }
    /// Empieza a recorrer `v` con el método `f`, ya leído.
    pub fn iter_by(&mut self, v: V, f: V) -> R { let i = self.call(f, v, &[])?; self.root(i); self.wrap_iter(i) }
    pub fn wrap_iter(&mut self, i: V) -> R { let V::Obj(o) = i else { return self.te("Result of the Symbol.iterator method is not an object") }; self.record(i, o) }
    /// Apunta el iterador y su `next`. Los del sistema que siguen como estaban se recorren sin pasar por él.
    pub fn record(&mut self, i: V, o: O) -> R { let n = self.get(i, k::next)?; if self.it_kind(o).is_some_and(|x| x < 6 && self.p.nexts[x] == n) { return Ok(i); } Ok(self.it(Iter::Gen(i, n, false))) }
    /// Siguiente valor, o `None` si se ha acabado.
    pub fn step(&mut self, it: V) -> R<Option<V>> {
        let V::Obj(o) = it else { return Ok(None) }; let Kind::Iter(b) = &mut self.h.m(o).k else { return Ok(None) };
        Ok(match &mut **b {
            Iter::Arr(a, i, m) => { let (a, i, m) = (*a, *i, *m); if i == usize::MAX { return Ok(None); } let n = match self.h.k(a) { Kind::Array(v) => v.len(), Kind::Typed { .. } => { super::bytes::check(self, V::Obj(a))?; super::bytes::count(self, a) } _ => { let n = self.geto(a, k::length)?; self.to_len(n)? } }; self.it_set(o, if i < n { i + 1 } else { usize::MAX }); if i >= n { return Ok(None); } let v = if m == 0 { V::Undef } else { match self.h.k(a) { Kind::Array(v) if v.at(i) != V::Empty => v.at(i), _ => self.geto(a, K::of(i))? } }; Some(match m { 0 => V::from(i), 1 => v, _ => self.array(vec![V::from(i), v]) }) }
            Iter::Keys(..) => loop { let Kind::Iter(b) = &mut self.h.m(o).k else { return Ok(None) }; let Iter::Keys(t, ks, i) = &mut **b else { return Ok(None) }; let Some(&k) = ks.get(*i) else { return Ok(None) }; *i += 1; let t = *t; if self.has(t, k)? { return Ok(Some(V::Str(self.h.kstr(k)))); } },
            Iter::Tab(t, i, m) => { let (t, mut i, m) = (*t, *i, *m); if i == usize::MAX { return Ok(None); } let r = { let (Kind::Map(tb) | Kind::Set(tb)) = self.h.k(t) else { return Ok(None) }; while tb.at(i).is_some_and(|e| e.0 == V::Empty) { i += 1; } tb.at(i) }; self.it_set(o, if r.is_some() { i + 1 } else { usize::MAX }); r.map(|(a, b)| match m { 0 => a, 1 => b, _ => self.array(vec![a, b]) }) }
            Iter::Str(s, i) => { let (s, at) = (*s, *i); self.h.flat(s); let r = self.h.sr(s); if at >= r.len() { self.it_set(o, usize::MAX); return Ok(None); } let n = r.cp(at).1; self.it_set(o, at + n); Some(V::Str(self.h.sub(s, at, at + n))) }
            Iter::Gen(g, next, done) => { if *done { return Ok(None); } let (g, next) = (*g, *next); if let (V::Obj(go), true) = (g, next == self.p.gen_next) { if matches!(self.h.k(go), Kind::Co(_)) { let r = match self.gen_step(go, 0, V::Undef) { Ok((v, Out::Raw)) => self.it_result(v), r => r.map(|(v, d)| (d != Out::Ret).then_some(v)) }; if !matches!(r, Ok(Some(_))) { self.it_done(o); } return r; } } let r = self.call(next, g, &[]); let r = self.it_try(o, r)?; let r = self.it_result(r); let r = self.it_try(o, r)?; if r.is_none() { self.it_done(o); } r }
            Iter::Re(..) => super::regexp::step(self, o)?, Iter::Help { .. } => super::base::help_step(self, o)?, Iter::Async(..) => None,
        })
    }
    fn it_try<T>(&mut self, o: O, r: R<T>) -> R<T> { if r.is_err() { self.it_done(o); } r }
    fn it_done(&mut self, o: O) { if let Kind::Iter(b) = &mut self.h.m(o).k { if let Iter::Gen(_, _, d) = &mut **b { *d = true; } } }
    fn it_set(&mut self, o: O, n: usize) { if let Kind::Iter(b) = &mut self.h.m(o).k { match &mut **b { Iter::Arr(_, i, _) | Iter::Tab(_, i, _) | Iter::Str(_, i) => *i = n, _ => {} } } }
    /// Lee `{ value, done }`.
    pub fn it_result(&mut self, r: V) -> R<Option<V>> { if r.obj().is_none() { let s = self.show(r); return self.te(format!("Iterator result {s} is not an object")); } let d = self.get(r, k::done)?; if self.truthy(d) { return Ok(None); } self.get(r, k::value).map(Some) }
    pub fn iter_close(&mut self, it: V, quiet: bool) -> R<()> {
        let Some(g) = self.closable(it) else { return Ok(()) };
        let f = match self.get(g, k::return_) { Ok(f) => f, Err(e) => return if quiet && e != V::Empty { Ok(()) } else { Err(e) } }; if f.nullish() { return Ok(()); } match self.call(f, g, &[]) { Err(e) if !quiet || e == V::Empty => Err(e), Ok(r) if !quiet && r.obj().is_none() => self.te("Iterator result is not an object"), _ => Ok(()) }
    }
    /// A quién hay que pedirle `return` al dejar este recorrido a medias. Lo da por terminado.
    fn closable(&mut self, it: V) -> Option<V> {
        let V::Obj(o) = it else { return None }; let Kind::Iter(b) = self.h.k(o) else { return None }; let g = match &**b { Iter::Gen(g, _, false) | Iter::Async(g, _) => *g, Iter::Gen(..) | Iter::Arr(_, usize::MAX, _) | Iter::Tab(_, usize::MAX, _) | Iter::Str(_, usize::MAX) | Iter::Re(.., true) => return None, _ => it };
        if g == it { self.h.proto(o)?; } self.it_done(o); Some(g)
    }
    /// Lo mismo en `for await`: deja en la pila lo que ha devuelto `return`, que hay que esperar.
    fn close_async(&mut self, it: V) -> R<Option<V>> {
        if let V::Obj(o) = it && let Kind::Iter(b) = self.h.k(o) && let Iter::Async(g, n) = **b { let f = self.get(g, k::return_)?; if f.nullish() { return Ok(None); } return self.from_sync(g, n, 1, None).map(Some); }
        let Some(g) = self.closable(it) else { return Ok(None) }; let f = self.get(g, k::return_)?; if f.nullish() { return Ok(None); } self.call(f, g, &[]).map(Some)
    }
    /// Pasa de largo un valor sin leerlo; dice si lo había.
    pub fn skip(&mut self, it: V) -> R<bool> {
        if let V::Obj(o) = it && let Kind::Iter(b) = self.h.k(o) && let Iter::Gen(g, n, done) = **b && n != self.p.gen_next { if done { return Ok(false); } let r = self.call(n, g, &[]); let r = self.it_try(o, r)?; if r.obj().is_none() { self.it_done(o); return self.te("Iterator result is not an object"); } let d = self.get(r, k::done); let d = self.it_try(o, d)?; let d = self.truthy(d); if d { self.it_done(o); } return Ok(!d); } Ok(self.step(it)?.is_some())
    }
    /// Un paso de un generador: valor y cómo ha salido.
    pub fn gen_step(&mut self, g: O, mode: u8, v: V) -> R<(V, Out)> {
        let c = match self.h.k(g) { Kind::Co(c) if !c.asy => c, _ => return self.te("next method called on incompatible receiver") }; match c.state { Cs::Running => return self.te("Generator is already running"), Cs::Done => return if mode == 2 { Err(v) } else { Ok((if mode == 1 { v } else { V::Undef }, Out::Ret)) }, Cs::Start if mode != 0 => { if let Kind::Co(c) = &mut self.h.m(g).k { c.state = Cs::Done; c.fr = None; c.stack = Vals::default(); } return if mode == 2 { Err(v) } else { Ok((v, Out::Ret)) }; } _ => {} }
        self.resume(g, mode, v)
    }
    fn for_in(&mut self, v: V) -> R {
        if v.nullish() { return Ok(self.it(Iter::Str(self.h.empty, 0))); } let o = self.to_obj(v)?; let mut ks = self.enum_keys(o)?; let mut p = self.proto_of(o)?; let mut seen: Option<std::collections::HashSet<K>> = None;
        while let Some(x) = p { let more = self.enum_keys(x)?; if !more.is_empty() { if seen.is_none() { seen = Some(self.keys(o)?.into_iter().collect()); } let s = seen.as_mut().unwrap(); for k in more { if s.insert(k) { ks.push(k); } } } p = self.proto_of(x)?; } Ok(self.it(Iter::Keys(o, ks, 0)))
    }

    // ---------- funciones y clases ----------
    fn closure(&mut self, cur: O, id: u32, fp: usize) -> V {
        let Kind::Func(c) = self.h.k(cur) else { return V::Undef }; let s = c.s.clone(); let (code, fl) = { let f = &s.fns.borrow()[id as usize]; (f.code.clone(), f.fl) };
        let ups: Box<[C]> = s.ups(id).iter().filter_map(|&u| match super::parse::unpack(u).0 { Up::Global => None, Up::Up(i) => match self.h.k(cur) { Kind::Func(f) => f.ups.get(i as usize).copied(), _ => None }, Up::Loc(s) => { let i = fp + s as usize; if let V::Cell(c) = self.st.at(i) { Some(c) } else { let c = self.h.cell(self.st.at(i)); self.st.set(i, V::Cell(c)); Some(c) } } }).collect();
        let p = match fl & (ASYNC | GEN) { 0 => self.p.function, ASYNC => self.p.asyncfn, GEN => self.p.genfn, _ => self.p.agenfn }; self.h.bytes += 80 + ups.len() * 4; let o = self.h.alloc(Kind::Func(Box::new(Fun { s, id, code, ups, home: None, cls: None })), Some(p)); self.h.m(o).fl = LAZY; V::Obj(o)
    }
    fn new_class(&mut self, sup: V, f: O) -> R<O> {
        let (pp, cp) = match sup { V::Empty => (Some(self.p.object), self.p.function), V::Null => (None, self.p.function), V::Obj(s) if self.is_ctor(sup) => match self.geto(s, k::prototype)? { V::Obj(p) => (Some(p), s), V::Null => (None, s), _ => return self.te("Class extends value does not have valid prototype property") }, _ => { let s = self.show(sup); return self.te(format!("Class extends value {s} is not a constructor or null")); } };
        let p = self.h.alloc(Kind::Plain, pp); self.ripen(f); self.h.set_proto(f, Some(cp)); self.h.put(f, k::prototype, V::Obj(p), 0); self.h.add(p, k::constructor, WC, V::Obj(f)); if let Kind::Func(fu) = &mut self.h.m(f).k { fu.home = Some(p); } Ok(p)
    }
    fn set_home(&mut self, f: V, home: O, key: K, prefix: &str) { let V::Obj(o) = f else { return }; let Kind::Func(fu) = &mut self.h.m(o).k else { return }; fu.home = Some(home); let anon = fu.s.fns.borrow()[fu.id as usize].name == NOK; if anon || !prefix.is_empty() { let n = self.h.title(key); self.ripen(o); let s = self.new_str(&format!("{prefix}{n}")); self.h.put(o, k::name, s, CF); } }
    fn accessor(&mut self, o: O, key: K, kind: u8, f: V, fl: u8) -> R<()> { let d = Desc { get: (kind == 2).then_some(f), set: (kind == 3).then_some(f), e: Some(fl & E != 0), c: Some(fl & CF != 0), ..Default::default() }; self.define(o, key, d)?; Ok(()) }
    fn member(&mut self, c: O, p: O, key: V, v: V, kind: u8, stat: bool) -> R<()> {
        let t = if stat { c } else { p }; let pk = if key == V::Undef { NOK } else { self.to_key(key)? }; let private = pk != NOK && self.h.is_priv(pk);
        if (1..=3).contains(&kind) {
            self.set_home(v, t, pk, ["", "get ", "set "][kind as usize - 1]); // Lo de las clases de la web se ve al recorrerlas (`for…in`), al revés que lo de las clases de una página.
            if !private { let e = if matches!(v, V::Obj(o) if matches!(self.h.k(o), Kind::Func(f) if f.s.url == "about:nativo")) { E } else { 0 }; if stat && pk == k::prototype { return self.te("Cannot redefine property: prototype"); } if kind == 1 { self.define(t, pk, Desc::data(v, WC | e))?; } else { self.accessor(t, pk, kind, v, CF | e)?; } return Ok(()); }
            if stat { return self.add_field(c, Field { key, val: v, kind }, false); }
        } else if kind < 6 { self.set_home(v, t, pk, ""); }
        let f = Field { key, val: v, kind: match kind { 4 => 0, 5 => 4, 6 => 5, x => x } }; if let Kind::Func(fu) = &mut self.h.m(c).k { let c = fu.cls.get_or_insert_default(); if stat { c.1.push(f) } else { c.0.push(f) } } Ok(())
    }
    /// La clave invisible con la que guarda un objeto lo que su clase enseña como atributo con ese nombre, si es así (ver `attrs.rs`).
    fn veiled(&self, o: O, k: K) -> Option<K> { let mut p = self.h.proto(o); while let Some(q) = p { if let Some((i, f)) = self.h.own(q, k) { if f & ACC == 0 { return None; } let V::Obj(a) = self.h.o(q).slots.at(i) else { return None }; let V::Obj(g) = self.h.acc(a)?.0 else { return None }; return match *self.h.k(g) { Kind::Native { magic, .. } if self.h.is_priv(magic) => Some(magic), _ => None }; } p = self.h.proto(q); } None }
    fn add_field(&mut self, o: O, f: Field, ours: bool) -> R<()> {
        let v = match f.kind { 0 | 4 => self.call(f.val, V::Obj(o), &[])?, _ => f.val }; if f.kind == 4 { return Ok(()); } let key = self.to_key(f.key)?;
        if self.h.is_priv(key) { if self.h.o(o).fl & NOEXT != 0 { return self.te("Cannot define private member on a non-extensible object"); } let cur = self.h.own(o, key); return match f.kind { 2 | 3 => { let (g, s) = match cur { Some((i, _)) => match self.h.o(o).slots.at(i) { V::Obj(a) => self.h.acc(a).unwrap_or((V::Undef, V::Undef)), _ => (V::Undef, V::Undef) }, None => (V::Undef, V::Undef) }; let a = self.h.alloc(accessor(if f.kind == 2 { v } else { g }, if f.kind == 3 { v } else { s }), None); self.h.put(o, key, V::Obj(a), ACC); Ok(()) } _ if cur.is_some() => self.te("Cannot initialize private member twice on the same object"), _ => { self.h.add(o, key, if f.kind == 1 { 0 } else { W }, v); Ok(()) } }; }
        if ours && let Some(k) = self.veiled(o, key) { self.h.put(o, k, v, WC); } else if matches!(self.h.k(o), Kind::Plain) && self.h.o(o).fl == 0 { self.h.put(o, key, v, WEC); } else if !self.define(o, key, Desc::data(v, WEC))? { return self.te("Cannot redefine property"); } Ok(())
    }
    fn init_fields(&mut self, this: V, c: O) -> R<()> { let Kind::Func(f) = self.h.k(c) else { return Ok(()) }; let ours = f.s.url == "about:nativo"; let Some(l) = f.cls.as_ref().filter(|c| !c.0.is_empty()).map(|c| c.0.clone()) else { return Ok(()) }; let V::Obj(o) = this else { return Ok(()) }; for f in l.iter().filter(|f| (1..=3).contains(&f.kind)) { self.add_field(o, *f, ours)?; } for f in l.iter().filter(|f| !(1..=3).contains(&f.kind)) { self.add_field(o, *f, ours)?; } Ok(()) }
    fn private(&mut self, o: V, key: V) -> R<(O, K, usize, u8)> { let V::Sym(k) = key else { return self.te("private") }; if let V::Obj(x) = o { if let Some((i, f)) = self.h.own(x, k) { return Ok((x, k, i, f)); } } let n = self.h.ktext(k); self.te(format!("Cannot read private member {n} from an object whose class did not declare it")) }
    fn priv_get(&mut self, o: V, key: V) -> R { let (x, _, i, f) = self.private(o, key)?; let v = self.h.o(x).slots.at(i); if f & ACC == 0 { return Ok(v); } let V::Obj(a) = v else { return Ok(V::Undef) }; let Some((g, _)) = self.h.acc(a) else { return Ok(V::Undef) }; if g == V::Undef { return self.te("private member was defined without a getter"); } self.call(g, o, &[]) }
    fn super_call(&mut self, n: Option<usize>) -> R { let i = self.st.len() - n.unwrap_or(1) - 2; let args = match n { Some(_) => self.st.tail(i + 2), None => { let a = self.st.at(i + 2); self.list(a)? } }; let (sup, nt) = (self.st.at(i), self.st.at(i + 1)); if !self.is_ctor(sup) { return self.te("Super constructor is not a constructor"); } let t = self.construct(sup, &args, nt)?; self.st.truncate(i); Ok(t) }
    /// `...lista` al final del array de arriba.
    fn spread(&mut self, a: V, v: V) -> R<()> { let l = self.collect(v)?; let V::Obj(a) = a else { return Ok(()) }; self.room(l.len() * 16)?; self.h.bytes += l.len() * 16; if let Kind::Array(x) = &mut self.h.m(a).k { x.extend(l); } Ok(()) }
    pub fn copy_props(&mut self, to: O, from: V, skip: &[K]) -> R<()> { if from.nullish() { return Ok(()); } let f = self.to_obj(from)?; for k in self.keys(f)? { if skip.contains(&k) { continue; } if self.own(f, k)?.is_some_and(|x| x.1 & E != 0) { let v = self.geto(f, k)?; self.define(to, k, Desc::data(v, WEC))?; } } Ok(()) }
    fn glob(&mut self, k: K, ic: Option<&std::cell::Cell<Ic>>, soft: bool) -> R {
        if let Some(&(c, _)) = self.glex.get(&k.0) { let v = self.h.cv(c); if v == V::Empty { return Err(self.tdz(Some(k))); } if let Some(i) = ic { i.set(Ic { shape: 0, stamp: 0, a: LEX, b: c.0 }); } return Ok(v); }
        let g = self.gl; if self.has(g, k)? { return self.get_ic(V::Obj(g), k, ic); } if let Some(v) = self.named(k) { return Ok(v); } if soft { return Ok(V::Undef); } let m = format!("{} is not defined", self.h.ktext(k)); Err(self.err(Er::Reference, &m))
    }
    /// ¿Se puede declarar este nombre arriba del todo? 0 `let` y compañía, 1 `var`, 2 función.
    fn declarable(&mut self, k: K, kind: u8) -> R<()> {
        let g = self.gl; let own = self.own(g, k)?; if self.glex.contains_key(&k.0) || kind == 0 && own.is_some_and(|x| x.1 & CF == 0) { let m = format!("Identifier '{}' has already been declared", self.h.ktext(k)); return Err(self.err(Er::Syntax, &m)); }
        let ok = match own { None => kind == 0 || self.is_ext(g)?, Some((_, f)) => kind < 2 || f & CF != 0 || f & ACC == 0 && f & (W | E) == W | E }; if !ok { let m = format!("Cannot declare global '{}'", self.h.ktext(k)); return self.te(m); } Ok(())
    }
    fn set_glob(&mut self, k: K, v: V, ic: Option<&std::cell::Cell<Ic>>, strict: bool) -> R<()> {
        if let Some(&(c, konst)) = self.glex.get(&k.0) { if self.h.cv(c) == V::Empty { return Err(self.tdz(Some(k))); } if konst { return self.te("Assignment to constant variable."); } self.h.set_cv(c, v); return Ok(()); }
        let g = self.gl; if strict && !self.has(g, k)? { let m = format!("{} is not defined", self.h.ktext(k)); return Err(self.err(Er::Reference, &m)); } if !self.put(g, k, v, V::Obj(g), ic)? && strict { return self.te("Cannot assign to read only property"); } Ok(())
    }
    #[cold] fn tdz(&mut self, k: Option<K>) -> V { let m = match k { Some(k) => format!("Cannot access '{}' before initialization", self.h.ktext(k)), None => "Cannot access variable before initialization".into() }; self.err(Er::Reference, &m) }

    // ---------- bucle principal ----------
    /// Bucle principal: solo lo frecuente, para que el compilador lo deje pequeño y rápido.
    fn exec(&mut self, base: usize) -> R<Option<V>> {
        'f: loop {
            let fi = self.fr.len() - 1; if !self.rooms.is_empty() { self.go_room(self.fr[fi].room); } let (code, mut pc, fp, func) = { let f = &self.fr[fi]; (f.code.clone(), f.pc as usize, f.fp as usize, f.func) }; let ops = &code.ops[..];
            macro_rules! t { ($e:expr) => {{ self.fr[fi].pc = pc as u32; $e? }}; }
            macro_rules! safe { () => { if self.h.bytes > self.h.gc_at || { self.ticks -= 1; self.ticks == 0 } { if t!(self.pause()) { return Ok(None); } } }; }
            macro_rules! go { ($t:expr) => {{ let t = $t as usize; let back = t < pc; pc = t; if back { safe!(); } }}; }
            macro_rules! num { ($a:ident, $b:ident, $e:expr) => { if let Some(($a, $b)) = self.st.two() { self.st.join($e); continue; } }; }
            macro_rules! int { ($a:ident, $b:ident, $e:expr) => { if let Some((x, y)) = self.st.two() { let ($a, $b) = (x as i32, y as i32); if $a as f64 == x && $b as f64 == y { self.st.join(V::Num($e as f64)); continue; } } }; }
            loop {
                let op = ops[pc]; pc += 1;
                match op {
                    Op::Get(i) => { self.st.dup(fp + i as usize); continue; } Op::Set(i) => { let n = self.st.len() - 1; self.st.mv(n, fp + i as usize); self.st.truncate(n); continue; } Op::Pop => { self.st.pop(); continue; } Op::Dup => { let n = self.st.len(); self.st.dup(n - 1); continue; }
                    Op::Int(i) => { self.st.push(V::Num(i as f64)); continue; } Op::Num(i) => { self.st.push(V::Num(code.nums[i as usize])); continue; } Op::Undef => { self.st.push(V::Undef); continue; } Op::Null => { self.st.push(V::Null); continue; } Op::True => { self.st.push(V::Bool(true)); continue; } Op::False => { self.st.push(V::Bool(false)); continue; }
                    Op::Str(k) => { let s = self.h.kstr(k); self.st.push(V::Str(s)); continue; } Op::This => { self.st.dup(fp - 1); continue; }
                    Op::GetCk(i) => { let v = self.st.at(fp + i as usize); if v != V::Empty { self.st.push(v); continue; } } Op::Inc1(i) => { let i = fp + i as usize; if let V::Num(n) = self.st.at(i) { self.st.set(i, V::Num(n + 1.)); continue; } } Op::Dec1(i) => { let i = fp + i as usize; if let V::Num(n) = self.st.at(i) { self.st.set(i, V::Num(n - 1.)); continue; } }
                    Op::GetC(i) => { if let V::Cell(c) = self.st.at(fp + i as usize) { let v = self.h.cv(c); if v != V::Empty { self.st.push(v); continue; } } } Op::GetU(i) => { if let Kind::Func(f) = self.h.k(func) { let v = self.h.cv(f.ups[i as usize]); if v != V::Empty { self.st.push(v); continue; } } }
                    Op::Glob(_, i) => { if let Some(c) = code.ics.get(i as usize) { let c = c.get(); if c.a == LEX { let v = self.h.cv(C(c.b)); self.st.push(v); continue; } if let Some(v) = self.get_fast(self.gl, c) { self.st.push(v); continue; } } }
                    Op::Dot(k, i) => { let n = self.st.len() - 1; if let V::Obj(o) = self.st.at(n) { if let Some(c) = code.ics.get(i as usize) { if let Some(v) = self.get_fast(o, c.get()) { self.st.set(n, v); continue; } } if k == k::length { if let Kind::Array(a) = self.h.k(o) { let l = V::from(a.len()); self.st.set(n, l); continue; } } } }
                    Op::Dot2(_, i) => { let n = self.st.len() - 1; if let V::Obj(o) = self.st.at(n) { if let Some(c) = code.ics.get(i as usize) { if let Some(v) = self.get_fast(o, c.get()) { self.st.set(n, v); self.st.push(V::Obj(o)); continue; } } } }
                    Op::SetDot(_, i) => { let n = self.st.len(); if let V::Obj(o) = self.st.at(n - 2) { if let Some(c) = code.ics.get(i as usize) { let v = self.st.at(n - 1); if self.put_fast(o, c.get(), v) { self.st.join(v); continue; } } } }
                    Op::IdxK => { let n = self.st.len(); if let (V::Obj(o), V::Num(d)) = (self.st.at(n - 2), self.st.at(n - 1)) { if let Kind::Array(a) = self.h.k(o) { let u = d as usize; if u as f64 == d { if let Some(v) = a.get(u) { if v != V::Empty { self.st.push(v); continue; } } } } } }
                    Op::Idx => { let n = self.st.len(); if let (V::Obj(o), V::Num(d)) = (self.st.at(n - 2), self.st.at(n - 1)) { if let Kind::Array(a) = self.h.k(o) { let u = d as usize; if u as f64 == d { if let Some(v) = a.get(u) { if v != V::Empty { self.st.join(v); continue; } } } } } }
                    Op::Call(n) => { if t!(self.begin(n as usize, V::Undef)) { safe!(); continue 'f; } continue; }
                    Op::Ret => if let Fk::Plain = self.fr[fi].k { let v = self.st.pop().unwrap_or(V::Undef); self.fr.pop(); self.st.truncate(fp - 2); if self.fr.len() == base { self.out = Out::Ret; return Ok(Some(v)); } self.st.push(v); continue 'f; },
                    Op::Wasm => match self.native_top(super::wasm::step)? { super::wasm::Step::Frame => continue 'f, super::wasm::Step::Yield => return Ok(None), super::wasm::Step::Ret(v) => { self.fr.pop(); self.st.truncate(fp - 2); if self.fr.len() == base { self.out = Out::Ret; return Ok(Some(v)); } self.st.push(v); continue 'f; } },
                    Op::Jmp(t) => { go!(t); continue; } Op::Jt(t) => { let v = self.st.pop().unwrap_or(V::Undef); if self.truthy(v) { go!(t); } continue; } Op::Jf(t) => { let v = self.st.pop().unwrap_or(V::Undef); if !self.truthy(v) { go!(t); } continue; }
                    Op::JLt(t) => if let Some((a, b)) = self.st.two() { self.st.drop2(); if a < b { go!(t); } continue; }, Op::JGe(t) => if let Some((a, b)) = self.st.two() { self.st.drop2(); if !(a < b) { go!(t); } continue; },
                    Op::Add => num!(a, b, V::Num(a + b)), Op::Sub_ => num!(a, b, V::Num(a - b)), Op::Mul => num!(a, b, V::Num(a * b)), Op::Div => num!(a, b, V::Num(a / b)), Op::Mod => if let Some((x, y)) = self.st.two() { let (a, b) = (x as i32, y as i32); if a > 0 && b > 0 && a as f64 == x && b as f64 == y { self.st.join(V::Num((a % b) as f64)); continue; } },
                    Op::Lt => num!(a, b, V::Bool(a < b)), Op::Gt => num!(a, b, V::Bool(a > b)), Op::Le => num!(a, b, V::Bool(a <= b)), Op::Ge => num!(a, b, V::Bool(a >= b)), Op::SEq => num!(a, b, V::Bool(a == b)), Op::SNe => num!(a, b, V::Bool(a != b)),
                    Op::And => int!(a, b, a & b), Op::Or => int!(a, b, a | b), Op::Xor => int!(a, b, a ^ b), Op::Shl => int!(a, b, a.wrapping_shl(b as u32 & 31)), Op::Shr => int!(a, b, a >> (b as u32 & 31)), Op::UShr => int!(a, b, a as u32 >> (b as u32 & 31)),
                    Op::Inc => { let n = self.st.len() - 1; if let V::Num(x) = self.st.at(n) { self.st.set(n, V::Num(x + 1.)); continue; } } Op::Dec => { let n = self.st.len() - 1; if let V::Num(x) = self.st.at(n) { self.st.set(n, V::Num(x - 1.)); continue; } } Op::Not => { let n = self.st.len() - 1; let b = self.truthy(self.st.at(n)); self.st.set(n, V::Bool(!b)); continue; }
                    _ => {}
                }
                match self.native_top(|vm| vm.rare(op, base, fi, &code, pc, fp, func))?  /* lo que cree queda a salvo del recolector: puede llamar a código de la página */ { Go::Next(p) => pc = p, Go::Frame => continue 'f, Go::Done(v) => return Ok(v) }
            }
        }
    }
    /// Una operación con todas sus rarezas. `exec` solo llega aquí cuando su camino corto no sirve.
    #[inline(never)] fn rare(&mut self, op: Op, base: usize, fi: usize, code: &Rc<Code>, mut pc: usize, fp: usize, func: O) -> R<Go> {
            let strict = code.fl & STRICT != 0;
            macro_rules! t { ($e:expr) => {{ self.fr[fi].pc = pc as u32; $e? }}; }
            macro_rules! pop { () => { self.st.pop().unwrap_or(V::Undef) }; }
            macro_rules! top { () => { self.st.at(self.st.len() - 1) }; }
            macro_rules! put { ($e:expr) => {{ let v = $e; let n = self.st.len() - 1; self.st.set(n, v); }}; }
            macro_rules! safe { () => { if self.h.bytes > self.h.gc_at || { self.ticks -= 1; self.ticks == 0 } { if t!(self.pause()) { return Ok(Go::Done(None)); } } }; }
            macro_rules! go { ($t:expr) => {{ let t = $t as usize; let back = t < pc; pc = t; if back { safe!(); } }}; }
            macro_rules! ic { ($i:expr) => { code.ics.get($i as usize) }; }
            macro_rules! arith { ($a:ident, $b:ident, $e:expr) => {{ let y = pop!(); let x = top!(); if let (V::Num($a), V::Num($b)) = (x, y) { put!(V::Num($e)); } else { self.st.push(y); let r = match t!(self.mixed(x, y, op)) { Ok(v) => v, Err(($a, $b)) => V::Num($e) }; self.st.pop(); put!(r); } }}; }
            macro_rules! one { ($n:ident, $e:expr, $($f:tt)*) => {{ let v = top!(); let v = if let V::Num(_) = v { v } else { t!(self.numeric(v)) }; let r = match v { V::Big(s) => { let b = self.big(s).$($f)*; self.new_big(&b) } V::Num($n) => V::Num($e), _ => V::Undef }; put!(r); }}; }
            macro_rules! bits { ($a:ident, $b:ident, $e:expr) => { arith!(x, y, { let ($a, $b) = (num::i32_of(x), num::i32_of(y)); $e }) }; }
            macro_rules! cmp { ($a:ident, $b:ident, $f:expr, $s:expr) => {{ let y = pop!(); let x = top!(); let r = if let (V::Num($a), V::Num($b)) = (x, y) { $f } else { self.st.push(y); let r = t!({ let ($a, $b) = (x, y); $s }); self.st.pop(); r }; put!(V::Bool(r)); }}; }
                match op {
                    Op::Wasm => {} Op::Undef => self.st.push(V::Undef), Op::Null => self.st.push(V::Null), Op::True => self.st.push(V::Bool(true)), Op::False => self.st.push(V::Bool(false)), Op::Empty => self.st.push(V::Empty),
                    Op::Int(i) => self.st.push(V::Num(i as f64)), Op::Num(i) => self.st.push(V::Num(code.nums[i as usize])), Op::Str(k) => { let s = self.h.kstr(k); self.st.push(V::Str(s)); } Op::Big(k) => { let t = self.h.ktext(k); let v = match super::big::B::parse(&t) { Some(b) => self.new_big(&b), None => V::Undef }; self.st.push(v); }
                    Op::Pop => { self.st.pop(); } Op::Dup => { let n = self.st.len(); self.st.dup(n - 1); } Op::Dup2 => { let n = self.st.len(); let (a, b) = (self.st.at(n - 2), self.st.at(n - 1)); self.st.push(a); self.st.push(b); } Op::Swap => { let n = self.st.len(); self.st.swap(n - 1, n - 2); }
                    Op::Rot3 => { let n = self.st.len(); self.st.rotate(n - 3); } Op::Rot4 => { let n = self.st.len(); self.st.rotate(n - 4); } Op::Rot5 => { let n = self.st.len(); self.st.rotate(n - 5); } Op::Dup3 => for _ in 0..3 { let n = self.st.len(); self.st.dup(n - 3); }, Op::JEmp(t) => { if pop!() == V::Empty { pc = t as usize; } }
                    Op::Get(i) => self.st.dup(fp + i as usize), Op::Set(i) => { let v = pop!(); self.st.set(fp + i as usize, v); } Op::GetCk(i) => { let v = self.st.at(fp + i as usize); if v == V::Empty { let this = code.fl & DERIVED != 0; t!(Err(if this { self.err(Er::Reference, "Must call super constructor in derived class before accessing 'this' or returning from derived constructor") } else { self.tdz(None) })); } self.st.push(v); }
                    Op::Inc1(i) | Op::Dec1(i) => { let up = matches!(op, Op::Inc1(_)); let i = fp + i as usize; let v = self.st.at(i); let v = t!(self.numeric(v)); let r = match v { V::Big(s) => { let b = self.big(s).step(up); self.new_big(&b) } V::Num(n) => V::Num(if up { n + 1. } else { n - 1. }), _ => V::Undef }; self.st.set(i, r); }
                    Op::CellE(i) => { let c = self.h.cell(V::Empty); self.st.set(fp + i as usize, V::Cell(c)); } Op::CellU(i) => { let i = fp + i as usize; let v = self.st.at(i); let v = if let V::Cell(_) = v { V::Undef } else { v }; let c = self.h.cell(v); self.st.set(i, V::Cell(c)); }
                    Op::GetC(i) => { let v = if let V::Cell(c) = self.st.at(fp + i as usize) { self.h.cv(c) } else { V::Empty }; if v == V::Empty { t!(Err(self.tdz(None))); } self.st.push(v); }
                    Op::SetC(i) => { let v = pop!(); if let V::Cell(c) = self.st.at(fp + i as usize) { if self.h.cv(c) == V::Empty { t!(Err(self.tdz(None))); } self.h.set_cv(c, v); } } Op::InitC(i) => { let v = pop!(); if let V::Cell(c) = self.st.at(fp + i as usize) { self.h.set_cv(c, v); } }
                    Op::CopyC(i) => { if let V::Cell(c) = self.st.at(fp + i as usize) { let v = self.h.cv(c); let c = self.h.cell(v); self.st.set(fp + i as usize, V::Cell(c)); } }
                    Op::GetU(i) => { let Kind::Func(f) = self.h.k(func) else { return Ok(Go::Done(None)) }; let v = self.h.cv(f.ups[i as usize]); if v == V::Empty { t!(Err(self.tdz(None))); } self.st.push(v); }
                    Op::GetR(i) => { let v = self.st.at(fp + i as usize); let v = if let V::Cell(c) = v { self.h.cv(c) } else { v }; self.st.push(v); } Op::GetUR(i) => { let v = match self.h.k(func) { Kind::Func(f) => self.h.cv(f.ups[i as usize]), _ => V::Undef }; self.st.push(v); }
                    Op::SetU(i) | Op::InitU(i) => { let v = pop!(); let Kind::Func(f) = self.h.k(func) else { return Ok(Go::Done(None)) }; let c = f.ups[i as usize]; if matches!(op, Op::SetU(_)) && self.h.cv(c) == V::Empty { t!(Err(self.tdz(None))); } self.h.set_cv(c, v); }
                    Op::This => { let v = self.st.at(fp - 1); self.st.push(v); } Op::ThisG => self.st.push(V::Obj(self.gl)), Op::NewT => { let v = self.fr[fi].nt; self.st.push(v); } Op::Callee => self.st.push(V::Obj(func)), Op::LinkArgs => self.link_args(fp), Op::Home => { let v = match self.h.k(func) { Kind::Func(f) => f.home.map_or(V::Undef, V::Obj), _ => V::Undef }; self.st.push(v); }
                    Op::Glob(k, i) => { let c = ic!(i).map_or(Ic::default(), |c| c.get()); let v = if c.a == LEX { self.h.cv(C(c.b)) } else if let Some(v) = self.get_fast(self.gl, c) { v } else { t!(self.glob(k, ic!(i), false)) }; self.st.push(v); }
                    Op::GlobT(k) => { let v = t!(self.glob(k, None, true)); self.st.push(v); } Op::SetG(k, i) => { let v = top!(); let c = ic!(i).map_or(Ic { shape: NIL, ..Default::default() }, |c| c.get()); if !(c.a == self.gl.0 && self.put_fast(self.gl, c, v)) { t!(self.set_glob(k, v, ic!(i), strict)); } self.st.pop(); }
                    Op::InitG(k) => { let v = pop!(); if let Some(&(c, _)) = self.glex.get(&k.0) { self.h.set_cv(c, v); } }
                    Op::DeclQ(k, kind) => { t!(self.declarable(k, kind)); } Op::DeclV(k, ev) => { let g = self.gl; if t!(self.own(g, k)).is_none() { self.h.add(g, k, if ev { WEC } else { W | E }, V::Undef); } }
                    Op::DeclF(k, ev) => { let v = top!(); let g = self.gl; let fl = if ev { WEC } else { W | E }; match self.h.own(g, k) { Some((_, f)) if f & CF == 0 => { t!(self.put(g, k, v, V::Obj(g), None)); } _ => self.h.put(g, k, v, fl) } self.st.pop(); }
                    Op::Bag => { let o = self.h.alloc(Kind::Plain, None); self.st.push(V::Obj(o)); } Op::DeclW(k) => { if let V::Obj(o) = pop!() && self.h.own(o, k).is_none() { self.h.add(o, k, WEC, V::Undef); } }
                    Op::DeclL(k, konst) => { let c = self.h.cell(V::Empty); self.glex.insert(k.0, (c, konst)); self.h.epoch += 1; }
                    Op::Dot(k, i) => { let v = top!(); let c = ic!(i).map_or(Ic { shape: NIL, ..Default::default() }, |c| c.get()); if let V::Obj(o) = v { if let Some(r) = self.get_fast(o, c) { put!(r); return Ok(Go::Next(pc)); } if c.b & IC_ACC != 0 { self.fr[fi].pc = pc as u32; if let Some(r) = self.get_acc(o, c) { let r = t!(r); put!(r); return Ok(Go::Next(pc)); } } if k == k::length { if let Kind::Array(a) = self.h.k(o) { put!(V::from(a.len())); return Ok(Go::Next(pc)); } } } let r = t!(self.get_ic(v, k, ic!(i))); put!(r); }
                    Op::Dot2(k, i) => { let v = top!(); let c = ic!(i).map_or(Ic { shape: NIL, ..Default::default() }, |c| c.get()); let r = match v { V::Obj(o) => self.get_fast(o, c), _ => None }; let r = match r { Some(r) => r, None => t!(self.get_ic(v, k, ic!(i))) }; put!(r); self.st.push(v); }
                    Op::SetDot(k, i) => { let v = pop!(); let o = top!(); let c = ic!(i).map_or(Ic { shape: NIL, ..Default::default() }, |c| c.get()); if let V::Obj(x) = o { if self.put_fast(x, c, v) { put!(v); return Ok(Go::Next(pc)); } self.st.push(v); let ok = t!(self.put(x, k, v, o, ic!(i))); if !ok && strict { let m = format!("Cannot assign to read only property '{}' of object", self.h.ktext(k)); t!(self.te::<()>(m)); } self.st.pop(); } else if o.nullish() { let m = format!("Cannot set properties of {} (setting '{}')", if o == V::Null { "null" } else { "undefined" }, self.h.ktext(k)); t!(self.te::<()>(m)); } else { self.st.push(v); t!(self.put_prim(o, k, v, strict)); self.st.pop(); } put!(v); }
                    Op::Idx => { let i = pop!(); let o = top!(); if let (V::Obj(x), V::Num(n)) = (o, i) { let u = n as usize; if u as f64 == n { if let Kind::Array(a) = self.h.k(x) { if let Some(v) = a.get(u) { if v != V::Empty { put!(v); return Ok(Go::Next(pc)); } } } } } self.st.push(i); let r = t!(self.index(o, i)); self.st.pop(); put!(r); }
                    Op::IdxK => { let (o, i) = { let n = self.st.len(); (self.st.at(n - 2), self.st.at(n - 1)) }; if !o.nullish() && !matches!(i, V::Str(_) | V::Num(_) | V::Sym(_)) { let k = t!(self.to_key(i)); let v = self.h.kval(k); put!(v); } let i = top!(); let r = t!(self.index(o, i)); self.st.push(r); }
                    Op::Idx2 => { let i = pop!(); let o = top!(); self.st.push(i); let r = t!(self.index(o, i)); self.st.pop(); put!(r); self.st.push(o); }
                    Op::SetIdx => {
                        let n = self.st.len(); let (o, i, v) = (self.st.at(n - 3), self.st.at(n - 2), self.st.at(n - 1)); let mut done = false;
                        if let (V::Obj(x), V::Num(d)) = (o, i) { let u = d as usize; let odd = self.h.spiky; let ob = self.h.m(x); if u as f64 == d && ob.fl == 0 && !odd { if let Kind::Array(a) = &mut ob.k { if u < a.len() { a.set(u, v); done = true; } else if u == a.len() { a.push(v); self.h.bytes += 8; done = true; } } } }
                        if !done { self.fr[fi].pc = pc as u32; let V::Obj(x) = o else { if o.nullish() { let k = self.show(i); let m = format!("Cannot set properties of {} (setting '{k}')", if o == V::Null { "null" } else { "undefined" }); return t!(self.te(m)); } let k = t!(self.to_key(i)); t!(self.put_prim(o, k, v, strict)); self.st.truncate(n - 3); self.st.push(v); return Ok(Go::Next(pc)) }; let k = t!(self.to_key(i)); let ok = t!(self.put(x, k, v, o, None)); if !ok && strict { let m = format!("Cannot assign to read only property '{}' of object", self.h.ktext(k)); t!(self.te::<()>(m)); } } self.st.truncate(n - 3); self.st.push(v);
                    }
                    Op::DelDot(k) => { let v = top!(); let o = t!(self.to_obj(v)); let r = t!(self.delete(o, k)); if !r && strict { t!(self.te::<()>("Cannot delete property")); } put!(V::Bool(r)); } Op::DelIdx => { let n = self.st.len(); let (v, i) = (self.st.at(n - 2), self.st.at(n - 1)); let o = t!(self.to_obj(v)); let k = t!(self.to_key(i)); let r = t!(self.delete(o, k)); if !r && strict { t!(self.te::<()>("Cannot delete property")); } self.st.pop(); put!(V::Bool(r)); }
                    // busca el `set` a partir del padre de la clase, no de `this`: el de la propia clase se llamaría a sí mismo
                    Op::SupBase => { let p = match top!() { V::Obj(h) => t!(self.proto_of(h)), _ => None }; put!(p.map_or(V::Null, V::Obj)); }
                    Op::SupSet(k) => { let n = self.st.len() - 3 - (k == NOK) as usize; let (this, b, v) = (self.st.at(n), self.st.at(n + 1), top!()); let V::Obj(p) = b else { return t!(self.te("Cannot set properties of null")) }; let k = if k == NOK { let key = self.st.at(n + 2); t!(self.to_key(key)) } else { k }; if !t!(self.put(p, k, v, this, None)) && strict { let m = format!("Cannot assign to read only property '{}' of object", self.h.ktext(k)); t!(self.te::<()>(m)); } self.st.truncate(n); self.st.push(v); }
                    Op::SupGet => { let n = self.st.len() - 3; let (this, b, key) = (self.st.at(n), self.st.at(n + 1), self.st.at(n + 2)); let V::Obj(p) = b else { return t!(self.te("Cannot read properties of null")) }; let k = t!(self.to_key(key)); let r = t!(self.get_from(p, k, this)); self.st.truncate(n); self.st.push(r); }
                    Op::PrivGet => { let n = self.st.len(); let r = t!(self.priv_get(self.st.at(n - 2), self.st.at(n - 1))); self.st.pop(); put!(r); } Op::PrivGet2 => { let n = self.st.len(); let o = self.st.at(n - 2); let r = t!(self.priv_get(o, self.st.at(n - 1))); self.st.set(n - 2, r); self.st.set(n - 1, o); }
                    Op::PrivSet => { let n = self.st.len(); let (o, k, v) = (self.st.at(n - 3), self.st.at(n - 2), self.st.at(n - 1)); let (x, _, i, f) = t!(self.private(o, k)); if f & ACC != 0 { let s = match self.h.o(x).slots.at(i) { V::Obj(a) => self.h.acc(a).map_or(V::Undef, |x| x.1), _ => V::Undef }; if s == V::Undef { t!(self.te::<()>("private member was defined without a setter")); } t!(self.call(s, o, &[v])); } else if f & W == 0 { t!(self.te::<()>("Private method is not writable")); } else { self.h.m(x).slots.set(i, v); } self.st.truncate(n - 3); self.st.push(v); }
                    Op::PrivIn => { let o = pop!(); let k = top!(); let (V::Obj(o), V::Sym(k)) = (o, k) else { return { self.fr[fi].pc = pc as u32; self.te("Cannot use 'in' operator to search for a private field in a non-object") } }; put!(V::Bool(self.h.own(o, k).is_some())); } Op::PrivSym(k) => { let s = self.h.kstr(k); let k = self.h.symbol(s, 2); self.st.push(V::Sym(k)); }
                    Op::Obj => { let s = self.p.obj_shape; let o = self.h.alloc_sh(Kind::Plain, s, 0); self.st.push(V::Obj(o)); } Op::Arr(n) => { let v = self.st.split_off(self.st.len() - n as usize); let a = self.array(v); self.st.push(a); }
                    Op::Push | Op::PushHole => { let v = if let Op::Push = op { pop!() } else { V::Empty }; if let V::Obj(a) = top!() { if let Kind::Array(x) = &mut self.h.m(a).k { x.push(v); self.h.bytes += 8; } } } Op::Spread => { let n = self.st.len(); t!(self.spread(self.st.at(n - 2), self.st.at(n - 1))); self.st.truncate(n - 1); }
                    Op::CopyObj => { let n = self.st.len(); if let V::Obj(o) = self.st.at(n - 2) { t!(self.copy_props(o, self.st.at(n - 1), &[])); } self.st.truncate(n - 1); }
                    Op::ObjRest(c) => { let n = self.st.len() - c as usize; let mut ks = vec![]; for i in 0..c as usize { let v = self.st.at(n + i); ks.push(t!(self.to_key(v))); } let o = self.obj(); self.st.push(V::Obj(o)); t!(self.copy_props(o, self.st.at(n - 1), &ks)); self.st.truncate(n - 1); self.st.push(V::Obj(o)); }
                    Op::Prop(k, i) => { let v = pop!(); if let V::Obj(o) = top!() { let c = ic!(i).map_or(Ic { shape: NIL, ..Default::default() }, |c| c.get()); let ob = &mut self.h.objs[o.0 as usize]; if ob.shape == c.shape && c.stamp == self.h.gcs && ob.slots.len() == c.b as usize { ob.shape = c.a; ob.slots.push(v); self.h.bytes += 8; } else { let old = ob.shape; let n = ob.slots.len(); self.h.put(o, k, v, WEC); let new = self.h.o(o).shape; if new != old && self.h.o(o).slots.len() == n + 1 && !self.h.shapes[new as usize].unique { if let Some(c) = ic!(i) { c.set(Ic { shape: old, stamp: self.h.gcs, a: new, b: n as u32 }); } } } } }
                    Op::PropK => { let n = self.st.len(); let (o, k, v) = (self.st.at(n - 3), self.st.at(n - 2), self.st.at(n - 1)); let k = t!(self.to_key(k)); if let V::Obj(o) = o { self.set_name(v, k); self.h.put(o, k, v, WEC); } self.st.truncate(n - 2); } Op::Proto => { let v = pop!(); if let V::Obj(o) = top!() { match v { V::Obj(p) => self.h.set_proto(o, Some(p)), V::Null => self.h.set_proto(o, None), _ => {} } } }
                    Op::DefO(kind) => { let n = self.st.len(); let (o, k, f) = (self.st.at(n - 3), self.st.at(n - 2), self.st.at(n - 1)); let k = t!(self.to_key(k)); if let V::Obj(o) = o { self.set_home(f, o, k, ["", "get ", "set "][kind as usize - 1]); if kind == 1 { self.h.put(o, k, f, WEC); } else { t!(self.accessor(o, k, kind, f, E | CF)); } } self.st.truncate(n - 2); }
                    Op::Fn(id) => { let f = self.closure(func, id, fp); self.st.push(f); if self.h.bytes > self.h.gc_at { t!(self.pause()); } } Op::Class => { let n = self.st.len(); let V::Obj(f) = self.st.at(n - 1) else { return Ok(Go::Done(None)) }; let p = t!(self.new_class(self.st.at(n - 2), f)); self.st.set(n - 2, V::Obj(f)); self.st.set(n - 1, V::Obj(p)); }
                    Op::DefM(kind, stat) => { let n = self.st.len(); let (V::Obj(c), V::Obj(p)) = (self.st.at(n - 4), self.st.at(n - 3)) else { return Ok(Go::Done(None)) }; t!(self.member(c, p, self.st.at(n - 2), self.st.at(n - 1), kind, stat)); self.st.truncate(n - 2); }
                    Op::Statics => { let V::Obj(c) = top!() else { return Ok(Go::Next(pc)) }; let l = if let Kind::Func(f) = &mut self.h.m(c).k { f.cls.as_mut().map_or(vec![], |c| std::mem::take(&mut c.1)) } else { vec![] }; for f in &l { self.st.push(f.key); self.st.push(f.val); } let n = l.len() * 2; for f in l { t!(self.add_field(c, f, false)); } let m = self.st.len() - n; self.st.truncate(m); }
                    Op::SupOf => { let p = match top!() { V::Obj(f) => t!(self.proto_of(f)), _ => None }; put!(p.map_or(V::Null, V::Obj)); } Op::Unbound => { if pop!() != V::Empty { let e = self.err(Er::Reference, "Super constructor may only be called once"); t!(Err(e)); } } Op::InitS => { let c = top!(); let this = self.st.at(self.st.len() - 2); if let V::Obj(c) = c { t!(self.init_fields(this, c)); } self.st.pop(); }
                    Op::InitF => { let this = self.st.at(fp - 1); t!(self.init_fields(this, func)); } Op::SupCall(n) => { let r = t!(self.super_call(Some(n as usize))); self.st.push(r); } Op::SupCallA => { let r = t!(self.super_call(None)); self.st.push(r); }
                    Op::Eval(n) => { let eye = pop!(); let i = self.st.len() - if n == NIL { 1 } else { n as usize }; let (f, x) = (self.st.at(i - 2), if n == NIL { let a = top!(); t!(self.index(a, V::Num(0.))) } else if n > 0 { self.st.at(i) } else { V::Undef }); if let (V::Obj(f), V::Str(x), V::Obj(eye)) = (f, x, eye) && matches!(self.h.k(f), Kind::Native { name: k::eval, .. }) { self.fr[fi].pc = pc as u32; let f = t!(self.near_eval(x, eye)); self.st.set(i - 2, f); self.st.set(i - 1, V::Obj(self.gl)); } }
                    Op::Call(n) => { if t!(self.begin(n as usize, V::Undef)) { safe!(); return Ok(Go::Frame); } } Op::New(n) => { let n = n as usize; let i = self.st.len() - n; let f = self.st.at(i - 1); if !self.is_ctor(f) { self.fr[fi].pc = pc as u32; let s = self.show(f); return self.te(format!("{} is not a constructor", if s == "function" { "function" } else { &s })); } self.st.insert(i, V::Empty); if t!(self.begin(n, f)) { safe!(); return Ok(Go::Frame); } }
                    Op::CallA => { let a = pop!(); let l = t!(self.list(a)); let n = l.len(); self.st.extend(l); if t!(self.begin(n, V::Undef)) { safe!(); return Ok(Go::Frame); } } Op::NewA => { let a = pop!(); let f = top!(); if !self.is_ctor(f) { t!(self.te::<()>("not a constructor")); } let l = t!(self.list(a)); let n = l.len(); self.st.push(V::Empty); self.st.extend(l); if t!(self.begin(n, f)) { safe!(); return Ok(Go::Frame); } }
                    Op::RetD => { let this = pop!(); if top!().obj().is_none() { if !matches!(top!(), V::Undef) { t!(self.te::<()>("Derived constructors may only return object or undefined")); } if this == V::Empty { let e = self.err(Er::Reference, "Must call super constructor in derived class before accessing 'this' or returning from derived constructor"); t!(Err(e)); } put!(this); } }
                    Op::Ret => {
                        let mut v = pop!(); let f = self.fr.pop().unwrap(); match f.k { Fk::Plain => {} Fk::New => if v.obj().is_none() { v = self.st.at(fp - 1); }, Fk::Async(p, _) => { self.resolve(p, v); v = V::Obj(p); } Fk::Gen(g) => if let Kind::Co(c) = &mut self.h.m(g).k { c.state = Cs::Done; } }
                        self.st.truncate(fp - 2); if self.fr.len() == base { self.out = Out::Ret; return Ok(Go::Done(Some(v))); } self.st.push(v); return Ok(Go::Frame);
                    }
                    Op::Throw => { let v = pop!(); t!(Err(v)); } Op::ThrowK(NOK) => { let e = self.err(super::obj::Er::Reference, "Invalid left-hand side in assignment"); t!(Err(e)); } Op::ThrowK(k::super_) => { let e = self.err(Er::Reference, "Unsupported reference to 'super'"); t!(Err(e)); } Op::ThrowK(k) => { let m = format!("Assignment to constant variable '{}'.", self.h.ktext(k)); t!(self.te::<()>(m)); }
                    Op::Sub(t) => { self.st.push(V::Num(pc as f64)); pc = t as usize; } Op::RetSub(s) => { if let V::Num(n) = self.st.at(fp + s as usize) { pc = n as usize; } }
                    Op::Tpl(n) => { let i = self.st.len() - n as usize; let mut r = self.h.empty; for j in 0..n as usize { let v = self.st.at(i + j); let s = t!(self.to_str(v)); r = t!(self.cat(r, s)); self.st.set(i + j, V::Str(r)); } self.st.truncate(i); self.st.push(V::Str(r)); }
                    Op::Tag(i) => { let i = i as usize; let mut v = code.tpc.borrow()[i]; if v == V::Undef { let (c, r) = &code.tpl[i]; let cooked: Vec<V> = c.iter().map(|&k| if k == NOK { V::Undef } else { V::Str(self.h.kstr(k)) }).collect(); let raw: Vec<V> = r.iter().map(|&k| V::Str(self.h.kstr(k))).collect(); v = self.array(cooked); self.st.push(v); let raw = self.array(raw); self.st.pop(); if let (V::Obj(a), V::Obj(b)) = (v, raw) { self.h.add(a, k::raw, 0, raw); self.h.m(a).fl |= FROZEN | NOEXT; self.h.m(b).fl |= FROZEN | NOEXT; } code.tpc.borrow_mut()[i] = v; } self.st.push(v); }
                    Op::Re(i) => { let (a, b) = code.res[i as usize]; let v = t!(self.regex(a, b)); self.st.push(v); } Op::ToKey => { let v = top!(); if !matches!(v, V::Str(_) | V::Num(_) | V::Sym(_)) { let k = t!(self.to_key(v)); let v = self.h.kval(k); put!(v); } } Op::ToNum => { let v = top!(); if !matches!(v, V::Num(_)) { let v = t!(self.numeric(v)); put!(v); } } Op::HasW(k) => { let v = top!(); let r = t!(self.in_with(v, k)); self.st.push(V::Bool(r)); } Op::ToObj => { let v = top!(); let o = t!(self.to_obj(v)); put!(V::Obj(o)); }
                    Op::GetW(k) => { let V::Obj(o) = top!() else { return Ok(Go::Done(None)) }; if t!(self.has(o, k)) { let r = t!(self.geto(o, k)); put!(r); } else if strict { let m = format!("{} is not defined", self.h.ktext(k)); let e = self.err(Er::Reference, &m); t!(Err(e)); } else { put!(V::Undef); } }
                    Op::SetW(k) => { let n = self.st.len(); let (o, v) = (self.st.at(n - 2), top!()); let V::Obj(x) = o else { return Ok(Go::Done(None)) }; if !t!(self.has(x, k)) && strict { let m = format!("{} is not defined", self.h.ktext(k)); let e = self.err(Er::Reference, &m); t!(Err(e)); } if !t!(self.put(x, k, v, o, None)) && strict { t!(self.te::<()>("Cannot assign to read only property")); } self.st.truncate(n - 2); self.st.push(v); }
                    Op::Plus => { let v = top!(); if !matches!(v, V::Num(_)) { let n = t!(self.to_num(v)); put!(V::Num(n)); } }
                    Op::NeedObj => { if top!().nullish() { let s = self.show(top!()); t!(self.te::<()>(format!("Cannot destructure '{s}' as it is {s}."))); } } Op::Import => { let v = top!(); let r = t!(self.import(v, func)); put!(r); } Op::Meta => { let r = self.meta(func); self.st.push(r); }
                    Op::Jmp(t) => go!(t), Op::Jt(t) => { let v = pop!(); if self.truthy(v) { go!(t); } } Op::Jf(t) => { let v = pop!(); if !self.truthy(v) { go!(t); } } Op::Jtk(t) => { if self.truthy(top!()) { pc = t as usize; } else { self.st.pop(); } } Op::Jfk(t) => { if !self.truthy(top!()) { pc = t as usize; } else { self.st.pop(); } }
                    Op::Jnn(t) => { if !top!().nullish() { pc = t as usize; } else { self.st.pop(); } } Op::Jdef(t) => { if top!() != V::Undef { pc = t as usize; } else { self.st.pop(); } } Op::Jnul(t) => { if top!().nullish() { self.st.pop(); pc = t as usize; } } Op::Jnul2(t) => { let n = self.st.len(); if self.st.at(n - 2).nullish() { self.st.truncate(n - 2); pc = t as usize; } }
                    Op::JLt(t) | Op::JGe(t) => { let y = pop!(); let x = pop!(); let r = if let (V::Num(a), V::Num(b)) = (x, y) { a < b } else { self.st.push(x); self.st.push(y); let r = t!(self.less(x, y, true)) == Some(true); self.st.pop(); self.st.pop(); r }; if r == matches!(op, Op::JLt(_)) { go!(t); } }
                    Op::Not => { let v = top!(); put!(V::Bool(!self.truthy(v))); } Op::Neg => one!(n, -n, neg()), Op::BitNot => one!(n, !num::i32_of(n) as f64, not()), Op::Typeof => { let k = self.type_of(top!()); let s = self.h.kstr(k); put!(V::Str(s)); }
                    Op::Inc => one!(n, n + 1., step(true)), Op::Dec => one!(n, n - 1., step(false)),
                    Op::Add => { let y = pop!(); let x = top!(); if let (V::Num(a), V::Num(b)) = (x, y) { put!(V::Num(a + b)); } else { self.st.push(y); let r = t!(self.add(x, y)); self.st.pop(); put!(r); } }
                    Op::Sub_ => arith!(a, b, a - b), Op::Mul => arith!(a, b, a * b), Op::Div => arith!(a, b, a / b), Op::Mod => arith!(a, b, if a >= 0. && b > 0. && a < 9e15 && b < 9e15 && a.fract() == 0. && b.fract() == 0. { (a as i64 % b as i64) as f64 } else { a % b }), Op::Exp => arith!(a, b, super::base::pow(a, b)),
                    Op::Shl => bits!(a, b, a.wrapping_shl(b as u32 & 31) as f64), Op::Shr => bits!(a, b, (a >> (b as u32 & 31)) as f64), Op::UShr => bits!(a, b, (a as u32 >> (b as u32 & 31)) as f64), Op::And => bits!(a, b, (a & b) as f64), Op::Or => bits!(a, b, (a | b) as f64), Op::Xor => bits!(a, b, (a ^ b) as f64),
                    Op::Lt => cmp!(a, b, a < b, Ok::<_, V>(self.less(a, b, true)? == Some(true))), Op::Gt => cmp!(a, b, a > b, Ok::<_, V>(self.less(b, a, false)? == Some(true))), Op::Le => cmp!(a, b, a <= b, Ok::<_, V>(self.less(b, a, false)? == Some(false))), Op::Ge => cmp!(a, b, a >= b, Ok::<_, V>(self.less(a, b, true)? == Some(false))),
                    Op::Eq => cmp!(a, b, a == b, self.eq(a, b)), Op::Ne => cmp!(a, b, a != b, self.eq(a, b).map(|x| !x)), Op::SEq => { let y = pop!(); let x = top!(); let r = self.seq(x, y); put!(V::Bool(r)); } Op::SNe => { let y = pop!(); let x = top!(); let r = self.seq(x, y); put!(V::Bool(!r)); }
                    Op::In => { let n = self.st.len(); let (k, o) = (self.st.at(n - 2), self.st.at(n - 1)); let V::Obj(o) = o else { self.fr[fi].pc = pc as u32; return self.te("Cannot use 'in' operator to search for a key in a non-object") }; let k = t!(self.to_key(k)); let r = t!(self.has(o, k)); self.st.pop(); put!(V::Bool(r)); } Op::InstOf => { let n = self.st.len(); let r = t!(self.instance_of(self.st.at(n - 2), self.st.at(n - 1))); self.st.pop(); put!(V::Bool(r)); }
                    Op::Iter(kind) => { let v = top!(); let r = match kind { 0 => t!(self.for_in(v)), 1 => t!(self.iter(v)), _ => t!(self.async_iter(v)) }; put!(r); }
                    Op::ForOf(s, t) => { let it = self.st.at(fp + s as usize); match t!(self.step(it)) { Some(v) => self.st.push(v), None => pc = t as usize } } Op::NextV(s) => { let it = self.st.at(fp + s as usize); let v = t!(self.step(it)); self.st.push(v.unwrap_or(V::Undef)); }
                    Op::RestV(s) => { let it = self.st.at(fp + s as usize); let a = self.array(vec![]); self.st.push(a); while let Some(v) = t!(self.step(it)) { if let V::Obj(a) = a { if let Kind::Array(x) = &mut self.h.m(a).k { x.push(v); self.h.bytes += 8; } } if self.h.bytes > self.h.gc_at { t!(self.pause()); } } }
                    Op::IterClose(s) | Op::IterCloseQ(s) => { let s = fp + s as usize; let it = self.st.at(s); self.st.set(s, V::Undef); self.st.push(it); t!(self.iter_close(it, matches!(op, Op::IterCloseQ(_)))); self.st.pop(); }
                    Op::NextA(s) => { let it = self.st.at(fp + s as usize); let r = t!(self.next_async(it)); self.st.push(r); } Op::ResDone(t) => { let r = top!(); if r.obj().is_none() { t!(self.te::<()>("Iterator result is not an object")); } let d = t!(self.get(r, k::done)); if self.truthy(d) { self.st.pop(); pc = t as usize; } else { let v = t!(self.get(r, k::value)); put!(v); } }
                    Op::Gen => { let asy = code.fl & ASYNC != 0; self.fr[fi].pc = pc as u32; self.ripen(func); let def = if asy { self.p.agen } else { self.p.gen_ }; let p = t!(self.geto(func, k::prototype)).obj().unwrap_or(def); let g = self.h.alloc(Kind::Co(Box::new(Co { fr: None, stack: Vals::default(), state: Cs::Start, asy, q: VecDeque::new() })), Some(p)); self.fr[fi].k = Fk::Gen(g); self.park(g, Cs::Start); if self.fr.len() == base { self.out = Out::Ret; return Ok(Go::Done(Some(V::Obj(g)))); } self.st.push(V::Obj(g)); return Ok(Go::Frame); }
                    Op::Yield | Op::YieldD => { let v = pop!(); self.fr[fi].pc = pc as u32; let Fk::Gen(g) = self.fr[fi].k else { return Ok(Go::Done(None)) }; self.park(g, Cs::Paused); self.out = Out::Yield; return Ok(Go::Done(Some(v))); }
                    Op::YieldS(s) => {
                        let it = self.st.at(fp + s as usize); let n = self.st.len(); let (v, m) = (self.st.at(n - 2), self.st.at(n - 1)); let m = if let V::Num(m) = m { m as u8 } else { 0 }; self.fr[fi].pc = pc as u32; let r = t!(self.delegate(it, v, m)); self.st.truncate(n - 2);
                        match r { (v, true) => { self.st.push(v); self.st.push(V::Bool(m == 1)); } (v, false) => { let Fk::Gen(g) = self.fr[fi].k else { return Ok(Go::Done(None)) }; self.fr[fi].pc = pc as u32 - 1; self.park(g, Cs::Paused); self.out = Out::Raw; return Ok(Go::Done(Some(v))); } }
                    }
                    Op::Disp(a, s) => { let s = fp + s as usize; if a == 0 { let l = self.pile(); self.st.set(s, l); } let l = self.st.at(s); match a { 0 => {} 1 | 2 => { let v = top!(); t!(self.disp_add(l, v, a == 2)); } 3 => { let e = pop!(); t!(self.disp_err(l, e)); } _ => { let r = t!(self.disp_next(l)); if a == 5 { let go = r.is_some(); if let Some(v) = r { self.st.push(v); } self.st.push(V::Bool(go)); } } } }
                    Op::CloseA(s, t) => { let i = fp + s as usize; let it = self.st.at(i); self.st.set(i, V::Undef); self.st.push(it); let r = t!(self.close_async(it)); self.st.pop(); match r { Some(r) => self.st.push(r), None => pc = t as usize } }
                    Op::NeedRes => { let r = pop!(); if r.obj().is_none() { t!(self.te::<()>("Iterator result is not an object")); } }
                    Op::DelA(s) => { let it = self.st.at(fp + s as usize); let n = self.st.len(); let (v, m) = (self.st.at(n - 2), self.st.at(n - 1)); let (r, c) = t!(self.delegate_async(it, v, if let V::Num(m) = m { m as u8 } else { 0 })); self.st.truncate(n - 2); self.st.push(r); self.st.push(V::from(c as i32)); }
                    Op::DelB => { let c = pop!(); let r = pop!(); let c = if let V::Num(c) = c { c as u8 } else { 0 }; let (v, d) = if c == 2 { (r, 2) } else if c == 3 { t!(self.te("The iterator does not provide a 'throw' method")) } else { if r.obj().is_none() { t!(self.te::<()>("Iterator result is not an object")); } self.st.push(r); let d = t!(self.get(r, k::done)); let d = self.truthy(d); let v = t!(self.get(r, k::value)); self.st.pop(); (v, if d { 1 + c as i32 } else { 0 }) }; self.st.push(v); self.st.push(V::from(d)); }
                    Op::JNext(t) => { if top!() == V::Num(1.) { self.st.pop(); } else { pc = t as usize; } }
                    Op::Await | Op::AwaitD => {
                        let v = pop!(); self.fr[fi].pc = pc as u32; let co = match self.fr[fi].k { Fk::Async(_, c) if c != NIL => O(c), Fk::Async(p, _) => { let c = self.h.alloc(Kind::Co(Box::new(Co { fr: None, stack: Vals::default(), state: Cs::Start, asy: false, q: VecDeque::new() })), None); self.fr[fi].k = Fk::Async(p, c.0); c } Fk::Gen(g) => g, _ => return t!(self.te("await")) };
                        self.st.push(V::Obj(co)); t!(self.await_on(v, co)); self.st.pop(); let k = self.fr[fi].k; self.park(co, Cs::Waiting); self.out = Out::Await; let Fk::Async(p, _) = k else { return Ok(Go::Done(Some(V::Undef))) }; if self.fr.len() == base { return Ok(Go::Done(Some(V::Obj(p)))); } self.st.push(V::Obj(p)); return Ok(Go::Frame);
                    }
                }
        Ok(Go::Next(pc))
    }
    /// Poner una propiedad a un texto, un número…: solo sirve si su prototipo tiene un `set` para ella.
    #[cold] fn put_prim(&mut self, o: V, k: K, v: V, strict: bool) -> R<()> { let ok = self.native_top(|vm| { let p = vm.to_obj(o)?; if matches!(o, V::Str(_)) && vm.own(p, k)?.is_some() { return Ok(false); } match vm.h.proto(p) { Some(q) => vm.put(q, k, v, o, None), None => Ok(false) } })?; if !ok && strict { let m = format!("Cannot create property '{}' on {}", self.h.ktext(k), { let t = self.type_of(o); self.h.ktext(t) }); return self.te(m); } Ok(()) }
    fn set_name(&mut self, v: V, k: K) { if let V::Obj(o) = v { if let Kind::Func(f) = self.h.k(o) { let fs = f.s.fns.borrow(); let i = &fs[f.id as usize]; if i.name == NOK && i.fl & NAMED == 0 && (self.h.o(o).fl & LAZY != 0 || (i.fl & CTOR != 0 && self.h.own(o, k::name).is_none_or(|(i, _)| self.h.o(o).slots.at(i) == V::Str(self.h.empty)))) { drop(fs); let n = self.h.title(k); self.ripen(o); let s = self.new_str(&n); self.h.put(o, k::name, s, CF); } } } }
    fn index(&mut self, o: V, i: V) -> R {
        if let (V::Str(s), V::Num(n)) = (o, i) { let u = n as usize; if u as f64 == n { return Ok(if u < self.h.slen(s) { V::Str(self.h.sub(s, u, u + 1)) } else { V::Undef }); } } if let (V::Obj(x), V::Num(n)) = (o, i) { let u = n as usize; if u as f64 == n && matches!(self.h.k(x), Kind::Typed { .. }) { return Ok(self.typed_get(x, u).unwrap_or(V::Undef)); } }
        if o.nullish() { let k = self.show(i); return self.te(format!("Cannot read properties of {} (reading '{k}')", if o == V::Null { "null" } else { "undefined" })); } let k = self.to_key(i)?; self.get_ic(o, k, None)
    }
    /// `yield*`: pasa la petición al iterador de dentro.
    fn delegate(&mut self, it: V, v: V, mode: u8) -> R<(V, bool)> {
        let V::Obj(o) = it else { return Ok((V::Undef, true)) }; let (g, next) = match self.h.k(o) { Kind::Iter(b) => match &**b { Iter::Gen(g, n, _) => (*g, *n), _ if self.h.proto(o).is_some() && mode > 0 => (it, V::Undef), _ => return Ok(if mode == 1 { (v, true) } else if mode == 2 { self.te("The iterator does not provide a 'throw' method")? } else { match self.step(it)? { Some(v) => (self.iter_res(v, false), false), None => (V::Undef, true) } }) }, _ => return Ok((V::Undef, true)) };
        let r = if mode == 0 { self.call(next, g, &[v])? } else { let f = self.get(g, if mode == 1 { k::return_ } else { k::throw })?; if f.nullish() { if mode == 1 { return Ok((v, true)); } self.iter_close(it, false)?; return self.te("The iterator does not provide a 'throw' method"); } self.call(f, g, &[v])? };
        if r.obj().is_none() { return self.te("Iterator result is not an object"); } let d = self.get(r, k::done)?; if !self.truthy(d) { return Ok((r, false)); } Ok((self.get(r, k::value)?, true))
    }
    /// Lo mismo en un generador asíncrono: lo que hay que esperar y qué hacer después (0 mirar el resultado, 1 también, pero venía de un `return`, 2 salir con ese valor, 3 protestar porque no tiene `throw`).
    fn delegate_async(&mut self, it: V, v: V, mode: u8) -> R<(V, u8)> {
        let V::Obj(o) = it else { return self.te("yield*") }; let Kind::Iter(b) = self.h.k(o) else { return self.te("yield*") }; let (g, n, sync) = match **b { Iter::Gen(g, n, _) => (g, n, false), Iter::Async(g, n) => (g, n, true), _ => return self.te("yield*") };
        if sync { return Ok((self.from_sync(g, n, mode, Some(v))?, (mode == 1) as u8)); } if mode == 0 { return Ok((self.call(n, g, &[v])?, 0)); }
        let f = self.get(g, if mode == 1 { k::return_ } else { k::throw })?; if !f.nullish() { return Ok((self.call(f, g, &[v])?, (mode == 1) as u8)); } if mode == 1 { return Ok((v, 2)); } Ok((self.close_async(it)?.unwrap_or(V::Undef), 3))
    }
}
