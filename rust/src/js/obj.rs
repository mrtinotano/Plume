//! Propiedades, conversiones y llamadas: las reglas del lenguaje que usan tanto el intérprete como las funciones del sistema.
use super::comp::Ic;
use super::heap::*;
use super::{A, Vm, num};
use super::bytes::{VIEW, count, numeric_key};
use super::parse::{ARROW, ASYNC, CTOR, GEN, METHOD};
use std::cell::Cell;

#[derive(Clone, Copy, PartialEq)] pub enum Er { Error, Type, Range, Reference, Syntax, Eval, Uri }
#[derive(Clone, Copy, Default)] pub struct Desc { pub v: Option<V>, pub get: Option<V>, pub set: Option<V>, pub w: Option<bool>, pub e: Option<bool>, pub c: Option<bool> }
impl Desc { pub fn data(v: V, fl: u8) -> Desc { Desc { v: Some(v), w: Some(fl & W != 0), e: Some(fl & E != 0), c: Some(fl & CF != 0), ..Default::default() } } }
/// Marcas dentro de una memoria de acceso: propiedad con `get`, propiedad nueva.
pub const IC_ACC: u32 = 1 << 31; pub const IC_ADD: u32 = 1 << 30; const NOPROTO: u32 = NIL;
/// Huecos seguidos que se guardan de verdad; a partir de ahí, el array pasa a ser de los raros.
const GAP: usize = 8_000_000;

impl Vm {
    // ---------- errores ----------
    pub fn err(&mut self, t: Er, m: &str) -> V { let p = self.p.errs[t as usize]; let o = self.h.alloc(Kind::Error(V::Undef), Some(p)); let s = self.h.str(m); self.h.add(o, k::message, WC, V::Str(s)); self.trace(o); V::Obj(o) }
    /// Apunta en un error dónde se estaba: lo que da su `stack`.
    pub fn trace(&mut self, o: O) -> V {
        let nm = match self.h.proto(o).and_then(|p| self.h.own(p, k::name).map(|x| self.h.o(p).slots.at(x.0))) { Some(V::Str(s)) => self.h.text(s), _ => "Error".into() }; let m = match self.h.own(o, k::message).map(|x| self.h.o(o).slots.at(x.0)) { Some(V::Str(s)) => self.h.text(s), _ => String::new() }; let mut s = if m.is_empty() { nm } else { format!("{nm}: {m}") }; s += &self.place();
        if option_env!("NAV_LAB").is_some() && std::env::var_os("NAV_ERR").is_some() { eprintln!("!! {}", s.replace('\n', " ")); }   // solo en compilaciones de prueba
        let s = V::Str(self.h.str(&s)); if let Kind::Error(x) = &mut self.h.m(o).k { *x = s; } s
    }
    /// Por dónde va la ejecución, una línea por función.
    pub fn place(&self) -> String {
        let mut s = String::new(); for f in self.fr.iter().rev().take(10) { let c = &f.code; let Kind::Func(fu) = self.h.k(f.func) else { continue }; let sc = &fu.s; let i = c.pos.partition_point(|p| p.0 < f.pc); let p = c.pos.get(i.wrapping_sub(1)).map_or(0, |p| p.1); let (l, col) = sc.line_col(p); let n = sc.fns.borrow()[c.id as usize].name; let n = self.h.ktext(n); s += &if n.is_empty() { format!("\n    at {}:{l}:{col}", sc.url) } else { format!("\n    at {n} ({}:{l}:{col})", sc.url) }; } s
    }
    #[cold] pub fn te<T>(&mut self, m: impl AsRef<str>) -> R<T> { Err(self.err(Er::Type, m.as_ref())) }
    #[cold] pub fn rg<T>(&mut self, m: impl AsRef<str>) -> R<T> { Err(self.err(Er::Range, m.as_ref())) }
    /// Texto corto de un valor para los mensajes y la consola, sin ejecutar código de la página.
    pub fn show(&mut self, v: V) -> String {
        match v { V::Str(s) => self.h.text(s), V::Undef | V::Empty | V::Cell(_) => "undefined".into(), V::Null => "null".into(), V::Bool(b) => b.to_string(), V::Num(n) => num::to_str(n, 10), V::Big(s) => self.big(s).text(10) + "n", V::Sym(k) => format!("Symbol({})", self.h.ktext(k)),
            V::Obj(o) => match self.h.k(o) { Kind::Error(t) => match (self.h.own(o, k::stack).map(|x| self.h.o(o).slots.at(x.0)), *t) { (Some(V::Str(s)), _) | (_, V::Str(s)) => self.h.text(s), _ => "Error".into() }, Kind::Func(_) | Kind::Native { .. } | Kind::Bound(_) | Kind::Data(..) => "function".into(), Kind::Wasm(w) => match **w { super::wasm::W::Func(..) => "function", super::wasm::W::Exn(..) => "[object WebAssembly.Exception]", _ => "[object]" }.into(), Kind::Array(v) => { let v: Vec<V> = v.iter().take(50).collect(); if self.depth > 60 { return "[…]".into(); } self.depth += 20; let r = format!("[{}]", v.into_iter().map(|x| self.show(x)).collect::<Vec<_>>().join(", ")); self.depth -= 20; r }
                Kind::Slow(n, _) => format!("[{n} elementos]"), Kind::Plain => { if self.depth > 60 { return "{…}".into(); } self.depth += 20; let ks: Vec<(K, V)> = { let ob = self.h.o(o); self.h.shapes[ob.shape as usize].keys.iter().zip(ob.slots.iter()).filter(|(k, _)| k.0 != NOK && k.1 & (E | ACC) == E).take(20).map(|(k, v)| (k.0, v)).collect() }; let r = format!("{{{}}}", ks.into_iter().map(|(k, v)| format!("{}: {}", self.h.ktext(k), self.show(v))).collect::<Vec<_>>().join(", ")); self.depth -= 20; r } _ => "[object]".into() } }
    }

