//! Motor de JavaScript propio: intérprete sin generar código máquina, con límites de tiempo y memoria por página.
pub mod attrs;
pub mod base;
pub mod big;
pub mod bytes;
pub mod comp;
pub mod date;
pub mod dom;
pub mod crew;
pub mod draw;
pub mod webgl;
pub mod tune;
pub mod heap;
pub mod mirror;
pub mod tree;
pub mod num;
pub mod obj;
#[macro_use] pub mod parse;
pub mod promise;
pub mod regexp;
pub mod rooms;
pub mod run;
pub mod uni;
pub mod wasm;
pub mod web;
#[cfg(test)] pub mod tests;
#[cfg(test)] pub mod tests_web;
#[cfg(test)] mod tests_262;
use crate::util::Map;
use heap::*;
use parse::Script;
use promise::{Cap, Job};
use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// Argumentos de una función del sistema: su sitio en la pila.
#[derive(Clone, Copy)] pub struct A { pub b: u32, pub n: u32 }
/// Prototipos y piezas que el motor necesita aunque la página cambie los nombres globales.
pub struct Protos {
    pub object: O, pub function: O, pub array: O, pub string: O, pub number: O, pub boolean: O, pub symbol: O, pub bigint: O, pub errs: [O; 7], pub aggregate: O, pub suppressed: O, pub gen_: O, pub agen: O, pub genfn: O, pub asyncfn: O, pub agenfn: O, pub iterator: O, /** los prototipos de los iteradores del sistema y su `next`: listas, textos, Map, Set, RegExp, los de `map` o `filter` y los de `Iterator.from` */ pub its: [O; 7], pub nexts: [V; 7], /** lo guardado en los WeakMap cuya clave es un símbolo */ pub syms: O, /** los constructores Iterator y RegExp */ pub iter_c: V, pub re_c: V, pub promise: O, pub promise_c: V, pub map: O, pub set: O, pub weakmap: O, pub weakset: O, pub weakref: O, pub finals: O, pub regexp: O, pub date: O, pub buf: O, pub shared: O, pub buf_c: [V; 2], /** el `add` de Set y el `set` de Map de fábrica */ pub adds: [V; 2], /** los prototipos de DisposableStack y AsyncDisposableStack */ pub piles: [O; 2], /** lo que trae de fábrica el prototipo de RegExp, para saber si alguien lo ha cambiado */ pub re_own: Vec<V>, pub view: O, pub typed: Vec<O>, pub typed_c: Vec<V>, pub typed_base: V, /** el `get` y `set` que siempre fallan */ pub thrower: V, /** las funciones de `lenguaje.js`, si ya se han leído */ pub js: V, /** el `Symbol.species` de cada constructor de datos, para saber si sigue siendo el suyo */ pub specs: Vec<(O, V)>,
    pub has_inst: V, pub arr_values: V, /** el constructor Array y su `Symbol.species`, para saber si siguen siendo los suyos */ pub arr_ctor: V, pub arr_spec: V, pub gen_next: V, pub obj_shape: u32, pub arr_shape: u32, pub iter_shape: u32,
}
pub const MEM: usize = 256 << 20; /// Trazas del laboratorio.
pub(crate) fn tic() -> bool { option_env!("NAV_LAB").is_some() && std::env::var_os("NAV_TIC").is_some() }
const TIME: Duration = Duration::from_secs(20);
pub struct Vm {
    pub h: Heap, pub st: Vals, pub fr: Vec<run::Frame>, pub scripts: Vec<Rc<Script>>, pub gl: O, pub glex: Map<u32, (C, bool)>, /** el documento en el que se está y los demás: ver `rooms` */ pub room: u32, pub rooms: Vec<rooms::Room>, pub p: Protos,
    /// De la función del sistema en curso.
    pub callee: O, pub magic: K, pub nt: V,
    pub depth: u32, pub lim: usize, pub ticks: u32, /** cuándo se recogió la memoria */ clean: Instant, pub slice: Instant, pub stop_at: Instant, left: Duration, pub fatal: &'static str, /** por dónde iba al pasarse de tiempo */ pub at: String, /** vueltas que ha dado; un trabajo largo es siempre la misma */ pub lap: u32, /** veces que se ha pasado de tiempo */ strikes: u8, /** no puede convertir texto en código */ pub noeval: bool, pub dead: bool, pub out: run::Out,
    pub micro: VecDeque<Job>, pub unhandled: Vec<O>, pub cont: Cap, pub log: Vec<String>, pub regs: Map<u64, Rc<regexp::Compiled>>, pub rb: regexp::Buf, pub re_exec: V, /** lo último que encontró una expresión regular (`RegExp.$1`): en qué texto, y dónde cada grupo */ pub re_last: (V, Vec<u32>), /** `RegExp.input`, que se puede cambiar */ pub re_in: V, pub symbols: Vec<(S, K)>, pub rng: u64, pub mods: Vec<Module>, /** programas de WebAssembly en marcha */ pub w: wasm::State, pub d: dom::Dom_,
}
/// Un módulo: su código, sus variables compartidas y en qué punto está (0 pedido, 1 leído, 2 enlazado, 3 ejecutado).
pub struct Module { /** de qué documento es */ pub room: u32, pub url: String, pub inline: bool, /** cada módulo que pide y cuál es */ pub to: Vec<(K, usize)>, pub s: Option<Rc<Script>>, pub id: u32, pub m: parse::Mod, pub env: Map<u32, C>, pub state: u8, pub ns: V, pub done: V, pub err: V }

