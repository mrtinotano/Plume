//! Los tipos de WebAssembly y sus parentescos. Los que escribe cada programa (funciones, registros y listas) se apuntan en una
//! tabla común, así que dos programas que escriban lo mismo tienen el mismo número y se entienden entre ellos.
use super::{E, bad};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::ControlFlow::{Break, Continue};
use std::rc::Rc;

/// A qué apunta una referencia.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)] pub enum H { Func, NoFunc, Ext, NoExt, Exn, NoExn, Any, Eq, I31, Struct, Array, None, /** escrito en un programa: función, registro o lista, y su número en la tabla común */ F(u32), S(u32), A(u32), /** en código al que no se llega: vale por cualquiera */ Bot }
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)] pub enum T { I32, I64, F32, F64, V128, /** ¿puede ser nula?, y a qué apunta */ Ref(bool, H), /** en código al que no se llega: vale por cualquiera */ Any }
/// Las formas de un tipo escrito, con el código de la norma.
pub const FUNC: u8 = 0x60; pub const STRUCT: u8 = 0x5F; pub const ARRAY: u8 = 0x5E;
/// Marca de que un número cuenta desde el principio de su grupo: aún no está en la tabla.
pub const REC: u32 = 1 << 31;
const CODES: [(H, u8, &str); 12] = [(H::NoExn, 0x74, "nullexnref"), (H::NoFunc, 0x73, "nullfuncref"), (H::NoExt, 0x72, "nullexternref"), (H::None, 0x71, "nullref"), (H::Func, 0x70, "funcref"), (H::Ext, 0x6F, "externref"), (H::Any, 0x6E, "anyref"), (H::Eq, 0x6D, "eqref"), (H::I31, 0x6C, "i31ref"), (H::Struct, 0x6B, "structref"), (H::Array, 0x6A, "arrayref"), (H::Exn, 0x69, "exnref")];
impl H {
    pub fn of(b: u8) -> Option<H> { CODES.iter().find(|c| c.1 == b).map(|c| c.0) }
    /// El de un tipo escrito, según su forma.
    fn to(kind: u8, id: u32) -> H { match kind { FUNC => H::F(id), STRUCT => H::S(id), _ => H::A(id) } }
    fn id(self) -> Option<u32> { match self { H::F(i) | H::S(i) | H::A(i) => Some(i), _ => None } }
    pub fn is_func(self) -> bool { matches!(self, H::Func | H::NoFunc | H::F(_)) }
    pub fn is_exn(self) -> bool { matches!(self, H::Exn | H::NoExn) }
    /// En dos números, para una instrucción.
    pub fn pack(self) -> (u8, u32) { match self { H::F(i) => (FUNC, i), H::S(i) => (STRUCT, i), H::A(i) => (ARRAY, i), h => (CODES.iter().find(|c| c.0 == h).map_or(0, |c| c.1), 0) } }
    pub fn unpack(c: u8, id: u32) -> H { if matches!(c, FUNC | STRUCT | ARRAY) { H::to(c, id) } else { H::of(c).unwrap_or(H::Bot) } }
    /// ¿Todo lo de este tipo es también del otro?
    pub fn under(self, b: H) -> bool {
        use H::*; self == b || self == Bot || match (self, b) {
            (NoFunc, Func | F(_)) | (F(_), Func) | (NoExt, Ext) | (NoExn, Exn) | (None, Any | Eq | I31 | Struct | Array | S(_) | A(_)) | (Eq | I31 | Struct | Array | S(_) | A(_), Any) | (I31 | Struct | Array | S(_) | A(_), Eq) | (S(_), Struct) | (A(_), Array) => true,
            (F(a), F(b)) | (S(a), S(b)) | (A(a), A(b)) => def(a).is(b), _ => false }
    }
}
impl T {
    pub const FUNC: T = T::Ref(true, H::Func); pub const EXT: T = T::Ref(true, H::Ext); pub const EXN: T = T::Ref(true, H::Exn);
    /// Registros que ocupa.
    pub fn wide(self) -> u16 { if self == T::V128 { 2 } else { 1 } }
    pub fn is_ref(self) -> bool { matches!(self, T::Ref(..)) }
    /// ¿Tiene un valor con el que empezar?
    pub fn blank(self) -> bool { !matches!(self, T::Ref(false, _)) }
    pub fn of(b: u8) -> Option<T> { Some(match b { 0x7F => T::I32, 0x7E => T::I64, 0x7D => T::F32, 0x7C => T::F64, 0x7B => T::V128, b => T::Ref(true, H::of(b)?) }) }
    pub fn name(self) -> String { match self { T::I32 => "i32".into(), T::I64 => "i64".into(), T::F32 => "f32".into(), T::F64 => "f64".into(), T::V128 => "v128".into(), T::Any => "any".into(), T::Ref(n, h) => match (CODES.iter().find(|c| c.0 == h), n) { (Some(c), true) => c.2.into(), (Some(c), false) => format!("(ref {})", c.2.trim_end_matches("ref")), (None, n) => format!("(ref {}{})", if n { "null " } else { "" }, h.id().map_or("bot".into(), |i| i.to_string())) } } }
    /// ¿Vale donde se pide el otro?
    pub fn fits(self, b: T) -> bool { self == b || self == T::Any || matches!((self, b), (T::Ref(n, x), T::Ref(m, y)) if (m || !n) && x.under(y)) }
}
pub fn width(l: &[T]) -> usize { l.iter().map(|t| t.wide() as usize).sum() }
/// El de ese nombre, de los que se pueden nombrar desde JavaScript.
pub fn named(s: &str) -> Option<T> { [T::I32, T::I64, T::F32, T::F64, T::V128].into_iter().find(|t| t.name() == s).or_else(|| CODES.iter().find(|c| c.2 == s).map(|c| T::Ref(true, c.0))) }
/// ¿Valen todos, uno por uno?
pub fn fit(a: &[T], b: &[T]) -> bool { a.len() == b.len() && a.iter().zip(b).all(|(a, b)| a.fits(*b)) }

