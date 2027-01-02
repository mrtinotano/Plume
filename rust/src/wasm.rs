//! WebAssembly propio: lee un programa, comprueba que está bien hecho y lo traduce a instrucciones de registros (`comp`)
//! que ejecuta un intérprete (`fly`). No genera código máquina: el proceso lo tiene prohibido y así seguirá.
//! Todo son tablas con sus límites mirados: un programa malicioso solo puede estropear su propia memoria.
//! La parte que ven las páginas está en `js/wasm.rs`.
pub mod comp;
pub mod fly;
pub mod gc;
mod simd;
pub mod types;
use crate::js::heap::{Heap, O, V};
use crate::util::Map;
use comp::Body;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
pub use types::{Def, H, T, fit, width};
use types::{ARRAY, FUNC, REC, Raw, STRUCT};

pub type E<T> = Result<T, String>;
pub fn bad<T>(m: impl Into<String>) -> E<T> { Err(m.into()) }
/// Referencia nula de cualquier tipo.
pub const NULL: u64 = u64::MAX;
pub const PAGE: usize = 1 << 16;
/// Lo más que puede pedir un programa: 1 GB de memoria y diez millones de huecos en una tabla.
pub const MEM_MAX: u32 = 1 << 14; pub const TAB_MAX: u32 = 10_000_000;
/// Lo más que puede decir un programa que mide su memoria, con direcciones de 32 bits y de 64.
pub const PAGES: [u64; 2] = [1 << 16, 1 << 48];

