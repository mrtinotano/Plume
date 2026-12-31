//! WebAssembly propio: lee un programa, comprueba que está bien hecho y lo traduce a instrucciones de registros (`comp`)
//! que ejecuta un intérprete (`fly`). No genera código máquina: el proceso lo tiene prohibido y así seguirá.
//! Todo son tablas con sus límites mirados: un programa malicioso solo puede estropear su propia memoria.
//! La parte que ven las páginas está en `js/wasm.rs`.
pub mod comp;
pub mod fly;
mod simd;
use crate::js::heap::{O, V};
use crate::util::Map;
use comp::Body;
use std::cell::{Cell, OnceCell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

pub type E<T> = Result<T, String>;
pub fn bad<T>(m: impl Into<String>) -> E<T> { Err(m.into()) }
/// Referencia nula de cualquier tipo.
pub const NULL: u64 = u64::MAX;
pub const PAGE: usize = 1 << 16;
/// Lo más que puede pedir un programa: 1 GB de memoria y diez millones de huecos en una tabla.
pub const MEM_MAX: u32 = 1 << 14; pub const TAB_MAX: u32 = 10_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)] pub enum T { I32, I64, F32, F64, V128, Func, Ext, Exn, /** en código al que no se llega: vale por cualquiera */ Any }
impl T {
    /// Registros que ocupa.
    pub fn wide(self) -> u16 { if self == T::V128 { 2 } else { 1 } }
    pub fn is_ref(self) -> bool { matches!(self, T::Func | T::Ext | T::Exn) }
    pub fn of(b: u8) -> Option<T> { Some(match b { 0x7F => T::I32, 0x7E => T::I64, 0x7D => T::F32, 0x7C => T::F64, 0x7B => T::V128, 0x70 => T::Func, 0x6F => T::Ext, 0x69 => T::Exn, _ => return None }) }
    pub fn name(self) -> &'static str { match self { T::I32 => "i32", T::I64 => "i64", T::F32 => "f32", T::F64 => "f64", T::V128 => "v128", T::Func => "funcref", T::Ext => "externref", T::Exn => "exnref", T::Any => "any" } }
}
#[derive(Clone, PartialEq, Eq, Hash, Debug)] pub struct Sig { pub p: Box<[T]>, pub r: Box<[T]> }
pub fn width(l: &[T]) -> usize { l.iter().map(|t| t.wide() as usize).sum() }
#[derive(Clone, Copy, Debug)] pub struct Lim { pub min: u32, pub max: Option<u32> }
#[derive(Clone, Copy, Debug)] pub enum Desc { Func(u32), Tab(T, Lim), Mem(Lim), Glob(T, bool), Tag(u32) }
impl Desc { pub fn name(self) -> &'static str { match self { Desc::Func(_) => "function", Desc::Tab(..) => "table", Desc::Mem(_) => "memory", Desc::Glob(..) => "global", Desc::Tag(_) => "tag" } } }
/// Un paso de una cuenta que se hace al arrancar.
#[derive(Clone, Copy, Debug)] pub enum Ce { K([u64; 2]), Glob(u32), Func(u32), /** suma, resta y producto, de 32 o 64 bits */ Do(u8, bool) }
pub enum Items { Funcs(Vec<u32>), Exprs(Vec<Vec<Ce>>) }
impl Items { pub fn len(&self) -> usize { match self { Items::Funcs(l) => l.len(), Items::Exprs(l) => l.len() } } }
/// Contenido inicial de una tabla o de la memoria. `at`: dónde se pone solo al arrancar (tabla y sitio).
pub struct Elem { pub t: T, pub at: Option<(u32, Vec<Ce>)>, pub items: Items, pub declared: bool }
pub struct Data { pub at: Option<Vec<Ce>>, pub r: (u32, u32) }

pub struct Module {
    pub src: Rc<[u8]>, pub sigs: Vec<Rc<Sig>>, /** cada tipo escrito, cuál es de `sigs` (los iguales comparten) */ pub types: Vec<u32>, pub imports: Vec<(String, String, Desc)>, pub exports: Vec<(String, u8, u32)>,
    /** el tipo de cada función, primero las que vienen de fuera */ pub fsig: Vec<u32>, pub nimp: u32, pub tabs: Vec<(T, Lim, Option<Vec<Ce>>)>, pub ntab: u32, pub mem: Option<Lim>, pub mem_in: bool, pub globs: Vec<(T, bool)>, pub ginit: Vec<Vec<Ce>>, pub tags: Vec<u32>, pub ntag: u32, pub start: Option<u32>,
    pub elems: Vec<Elem>, pub datas: Vec<Data>, ndata: Option<u32>, /** desde dónde hasta dónde está el código de cada función propia */ pub code: Vec<(u32, u32)>, bodies: Vec<OnceCell<E<Box<Body>>>>, pub customs: Vec<(String, u32, u32)>,
}
/// Una tabla y una variable global: las comparten todos los programas que las usan.
pub struct Tab { pub t: T, pub el: RefCell<Vec<u64>>, pub max: Option<u32> }
pub struct Glob { pub t: T, pub m: bool, pub v: Cell<[u64; 2]> }
pub struct Tag { pub sig: Rc<Sig> }
/// Un programa en marcha. Una función se señala con el número de objeto de su programa y su número dentro de él (`fref`).
pub struct Inst { pub m: Rc<Module>, pub me: u32, pub mem: Option<O>, pub tabs: Vec<Rc<Tab>>, pub globs: Vec<Rc<Glob>>, pub tags: Vec<Rc<Tag>>, /** con qué se llama a cada función de fuera */ pub imps: Vec<V>, /** contenidos iniciales ya soltados */ pub gone: RefCell<(Vec<bool>, Vec<bool>)>, /** las funciones que ya ha visto JavaScript */ pub seen: RefCell<Map<u32, u32>> }
impl Inst { pub fn fref(&self, f: u32) -> u64 { (self.me as u64) << 32 | f as u64 } }
/// Huecos de todas las tablas vivas: juntas, 256 MB como mucho.
static HOLES: AtomicUsize = AtomicUsize::new(0);
fn holes(n: usize) -> bool { let ok = HOLES.fetch_add(n, Relaxed) + n <= 32 << 20; if !ok { HOLES.fetch_sub(n, Relaxed); } ok }
impl Tab {
    pub fn new(t: T, n: u32, v: u64, max: Option<u32>) -> Option<Rc<Tab>> { (n <= TAB_MAX && holes(n as usize)).then(|| Rc::new(Tab { t, el: RefCell::new(vec![v; n as usize]), max })) }
    pub fn grow(&self, n: u32, v: u64) -> Option<u32> { let mut l = self.el.borrow_mut(); let was = l.len() as u32; let to = was.checked_add(n)?; if to > self.max.unwrap_or(u32::MAX).min(TAB_MAX) || !holes(n as usize) { return None; } l.resize(to as usize, v); Some(was) }
}
impl Drop for Tab { fn drop(&mut self) { HOLES.fetch_sub(self.el.get_mut().len(), Relaxed); } }

// ---------- lectura ----------
pub struct Rd<'a> { pub b: &'a [u8], pub p: usize }
impl<'a> Rd<'a> {
    #[inline] pub fn u8(&mut self) -> E<u8> { let v = *self.b.get(self.p).ok_or("unexpected end")?; self.p += 1; Ok(v) }
    #[inline] pub fn u32(&mut self) -> E<u32> { if let Some(&v) = self.b.get(self.p) && v < 128 { self.p += 1; return Ok(v as u32); } let v = self.leb(32, false)?; Ok(v as u32) }
    #[inline] pub fn i32(&mut self) -> E<i32> { Ok(self.leb(32, true)? as i32) }
    pub fn i64(&mut self) -> E<i64> { self.leb(64, true) }
    fn leb(&mut self, n: u32, signed: bool) -> E<i64> {
        let (mut v, mut s) = (0i64, 0); loop { let b = self.u8()?; v |= ((b & 127) as i64) << s; s += 7;
            if b & 128 == 0 { if s > n { let left = n + 7 - s; let top = b >> left.saturating_sub(signed as u32); let all = 127u8 >> left.saturating_sub(signed as u32); if !(top == 0 || (signed && top == all)) { return bad("invalid LEB128, unused bits set"); } } return Ok(if signed && b & 64 != 0 && s < 64 { v | -1 << s } else { v }); }
            if s >= n { return bad("invalid LEB128, length overflow"); } }
    }
    pub fn take(&mut self, n: usize) -> E<&'a [u8]> { let e = self.p.checked_add(n).ok_or("length out of bounds")?; let r = self.b.get(self.p..e).ok_or("length out of bounds")?; self.p = e; Ok(r) }
    pub fn u32le(&mut self) -> E<u32> { let b = self.take(4)?; Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
    pub fn u64le(&mut self) -> E<u64> { Ok(self.u32le()? as u64 | (self.u32le()? as u64) << 32) }
    fn name(&mut self) -> E<String> { let n = self.u32()? as usize; String::from_utf8(self.take(n)?.to_vec()).map_err(|_| "invalid UTF-8 string".into()) }
    pub fn ty(&mut self) -> E<T> { let b = self.u8()?; T::of(b).ok_or_else(|| format!("invalid value type 0x{b:x}")) }
    pub fn rf(&mut self) -> E<T> { let t = self.ty()?; if t.is_ref() { Ok(t) } else { bad("expected a reference type") } }
    /// Cuántos hay, sin fiarse de números que no caben en lo que queda.
    fn many(&mut self) -> E<usize> { let n = self.u32()? as usize; if n > self.b.len() - self.p { return bad("length out of bounds"); } Ok(n) }
    fn lim(&mut self, top: u32) -> E<Lim> { let f = self.u8()?; if f > 1 { return bad(if f & 2 != 0 { "shared memory is not supported" } else { "invalid limits flags" }); } let min = self.u32()?; let max = if f == 1 { Some(self.u32()?) } else { None }; if min > top || max.is_some_and(|m| m > top || m < min) { return bad("invalid limits"); } Ok(Lim { min, max }) }
}

impl Module {
    /// Lee un programa. Con `all` se comprueba ya cada función; si no, cada una la primera vez que se llama.
    pub fn new(src: Rc<[u8]>, all: bool) -> E<Module> {
        let mut m = Module { src: src.clone(), sigs: vec![], types: vec![], imports: vec![], exports: vec![], fsig: vec![], nimp: 0, tabs: vec![], ntab: 0, mem: None, mem_in: false, globs: vec![], ginit: vec![], tags: vec![], ntag: 0, start: None, elems: vec![], datas: vec![], ndata: None, code: vec![], bodies: vec![], customs: vec![] };
        let mut r = Rd { b: &src, p: 0 }; let at = |p: usize, e: String| format!("{e} @+{p}");
        let head = r.take(4); if head != Ok(b"\0asm") { let l: Vec<String> = src.iter().take(4).map(|b| format!("{b:02x}")).collect(); return bad(format!("expected magic word 00 61 73 6d, found {} @+0", l.join(" "))); } if r.take(4).ok() != Some(&[1, 0, 0, 0]) { return bad("expected version 01 00 00 00 @+4"); }
        let mut last = 0; while r.p < src.len() {
            let from = r.p; let id = r.u8()?; let n = r.u32().map_err(|e| at(r.p, e))? as usize; let end = r.p.checked_add(n).filter(|&e| e <= src.len()).ok_or_else(|| at(from, format!("section (code {id}) extends past end of the module")))?; let mut s = Rd { b: &src[..end], p: r.p }; r.p = end;
            if id == 0 { let k = s.name().map_err(|e| at(s.p, e))?; m.customs.push((k, s.p as u32, end as u32)); continue; }
            let Some(o) = [1, 2, 3, 4, 5, 13, 6, 7, 8, 9, 12, 10, 11].iter().position(|&x| x == id) else { return Err(at(from, format!("unknown section code #0x{id:02x}"))) }; if o + 1 <= last { return Err(at(from, format!("unexpected section (code {id})"))); } last = o + 1;
            m.section(id, &mut s).map_err(|e| at(s.p, e))?; if s.p != end { return Err(at(s.p, "section was shorter than expected size".into())); }
        }
        if m.code.len() != m.fsig.len() - m.nimp as usize { return bad(format!("function count is {}, but code section has {}", m.fsig.len() - m.nimp as usize, m.code.len())); } if m.ndata.is_some_and(|n| n as usize != m.datas.len()) { return bad("data segments count does not match the data count section"); }
        m.bodies.resize_with(m.code.len(), OnceCell::new); if all { for f in 0..m.code.len() as u32 { comp::func(&m, m.nimp + f)?; } } Ok(m)
    }
    pub fn sig(&self, f: u32) -> &Rc<Sig> { &self.sigs[self.fsig[f as usize] as usize] }
    fn typ(&self, r: &mut Rd) -> E<u32> { let i = r.u32()?; self.types.get(i as usize).copied().ok_or_else(|| format!("type index {i} out of bounds")) }
    pub fn data_known(&self) -> Option<u32> { self.ndata }
    /// El código de una función propia, traducido la primera vez que se pide.
    #[inline] pub fn body(&self, f: u32) -> E<&Body> { match self.bodies.get(f.wrapping_sub(self.nimp) as usize) { Some(c) => match c.get_or_init(|| comp::func(self, f).map(Box::new)) { Ok(b) => Ok(b), Err(e) => Err(e.clone()) }, None => bad("no such function") } }
    /// La misma, si ya está traducida (siempre lo está si se ha llegado a llamar).
    #[inline(always)] pub fn ready(&self, f: u32) -> Option<&Body> { match self.bodies.get(f.wrapping_sub(self.nimp) as usize)?.get() { Some(Ok(b)) => Some(b), _ => None } }
    /// Bytes que ocupa, más o menos.
    pub fn bytes(&self) -> usize { self.src.len() + self.fsig.len() * 24 + self.bodies.iter().filter_map(|b| b.get()).map(|b| b.as_ref().map_or(0, |b| b.bytes())).sum::<usize>() }
    fn expr(&self, r: &mut Rd, want: T) -> E<Vec<Ce>> {
        let (mut l, mut st) = (vec![], vec![]);
        loop { let o = r.u8()?; let (c, t) = match o {
            0x0B => break, 0x41 => (Ce::K([r.i32()? as u32 as u64, 0]), T::I32), 0x42 => (Ce::K([r.i64()? as u64, 0]), T::I64), 0x43 => (Ce::K([r.u32le()? as u64, 0]), T::F32), 0x44 => (Ce::K([r.u64le()?, 0]), T::F64),
            0x23 => { let i = r.u32()?; let Some(g) = self.globs.get(i as usize) else { return bad("global index out of bounds") }; if g.1 { return bad("mutable globals cannot be used in constant expressions"); } (Ce::Glob(i), g.0) }
            0xD0 => (Ce::K([NULL, 0]), r.rf()?), 0xD2 => { let f = r.u32()?; if f as usize >= self.fsig.len() { return bad("function index out of bounds"); } (Ce::Func(f), T::Func) }
            0x6A..=0x6C | 0x7C..=0x7E => { let (k, big) = if o < 0x70 { (o - 0x6A, false) } else { (o - 0x7C, true) }; let t = if big { T::I64 } else { T::I32 }; if st.pop() != Some(t) || st.pop() != Some(t) { return bad("type error in constant expression"); } (Ce::Do(k, big), t) }
            0xFD => { if r.u32()? != 12 { return bad("opcode is not allowed in constant expressions"); } (Ce::K([r.u64le()?, r.u64le()?]), T::V128) }
            _ => return bad(format!("opcode 0x{o:02x} is not allowed in constant expressions")) }; l.push(c); st.push(t); }
        if st[..] != [want] { return bad(format!("type error in constant expression, expected {}", want.name())); } Ok(l)
    }
    fn section(&mut self, id: u8, r: &mut Rd) -> E<()> {
        match id {
            1 => { let mut ix: std::collections::HashMap<Rc<Sig>, u32> = Default::default(); for _ in 0..r.many()? {
                let f = r.u8()?; if f != 0x60 { return bad(format!("unknown type form: 0x{f:02x}")); } let list = |r: &mut Rd| -> E<Box<[T]>> { let n = r.many()?; if n > 1000 { return bad("too many parameters or results"); } (0..n).map(|_| r.ty()).collect() };
                let s = Rc::new(Sig { p: list(r)?, r: list(r)? }); let k = *ix.entry(s.clone()).or_insert_with(|| { self.sigs.push(s); self.sigs.len() as u32 - 1 }); self.types.push(k); } }
            2 => for _ in 0..r.many()? { let (a, b) = (r.name()?, r.name()?); let d = match r.u8()? {
                0 => { let t = self.typ(r)?; self.fsig.push(t); self.nimp += 1; Desc::Func(t) } 1 => { let (t, l) = (r.rf()?, r.lim(u32::MAX)?); self.tabs.push((t, l, None)); self.ntab += 1; Desc::Tab(t, l) }
                2 => { if self.mem.is_some() { return bad("multiple memories are not supported"); } let l = r.lim(1 << 16)?; self.mem = Some(l); self.mem_in = true; Desc::Mem(l) } 3 => { let (t, m) = (r.ty()?, r.u8()?); if m > 1 { return bad("invalid mutability"); } self.globs.push((t, m == 1)); Desc::Glob(t, m == 1) }
                4 => { if r.u8()? != 0 { return bad("invalid tag attribute"); } let t = self.typ(r)?; if !self.sigs[t as usize].r.is_empty() { return bad("tag signature has results"); } self.tags.push(t); self.ntag += 1; Desc::Tag(t) } k => return bad(format!("unknown import kind {k}")) }; self.imports.push((a, b, d)); },
            3 => for _ in 0..r.many()? { let t = self.typ(r)?; self.fsig.push(t); },
            4 => for _ in 0..r.many()? { let own = r.b.get(r.p) == Some(&0x40); if own { r.p += 1; if r.u8()? != 0 { return bad("invalid table"); } } let (t, l) = (r.rf()?, r.lim(u32::MAX)?); if l.min > TAB_MAX { return bad("initial table size is larger than implementation limit"); } let i = if own { Some(self.expr(r, t)?) } else { None }; self.tabs.push((t, l, i)); },
            5 => { let n = r.many()?; if n + self.mem.is_some() as usize > 1 { return bad("multiple memories are not supported"); } if n == 1 { self.mem = Some(r.lim(1 << 16)?); } }
            13 => for _ in 0..r.many()? { if r.u8()? != 0 { return bad("invalid tag attribute"); } let t = self.typ(r)?; if !self.sigs[t as usize].r.is_empty() { return bad("tag signature has results"); } self.tags.push(t); },
            6 => for _ in 0..r.many()? { let (t, m) = (r.ty()?, r.u8()?); if m > 1 { return bad("invalid mutability"); } let e = self.expr(r, t)?; self.globs.push((t, m == 1)); self.ginit.push(e); },
            7 => { let mut seen = std::collections::HashSet::new(); for _ in 0..r.many()? { let n = r.name()?; let (k, i) = (r.u8()?, r.u32()?); let top = match k { 0 => self.fsig.len(), 1 => self.tabs.len(), 2 => self.mem.is_some() as usize, 3 => self.globs.len(), 4 => self.tags.len(), _ => return bad("unknown export kind") }; if i as usize >= top { return bad("export index out of bounds"); } if !seen.insert(n.clone()) { return bad(format!("Duplicate export name '{n}'")); } self.exports.push((n, k, i)); } }
            8 => { let f = r.u32()?; if f as usize >= self.fsig.len() { return bad("start function index out of bounds"); } let s = self.sig(f); if !s.p.is_empty() || !s.r.is_empty() { return bad("invalid start function: non-zero parameter or return count"); } self.start = Some(f); }
            9 => for _ in 0..r.many()? {
                let f = r.u32()?; if f > 7 { return bad("illegal flag value for element segment"); } let at = if f & 1 == 0 { let t = if f & 2 != 0 { r.u32()? } else { 0 }; if t as usize >= self.tabs.len() { return bad("table index out of bounds"); } Some((t, self.expr(r, T::I32)?)) } else { None };
                let t = if f & 3 == 0 { T::Func } else if f & 4 != 0 { r.rf()? } else { if r.u8()? != 0 { return bad("illegal element kind"); } T::Func }; if at.as_ref().is_some_and(|a| self.tabs[a.0 as usize].0 != t) { return bad("element segment type does not match the table"); }
                let n = r.many()?; let items = if f & 4 != 0 { Items::Exprs((0..n).map(|_| self.expr(r, t)).collect::<E<_>>()?) } else { let l: Vec<u32> = (0..n).map(|_| r.u32()).collect::<E<_>>()?; if l.iter().any(|&f| f as usize >= self.fsig.len()) { return bad("function index out of bounds"); } Items::Funcs(l) };
                self.elems.push(Elem { t, at, items, declared: f & 3 == 3 }); },
            12 => self.ndata = Some(r.u32()?),
            10 => { let n = r.many()?; if n != self.fsig.len() - self.nimp as usize { return bad(format!("function body count {n} mismatch ({} expected)", self.fsig.len() - self.nimp as usize)); } for _ in 0..n { let n = r.u32()? as usize; if n > 7_654_321 { return bad("size of function body exceeds the limit"); } let a = r.p as u32; r.take(n)?; self.code.push((a, r.p as u32)); } }
            _ => for _ in 0..r.many()? { let f = r.u32()?; if f > 2 { return bad("invalid flag value for data segment"); } if f != 1 { if f == 2 && r.u32()? != 0 { return bad("invalid memory index"); } if self.mem.is_none() { return bad("data segment without a memory"); } } let at = if f == 1 { None } else { Some(self.expr(r, T::I32)?) }; let n = r.u32()? as usize; let a = r.p as u32; r.take(n)?; self.datas.push(Data { at, r: (a, r.p as u32) }); },
        } Ok(())
    }
}
/// Hace una cuenta de arranque.
pub fn eval(e: &[Ce], globs: &[Rc<Glob>], fref: &dyn Fn(u32) -> u64) -> [u64; 2] {
    if let [Ce::K(k)] = e { return *k; } let mut st: Vec<[u64; 2]> = vec![];
    for c in e { let v = match *c { Ce::K(k) => k, Ce::Glob(i) => globs[i as usize].v.get(), Ce::Func(f) => [fref(f), 0], Ce::Do(k, big) => { let (b, a) = (st.pop().unwrap_or_default()[0], st.pop().unwrap_or_default()[0]); let v = match k { 0 => a.wrapping_add(b), 1 => a.wrapping_sub(b), _ => a.wrapping_mul(b) }; [if big { v } else { v as u32 as u64 }, 0] } }; st.push(v); }
    st.pop().unwrap_or_default()
}