    // ---------- conversiones ----------
    pub fn truthy(&self, v: V) -> bool { match v { V::Bool(b) => b, V::Undef | V::Null | V::Empty => false, V::Num(n) => !(n == 0. || n.is_nan()), V::Str(s) | V::Big(s) => self.h.slen(s) > 0, _ => true } }
    pub fn to_prim(&mut self, v: V, hint: u8) -> R {
        let V::Obj(o) = v else { return Ok(v) }; let f = self.get(v, k::s_toPrimitive)?; if !f.nullish() { let h = self.h.kstr([k::default, k::number, k::string][hint as usize]); let r = self.call(f, v, &[V::Str(h)])?; if r.obj().is_none() { return Ok(r); } return self.te("Cannot convert object to primitive value"); }
        for q in if hint == 2 { [k::toString, k::valueOf] } else { [k::valueOf, k::toString] } { let f = self.get(V::Obj(o), q)?; if self.callable(f) { let r = self.call(f, v, &[])?; if r.obj().is_none() { return Ok(r); } } } self.te("Cannot convert object to primitive value")
    }
    pub fn to_num(&mut self, v: V) -> R<f64> { Ok(match v { V::Num(n) => n, V::Undef | V::Empty => f64::NAN, V::Null => 0., V::Bool(b) => b as u8 as f64, V::Str(s) => num::parse(self.h.fsr(s)), V::Sym(_) => return self.te("Cannot convert a Symbol value to a number"), V::Big(_) => return self.te("Cannot convert a BigInt value to a number"), _ => { let p = self.to_prim(v, 1)?; return self.to_num(p); } }) }
    /// Entero (sin decimales; NaN es 0).
    pub fn to_int(&mut self, v: V) -> R<f64> { let n = self.to_num(v)?; Ok(if n.is_nan() { 0. } else { n.trunc() }) }
    pub fn to_i32(&mut self, v: V) -> R<i32> { Ok(num::i32_of(self.to_num(v)?)) }
    /// Lo mismo que `to_len`, pero lo que no cabe es un fallo.
    pub fn to_index(&mut self, v: V) -> R<usize> { let n = self.to_int(v)?; if !(0. ..=9007199254740991.).contains(&n) { return self.rg("Invalid index or length"); } Ok(n as usize) }
    pub fn to_len(&mut self, v: V) -> R<usize> { Ok(self.to_int(v)?.clamp(0., 9007199254740991.) as usize) }
    /// Posición relativa (`-1` es la última) limitada a `0..=len`.
    pub fn rel(&mut self, v: V, len: usize, def: usize) -> R<usize> { if v == V::Undef { return Ok(def); } let n = self.to_int(v)?; Ok(if n < 0. { (n + len as f64).max(0.) } else { n.min(len as f64) } as usize) }
    pub fn to_str(&mut self, v: V) -> R<S> { Ok(match v { V::Str(s) => s, V::Undef | V::Empty | V::Cell(_) => self.h.kstr(k::undefined), V::Null => self.h.kstr(k::null), V::Bool(b) => self.h.kstr(if b { k::true_ } else { k::false_ }), V::Num(n) => { if n >= 0. && n < 10. && n.fract() == 0. { return Ok(self.h.lat(&[b'0' + n as u8])); } let s = num::to_str(n, 10); self.h.lat(s.as_bytes()) } V::Sym(_) => return self.te("Cannot convert a Symbol value to a string"), V::Big(s) => { let t = self.big(s).text(10); self.h.lat(t.as_bytes()) } V::Obj(_) => { let p = self.to_prim(v, 2)?; return self.to_str(p); } }) }
    pub fn text(&mut self, v: V) -> R<String> { let s = self.to_str(v)?; Ok(self.h.text(s)) }
    pub fn to_key(&mut self, v: V) -> R<K> { Ok(match v { V::Str(s) => self.h.skey(s), V::Sym(k) => k, V::Num(n) if n >= 0. && n <= MAX_IX as f64 && n.fract() == 0. => K::of(n as usize), V::Obj(_) => { let p = self.to_prim(v, 2)?; return self.to_key(p); } _ => { let s = self.to_str(v)?; self.h.skey(s) } }) }
    pub fn to_obj(&mut self, v: V) -> R<O> { Ok(match v { V::Obj(o) => o, V::Undef | V::Null | V::Empty | V::Cell(_) => return self.te("Cannot convert undefined or null to object"), _ => { let p = self.proto_for(v); self.h.alloc(Kind::Prim(v), Some(p)) } }) }
    fn proto_for(&self, v: V) -> O { match v { V::Str(_) => self.p.string, V::Num(_) => self.p.number, V::Bool(_) => self.p.boolean, V::Big(_) => self.p.bigint, _ => self.p.symbol } }
    pub fn type_of(&self, v: V) -> K { match v { V::Undef | V::Empty | V::Cell(_) => k::undefined, V::Null => k::object, V::Bool(_) => k::boolean, V::Num(_) => k::number, V::Str(_) => k::string, V::Sym(_) => k::symbol, V::Big(_) => k::bigint, V::Obj(_) => if self.callable(v) { k::function } else { k::object } } }
    pub fn seq(&mut self, a: V, b: V) -> bool { match (a, b) { (V::Str(x), V::Str(y)) | (V::Big(x), V::Big(y)) => { if x == y { return true; } if self.h.slen(x) != self.h.slen(y) { return false; } self.h.flat(x); self.h.flat(y); self.h.sr(x).same(self.h.sr(y)) } _ => a == b } }
    pub fn same(&mut self, a: V, b: V) -> bool { match (a, b) { (V::Num(x), V::Num(y)) => x.to_bits() == y.to_bits() || (x.is_nan() && y.is_nan()), _ => self.seq(a, b) } }
    pub fn eq(&mut self, a: V, b: V) -> R<bool> {
        Ok(match (a, b) { (V::Undef | V::Null, V::Undef | V::Null) => true, (V::Undef | V::Null, _) | (_, V::Undef | V::Null) => false, (V::Num(_), V::Num(_)) | (V::Str(_), V::Str(_)) | (V::Bool(_), V::Bool(_)) | (V::Obj(_), V::Obj(_)) | (V::Sym(_), V::Sym(_)) | (V::Big(_), V::Big(_)) => self.seq(a, b),
            (V::Obj(_), _) => { let p = self.to_prim(a, 0)?; return self.eq(p, b); } (_, V::Obj(_)) => { let p = self.to_prim(b, 0)?; return self.eq(a, p); } (V::Sym(_), _) | (_, V::Sym(_)) => false, (V::Big(_), _) | (_, V::Big(_)) => self.big_ord(a, b)? == Some(std::cmp::Ordering::Equal), _ => self.to_num(a)? == self.to_num(b)? })
    }
    /// `a < b`; `None` si alguno no es número.
    pub fn less(&mut self, a: V, b: V, left_first: bool) -> R<Option<bool>> {
        if a.obj().is_some() && b.obj().is_some() { return self.native_top(|vm| { let (a, b) = if left_first { let a = vm.to_prim(a, 1)?; (a, vm.to_prim(b, 1)?) } else { let b = vm.to_prim(b, 1)?; (vm.to_prim(a, 1)?, b) }; vm.less(a, b, left_first) }); }
        let (a, b) = if left_first { let a = self.to_prim(a, 1)?; (a, self.to_prim(b, 1)?) } else { let b = self.to_prim(b, 1)?; (self.to_prim(a, 1)?, b) }; if let (V::Str(x), V::Str(y)) = (a, b) { self.h.flat(x); self.h.flat(y); return Ok(Some(self.h.sr(x).less(self.h.sr(y)))); }
        if matches!(a, V::Big(_)) || matches!(b, V::Big(_)) { return Ok(self.big_ord(a, b)?.map(|o| o.is_lt())); }
        let (x, y) = (self.to_num(a)?, self.to_num(b)?); Ok(if x.is_nan() || y.is_nan() { None } else { Some(x < y) })
    }
    pub fn add(&mut self, a: V, b: V) -> R {
        if let (V::Str(x), V::Str(y)) = (a, b) { return self.cat(x, y).map(V::Str); } if a.obj().is_some() || b.obj().is_some() { return self.native_top(|vm| { let a = vm.to_prim(a, 0)?; let b = vm.to_prim(b, 0)?; vm.add(a, b) }); }
        if matches!(a, V::Str(_)) || matches!(b, V::Str(_)) { let x = self.to_str(a)?; let y = self.to_str(b)?; return self.cat(x, y).map(V::Str); }
        if matches!(a, V::Big(_)) || matches!(b, V::Big(_)) { return Ok(self.mixed(a, b, super::comp::Op::Add)?.unwrap_or(V::Undef)); } Ok(V::Num(self.to_num(a)? + self.to_num(b)?))
    }
    pub fn in_with(&mut self, v: V, k: K) -> R<bool> { let o = self.to_obj(v)?; if !self.has(o, k)? { return Ok(false); } let u = self.geto(o, k::s_unscopables)?; Ok(if let V::Obj(u) = u { let b = self.geto(u, k)?; !self.truthy(b) } else { true }) }
    pub fn cat(&mut self, a: S, b: S) -> R<S> { if self.h.slen(a) + self.h.slen(b) > 1 << 28 { return self.rg("Invalid string length"); } Ok(self.h.cat(a, b)) }
    /// ¿Cabe esto? Lo grande se pregunta antes de reservarlo.
    /// ¿Cabe un bloque de datos? Los grandes tienen un tope aparte, cuatro veces mayor: los juegos descargan y manejan cientos de megas.
    pub fn room_buf(&mut self, n: usize) -> R<()> { if n < 1 << 20 { return self.room(n); } let top = (self.h.max * 4).min(1 << 30); if self.h.big.saturating_add(n) > top { self.gc(); } if self.h.big.saturating_add(n) > top { return self.rg("Array buffer allocation failed"); } Ok(()) }
    pub fn room(&mut self, bytes: usize) -> R<()> { if self.h.bytes.saturating_add(bytes) > self.h.max { if bytes > self.h.max / 2 { return self.rg("Array buffer allocation failed"); } self.fatal = "ha usado demasiada memoria"; return Err(V::Empty); } Ok(()) }