/// Lo que dicen las pruebas oficiales desde la página, esté en el hilo que esté.
#[cfg(test)] pub static HEARD: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(vec![]);
impl Vm {
    pub fn new(url: &str) -> Vm {
        let mut h = Heap::new(MEM); let z = O(0); let now = Instant::now(); let object = h.alloc(Kind::Plain, None); let function = h.alloc(Kind::Native { f: |_, _, _| Ok(V::Undef), name: NOK, magic: NOK }, Some(object)); let array = h.alloc(Kind::Array(Vals::default()), Some(object)); let gl = h.alloc(Kind::Plain, Some(object));
        let p = Protos { object, function, array, string: z, number: z, boolean: z, symbol: z, bigint: z, errs: [z; 7], aggregate: z, suppressed: z, gen_: z, agen: z, genfn: z, asyncfn: z, agenfn: z, iterator: z, its: [z; 7], piles: [z; 2], nexts: [V::Undef; 7], syms: z, iter_c: V::Undef, re_c: V::Undef, promise: z, promise_c: V::Undef, map: z, set: z, weakmap: z, weakset: z, weakref: z, finals: z, regexp: z, date: z, buf: z, shared: z, buf_c: [V::Undef; 2], adds: [V::Undef; 2], view: z, typed: vec![], typed_c: vec![], typed_base: V::Undef, thrower: V::Undef, js: V::Undef, specs: vec![], has_inst: V::Undef, arr_values: V::Undef, arr_ctor: V::Undef, arr_spec: V::Undef, re_own: vec![], gen_next: V::Undef, obj_shape: 0, arr_shape: 0, iter_shape: 0 };
        let mut vm = Vm { h, st: Vals::default(), fr: vec![], noeval: false, scripts: vec![], gl, glex: Map::default(), room: 0, rooms: vec![], p, callee: z, magic: NOK, nt: V::Undef, depth: 0, lim: 0, ticks: 3000, clean: now, slice: now, stop_at: now + TIME, left: TIME, fatal: "", at: String::new(), strikes: 0, lap: 0, dead: false, out: run::Out::Ret, micro: VecDeque::new(), unhandled: vec![], cont: Cap::None, log: vec![], regs: Map::default(), rb: Default::default(), re_exec: V::Undef, re_last: (V::Undef, vec![]), re_in: V::Undef, symbols: vec![], rng: seed(), mods: vec![], w: Default::default(), d: dom::Dom_::default() };
        vm.p.obj_shape = vm.h.root(Some(object)); vm.p.arr_shape = vm.h.root(Some(array)); let o = vm.obj(); vm.h.add(o, k::value, WEC, V::Undef); vm.h.add(o, k::done, WEC, V::Undef); vm.p.iter_shape = vm.h.o(o).shape; vm.init_base(); vm.init_promise(); vm.init_regexp(); vm.init_date(); vm.init_big(); vm.lap = 1; let _ = url; vm
    }