/// Tamaño de una tabla o una memoria. `big`: sus direcciones son de 64 bits.
#[derive(Clone, Copy, Debug)] pub struct Lim { pub min: u64, pub max: Option<u64>, pub big: bool }
#[derive(Clone, Copy, Debug)] pub enum Desc { Func(u32), Tab(T, Lim), Mem(Lim), Glob(T, bool), Tag(u32) }
impl Desc { pub fn name(self) -> &'static str { match self { Desc::Func(_) => "function", Desc::Tab(..) => "table", Desc::Mem(_) => "memory", Desc::Glob(..) => "global", Desc::Tag(_) => "tag" } } }
/// Un paso de una cuenta que se hace al arrancar. Las últimas hacen un registro o una lista: con sus valores o con los de empezar.
#[derive(Clone, Copy, Debug)] pub enum Ce { K([u64; 2]), Glob(u32), Func(u32), /** suma, resta y producto, de 32 o 64 bits */ Do(u8, bool), I31, New(u32), NewD(u32), Fill(u32), FillD(u32), Fixed(u32, u32) }
pub enum Items { Funcs(Vec<u32>), Exprs(Vec<Vec<Ce>>) }
impl Items { pub fn len(&self) -> usize { match self { Items::Funcs(l) => l.len(), Items::Exprs(l) => l.len() } } }
/// Contenido inicial de una tabla o de la memoria. `at`: dónde se pone solo al arrancar (tabla y sitio).
pub struct Elem { pub t: T, pub at: Option<(u32, Vec<Ce>)>, pub items: Items, pub declared: bool }
pub struct Data { pub at: Option<(u32, Vec<Ce>)>, pub r: (u32, u32) }

pub struct Module {
    pub src: Rc<[u8]>, pub sigs: Vec<Rc<Def>>, /** cada tipo escrito, cuál es de `sigs` (los iguales comparten) */ pub types: Vec<u32>, pub imports: Vec<(String, String, Desc)>, pub exports: Vec<(String, u8, u32)>,
    /** el tipo de cada función, primero las que vienen de fuera */ pub fsig: Vec<u32>, pub nimp: u32, pub tabs: Vec<(T, Lim, Option<Vec<Ce>>)>, pub ntab: u32, pub mems: Vec<Lim>, pub nmem: u32, pub globs: Vec<(T, bool)>, pub ginit: Vec<Vec<Ce>>, pub tags: Vec<u32>, pub ntag: u32, pub start: Option<u32>,
    pub elems: Vec<Elem>, pub datas: Vec<Data>, ndata: Option<u32>, /** desde dónde hasta dónde está el código de cada función propia */ pub code: Vec<(u32, u32)>, bodies: Vec<OnceCell<E<Box<Body>>>>, pub customs: Vec<(String, u32, u32)>, /** las funciones que se nombran fuera del código: solo esas se pueden señalar */ named: HashSet<u32>,
}
/// Una tabla y una variable global: las comparten todos los programas que las usan.
pub struct Tab { pub t: T, pub el: RefCell<Vec<u64>>, pub max: Option<u64>, pub big: bool }
pub struct Glob { pub t: T, pub m: bool, pub v: Cell<[u64; 2]> }
pub struct Tag { pub sig: Rc<Def> }
/// Un programa en marcha. Una función se señala con el número de objeto de su programa y su número dentro de él (`fref`).
pub struct Inst { pub m: Rc<Module>, pub me: u32, /** sus memorias, sin repetir, y cuál es cada una de las que nombra */ pub mems: Vec<O>, pub mix: Vec<u16>, pub tabs: Vec<Rc<Tab>>, pub globs: Vec<Rc<Glob>>, pub tags: Vec<Rc<Tag>>, /** con qué se llama a cada función de fuera */ pub imps: Vec<V>, /** contenidos iniciales ya soltados */ pub gone: RefCell<(Vec<bool>, Vec<bool>)>, /** los de las tablas que hubo que calcular */ pub vals: RefCell<Vec<Vec<u64>>>, /** las funciones que ya ha visto JavaScript */ pub seen: RefCell<Map<u32, u32>> }
impl Inst {
    pub fn fref(&self, f: u32) -> u64 { (self.me as u64) << 32 | f as u64 }
    /// Suelta un contenido inicial de tabla: ya no se usará.
    pub fn drop_elem(&self, n: usize) { self.gone.borrow_mut().0[n] = true; if let Some(l) = self.vals.borrow_mut().get_mut(n) { *l = vec![]; } }
}
/// Huecos de todas las tablas vivas: juntas, 256 MB como mucho.
static HOLES: AtomicUsize = AtomicUsize::new(0);
fn holes(n: usize) -> bool { let ok = HOLES.fetch_add(n, Relaxed) + n <= 32 << 20; if !ok { HOLES.fetch_sub(n, Relaxed); } ok }
impl Tab {
    pub fn new(t: T, l: Lim, v: u64) -> Option<Rc<Tab>> { let n = l.min as usize; (l.min <= TAB_MAX as u64 && holes(n)).then(|| Rc::new(Tab { t, el: RefCell::new(vec![v; n]), max: l.max, big: l.big })) }
    pub fn grow(&self, n: u32, v: u64) -> Option<u32> { let mut l = self.el.borrow_mut(); let was = l.len() as u32; let to = was.checked_add(n)?; if to as u64 > self.max.unwrap_or(u64::MAX).min(TAB_MAX as u64) || !holes(n as usize) { return None; } l.resize(to as usize, v); Some(was) }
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
    fn peek(&self) -> u8 { self.b.get(self.p).copied().unwrap_or(0) }
    /// A qué apunta una referencia. `id`: a cuál corresponde un tipo escrito.
    fn heap(&mut self, id: &dyn Fn(u32) -> E<H>) -> E<H> { if let Some(h) = H::of(self.peek()) { self.p += 1; return Ok(h); } id(self.index()?) }
    /// El número de un tipo escrito donde también podría ir uno de los de siempre.
    fn index(&mut self) -> E<u32> { let b = self.peek(); u32::try_from(self.leb(33, true)?).map_err(|_| format!("invalid value type 0x{b:x}")) }
    fn ty(&mut self, id: &dyn Fn(u32) -> E<H>) -> E<T> { let b = self.u8()?; if b == 0x63 || b == 0x64 { return Ok(T::Ref(b == 0x63, self.heap(id)?)); } T::of(b).ok_or_else(|| format!("invalid value type 0x{b:x}")) }
    /// Cuántos hay, sin fiarse de números que no caben en lo que queda.
    fn many(&mut self) -> E<usize> { let n = self.u32()? as usize; if n > self.b.len() - self.p { return bad("length out of bounds"); } Ok(n) }
    fn lim(&mut self, top: [u64; 2]) -> E<Lim> {
        let f = self.u8()?; if f & !5 != 0 { return bad(if f & 2 != 0 && f < 8 { "shared memory is not supported" } else { "invalid limits flags" }); } let big = f & 4 != 0; let one = |r: &mut Self| if big { r.leb(64, false).map(|v| v as u64) } else { r.u32().map(u64::from) };
        let min = one(self)?; let max = if f & 1 != 0 { Some(one(self)?) } else { None }; let top = top[big as usize]; if min > top || max.is_some_and(|m| m > top || m < min) { return bad("invalid limits"); } Ok(Lim { min, max, big })
    }
}

impl Module {
    /// Lee un programa. Con `all` se comprueba ya cada función; si no, cada una la primera vez que se llama.
    pub fn new(src: Rc<[u8]>, all: bool) -> E<Module> {
        let mut m = Module { src: src.clone(), sigs: vec![], types: vec![], imports: vec![], exports: vec![], fsig: vec![], nimp: 0, tabs: vec![], ntab: 0, mems: vec![], nmem: 0, globs: vec![], ginit: vec![], tags: vec![], ntag: 0, start: None, elems: vec![], datas: vec![], ndata: None, code: vec![], bodies: vec![], customs: vec![], named: HashSet::new() };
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
    pub fn sig(&self, f: u32) -> &Rc<Def> { &self.sigs[self.fsig[f as usize] as usize] }
    /// ¿Se puede llamar a la función `f` donde se espera el tipo `s`?
    #[inline(always)] pub fn suits(&self, f: u32, s: u32) -> bool { self.fsig.get(f as usize).is_some_and(|&t| t == s || self.sigs[t as usize].is(self.sigs[s as usize].id)) }
    fn typ(&self, i: u32) -> E<u32> { self.types.get(i as usize).copied().ok_or_else(|| format!("type index {i} out of bounds")) }
    /// El número de un tipo, que tiene que ser de esa forma.
    pub fn shape(&self, r: &mut Rd, kind: u8) -> E<u32> { let i = r.u32()?; let t = self.typ(i)?; if self.sigs[t as usize].kind != kind { return bad(format!("type index {i} is not a {} type", match kind { FUNC => "function", STRUCT => "struct", _ => "array" })); } Ok(t) }
    fn head(&self, i: u32) -> E<H> { Ok(self.sigs[self.typ(i)? as usize].h()) }
    pub fn heap(&self, r: &mut Rd) -> E<H> { r.heap(&|i| self.head(i)) }
    pub fn ty(&self, r: &mut Rd) -> E<T> { r.ty(&|i| self.head(i)) }
    fn rf(&self, r: &mut Rd) -> E<T> { let t = self.ty(r)?; if t.is_ref() { Ok(t) } else { bad("expected a reference type") } }
    fn tag(&self, r: &mut Rd) -> E<u32> { if r.u8()? != 0 { return bad("invalid tag attribute"); } let t = self.shape(r, FUNC)?; if !self.sigs[t as usize].r.is_empty() { return bad("tag signature has results"); } Ok(t) }
    fn glob(&self, r: &mut Rd) -> E<(T, bool)> { let (t, m) = (self.ty(r)?, r.u8()?); if m > 1 { return bad("invalid mutability"); } Ok((t, m == 1)) }
    /// Un tipo, el número `k` de un grupo de `n` que empieza en el `s`.
    fn raw(&self, r: &mut Rd, s: u32, n: u32, k: u32) -> E<Raw> {
        let id = |i: u32| if i >= s && i - s < n { Ok(H::F(REC | (i - s))) } else { self.head(i) }; let (mut f, mut open, mut sup) = (r.u8()?, false, None);
        if f == 0x50 || f == 0x4F { open = f == 0x50; match r.u32()? { 0 => {} 1 => { let i = r.u32()?; if i >= s + k { return bad(format!("type {}: forward-declared supertype {i}", s + k)); } sup = Some(if i >= s { REC | (i - s) } else { self.sigs[self.typ(i)? as usize].id }); } _ => return bad("a type can have only one supertype") } f = r.u8()?; }
        let list = |r: &mut Rd| -> E<Vec<T>> { let n = r.many()?; if n > 1000 { return bad("too many parameters or results"); } (0..n).map(|_| r.ty(&id)).collect() };
        let field = |r: &mut Rd| -> E<(T, u8, bool)> { let (t, pack) = match r.peek() { b @ (0x77 | 0x78) => { r.p += 1; (T::I32, 0x79 - b) } _ => (r.ty(&id)?, 0) }; let m = r.u8()?; if m > 1 { return bad("invalid mutability"); } Ok((t, pack, m == 1)) };
        let mut d = Raw { open, sup, kind: f, p: vec![], r: vec![], f: vec![] }; match f { FUNC => (d.p, d.r) = (list(r)?, list(r)?), STRUCT => { let n = r.many()?; if n > 10_000 { return bad("too many fields"); } d.f = (0..n).map(|_| field(r)).collect::<E<_>>()?; } ARRAY => d.f = vec![field(r)?], _ => return bad(format!("unknown type form: 0x{f:02x}")) } Ok(d)
    }
    pub fn data_known(&self) -> Option<u32> { self.ndata }
    /// El código de una función propia, traducido la primera vez que se pide.
    #[inline] pub fn body(&self, f: u32) -> E<&Body> { match self.bodies.get(f.wrapping_sub(self.nimp) as usize) { Some(c) => match c.get_or_init(|| comp::func(self, f).map(Box::new)) { Ok(b) => Ok(b), Err(e) => Err(e.clone()) }, None => bad("no such function") } }
    /// La misma, si ya está traducida (siempre lo está si se ha llegado a llamar).
    #[inline(always)] pub fn ready(&self, f: u32) -> Option<&Body> { match self.bodies.get(f.wrapping_sub(self.nimp) as usize)?.get() { Some(Ok(b)) => Some(b), _ => None } }
    /// Bytes que ocupa, más o menos.
    pub fn bytes(&self) -> usize { self.src.len() + self.fsig.len() * 24 + self.bodies.iter().filter_map(|b| b.get()).map(|b| b.as_ref().map_or(0, |b| b.bytes())).sum::<usize>() }
    fn expr(&mut self, r: &mut Rd, want: T) -> E<Vec<Ce>> {
        let (mut l, mut st) = (vec![], vec![]); let wrong = || Err("type error in constant expression".to_string());
        loop { let o = r.u8()?; let (c, t) = match o {
            0x0B => break, 0x41 => (Ce::K([r.i32()? as u32 as u64, 0]), T::I32), 0x42 => (Ce::K([r.i64()? as u64, 0]), T::I64), 0x43 => (Ce::K([r.u32le()? as u64, 0]), T::F32), 0x44 => (Ce::K([r.u64le()?, 0]), T::F64),
            0x23 => { let i = r.u32()?; let Some(g) = self.globs.get(i as usize) else { return bad("global index out of bounds") }; if g.1 { return bad("mutable globals cannot be used in constant expressions"); } (Ce::Glob(i), g.0) }
            0xD0 => (Ce::K([NULL, 0]), T::Ref(true, self.heap(r)?)), 0xD2 => { let f = r.u32()?; if f as usize >= self.fsig.len() { return bad("function index out of bounds"); } self.named.insert(f); (Ce::Func(f), T::Ref(false, self.sig(f).h())) }
            0x6A..=0x6C | 0x7C..=0x7E => { let (k, big) = if o < 0x70 { (o - 0x6A, false) } else { (o - 0x7C, true) }; let t = if big { T::I64 } else { T::I32 }; if st.pop() != Some(t) || st.pop() != Some(t) { return wrong(); } (Ce::Do(k, big), t) }
            0xFD => { if r.u32()? != 12 { return bad("opcode is not allowed in constant expressions"); } (Ce::K([r.u64le()?, r.u64le()?]), T::V128) }
            0xFB => { let o = r.u32()?; match o {
                0 | 1 => { let t = self.shape(r, STRUCT)?; let d = self.sigs[t as usize].clone(); if o == 1 { if !d.f.iter().all(|f| f.t.blank()) { return bad("struct.new_default: a field has no default value"); } } else { for f in d.f.iter().rev() { if !st.pop().is_some_and(|t: T| t.fits(f.t)) { return wrong(); } } } (if o == 0 { Ce::New(t) } else { Ce::NewD(t) }, T::Ref(false, d.h())) }
                6..=8 => { let t = self.shape(r, ARRAY)?; let d = self.sigs[t as usize].clone(); let e = d.f[0].t; let n = if o == 8 { r.u32()? } else { if st.pop() != Some(T::I32) { return wrong(); } 1 }; if n > 10_000 { return bad("array.new_fixed: too many elements"); } if o == 7 { if !e.blank() { return bad("array.new_default: the element has no default value"); } } else { for _ in 0..n { if !st.pop().is_some_and(|t| t.fits(e)) { return wrong(); } } }
                    (match o { 6 => Ce::Fill(t), 7 => Ce::FillD(t), _ => Ce::Fixed(t, n) }, T::Ref(false, d.h())) }
                26 | 27 => { let (from, to) = if o == 26 { (H::Ext, H::Any) } else { (H::Any, H::Ext) }; match st.pop() { Some(T::Ref(n, h)) if h.under(from) => st.push(T::Ref(n, to)), _ => return wrong() } continue; }   // son lo mismo por dentro
                28 => { if st.pop() != Some(T::I32) { return wrong(); } (Ce::I31, T::Ref(false, H::I31)) }
                _ => return bad(format!("opcode 0xfb{o:02x} is not allowed in constant expressions")) } }
            _ => return bad(format!("opcode 0x{o:02x} is not allowed in constant expressions")) }; l.push(c); st.push(t); }
        if !matches!(st[..], [t] if t.fits(want)) { return bad(format!("type error in constant expression, expected {}", want.name())); } Ok(l)
    }
    fn section(&mut self, id: u8, r: &mut Rd) -> E<()> {
        match id {
            1 => { let mut ix: HashMap<u32, u32> = Default::default(); for _ in 0..r.many()? {
                let n = if r.peek() == 0x4E { r.p += 1; r.many()? } else { 1 } as u32; let s = self.types.len() as u32; let l = (0..n).map(|k| self.raw(r, s, n, k)).collect::<E<Vec<_>>>()?;
                for d in types::group(l)? { let k = *ix.entry(d.id).or_insert_with(|| { self.sigs.push(d); self.sigs.len() as u32 - 1 }); self.types.push(k); } } }
            2 => for _ in 0..r.many()? { let (a, b) = (r.name()?, r.name()?); let d = match r.u8()? {
                0 => { let t = self.shape(r, FUNC)?; self.fsig.push(t); self.nimp += 1; Desc::Func(t) } 1 => { let (t, l) = (self.rf(r)?, r.lim([u32::MAX as u64, u64::MAX])?); self.tabs.push((t, l, None)); self.ntab += 1; Desc::Tab(t, l) }
                2 => { let l = r.lim(PAGES)?; self.mems.push(l); self.nmem += 1; Desc::Mem(l) } 3 => { let (t, m) = self.glob(r)?; self.globs.push((t, m)); Desc::Glob(t, m) }
                4 => { let t = self.tag(r)?; self.tags.push(t); self.ntag += 1; Desc::Tag(t) } k => return bad(format!("unknown import kind {k}")) }; self.imports.push((a, b, d)); },
            3 => for _ in 0..r.many()? { let t = self.shape(r, FUNC)?; self.fsig.push(t); },
            4 => for _ in 0..r.many()? { let own = r.peek() == 0x40; if own { r.p += 1; if r.u8()? != 0 { return bad("invalid table"); } } let (t, l) = (self.rf(r)?, r.lim([u32::MAX as u64, u64::MAX])?); let i = if own { Some(self.expr(r, t)?) } else if t.blank() { None } else { return bad("a table of non-nullable references needs an initial value") }; self.tabs.push((t, l, i)); },
            5 => for _ in 0..r.many()? { if self.mems.len() > 60_000 { return bad("too many memories"); } let l = r.lim(PAGES)?; self.mems.push(l); },
            13 => for _ in 0..r.many()? { let t = self.tag(r)?; self.tags.push(t); },
            6 => for _ in 0..r.many()? { let g = self.glob(r)?; let e = self.expr(r, g.0)?; self.globs.push(g); self.ginit.push(e); },
            7 => { let mut seen = HashSet::new(); for _ in 0..r.many()? { let n = r.name()?; let (k, i) = (r.u8()?, r.u32()?); let top = match k { 0 => self.fsig.len(), 1 => self.tabs.len(), 2 => self.mems.len(), 3 => self.globs.len(), 4 => self.tags.len(), _ => return bad("unknown export kind") }; if i as usize >= top { return bad("export index out of bounds"); } if !seen.insert(n.clone()) { return bad(format!("Duplicate export name '{n}'")); } if k == 0 { self.named.insert(i); } self.exports.push((n, k, i)); } }
            8 => { let f = r.u32()?; if f as usize >= self.fsig.len() { return bad("start function index out of bounds"); } let s = self.sig(f); if !s.p.is_empty() || !s.r.is_empty() { return bad("invalid start function: non-zero parameter or return count"); } self.start = Some(f); }
            9 => for _ in 0..r.many()? {
                let f = r.u32()?; if f > 7 { return bad("illegal flag value for element segment"); } let at = if f & 1 == 0 { let t = if f & 2 != 0 { r.u32()? } else { 0 }; let Some(x) = self.tabs.get(t as usize) else { return bad("table index out of bounds") }; let want = if x.1.big { T::I64 } else { T::I32 }; Some((t, self.expr(r, want)?)) } else { None };
                let t = if f == 4 { T::FUNC } else if f & 3 == 0 { T::Ref(false, H::Func) } else if f & 4 != 0 { self.rf(r)? } else { if r.u8()? != 0 { return bad("illegal element kind"); } T::Ref(false, H::Func) }; if at.as_ref().is_some_and(|a| !t.fits(self.tabs[a.0 as usize].0)) { return bad("element segment type does not match the table"); }
                let n = r.many()?; let items = if f & 4 != 0 { Items::Exprs((0..n).map(|_| self.expr(r, t)).collect::<E<_>>()?) } else { let l: Vec<u32> = (0..n).map(|_| r.u32()).collect::<E<_>>()?; if l.iter().any(|&f| f as usize >= self.fsig.len()) { return bad("function index out of bounds"); } self.named.extend(&l); Items::Funcs(l) };
                self.elems.push(Elem { t, at, items, declared: f & 3 == 3 }); },
            12 => self.ndata = Some(r.u32()?),
            10 => { let n = r.many()?; if n != self.fsig.len() - self.nimp as usize { return bad(format!("function body count {n} mismatch ({} expected)", self.fsig.len() - self.nimp as usize)); } for _ in 0..n { let n = r.u32()? as usize; if n > 7_654_321 { return bad("size of function body exceeds the limit"); } let a = r.p as u32; r.take(n)?; self.code.push((a, r.p as u32)); } }
            _ => for _ in 0..r.many()? { let f = r.u32()?; if f > 2 { return bad("invalid flag value for data segment"); } let at = if f == 1 { None } else { let k = if f == 2 { r.u32()? } else { 0 }; let Some(m) = self.mems.get(k as usize) else { return bad("data segment without a memory") }; let want = if m.big { T::I64 } else { T::I32 }; Some((k, self.expr(r, want)?)) }; let n = r.u32()? as usize; let a = r.p as u32; r.take(n)?; self.datas.push(Data { at, r: (a, r.p as u32) }); },
        } Ok(())
    }
}