    // ---------- leer ----------
    pub fn callable(&self, v: V) -> bool { let V::Obj(o) = v else { return false }; match self.h.k(o) { Kind::Func(_) | Kind::Native { .. } | Kind::Bound(_) | Kind::Data(..) => true, Kind::Wasm(w) => matches!(**w, super::wasm::W::Func(..)), Kind::Proxy(t, _) => self.callable(t.v()), _ => false } }
    pub fn is_ctor(&self, v: V) -> bool { let V::Obj(o) = v else { return false }; match self.h.k(o) { Kind::Func(f) => { let fl = f.s.fns.borrow()[f.id as usize].fl; fl & CTOR != 0 || fl & (ARROW | METHOD | ASYNC | GEN) == 0 } Kind::Native { .. } => self.h.o(o).fl & NEWS != 0, Kind::Bound(b) => self.is_ctor(b.0), Kind::Proxy(t, _) => self.is_ctor(t.v()), _ => false } }
    pub fn is_array(&self, v: V) -> bool { match v { V::Obj(o) => match self.h.k(o) { Kind::Array(_) => self.h.o(o).fl & LIST == 0, Kind::Slow(..) => true, Kind::Proxy(t, _) => self.is_array(t.v()), _ => false }, _ => false } }
    /// Lo mismo, pero un `Proxy` ya anulado es un fallo.
    pub fn is_arr(&mut self, v: V) -> R<bool> { let mut v = v; while let V::Obj(o) = v { let Some((t, h)) = self.h.proxy(o) else { break }; if h == V::Null { return self.te("Cannot perform operation on a proxy that has been revoked"); } v = t; } Ok(self.is_array(v)) }
    /// Crea `name`, `length` y `prototype` de una función la primera vez que alguien los mira.
    pub fn ripen(&mut self, o: O) {
        if self.h.o(o).fl & LAZY == 0 { return; } self.h.m(o).fl &= !LAZY; let (name, len, proto) = match self.h.k(o) { Kind::Func(f) => { let i = &f.s.fns.borrow()[f.id as usize]; (i.name, i.len as f64, if i.fl & GEN != 0 { 2 } else { (i.fl & (ARROW | METHOD | ASYNC) == 0) as u8 }) } Kind::Native { name, .. } => (*name, self.h.o(o).len as f64, 0), Kind::Data(_) => (NOK, self.h.o(o).len as f64, 0), _ => return };
        let s = if name == NOK { self.h.empty } else { self.h.kstr(name) }; if self.h.own(o, k::length).is_none() { self.h.add(o, k::length, CF, V::Num(len)); } if self.h.own(o, k::name).is_none() { self.h.add(o, k::name, CF, V::Str(s)); }
        if proto > 0 && self.h.own(o, k::prototype).is_none() { let asy = proto == 2 && matches!(self.h.k(o), Kind::Func(f) if f.s.fns.borrow()[f.id as usize].fl & ASYNC != 0); let pp = if proto == 1 { self.p.object } else if asy { self.p.agen } else { self.p.gen_ }; let p = self.h.alloc(Kind::Plain, Some(pp)); if proto == 1 { self.h.add(p, k::constructor, WC, V::Obj(o)); } self.h.add(o, k::prototype, W, V::Obj(p)); }
    }
    /// Propiedad propia: valor (o su par `get`/`set`) y marcas.
    pub fn own(&mut self, o: O, k: K) -> R<Option<(V, u8)>> {
        let ob = self.h.o(o);
        match &ob.k {
            &Kind::Node(n) if ob.fl & ODD != 0 => if let Some(v) = super::dom::inner(self, n, k)? { return Ok(Some((v, CF))); }, Kind::Plain | Kind::Node(_) => {}
            Kind::Array(v) => { if let Some(i) = k.idx() { return Ok(v.get(i as usize).filter(|v| *v != V::Empty).map(|v| (v, if ob.fl & FROZEN != 0 { E } else if ob.fl & SEALED != 0 { W | E } else { WEC }))); } if k == k::length { return Ok(Some((V::from(v.len()), if ob.fl & FROZEN != 0 { 0 } else { W }))); } }
            Kind::Slow(n, w) if k == k::length => return Ok(Some((V::Num(*n as f64), if *w { W } else { 0 }))), Kind::Prim(V::Str(s)) => { let s = *s; let n = self.h.slen(s); if k == k::length { return Ok(Some((V::from(n), 0))); } if let Some(i) = k.idx().filter(|&i| (i as usize) < n) { return Ok(Some((V::Str(self.h.sub(s, i as usize, i as usize + 1)), E))); } }
            Kind::Func(_) | Kind::Native { .. } | Kind::Data(_) => if ob.fl & LAZY != 0 && matches!(k, k::name | k::length | k::prototype) { self.ripen(o); },
            Kind::Typed { ty, .. } if *ty < VIEW && numeric_key(self, k) => return Ok(k.idx().and_then(|i| self.typed_get(o, i as usize)).map(|v| (v, WEC))), Kind::Args(m) if !m.is_empty() => if let Some(c) = k.idx().and_then(|i| m.get(i as usize).copied().flatten()) { let v = self.h.cv(c); return Ok(self.h.own(o, k).map(|(_, f)| (v, f))); }, Kind::Live(_) if k == k::length => {} Kind::Host(_) | Kind::Live(_) => if let Some(r) = super::dom::own(self, o, k)? { return Ok(Some(r)); }, Kind::Proxy(..) => return self.proxy_own(o, k), _ => {}
        }
        if let Some((i, f)) = self.h.own(o, k) { if f == E && let Some(m) = self.d.masks.iter().find(|m| (m.0, m.1) == (o, k)) { return Ok(Some((m.2, ACC | E))); } return Ok(Some((self.h.o(o).slots.at(i), f))); } if let Kind::Node(n) = *self.h.k(o) { return Ok(super::dom::titled(self, n, k)?.map(|v| (v, CF))); } Ok(None)
    }
    pub fn get(&mut self, v: V, k: K) -> R { self.get_ic(v, k, None) }
    pub fn geto(&mut self, o: O, k: K) -> R { self.get_ic(V::Obj(o), k, None) }
    fn getter(&mut self, a: V, recv: V) -> R { let V::Obj(a) = a else { return Ok(V::Undef) }; let Some((g, _)) = self.h.acc(a) else { return Ok(V::Undef) }; if g == V::Undef { return Ok(g); } self.call(g, recv, &[]) }
    pub fn get_ic(&mut self, recv: V, k: K, ic: Option<&Cell<Ic>>) -> R {
        let start = match recv { V::Obj(o) => o, V::Str(s) => { let n = self.h.slen(s); if k == k::length { return Ok(V::from(n)); } if let Some(i) = k.idx() { return Ok(if (i as usize) < n { V::Str(self.h.sub(s, i as usize, i as usize + 1)) } else { V::Undef }); } self.p.string } V::Undef | V::Null | V::Empty | V::Cell(_) => { let m = format!("Cannot read properties of {} (reading '{}')", if recv == V::Null { "null" } else { "undefined" }, self.h.ktext(k)); return self.te(m); } _ => self.proto_for(recv) };
        let (mut o, mut cache) = (start, ic.is_some() && matches!(recv, V::Obj(_)));
        loop {
            match &self.h.o(o).k { &Kind::Node(n) if self.h.o(o).fl & ODD != 0 => { cache = false; if let Some(v) = super::dom::inner(self, n, k)? { return Ok(v); } } Kind::Plain | Kind::Node(_) | Kind::Error(_) => {} Kind::Array(_) | Kind::Slow(..) | Kind::Func(_) | Kind::Native { .. } | Kind::Data(_) | Kind::Prim(_) | Kind::Args(_) => if k.idx().is_some() || matches!(k, k::name | k::length | k::prototype) { cache = false; if let Some((v, f)) = self.own(o, k)? { return if f & ACC != 0 { self.getter(v, recv) } else { Ok(v) }; } } Kind::Typed { ty, .. } if *ty < VIEW => if numeric_key(self, k) { return Ok(k.idx().and_then(|i| self.typed_get(o, i as usize)).unwrap_or(V::Undef)); },
                Kind::Proxy(..) => return self.proxy_get(o, k, recv), Kind::Host(_) | Kind::Live(_) => { cache = false; if let Some((v, f)) = super::dom::own(self, o, k)? { return if f & ACC != 0 { self.getter(v, recv) } else { Ok(v) }; } } _ => {} }
            if let Some((i, f)) = self.h.own(o, k) {
                let v = self.h.o(o).slots.at(i);
                if let (true, Some(ic)) = (cache, ic) {
                    let sh = self.h.o(start).shape; let b = i as u32 | if f & ACC != 0 { IC_ACC } else { 0 };
                    if o == start && !self.h.shapes[sh as usize].unique { ic.set(Ic { shape: sh, stamp: self.h.gcs, a: NOPROTO, b }); }
                    else { let mut w = start; loop { if w != start || self.h.shapes[sh as usize].unique { self.h.watch(w); } if w == o { break; } match self.h.proto(w) { Some(p) => w = p, None => break } } ic.set(Ic { shape: sh, stamp: self.h.epoch, a: o.0, b }); }
                }
                return if f & ACC != 0 { self.getter(v, recv) } else { Ok(v) };
            }
            match self.h.proto(o) { Some(p) => o = p, None => return if let Kind::Node(n) = *self.h.k(start) { Ok(super::dom::titled(self, n, k)?.unwrap_or(V::Undef)) } else if start == self.gl { let v = if self.d.framed { super::web::pane(self, start, k)? } else { V::Undef }; Ok(if v != V::Undef { v } else { self.named(k).unwrap_or(v) }) } else if self.d.framed { super::web::pane(self, start, k) } else { Ok(V::Undef) } }
        }
    }
    /// Lectura rápida con la memoria de la instrucción.
    #[inline(always)] pub fn get_fast(&self, o: O, c: Ic) -> Option<V> { let ob = &self.h.objs[o.0 as usize]; if ob.shape != c.shape { return None; } if c.a == NOPROTO { if c.stamp == self.h.gcs && c.b & IC_ACC == 0 { return ob.slots.get(c.b as usize); } } else if c.stamp == self.h.epoch && c.b & IC_ACC == 0 { return self.h.objs[c.a as usize].slots.get(c.b as usize); } None }
    pub fn get_acc(&mut self, o: O, c: Ic) -> Option<R> { if self.h.o(o).shape != c.shape || c.b & IC_ACC == 0 { return None; } let v = if c.a == NOPROTO { if c.stamp != self.h.gcs { return None; } self.h.o(o).slots.at((c.b & !IC_ACC) as usize) } else { if c.stamp != self.h.epoch { return None; } self.h.o(O(c.a)).slots.at((c.b & !IC_ACC) as usize) }; Some(self.getter(v, V::Obj(o))) }
    pub fn has(&mut self, o: O, k: K) -> R<bool> {
        let me = o; let mut o = o; loop { if let Some((t, h)) = self.h.proxy(o) { let f = self.trap(h, k::has)?; let to = self.to_obj(t)?; if f == V::Undef { return self.has(to, k); } let kv = self.h.kval(k); let r = self.call(f, h, &[t, kv])?; let r = self.truthy(r); if !r && let Some((_, f)) = self.own(to, k)? && (f & CF == 0 || !self.is_ext(to)?) { return self.broken("has"); } return Ok(r); } if self.own(o, k)?.is_some() { return Ok(true); } if matches!(self.h.k(o), Kind::Typed { ty, .. } if *ty < VIEW) && numeric_key(self, k) { return Ok(false); } match self.h.proto(o) { Some(p) => o = p, None => return Ok(me == self.gl && self.named(k).is_some()) } }
    }