    // ---------- definir cosas del sistema ----------
    pub fn func(&mut self, name: &str, len: u8, f: Nf, ctor: bool, magic: K) -> O { let name = self.h.atom(name); let p = self.p.function; let o = self.h.alloc(Kind::Native { f, name, magic }, Some(p)); let x = self.h.m(o); x.fl = LAZY | if ctor { NEWS } else { 0 }; x.len = len; o }
    /// Funciones de un objeto. `get x` y `set x` definen una propiedad calculada; `@iterator` y similares, símbolos.
    pub fn defs(&mut self, o: O, l: &[(&str, u8, Nf)]) {
        self.h.make_unique(o);
        for &(name, len, f) in l {
            let (kind, n) = match name.split_once(' ') { Some((k @ ("get" | "set"), n)) => (k, n), _ => ("", name) }; let key = if let Some(s) = n.strip_prefix('@') { self.sym(s) } else { self.h.atom(n) }; let nm = if n.starts_with('@') { format!("[Symbol.{}]", &n[1..]) } else { n.into() }; let f = self.func(&if kind.is_empty() { nm } else { format!("{kind} {nm}") }, len, f, false, key);
            let e = if self.lap > 0 && !n.starts_with('@') { E } else { 0 }; if kind.is_empty() { self.h.put(o, key, V::Obj(f), WC | e); continue; } let (g, s) = match self.h.own(o, key) { Some((i, fl)) if fl & ACC != 0 => match self.h.o(o).slots.at(i) { V::Obj(a) => self.h.acc(a).unwrap_or((V::Undef, V::Undef)), _ => (V::Undef, V::Undef) }, _ => (V::Undef, V::Undef) };
            let a = self.h.alloc(if kind == "get" { accessor(V::Obj(f), s) } else { accessor(g, V::Obj(f)) }, None); self.h.put(o, key, V::Obj(a), ACC | CF | e);   // lo propio de JavaScript no sale en `for…in`; lo de la página, sí
        }
    }
    /// La misma función con otro nombre más.
    pub fn alias(&mut self, o: O, from: &str, to: &[K]) { let k = self.h.atom(from); let Some((i, _)) = self.h.own(o, k) else { return }; let v = self.h.o(o).slots.at(i); for &k in to { self.h.put(o, k, v, WC); } }
    fn sym(&self, s: &str) -> K { match s { "iterator" => k::s_iterator, "asyncIterator" => k::s_asyncIterator, "hasInstance" => k::s_hasInstance, "toPrimitive" => k::s_toPrimitive, "match" => k::s_match, "matchAll" => k::s_matchAll, "replace" => k::s_replace, "search" => k::s_search, "split" => k::s_split, "species" => k::s_species, "dispose" => k::s_dispose, "asyncDispose" => k::s_asyncDispose, _ => k::s_toStringTag } }
    /// Constructor global con su prototipo.
    pub fn class(&mut self, name: &str, len: u8, f: Nf, parent: Option<O>) -> (O, O) { let base = parent.unwrap_or(self.p.object); let p = self.h.alloc(Kind::Plain, Some(base)); let c = self.class_with(name, len, f, p); if let Some(b) = parent && let Some((i, _)) = self.h.own(b, k::constructor) && let V::Obj(b) = self.h.o(b).slots.at(i) { self.h.set_proto(c, Some(b)); } (c, p) }
    pub fn class_with(&mut self, name: &str, len: u8, f: Nf, p: O) -> O { let c = self.func(name, len, f, true, NOK); self.h.add(c, k::prototype, 0, V::Obj(p)); self.h.put(p, k::constructor, V::Obj(c), WC); self.global(name, V::Obj(c)); c }
    pub fn global(&mut self, name: &str, v: V) { let (g, k) = (self.gl, self.h.atom(name)); self.h.put(g, k, v, WC); }
    pub fn tag(&mut self, o: O, s: &str) { let s = self.new_str(s); self.h.put(o, k::s_toStringTag, s, CF); }
    pub fn species(&mut self, c: O) { self.defs(c, &[("get @species", 0, |_, this, _| Ok(this))]); }
    pub fn species_of(&mut self, o: O, def: V) -> R { let c = self.geto(o, k::constructor)?; if c == V::Undef || c == def && self.p.specs.iter().any(|x| V::Obj(x.0) == c && self.h.own(x.0, k::s_species).is_some_and(|(i, _)| self.h.o(x.0).slots.at(i) == x.1)) { return Ok(def); } if c.obj().is_none() { return self.te("object.constructor is not an object"); } let s = self.get(c, k::s_species)?; if s.nullish() { return Ok(def); } if !self.is_ctor(s) { return self.te("object.constructor[Symbol.species] is not a constructor"); } Ok(s) }
    /// Función del sistema con datos propios, que lee con `slot`.
    pub fn data(&mut self, f: Nf, d: Vec<V>) -> V { let p = self.p.function; let o = self.h.alloc(Kind::Data(Box::new((f, d.into()))), Some(p)); let x = self.h.m(o); x.fl = LAZY; x.len = 1; V::Obj(o) }
    /// Lo mismo, diciendo cuántos argumentos espera.
    pub fn data_n(&mut self, n: u8, f: Nf, d: Vec<V>) -> V { let v = self.data(f, d); if let V::Obj(o) = v { self.h.m(o).len = n; } v }
    pub fn slot(&self, i: usize) -> V { if let Kind::Data(d) = self.h.k(self.callee) { d.1.get(i).copied().unwrap_or(V::Undef) } else { V::Undef } }
    pub fn method(&mut self, o: V, name: &str, args: &[V]) -> R { let k = self.h.atom(name); let f = self.get(o, k)?; self.call(f, o, args) }