/// Un campo de un registro, o el de cada elemento de una lista.
#[derive(Clone, Debug)] pub struct Fd { pub t: T, /** bytes, si son uno o dos */ pub pack: u8, pub m: bool, /** su sitio en el registro */ pub at: u16 }
/// Un tipo escrito: lo que recibe y deja una función, o los campos de un registro o una lista.
#[derive(Debug)] pub struct Def { pub id: u32, /** de quién desciende, del más cercano al más lejano */ sup: Box<[u32]>, open: bool, pub kind: u8, pub p: Box<[T]>, pub r: Box<[T]>, pub f: Box<[Fd]>, /** huecos que ocupa un registro */ pub slots: u16 }
impl Def {
    pub fn h(&self) -> H { H::to(self.kind, self.id) }
    pub fn is(&self, id: u32) -> bool { self.id == id || self.sup.contains(&id) }
    /// ¿Puede descender de ese otro?
    fn suits(&self, s: &Def) -> bool {
        let fd = |(a, b): (&Fd, &Fd)| a.m == b.m && a.pack == b.pack && if a.m { a.t == b.t } else { a.t.fits(b.t) };
        s.open && s.kind == self.kind && if self.kind == FUNC { fit(&s.p, &self.p) && fit(&self.r, &s.r) } else { self.f.len() >= s.f.len() && self.f.iter().zip(&s.f).all(fd) }
    }
    /// Bytes de cada elemento de una lista.
    pub fn size(&self) -> usize { let f = &self.f[0]; match (f.pack, f.t) { (0, T::I32 | T::F32) => 4, (0, T::V128) => 16, (0, _) => 8, (n, _) => n as usize } }
}
/// Uno recién leído. Los de su mismo grupo van con `REC` y su puesto dentro de él.
#[derive(Clone, PartialEq, Eq, Hash)] pub struct Raw { pub open: bool, pub sup: Option<u32>, pub kind: u8, pub p: Vec<T>, pub r: Vec<T>, pub f: Vec<(T, u8, bool)> }
#[derive(Default)] struct Reg { defs: Vec<Rc<Def>>, ix: HashMap<Vec<Raw>, u32> }
thread_local! { static REG: RefCell<Reg> = Default::default(); }
// límite: los tipos no se borran nunca de la tabla; son pocos y se comparten, y con medio millón ya no se admiten más
const MOST: usize = 500_000;

pub fn def(id: u32) -> Rc<Def> { REG.with_borrow(|g| g.defs[id as usize].clone()) }
/// Apunta un grupo de tipos que se nombran entre ellos, o encuentra el que ya había igual.
pub fn group(l: Vec<Raw>) -> E<Vec<Rc<Def>>> {
    let n = l.len() as u32; let at = REG.with_borrow(|g| match g.ix.get(&l) { Some(&b) => Break(b), None => Continue(g.defs.len() as u32) }); let base = match at { Break(b) | Continue(b) => b };
    if at.is_continue() {
        if (base + n) as usize > MOST { return bad("too many types"); } let own = |x: u32| if x & REC != 0 { base + (x & !REC) } else { x };
        let t = |t: T| match t { T::Ref(n, H::F(x)) if x & REC != 0 => T::Ref(n, H::to(l[(x & !REC) as usize].kind, own(x))), t => t };
        for (k, r) in l.iter().enumerate() {
            let sup: Box<[u32]> = r.sup.map(own).into_iter().flat_map(|u| std::iter::once(u).chain(def(u).sup.iter().copied().collect::<Vec<_>>())).collect(); if sup.len() > 63 { return bad("subtyping depth is greater than allowed"); }
            let mut at = 0; let f = r.f.iter().map(|f| { let d = Fd { t: t(f.0), pack: f.1, m: f.2, at }; at += f.0.wide(); d }).collect(); let d = Def { id: base + k as u32, sup, open: r.open, kind: r.kind, p: r.p.iter().map(|x| t(*x)).collect(), r: r.r.iter().map(|x| t(*x)).collect(), f, slots: at };
            REG.with_borrow_mut(|g| g.defs.push(Rc::new(d)));
        }
        REG.with_borrow_mut(|g| g.ix.insert(l, base));
    }
    let l: Vec<Rc<Def>> = (base..base + n).map(def).collect(); if let Some(d) = l.iter().find(|d| d.sup.first().is_some_and(|&u| !d.suits(&def(u)))) { return bad(format!("type {} does not match its supertype", d.id - base)); } Ok(l)
}
/// El tipo de una función suelta.
pub fn func(p: Vec<T>, r: Vec<T>) -> E<Rc<Def>> { Ok(group(vec![Raw { open: false, sup: None, kind: FUNC, p, r, f: vec![] }])?.remove(0)) }