    // ---------- escribir ----------
    pub fn set(&mut self, o: O, k: K, v: V) -> R<()> { if !self.put(o, k, v, V::Obj(o), None)? { let m = format!("Cannot assign to read only property '{}' of object", self.h.ktext(k)); return self.te(m); } Ok(()) }
    pub fn put(&mut self, o: O, k: K, v: V, recv: V, ic: Option<&Cell<Ic>>) -> R<bool> {
        let direct = recv == V::Obj(o); let mut p = o;
        loop {
            let first = p == o;
            match &self.h.o(p).k {
                &Kind::Node(n) if self.h.o(p).fl & ODD != 0 && direct && first && k.idx().is_some() => { if super::dom::tag(self, n) == crate::a!("select") { let h = self.d.hooks; self.method(h, "opt", &[V::Obj(o), V::Num(k.idx().unwrap_or(0) as f64), v])?; } return Ok(true); }
                Kind::Plain | Kind::Node(_) | Kind::Error(_) => {}
                Kind::Array(a) if direct && first => if let Some(i) = k.idx() { if a.get(i as usize).is_some_and(|v| v != V::Empty) || !self.h.spiky && self.h.proto(o) == Some(self.p.array) || o == self.p.array { return self.arr_put(o, i as usize, v); } } else if k == k::length { if self.h.o(o).fl & FROZEN != 0 { return Ok(false); } return self.def_len(o, Desc { v: Some(v), ..Default::default() }); },
                Kind::Slow(_, w) if direct && first && k == k::length => { if !w { return Ok(false); } return self.def_len(o, Desc { v: Some(v), ..Default::default() }); }
                Kind::Typed { ty, .. } if *ty < VIEW && numeric_key(self, k) => { let i = k.idx().map_or(usize::MAX, |i| i as usize); if recv == V::Obj(p) { return self.typed_set(p, i, v).map(|_| true); } if i >= count(self, p) { return Ok(true); } break; }
                Kind::Args(m) if direct && first && !m.is_empty() => if let Some(c) = k.idx().and_then(|i| m.get(i as usize).copied().flatten()) { self.h.set_cv(c, v); },
                Kind::Array(_) | Kind::Slow(..) if k.idx().is_some() || k == k::length => if let Some((_, f)) = self.own(p, k)? && f & ACC == 0 { if f & W == 0 { return Ok(false); } if !(first && direct) { break; } },
                Kind::Host(_) | Kind::Live(_) if direct && first => if super::dom::set(self, o, k, v)? { return Ok(true); },
                Kind::Proxy(t, h) => { let (t, h) = (t.v(), h.v()); let f = self.trap(h, k::set)?; let to = self.to_obj(t)?; if f == V::Undef { return self.put(to, k, v, recv, None); } let kv = self.h.kval(k); let r = self.call(f, h, &[t, kv, v, recv])?; if !self.truthy(r) { return Ok(false); } if let Some((w, f)) = self.own(to, k)? && f & CF == 0 { let bad = if f & ACC != 0 { matches!(w, V::Obj(a) if self.h.acc(a).is_some_and(|a| a.1 == V::Undef)) } else { f & W == 0 && !self.same(v, w) }; if bad { return self.broken("set"); } } return Ok(true); }
                Kind::Func(_) | Kind::Native { .. } | Kind::Data(_) if matches!(k, k::name | k::length | k::prototype) => self.ripen(p), Kind::Prim(V::Str(_)) if first => if k.idx().is_some() || k == k::length { if self.own(o, k)?.is_some() { return Ok(false); } }, _ => {}
            }
            if let Some((i, f)) = self.h.own(p, k) {
                if f & ACC != 0 { let V::Obj(a) = self.h.o(p).slots.at(i) else { return Ok(false) }; let Some((g, s)) = self.h.acc(a) else { return Ok(false) }; if s == V::Undef { return Ok(self.stow(g, recv, v)); } self.call(s, recv, &[v])?; return Ok(true); }
                if f & W == 0 { return Ok(false); } if !(first && direct) { break; }
                if let Some(ic) = ic { let sh = self.h.o(o).shape; if !self.h.shapes[sh as usize].unique { ic.set(Ic { shape: sh, stamp: self.h.gcs, a: NOPROTO, b: i as u32 }); } else { self.h.watch(o); ic.set(Ic { shape: sh, stamp: self.h.epoch, a: o.0, b: i as u32 }); } } self.h.m(o).slots.set(i, v); return Ok(true);
            }
            match self.h.proto(p) { Some(q) => p = q, None => break }
        }
        let V::Obj(r) = recv else { return Ok(false) }; if !direct { return match self.own(r, k)? { Some((_, f)) if f & ACC != 0 || f & W == 0 => Ok(false), Some(_) => self.define(r, k, Desc { v: Some(v), ..Default::default() }), None => self.define(r, k, Desc::data(v, WEC)) }; }
        if matches!(self.h.k(o), Kind::Array(_) | Kind::Slow(..)) && self.ix(k).is_some() { return self.define(o, k, Desc::data(v, WEC)); } if self.h.o(o).fl & NOEXT != 0 { return Ok(false); } self.ripen(o); let old = self.h.o(o).shape; self.h.add(o, k, WEC, v);
        if let Some(ic) = ic { let new = self.h.o(o).shape; if new != old && !self.h.shapes[new as usize].unique && matches!(self.h.k(o), Kind::Plain | Kind::Node(_) | Kind::Error(_) | Kind::Func(_)) { let mut w = self.h.proto(o); while let Some(p) = w { self.h.watch(p); w = self.h.proto(p); } ic.set(Ic { shape: old, stamp: self.h.epoch, a: new, b: self.h.o(o).slots.len() as u32 - 1 | IC_ADD }); } } Ok(true)
    }
    /// ¿Lo que se está ejecutando es del propio navegador, y no de la página?
    pub fn inside(&self) -> bool { self.fr.last().is_some_and(|f| matches!(self.h.k(f.func), Kind::Func(f) if f.s.url == "about:nativo")) }
    /// Un atributo que las páginas solo pueden leer lo escribe el propio navegador con la misma sintaxis (ver `attrs.rs`).
    #[cold] fn stow(&mut self, g: V, to: V, v: V) -> bool { if let (V::Obj(g), V::Obj(o)) = (g, to) && let Kind::Native { magic, .. } = *self.h.k(g) && self.h.is_priv(magic) && self.inside() { self.h.put(o, magic, v, WC); return true; } false }
    #[inline(always)] pub fn put_fast(&mut self, o: O, c: Ic, v: V) -> bool {
        let ob = &mut self.h.objs[o.0 as usize]; if ob.shape != c.shape { return false; }
        if c.a == NOPROTO { if c.stamp == self.h.gcs { if (c.b as usize) < ob.slots.len() { ob.slots.set(c.b as usize, v); return true; } } return false; }
        if c.a == o.0 && c.b & IC_ADD == 0 && c.stamp == self.h.epoch { if (c.b as usize) < ob.slots.len() { ob.slots.set(c.b as usize, v); return true; } return false; }
        if c.b & IC_ADD != 0 && c.stamp == self.h.epoch && ob.fl & NOEXT == 0 && ob.slots.len() == (c.b & !IC_ADD) as usize { ob.shape = c.a; ob.slots.push(v); self.h.bytes += 20; return true; } false
    }
    pub fn arr_put(&mut self, o: O, i: usize, v: V) -> R<bool> {
        let ob = self.h.m(o); let fl = ob.fl; let Kind::Array(a) = &mut ob.k else { return Ok(false) }; let n = a.len(); if fl & FROZEN != 0 { return Ok(false); } if i < n && (fl & NOEXT == 0 || a.at(i) != V::Empty) { a.set(i, v); if o == self.p.array { self.h.spiky = true; } return Ok(true); } if fl & NOEXT != 0 { return Ok(false); }
        if o == self.p.array { self.h.spiky = true; } if i > n + GAP { self.slow(o); return self.define(o, K::of(i), Desc::data(v, WEC)); } if i > n { self.arr_len(o, i)?; } let Kind::Array(a) = &mut self.h.m(o).k else { return Ok(false) }; a.push(v); self.h.bytes += 8; Ok(true)
    }
    /// Convierte un array normal en uno raro: a partir de ahí cada elemento es una propiedad, con sus permisos. Hace falta para `length` fijo, elementos con `get` o de solo lectura y huecos enormes.
    pub fn slow(&mut self, o: O) {
        let n = match self.h.k(o) { Kind::Array(v) => v.len(), _ => return }; let fl = self.h.o(o).fl; let Kind::Array(v) = std::mem::replace(&mut self.h.m(o).k, Kind::Slow(n as u32, fl & FROZEN == 0)) else { return }; self.h.m(o).fl &= !(FROZEN | SEALED); self.h.make_unique(o); let f = if fl & FROZEN != 0 { E } else if fl & SEALED != 0 { W | E } else { WEC };
        for (i, v) in v.iter().enumerate() { if v != V::Empty { self.h.add(o, K::of(i), f, v); } }
    }
    /// El número de elemento que es `k`, también los que no caben en una clave de las cortas.
    pub fn ix(&self, k: K) -> Option<u32> { if k.0 & IDX != 0 { return k.idx(); } let s = self.h.name_of(k)?; if s.len() != 10 || s.at(0) == 48 || !s.iter().all(|c| (48..58).contains(&c)) { return None; } let n = s.iter().fold(0u64, |n, c| n * 10 + c as u64 - 48); (n < NIL as u64).then_some(n as u32) }
    /// `length` de un array, con sus permisos: al encoger borra por el final, y se para en lo que no se puede borrar.
    fn def_len(&mut self, o: O, d: Desc) -> R<bool> {
        let new = match d.v { Some(v) => { let n = self.to_num(v)?; let u = num::i32_of(n) as u32; let m = if v.obj().is_some() { self.to_num(v)? } else { n }; if u as f64 != m { return self.rg("Invalid array length"); } Some(u) } None => None };
        let (len, w) = match self.h.k(o) { Kind::Array(v) => (v.len() as u32, self.h.o(o).fl & FROZEN == 0), Kind::Slow(n, w) => (*n, *w), _ => return Ok(false) }; if d.get.is_some() || d.set.is_some() || d.c == Some(true) || d.e == Some(true) || d.w == Some(true) && !w { return Ok(false); } let mut ok = true;
        if let Some(n) = new && n != len { if !w { return Ok(false); } if n as usize > len as usize + GAP || n < len && self.h.o(o).fl & SEALED != 0 { self.slow(o); } if let Kind::Array(_) = self.h.k(o) { self.arr_len(o, n as usize)?; } else {
            let mut end = n; if n < len { let sh = self.h.o(o).shape as usize; let mut l: Vec<(u32, K)> = self.h.shapes[sh].keys.iter().filter_map(|k| if k.0 == NOK { None } else { self.ix(k.0).filter(|&i| i >= n).map(|i| (i, k.0)) }).collect(); l.sort_unstable(); for (i, k) in l.into_iter().rev() { let Some((at, f)) = self.h.own(o, k) else { continue }; if f & CF == 0 { (end, ok) = (i + 1, false); break; } self.h.remove(o, at); } } if let Kind::Slow(m, _) = &mut self.h.m(o).k { *m = end; }
        } } if d.w == Some(false) { self.slow(o); if let Kind::Slow(_, w) = &mut self.h.m(o).k { *w = false; } } Ok(ok)
    }
    /// Cambia el largo de un array normal; lo nuevo son huecos.
    pub fn arr_len(&mut self, o: O, n: usize) -> R<()> { let len = match self.h.k(o) { Kind::Array(v) => v.len(), _ => return self.def_len(o, Desc { v: Some(V::from(n)), ..Default::default() }).map(|_| ()) }; if n > len { if n - len > GAP { self.slow(o); return self.arr_len(o, n); } self.room((n - len) * 16)?; self.h.bytes += (n - len) * 16; } if let Kind::Array(a) = &mut self.h.m(o).k { a.resize(n, V::Empty); } Ok(()) }
    pub fn arr(&self, o: O) -> Vec<V> { if let Kind::Array(v) = self.h.k(o) { v.to_vec() } else { vec![] } }
    /// Crea o cambia una propiedad según una descripción completa o parcial.
    pub fn define(&mut self, o: O, k: K, d: Desc) -> R<bool> {
        if let Some((t, h)) = self.h.proxy(o) { let f = self.trap(h, k::defineProperty)?; let to = self.to_obj(t)?; if f == V::Undef { return self.define(to, k, d); } let kv = self.h.kval(k); let dv = self.desc_obj(d); let r = self.call(f, h, &[t, kv, V::Obj(dv)])?; if !self.truthy(r) { return Ok(false); } let cur = self.own(to, k)?; let ext = self.is_ext(to)?; let hard = d.c == Some(false); let bad = match cur { None => !ext || hard, Some((_, cf)) => !self.fits(cur, &d, ext) || hard && cf & CF != 0 || cf & (ACC | CF | W) == W && d.w == Some(false) }; if bad { return self.broken("defineProperty"); } return Ok(true); }
        if matches!(self.h.k(o), Kind::Typed { ty, .. } if *ty < VIEW) && numeric_key(self, k) { let i = k.idx().map_or(usize::MAX, |i| i as usize); if i >= count(self, o) || d.c == Some(false) || d.e == Some(false) || d.w == Some(false) || d.get.is_some() || d.set.is_some() { return Ok(false); } if let Some(v) = d.v { self.typed_set(o, i, v)?; } return Ok(true); }
        if let Kind::Array(_) | Kind::Slow(..) = self.h.k(o) { if k == k::length { return self.def_len(o, d); } if let Some(i) = self.ix(k) {
            if let Kind::Array(a) = self.h.k(o) { let here = a.get(i as usize).is_some_and(|v| v != V::Empty); let all = d.get.is_none() && d.set.is_none() && self.h.o(o).fl & (FROZEN | SEALED) == 0 && [d.w, d.e, d.c].iter().all(|b| b.unwrap_or(here)); if all && k.idx().is_some() { return if let Some(v) = d.v.or((!here).then_some(V::Undef)) { self.arr_put(o, i as usize, v) } else { Ok(true) }; } self.slow(o); }
            if let Kind::Slow(n, w) = *self.h.k(o) && i >= n { if !w || self.h.o(o).fl & NOEXT != 0 { return Ok(false); } if let Kind::Slow(n, _) = &mut self.h.m(o).k { *n = i + 1; } }
        } }
        let cur = self.own(o, k)?; let bit = |b: Option<bool>, m: u8, c: u8| if b.unwrap_or(c & m != 0) { m } else { 0 }; let acc = d.get.is_some() || d.set.is_some();
        let Some((cv, cf)) = cur else {
            if self.h.o(o).fl & NOEXT != 0 { return Ok(false); } self.ripen(o); let fl = bit(d.e, E, 0) | bit(d.c, CF, 0);
            if acc { let a = self.h.alloc(accessor(d.get.unwrap_or(V::Undef), d.set.unwrap_or(V::Undef)), None); self.h.add(o, k, fl | ACC, V::Obj(a)); } else { self.h.add(o, k, fl | bit(d.w, W, 0), d.v.unwrap_or(V::Undef)); } return Ok(true);
        };
        if !self.fits(cur, &d, true) { return Ok(false); }
        // `arguments` enlazado: lo que se ponga pasa al parámetro, y al dejar de ser un valor corriente se corta el enlace
        if let Kind::Args(m) = self.h.k(o) && let Some(i) = k.idx().map(|i| i as usize) && let Some(c) = m.get(i).copied().flatten() { if let Some(v) = d.v { self.h.set_cv(c, v); } let now = self.h.cv(c); if acc || d.w == Some(false) { if let Kind::Args(m) = &mut self.h.m(o).k { m[i] = None; } } if let Some((at, _)) = self.h.own(o, k) { self.h.m(o).slots.set(at, now); } }
        let Some((i, _)) = self.h.own(o, k) else { return if let Some(v) = d.v { self.put(o, k, v, V::Obj(o), None) } else { Ok(true) } }; let fl = bit(d.e, E, cf) | bit(d.c, CF, cf);
        if acc { let (g, s) = match (cf & ACC != 0, cv) { (true, V::Obj(a)) => self.h.acc(a).unwrap_or((V::Undef, V::Undef)), _ => (V::Undef, V::Undef) }; let a = self.h.alloc(accessor(d.get.unwrap_or(g), d.set.unwrap_or(s)), None); self.h.set_flags(o, i, fl | ACC); self.h.m(o).slots.set(i, V::Obj(a)); }
        else { let keep = cf & ACC != 0 && d.v.is_none() && d.w.is_none(); self.h.set_flags(o, i, if keep { fl | ACC } else { fl | bit(d.w, W, if cf & ACC != 0 { 0 } else { cf }) }); if let Some(v) = d.v { self.h.m(o).slots.set(i, v); } else if cf & ACC != 0 && !keep { self.h.m(o).slots.set(i, V::Undef); } } Ok(true)
    }
    /// ¿Se puede pasar de la propiedad que hay a la que piden?
    fn fits(&mut self, cur: Option<(V, u8)>, d: &Desc, ext: bool) -> bool {
        let Some((cv, cf)) = cur else { return ext }; if cf & CF != 0 { return true; } let acc = d.get.is_some() || d.set.is_some(); if d.c == Some(true) || d.e.is_some_and(|e| e != (cf & E != 0)) || acc != (cf & ACC != 0) && (acc || d.v.is_some() || d.w.is_some()) { return false; }
        if cf & ACC != 0 { let V::Obj(a) = cv else { return false }; let Some((g, s)) = self.h.acc(a) else { return false }; return !(d.get.is_some_and(|x| x != g) || d.set.is_some_and(|x| x != s)); } cf & W != 0 || d.w != Some(true) && d.v.is_none_or(|v| self.same(v, cv))
    }
    #[cold] fn broken<T>(&mut self, trap: &str) -> R<T> { self.te(format!("'{trap}' on proxy: the trap's result does not agree with the target")) }
    pub fn is_ext(&mut self, o: O) -> R<bool> { let Some((t, h)) = self.h.proxy(o) else { return Ok(self.h.o(o).fl & NOEXT == 0) }; let f = self.trap(h, k::isExtensible)?; let to = self.to_obj(t)?; if f == V::Undef { return self.is_ext(to); } let r = self.call(f, h, &[t])?; let r = self.truthy(r); if r != self.is_ext(to)? { return self.broken("isExtensible"); } Ok(r) }
    /// Impide añadir propiedades a un objeto.
    pub fn prevent(&mut self, o: O) -> R<bool> {
        if let Some((t, h)) = self.h.proxy(o) { let f = self.trap(h, k::preventExtensions)?; let to = self.to_obj(t)?; if f == V::Undef { return self.prevent(to); } let r = self.call(f, h, &[t])?; let r = self.truthy(r); if r && self.is_ext(to)? { return self.broken("preventExtensions"); } return Ok(r); }
        if super::bytes::stretchy(self, o) { return Ok(false); } self.ripen(o); self.h.m(o).fl |= NOEXT; Ok(true)
    }
    pub fn delete(&mut self, o: O, k: K) -> R<bool> {
        if let Some((t, h)) = self.h.proxy(o) { let f = self.trap(h, k::deleteProperty)?; let to = self.to_obj(t)?; if f == V::Undef { return self.delete(to, k); } let kv = self.h.kval(k); let r = self.call(f, h, &[t, kv])?; if !self.truthy(r) { return Ok(false); } if let Some((_, f)) = self.own(to, k)? && (f & CF == 0 || !self.is_ext(to)?) { return self.broken("deleteProperty"); } return Ok(true); }
        if matches!(self.h.k(o), Kind::Typed { ty, .. } if *ty < VIEW) && numeric_key(self, k) { return Ok(k.idx().is_none_or(|i| i as usize >= count(self, o))); } if matches!(self.h.k(o), Kind::Host(_)) && super::dom::del(self, o, k)? { return Ok(true); } let Some((_, f)) = self.own(o, k)? else { return Ok(true) }; if f & CF == 0 { return Ok(false); } if let (Kind::Array(v), Some(i)) = (&mut self.h.m(o).k, k.idx()) { v.set(i as usize, V::Empty); return Ok(true); } if let (Kind::Args(m), Some(i)) = (&mut self.h.m(o).k, k.idx()) && let Some(c) = m.get_mut(i as usize) { *c = None; } if let Some((i, _)) = self.h.own(o, k) { self.h.remove(o, i); } Ok(true)
    }
    /// Claves propias en el orden del lenguaje: índices, textos y símbolos.
    pub fn keys(&mut self, o: O) -> R<Vec<K>> {
        if let Some((t, h)) = self.h.proxy(o) { let f = self.trap(h, k::ownKeys)?; let to = self.to_obj(t)?; if f == V::Undef { return self.keys(to); } let r = self.call(f, h, &[t])?; if r.obj().is_none() { return self.te("CreateListFromArrayLike called on non-object"); } let l = self.list(r)?; let mut ks = vec![]; let mut set = std::collections::HashSet::new(); for v in l { if !matches!(v, V::Str(_) | V::Sym(_)) { return self.te("the result of the 'ownKeys' trap must only contain strings and symbols"); } let k = self.to_key(v)?; if !set.insert(k) { return self.broken("ownKeys"); } ks.push(k); }
            let ext = self.is_ext(to)?; let mine = self.keys(to)?; let mut all = true; for &k in &mine { let soft = self.own(to, k)?.is_none_or(|x| x.1 & CF != 0); all &= set.contains(&k); if !(soft && ext) && !set.contains(&k) { return self.broken("ownKeys"); } } if !ext && (!all || set.len() != mine.len()) { return self.broken("ownKeys"); } return Ok(ks); }
        self.ripen(o); let mut r: Vec<K> = match self.h.k(o) { Kind::Array(v) => (0..v.len()).filter(|&i| v.at(i) != V::Empty).map(K::of).collect(), Kind::Prim(V::Str(s)) => (0..self.h.slen(*s)).map(K::of).collect(), Kind::Typed { ty, .. } if *ty < VIEW => (0..count(self, o)).map(K::of).collect(), Kind::Host(_) | Kind::Live(_) => super::dom::keys(self, o), &Kind::Node(n) if self.h.o(o).fl & ODD != 0 => super::dom::inners(self, n), _ => vec![] };
        let sh = &self.h.shapes[self.h.o(o).shape as usize]; let mut ix: Vec<(u32, K)> = sh.keys.iter().filter_map(|k| if k.0 == NOK { None } else { self.ix(k.0).map(|i| (i, k.0)) }).collect(); ix.sort_unstable(); r.extend(ix.into_iter().map(|x| x.1)); if matches!(self.h.k(o), Kind::Array(_) | Kind::Slow(..) | Kind::Prim(V::Str(_))) { r.push(k::length); }
        r.extend(sh.keys.iter().map(|k| k.0).filter(|&k| k != NOK && self.ix(k).is_none() && !self.h.is_sym(k))); r.extend(sh.keys.iter().map(|k| k.0).filter(|&k| k != NOK && self.h.is_sym(k) && !self.h.is_priv(k))); Ok(r)
    }
    /// Claves de texto enumerables.
    pub fn enum_keys(&mut self, o: O) -> R<Vec<K>> { let mut r = vec![]; if let Kind::Plain = self.h.k(o) { let sh = &self.h.shapes[self.h.o(o).shape as usize]; if sh.keys.iter().all(|k| k.0 != NOK && self.ix(k.0).is_none()) { return Ok(sh.keys.iter().filter(|k| k.1 & E != 0 && !self.h.is_sym(k.0)).map(|k| k.0).collect()); } } for k in self.keys(o)? { if !self.h.is_sym(k) && self.own(o, k)?.is_some_and(|x| x.1 & E != 0) { r.push(k); } } Ok(r) }
    pub fn proto_of(&mut self, o: O) -> R<Option<O>> { if let Some((t, h)) = self.h.proxy(o) { let f = self.trap(h, k::getPrototypeOf)?; if f == V::Undef { let t = self.to_obj(t)?; return self.proto_of(t); } let r = self.call(f, h, &[t])?; if !matches!(r, V::Obj(_) | V::Null) { return self.te("'getPrototypeOf' on proxy: trap returned neither object nor null"); } let to = self.to_obj(t)?; if !self.is_ext(to)? && self.proto_of(to)? != r.obj() { return self.broken("getPrototypeOf"); } return Ok(r.obj()); } Ok(self.h.proto(o)) }
    pub fn set_proto_of(&mut self, o: O, p: Option<O>) -> R<bool> {
        if let Some((t, h)) = self.h.proxy(o) { let f = self.trap(h, k::setPrototypeOf)?; let to = self.to_obj(t)?; if f == V::Undef { return self.set_proto_of(to, p); } let r = self.call(f, h, &[t, p.map_or(V::Null, V::Obj)])?; if !self.truthy(r) { return Ok(false); } if !self.is_ext(to)? && self.proto_of(to)? != p { return self.broken("setPrototypeOf"); } return Ok(true); }
        if self.h.proto(o) == p { return Ok(true); } if self.h.o(o).fl & NOEXT != 0 || o == self.p.object || self.d.still.contains(&o) { return Ok(false); } let mut q = p; while let Some(x) = q { if x == o { return Ok(false); } q = self.h.proto(x); } self.h.set_proto(o, p); if let Kind::Array(_) = self.h.k(o) { self.h.m(o).fl |= ODD; } Ok(true)
    }

    // ---------- Proxy ----------
    pub fn trap(&mut self, h: V, k: K) -> R { if super::parse::here() < self.lim { return self.rg("Maximum call stack size exceeded"); } if h == V::Null { return self.te("Cannot perform operation on a proxy that has been revoked"); } let f = self.get(h, k)?; if f.nullish() { return Ok(V::Undef); } if !self.callable(f) { let m = format!("{} is not a function", self.h.ktext(k)); return self.te(m); } Ok(f) }
    fn proxy_get(&mut self, o: O, k: K, recv: V) -> R { let Some((t, h)) = self.h.proxy(o) else { return Ok(V::Undef) }; let f = self.trap(h, k::get)?; if f == V::Undef { let to = self.to_obj(t)?; return self.get_from(to, k, recv); } let kv = self.h.kval(k); let v = self.call(f, h, &[t, kv, recv])?; let to = self.to_obj(t)?; if let Some((w, f)) = self.own(to, k)? && f & CF == 0 { let bad = if f & ACC != 0 { v != V::Undef && matches!(w, V::Obj(a) if self.h.acc(a).is_some_and(|a| a.0 == V::Undef)) } else { f & W == 0 && !self.same(v, w) }; if bad { return self.broken("get"); } } Ok(v) }
    /// Lee de `o` pero con otro `this` para los `get`.
    pub fn get_from(&mut self, o: O, k: K, recv: V) -> R { let mut o = o; loop { if let Kind::Proxy(..) = self.h.k(o) { return self.proxy_get(o, k, recv); } if let Some((v, f)) = self.own(o, k)? { return if f & ACC != 0 { self.getter(v, recv) } else { Ok(v) }; } match self.h.proto(o) { Some(p) => o = p, None => return Ok(V::Undef) } } }
    fn proxy_own(&mut self, o: O, k: K) -> R<Option<(V, u8)>> { let Some((t, h)) = self.h.proxy(o) else { return Ok(None) }; let f = self.trap(h, k::getOwnPropertyDescriptor)?; let to = self.to_obj(t)?; if f == V::Undef { return self.own(to, k); } let kv = self.h.kval(k); let r = self.call(f, h, &[t, kv])?; let cur = self.own(to, k)?;
        if r == V::Undef { if let Some((_, f)) = cur && (f & CF == 0 || !self.is_ext(to)?) { return self.broken("getOwnPropertyDescriptor"); } return Ok(None); } if r.obj().is_none() { return self.te("'getOwnPropertyDescriptor' on proxy: trap returned neither object nor undefined"); } let ext = self.is_ext(to)?; let d = self.desc_of(r)?; let acc = d.get.is_some() || d.set.is_some(); let all = Desc { v: if acc { None } else { Some(d.v.unwrap_or(V::Undef)) }, w: if acc { None } else { Some(d.w.unwrap_or(false)) }, get: acc.then_some(d.get.unwrap_or(V::Undef)), set: acc.then_some(d.set.unwrap_or(V::Undef)), e: Some(d.e.unwrap_or(false)), c: Some(d.c.unwrap_or(false)) };
        if !self.fits(cur, &all, ext) || all.c == Some(false) && cur.is_none_or(|(_, f)| f & CF != 0 || all.w == Some(false) && f & W != 0) { return self.broken("getOwnPropertyDescriptor"); } let fl = all.e.unwrap() as u8 * E | all.c.unwrap() as u8 * CF; if acc { let a = self.h.alloc(accessor(all.get.unwrap(), all.set.unwrap()), None); return Ok(Some((V::Obj(a), fl | ACC))); } Ok(Some((all.v.unwrap(), fl | all.w.unwrap() as u8 * W)))
    }
    pub fn desc_of(&mut self, v: V) -> R<Desc> {
        let V::Obj(o) = v else { return self.te("Property description must be an object") }; let mut d = Desc::default(); let f = |vm: &mut Vm, k: K| -> R<Option<V>> { Ok(if vm.has(o, k)? { Some(vm.geto(o, k)?) } else { None }) };
        let (e, c, v, w, g, s) = (f(self, k::enumerable)?, f(self, k::configurable)?, f(self, k::value)?, f(self, k::writable)?, f(self, k::get)?, f(self, k::set)?); d.e = e.map(|v| self.truthy(v)); d.c = c.map(|v| self.truthy(v)); d.w = w.map(|v| self.truthy(v)); d.v = v; d.get = g; d.set = s;
        if [d.get, d.set].iter().flatten().any(|&f| f != V::Undef && !self.callable(f)) { return self.te("Getter must be a function"); } if (d.get.is_some() || d.set.is_some()) && (d.v.is_some() || d.w.is_some()) { return self.te("Invalid property descriptor. Cannot both specify accessors and a value or writable attribute"); } Ok(d)
    }
    pub fn desc_obj(&mut self, d: Desc) -> O { let o = self.obj(); for (k, v) in [(k::value, d.v), (k::writable, d.w.map(V::Bool)), (k::get, d.get), (k::set, d.set), (k::enumerable, d.e.map(V::Bool)), (k::configurable, d.c.map(V::Bool))] { if let Some(v) = v { self.h.add(o, k, WEC, v); } } o }

    // ---------- llamadas y utilidades ----------
    pub fn obj(&mut self) -> O { let s = self.p.obj_shape; self.h.alloc_sh(Kind::Plain, s, 0) }
    pub fn array(&mut self, v: impl Into<Vals>) -> V { let s = self.p.arr_shape; V::Obj(self.h.alloc_sh(Kind::Array(v.into()), s, 0)) }
    pub fn new_str(&mut self, s: &str) -> V { V::Str(self.h.str(s)) }
    /// Propiedad normal en un objeto recién hecho.
    pub fn field(&mut self, o: O, k: K, v: V) { self.h.put(o, k, v, WEC); }
    pub fn a(&self, a: A, i: usize) -> V { if i < a.n as usize { self.st.at(a.b as usize + i) } else { V::Undef } }
    pub fn args(&self, a: A) -> Vec<V> { self.st.part(a.b as usize, (a.b + a.n) as usize).to_vec() }
    /// Prototipo con el que se construye: el de `new.target` o el habitual.
    pub fn new_proto(&mut self, def: O) -> R<O> { let V::Obj(_) = self.nt else { return Ok(def) }; if self.nt == V::Obj(self.callee) { return Ok(def); } let nt = self.nt; match self.get(nt, k::prototype)? { V::Obj(p) => Ok(p), _ => { self.alive(nt)?; Ok(def) } } }
    /// Falla si se construye con un `Proxy` ya anulado.
    pub fn alive(&mut self, f: V) -> R<()> { let mut f = f; while let V::Obj(o) = f { f = match self.h.k(o) { Kind::Bound(b) => b.0, Kind::Proxy(t, h) => { if h.v() == V::Null { return self.te("Cannot perform operation on a proxy that has been revoked"); } t.v() } _ => break }; } Ok(()) }
    pub fn instance_of(&mut self, v: V, f: V) -> R<bool> {
        let V::Obj(fo) = f else { return self.te("Right-hand side of 'instanceof' is not callable") }; let h = self.get(f, k::s_hasInstance)?; if !h.nullish() && h != self.p.has_inst { let r = self.call(h, f, &[v])?; return Ok(self.truthy(r)); } if !self.callable(f) { return self.te("Right-hand side of 'instanceof' is not callable"); } self.is_instance(v, fo)
    }
    pub fn is_instance(&mut self, v: V, f: O) -> R<bool> { if let Kind::Bound(b) = self.h.k(f) { let t = b.0; return self.instance_of(v, t); } let V::Obj(o) = v else { return Ok(false) }; let V::Obj(p) = self.geto(f, k::prototype)? else { return self.te("Function has non-object prototype in instanceof check") }; let mut o = self.proto_of(o)?; while let Some(x) = o { if x == p { return Ok(true); } o = self.proto_of(x)?; } Ok(false) }
    /// Elementos de algo parecido a un array (`arguments`, NodeList...).
    pub fn list(&mut self, v: V) -> R<Vec<V>> { let V::Obj(o) = v else { return if v.nullish() { Ok(vec![]) } else { self.te("CreateListFromArrayLike called on non-object") } }; if let Kind::Array(a) = self.h.k(o) { return Ok(a.iter().map(|v| v.or_undef()).collect()); } let n = self.geto(o, k::length)?; let n = self.to_len(n)?; self.room(n.saturating_mul(16))?; let mut r = Vec::with_capacity(n); for i in 0..n { r.push(self.geto(o, K::of(i))?); } Ok(r) }
    /// Recorre algo iterable; `f` devuelve `false` para parar.
    pub fn each(&mut self, v: V, f: &mut dyn FnMut(&mut Vm, V) -> R<bool>) -> R<()> {
        let it = self.iter(v)?; self.root(it); loop { let Some(x) = self.step(it)? else { return Ok(()) }; self.root(x); match f(self, x) { Ok(true) => {} Ok(false) => return self.iter_close(it, false), Err(e) => { let _ = self.iter_close(it, true); return Err(e); } } }
    }
    pub fn collect(&mut self, v: V) -> R<Vec<V>> { if let V::Obj(o) = v { if self.plain_iter(o) { return Ok(self.arr(o).iter().map(|v| v.or_undef()).collect()); } } let mut r = vec![]; self.each(v, &mut |vm, x| { r.push(x); if r.len() & 1023 == 0 { vm.room(r.len() * 16)?; } Ok(true) })?; Ok(r) }
    pub fn root(&mut self, v: V) { if self.h.native { self.h.temps.push(v); } }
    pub fn iter_res(&mut self, v: V, done: bool) -> V { let s = self.p.iter_shape; let o = self.h.alloc_sh(Kind::Plain, s, 2); let ob = self.h.m(o); ob.slots.push(v); ob.slots.push(V::Bool(done)); V::Obj(o) }
}