    // ---------- memoria ----------
    /// Olvida el código ya compilado: casi todo es de arranque y no se vuelve a usar; lo que haga falta se compila otra vez al llamarlo.
    pub fn shed(&mut self) {
        self.w.trim(); self.st.trim(); self.fr.shrink_to_fit(); self.micro.shrink_to_fit(); self.h.temps.shrink_to_fit(); self.regs = Map::default(); self.rb = Default::default();
        for o in &mut self.h.objs { if let Kind::Func(f) = &mut o.k { if f.code.is_some() && f.s.fns.borrow()[f.id as usize].ps != 0 { f.code = None; } } }
        for s in &self.scripts { s.pool.borrow_mut().shrink_to_fit(); s.fns.borrow_mut().shrink_to_fit(); for f in s.fns.borrow_mut().iter_mut() { if f.ps != 0 && f.code.as_ref().is_some_and(|c| Rc::strong_count(c) == 1 && c.tpc.borrow().iter().all(|v| *v == V::Undef)) { f.code = None; } } }
    }
    pub fn gc(&mut self) {
        let t = Instant::now();
        let h = &mut self.h; let p = &self.p;
        for o in [p.object, p.function, p.array, p.string, p.number, p.boolean, p.symbol, p.bigint, p.aggregate, p.suppressed, p.gen_, p.agen, p.genfn, p.asyncfn, p.agenfn, p.iterator, p.syms, p.promise, p.map, p.set, p.weakmap, p.weakset, p.weakref, p.finals, p.regexp, p.date, p.buf, p.shared, p.view, self.gl, self.callee].iter().chain(&p.errs).chain(&p.typed).chain(&p.its).chain(&p.piles).chain(&self.unhandled) { h.mark(V::Obj(*o)); } for v in p.typed_c.iter().chain(&p.buf_c).chain(&p.adds).chain(&p.nexts) { h.mark(*v); } for (o, v) in &p.specs { h.mark(V::Obj(*o)); h.mark(*v); }
        for v in [p.promise_c, p.iter_c, p.re_c, p.typed_base, p.thrower, p.js, p.has_inst, p.arr_values, p.arr_ctor, p.arr_spec, p.gen_next, self.nt, self.re_exec, self.re_last.0, self.re_in] { h.mark(v); } for &v in p.re_own.iter() { h.mark(v); } for s in [p.obj_shape, p.arr_shape, p.iter_shape] { h.keep_shape(s); } for v in self.st.iter() { h.mark(v); } for f in &self.fr { f.each(&mut |v| h.mark(v)); } for c in self.glex.values() { h.mark(V::Cell(c.0)); }
        for j in &self.micro { j.each(&mut |v| h.mark(v)); } self.cont.each(&mut |v| h.mark(v)); for i in 0..h.temps.len() { let v = h.temps[i]; h.mark(v); } for m in &self.mods { h.mark(m.ns); h.mark(m.done); h.mark(m.err); for &c in m.env.values() { h.mark(V::Cell(c)); } } for s in &self.symbols { h.mark(V::Str(s.0)); }
        self.scripts.retain(|s| Rc::strong_count(s) > 1); self.mark_rooms(); let h = &mut self.h; for s in &self.scripts { for f in s.fns.borrow().iter() { if let Some(c) = &f.code { for &v in c.tpc.borrow().iter() { h.mark(v); } } } } self.d.each(&mut |v| h.mark(v)); self.w.each(h); h.trace(); web::keep_nodes(self); self.h.sweep(); web::drop_nodes(self);
        let (gap, now) = (t.duration_since(self.clean), Instant::now()); self.clean = now; let h = &mut self.h; h.slack = if gap > Duration::from_secs(1) { 1 } else if (now - t) * 8 > gap { (h.slack + 1).min(3) } else { (h.slack - 1).max(1) }; h.plan(h.bytes);   // si no da tiempo a otra cosa que recoger, se recoge menos
    }

    /// Reparto de la memoria, para medir: MB de textos fuente, código ya compilado, funciones, tablas de objetos, propiedades, textos, celdas, formas y lo vivo tras recoger.
    pub fn sizes(&mut self) -> String {
        let mb = |n: usize| n as f64 / 1048576.; let was = self.h.bytes; self.gc(); let h = &self.h; let (mut src, mut code, mut fns, mut nf, mut nc) = (0, 0, 0, 0, 0);
        for s in &self.scripts { src += s.src.len(); let l = s.fns.borrow(); fns += l.capacity() * size_of::<parse::FnInfo>() + s.pool.borrow().capacity() * 4; nf += l.len(); for f in l.iter() { if let Some(c) = &f.code { nc += 1; code += size_of::<comp::Code>() + c.ops.len() * size_of::<comp::Op>() + c.nums.len() * 8 + c.pos.len() * 8 + c.hs.len() * 12 + c.ics.len() * 16; } } }
        let free = h.objs.iter().filter(|o| matches!(o.k, Kind::Free)).count(); let slots: usize = h.objs.iter().map(|o| o.slots.cap() * 8).sum(); let text: usize = h.strs.iter().map(|s| match &s.s { heap::Str::L(b) => b.len(), heap::Str::W(b) => b.len() * 2, _ => 0 }).sum(); let sh: usize = h.shapes.iter().map(|s| size_of::<heap::Shape>() + s.keys.capacity() * 8).sum();
        format!("fuente {:.1} ({}), código {:.1} ({nc} de {nf} funciones), índice {:.1}, objetos {:.1} ({} + {free} libres de {} B), propiedades {:.1}, textos {:.1}+{:.1} ({}), formas {:.1} ({}), celdas {}, montón {:.1} → {:.1}, recogidas {}", mb(src), self.scripts.len(), mb(code), mb(fns), mb(h.objs.capacity() * size_of::<heap::Obj>()), h.objs.len() - free, size_of::<heap::Obj>(), mb(slots), mb(h.strs.capacity() * size_of::<heap::StrC>()), mb(text), h.strs.len(), mb(sh), h.shapes.len(), h.cells.len(), mb(was), mb(h.bytes), h.gcs)
    }

    // ---------- tareas ----------
    /// Ejecuta código del sistema fuera de cualquier función de la página.
    pub fn native_top<T>(&mut self, f: impl FnOnce(&mut Vm) -> T) -> T { let n = self.h.temps.len(); let was = std::mem::replace(&mut self.h.native, true); let r = f(self); self.h.native = was; self.h.temps.truncate(n); r }
    /// Monta una llamada como tarea principal y la ejecuta hasta que acabe o haya que ceder el paso.
    pub fn start(&mut self, f: V, this: V, args: &[V]) { self.st.push(f); self.st.push(this); self.st.extend(args.iter().copied()); let n = args.len(); match self.begin(n, V::Undef) { Ok(true) => self.go(), Ok(false) => { let v = self.st.pop().unwrap_or(V::Undef); self.landed(Ok(Some(v))); } Err(e) => { self.st.clear(); self.landed(Err(e)); } } }
    pub fn go(&mut self) { let r = self.run(0); self.landed(r); }
    /// Fin (o pausa) de la tarea principal.
    pub fn landed(&mut self, r: R<Option<V>>) { self.go_room(0); let r = match r { Ok(None) => return, Ok(Some(v)) => Ok(v), Err(e) => Err(e) }; self.st.clear(); self.fr.clear(); let c = std::mem::replace(&mut self.cont, Cap::None); let id = std::mem::take(&mut self.d.doing); if r == Err(V::Empty) { if id > 0 { self.d.req.push(web::Req::Done(id, "err", "The script was stopped.".into())); } return self.uncaught(V::Empty); } self.native_top(|vm| { let (Ok(v) | Err(v)) = r; vm.root(v); vm.cap_done(c, r) }); }
    pub fn uncaught(&mut self, e: V) { if e == V::Empty { let m = format!("Script detenido: {}.{}", if self.fatal.is_empty() { "error interno" } else { self.fatal }, std::mem::take(&mut self.at)); self.strikes += 1; if self.fatal.contains("memoria") || self.strikes > 2 { self.kill(); } self.fatal = ""; self.say(m); return; } let s = self.show(e); self.say(format!("Uncaught {s}")); dom::on_error(self, e); }
    pub fn say(&mut self, mut s: String) { #[cfg(test)] if s.starts_with('\u{1}') { HEARD.lock().unwrap_or_else(|e| e.into_inner()).push(s.clone()); } if s.len() > 4000 { s = s.chars().take(4000).collect(); } if self.log.len() > 300 { self.log.remove(0); } self.log.push(s); }
    /// Apaga el JavaScript de la página y suelta su memoria.
    pub fn kill(&mut self) { self.dead = true; self.micro.clear(); self.unhandled.clear(); self.d.clear_tasks(); }
    /// Parado hasta que llegue lo que ha pedido (`importScripts` o una petición síncrona).
    pub fn held(&self) -> bool { self.d.hold }
    pub fn wait(&mut self) { self.d.hold = true; self.ticks = 1; self.slice = Instant::now() - Duration::from_millis(1); }
    pub fn busy(&self) -> bool { !self.dead && !self.held() && (!self.fr.is_empty() || !self.micro.is_empty() || dom::ready(self)) }
    pub fn midway(&self) -> bool { !self.dead && !self.held() && (!self.fr.is_empty() || !self.micro.is_empty()) }
    /// ¿Lleva una tarea más de un segundo sin acabar? Entonces la persona no espera por ella.
    pub fn stuck(&self) -> bool { !self.fr.is_empty() && self.left + Duration::from_secs(1) < self.most() }
    /// Lo que puede estar una tarea sin terminar. Un trabajador, el triple: no hace esperar a la página, y para eso está.
    fn most(&self) -> Duration { if self.d.job.is_some() { TIME * 3 } else { TIME } }
    /// Trabaja como mucho durante `budget`. Dice si queda algo por hacer ya mismo.
    pub fn pump(&mut self, budget: Duration) -> bool {
        if !self.midway() { self.lap = self.lap.wrapping_add(1).max(1); } self.lim = parse::here().saturating_sub(STACK); let t0 = Instant::now(); self.slice = t0 + budget;
        while !self.dead && !self.held() {
            let t = Instant::now(); if t >= self.slice { break; } if self.fr.is_empty() { self.left = self.most(); } self.stop_at = t + self.left; self.ticks = 3000;
            if !self.fr.is_empty() { self.go(); } else if let Some(j) = self.micro.pop_front() { self.start_job(j); } else { self.flush_unhandled(); if self.d.pause() || !self.native_top(dom::next_task) { break; } }
            if self.fr.is_empty() { if self.h.bytes > self.h.gc_at { self.gc(); if self.h.bytes > self.h.max { self.say("Script detenido: ha usado demasiada memoria.".into()); self.kill(); } } } else { self.left = self.left.saturating_sub(t.elapsed()); }
        }
        self.busy()
    }
    fn flush_unhandled(&mut self) { for p in std::mem::take(&mut self.unhandled) { if let Kind::Promise(x) = self.h.k(p) { if !x.handled { let v = x.v; let s = self.show(v); self.say(format!("Uncaught (in promise) {s}")); web::on_reject(self, p, v); } } } }
    /// Compila un programa y devuelve su función.
    pub fn compile_script(&mut self, src: Vec<u8>, url: &str, line: u32, value: bool) -> R { self.build(src, url, line, value, None) }
    /// Compila un programa; en los `eval` da además las variables de fuera que usa.
    fn build(&mut self, src: Vec<u8>, url: &str, line: u32, value: bool, eye: Option<(parse::Eye, &Map<u32, C>)>) -> R {
        let s = Rc::new(Script::new(src, url, line, false)); if s.room.get() == 0 { s.room.set(self.room); } let n = std::mem::replace(&mut self.h.native, false); let (eye, cells) = eye.map_or((None, None), |e| (Some(e.0), Some(e.1))); let r = comp::program(&mut self.h, &s, value, self.lim, eye); self.h.native = n; self.h.bytes += s.src.len(); match r { Ok((id, _)) => { self.scripts.push(s.clone()); let ups = cells.map_or(Box::new([]) as Box<[C]>, |c| s.free(id).iter().filter_map(|k| c.get(&k.0).copied()).collect()); Ok(self.program_fn(s, id, ups)) } Err((m, p)) => Err(self.syntax(&s, &m, p)) } }
    pub fn program_fn(&mut self, s: Rc<Script>, id: u32, ups: Box<[C]>) -> V { let code = s.fns.borrow()[id as usize].code.clone(); let p = self.p.function; V::Obj(self.h.alloc(Kind::Func(Box::new(Fun { s, id, code, ups, home: None, cls: None })), Some(p))) }
    /// El guion que está en marcha: lo que se crea a partir de un texto pide sus módulos desde el mismo sitio.
    pub fn whence(&self) -> String { self.fr.iter().rev().find_map(|f| if let Kind::Func(f) = self.h.k(f.func) { Some(f.s.url.clone()) } else { None }).unwrap_or_else(|| "anonymous".into()) }
    pub fn may_eval(&mut self) -> R<()> { if self.noeval { Err(self.err(obj::Er::Eval, "Refused to evaluate a string as JavaScript because 'unsafe-eval' is not an allowed source of script (Content Security Policy).")) } else { Ok(()) } }
    pub fn eval(&mut self, src: &str) -> R { let url = self.whence(); let f = self.build(src.as_bytes().to_vec(), &url, 1, true, Some((parse::Eye::default(), &Map::default())))?; self.root(f); self.call(f, V::Obj(self.gl), &[]) }
    /// Una orden suelta: lo que declara queda para las siguientes.
    #[cfg(test)] pub fn typed(&mut self, src: &str) -> R { let f = self.compile_script(src.as_bytes().to_vec(), "eval", 1, true)?; self.root(f); self.call(f, V::Obj(self.gl), &[]) }
    /// Un `eval(...)` escrito tal cual: compila su texto con las variables que coge el cierre `eye`.
    pub fn near_eval(&mut self, src: S, eye: O) -> R {
        self.may_eval()?; let src = self.h.text(src); let Kind::Func(e) = self.h.k(eye) else { return Ok(V::Undef) };
        let env: Vec<_> = e.s.free(e.id).into_iter().zip(e.s.ups(e.id).iter().map(|&u| parse::unpack(u))).filter(|x| x.1.0 != parse::Up::Global).map(|(k, u)| (k, u.1)).collect(); let cells: Map<u32, C> = env.iter().zip(&e.ups).map(|(x, c)| (x.0.0, *c)).collect();
        let strict = e.s.fns.borrow()[e.id as usize].fl & parse::STRICT != 0; let s = e.s.sights.borrow().get(&e.id).cloned().unwrap_or_default(); let url = self.whence(); self.build(src.into_bytes(), &url, 1, true, Some((parse::Eye { env, s, strict, sc: heap::NIL }, &cells)))
    }
    pub fn named(&mut self, k: K) -> Option<V> { dom::named(self, k) }
}
/// Pila que puede gastar una página antes de que se corte la recursión de las funciones del sistema.
pub const STACK: usize = 12 << 20;
fn seed() -> u64 { use std::hash::{BuildHasher, Hasher}; std::collections::hash_map::RandomState::new().build_hasher().finish() | 1 }
