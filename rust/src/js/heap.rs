//! Memoria del motor de JavaScript. Todo vive en tablas y se señala por su número: sin punteros, un fallo del
//! recolector da como mucho un resultado equivocado dentro de la propia página, nunca corrupción de memoria.
use super::comp::Code;
use super::parse::Script;
use crate::util::{Id, Map};
use std::rc::Rc;

/// Cadena, objeto, variable compartida entre funciones y clave de propiedad.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)] pub struct S(pub u32);
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)] pub struct O(pub u32);
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)] pub struct C(pub u32);
/// Un nombre, un símbolo o, con el bit alto, un índice.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, PartialOrd, Ord)] pub struct K(pub u32);
pub const IDX: u32 = 1 << 31;
pub const NIL: u32 = u32::MAX;
pub const NOK: K = K(NIL);
impl K { pub fn idx(self) -> Option<u32> { (self.0 & IDX != 0 && self.0 != NIL).then_some(self.0 & !IDX) } pub fn of(i: usize) -> K { K(i as u32 | IDX) } }
/// Mayor índice que cabe en una clave.
pub const MAX_IX: u32 = IDX - 2;

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum V { #[default] Undef, Null, Bool(bool), Num(f64), Str(S), /** BigInt: ver `big.rs` */ Big(S), Sym(K), Obj(O), /** solo interno: variable compartida */ Cell(C), /** hueco de array o variable sin inicializar */ Empty }
impl V {
    pub fn nullish(self) -> bool { matches!(self, V::Undef | V::Null) }
    pub fn obj(self) -> Option<O> { if let V::Obj(o) = self { Some(o) } else { None } }
    pub fn or_undef(self) -> V { if self == V::Empty { V::Undef } else { self } }
}
impl From<f64> for V { fn from(v: f64) -> V { V::Num(v) } }
impl From<usize> for V { fn from(v: usize) -> V { V::Num(v as f64) } }
impl From<i32> for V { fn from(v: i32) -> V { V::Num(v as f64) } }
impl From<bool> for V { fn from(v: bool) -> V { V::Bool(v) } }
impl From<O> for V { fn from(v: O) -> V { V::Obj(v) } }
impl From<S> for V { fn from(v: S) -> V { V::Str(v) } }
pub type R<T = V> = Result<T, V>;

/// Un valor en 8 bytes: los números tal cual y lo demás escondido en los «no es un número» que nadie usa.
#[derive(Clone, Copy, PartialEq)] pub struct P(u64);
const TAG: u64 = 0xFFF9 << 48;
impl P {
    /// Los 8 bytes tal cual, para guardarlos fuera.
    pub fn bits(self) -> u64 { self.0 } pub fn raw(v: u64) -> P { P(v) }
    #[inline(always)] pub fn new(v: V) -> P { let t = |t: u64, x: u32| TAG + (t << 48) + x as u64; P(match v { V::Num(n) => if n.is_nan() { 0x7FF8 << 48 } else { n.to_bits() }, V::Undef => t(0, 0), V::Null => t(0, 1), V::Bool(b) => t(0, 2 + b as u32), V::Empty => t(0, 4), V::Str(s) => t(1, s.0), V::Sym(k) => t(2, k.0), V::Obj(o) => t(3, o.0), V::Cell(c) => t(4, c.0), V::Big(s) => t(5, s.0) }) }
    #[inline(always)] pub fn v(self) -> V { if self.0 < TAG { return V::Num(f64::from_bits(self.0)); } let x = self.0 as u32; match self.0 >> 48 { 0xFFF9 => match x { 0 => V::Undef, 1 => V::Null, 2 => V::Bool(false), 3 => V::Bool(true), _ => V::Empty }, 0xFFFA => V::Str(S(x)), 0xFFFB => V::Sym(K(x)), 0xFFFC => V::Obj(O(x)), 0xFFFD => V::Cell(C(x)), _ => V::Big(S(x)) } }
}
/// Lista de valores compactos: la pila, las propiedades de los objetos y los arrays.
#[derive(Clone, Default)] pub struct Vals(Vec<P>);
impl Vals {
    pub fn with_capacity(n: usize) -> Vals { Vals(Vec::with_capacity(n)) }
    #[inline(always)] pub fn len(&self) -> usize { self.0.len() }
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
    pub fn capacity(&self) -> usize { self.0.capacity() }
    #[inline(always)] pub fn at(&self, i: usize) -> V { self.0[i].v() }
    #[inline(always)] pub fn get(&self, i: usize) -> Option<V> { self.0.get(i).map(|p| p.v()) }
    pub fn cap(&self) -> usize { self.0.capacity() }
    #[inline(always)] pub fn set(&mut self, i: usize, v: V) { self.0[i] = P::new(v); }
    /// Copia de un sitio a otro sin mirar qué es.
    #[inline(always)] pub fn mv(&mut self, from: usize, to: usize) { self.0[to] = self.0[from]; }
    #[inline(always)] pub fn dup(&mut self, i: usize) { let p = self.0[i]; self.0.push(p); }
    #[inline(always)] pub fn push(&mut self, v: V) { self.0.push(P::new(v)); }
    #[inline(always)] pub fn pop(&mut self) -> Option<V> { self.0.pop().map(|p| p.v()) }
    /// Los dos de arriba si son números.
    #[inline(always)] pub fn two(&self) -> Option<(f64, f64)> { let [.., a, b] = self.0[..] else { return None }; (a.0 < TAG && b.0 < TAG).then(|| (f64::from_bits(a.0), f64::from_bits(b.0))) }
    /// Cambia los dos de arriba por uno.
    #[inline(always)] pub fn join(&mut self, v: V) { self.0.pop(); if let Some(p) = self.0.last_mut() { *p = P::new(v); } }
    #[inline(always)] pub fn drop2(&mut self) { let n = self.0.len() - 2; self.0.truncate(n); }
    pub fn iter(&self) -> impl DoubleEndedIterator<Item = V> + ExactSizeIterator + '_ { self.0.iter().map(|p| p.v()) }
    pub fn to_vec(&self) -> Vec<V> { self.iter().collect() }
    /// Copia desde `i` hasta el final.
    pub fn tail(&self, i: usize) -> Vec<V> { self.0.get(i..).unwrap_or(&[]).iter().map(|p| p.v()).collect() }
    pub fn part(&self, a: usize, b: usize) -> Vals { Vals(self.0.get(a..b).unwrap_or(&[]).to_vec()) }
    pub fn truncate(&mut self, n: usize) { self.0.truncate(n); }
    pub fn clear(&mut self) { self.0.clear(); }
    pub fn trim(&mut self) { self.0.shrink_to_fit(); }
    pub fn swap(&mut self, a: usize, b: usize) { self.0.swap(a, b); }
    pub fn rotate(&mut self, from: usize) { self.0[from..].rotate_right(1); }
    pub fn insert(&mut self, i: usize, v: V) { self.0.insert(i, P::new(v)); }
    pub fn remove(&mut self, i: usize) -> V { self.0.remove(i).v() }
    pub fn resize(&mut self, n: usize, v: V) { self.0.resize(n, P::new(v)); }
    pub fn fill(&mut self, a: usize, b: usize, v: V) { self.0[a..b].fill(P::new(v)); }
    pub fn reverse(&mut self) { self.0.reverse(); }
    pub fn holes(&self) -> bool { self.0.contains(&P::new(V::Empty)) }
    pub fn extend(&mut self, l: impl IntoIterator<Item = V>) { self.0.extend(l.into_iter().map(P::new)); }
    pub fn append(&mut self, l: &Vals) { self.0.extend_from_slice(&l.0); }
    pub fn split_off(&mut self, i: usize) -> Vals { Vals(self.0.split_off(i)) }
    pub fn splice(&mut self, a: usize, b: usize, l: &[V]) -> Vals { Vals(self.0.splice(a..b, l.iter().map(|&v| P::new(v))).collect()) }
    pub fn retain(&mut self, mut f: impl FnMut(V) -> bool) { self.0.retain(|p| f(p.v())); }
}
impl From<Vec<V>> for Vals { fn from(v: Vec<V>) -> Vals { Vals(v.into_iter().map(P::new).collect()) } }

// ---------- cadenas ----------
/// Un byte por letra si caben en Latin-1; si no, UTF-16. Las sumas largas se guardan como árbol y se juntan al leerlas.
pub enum Str { L(Box<[u8]>), W(Box<[u16]>), Cat(S, S, u32), Free }
pub struct StrC { pub s: Str, atom: K, mark: bool }
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sr<'a> { L(&'a [u8]), W(&'a [u16]) }
impl<'a> Sr<'a> {
    pub fn len(self) -> usize { match self { Sr::L(s) => s.len(), Sr::W(s) => s.len() } }
    pub fn at(self, i: usize) -> u16 { match self { Sr::L(s) => s[i] as u16, Sr::W(s) => s[i] } }
    pub fn get(self, i: usize) -> Option<u16> { (i < self.len()).then(|| self.at(i)) }
    pub fn iter(self) -> impl DoubleEndedIterator<Item = u16> + 'a { (0..self.len()).map(move |i| self.at(i)) }
    pub fn sub(self, a: usize, b: usize) -> Sr<'a> { match self { Sr::L(s) => Sr::L(&s[a..b]), Sr::W(s) => Sr::W(&s[a..b]) } }
    pub fn text(self) -> String { match self { Sr::L(s) if s.is_ascii() => String::from_utf8_lossy(s).into_owned(), Sr::L(s) => s.iter().map(|&c| c as char).collect(), Sr::W(s) => String::from_utf16_lossy(s) } }
    pub fn same(self, o: Sr) -> bool { match (self, o) { (Sr::L(a), Sr::L(b)) => a == b, (Sr::W(a), Sr::W(b)) => a == b, _ => self.len() == o.len() && self.iter().eq(o.iter()) } }
    pub fn less(self, o: Sr) -> bool { match (self, o) { (Sr::L(a), Sr::L(b)) => a < b, _ => self.iter().lt(o.iter()) } }
    pub fn find(self, n: Sr, from: usize) -> Option<usize> {
        let (l, m) = (self.len(), n.len()); if m == 0 { return (from <= l).then_some(from); } if m > l { return None; } let f = n.at(0);
        (from..=l - m).find(|&i| self.at(i) == f && self.sub(i, i + m).same(n))
    }
    pub fn rfind(self, n: Sr, from: usize) -> Option<usize> { let (l, m) = (self.len(), n.len()); if m > l { return None; } (0..=from.min(l - m)).rev().find(|&i| self.sub(i, i + m).same(n)) }
    /// Punto de código en `i` y cuántas unidades ocupa.
    pub fn cp(self, i: usize) -> (u32, usize) { let c = self.at(i) as u32; if c & 0xFC00 == 0xD800 { if let Some(d) = self.get(i + 1).filter(|d| d & 0xFC00 == 0xDC00) { return (0x10000 + ((c & 0x3FF) << 10 | d as u32 & 0x3FF), 2); } } (c, 1) }
    fn hash(self) -> u64 { let mut h = 0xCBF2_9CE4_8422_2325u64; let mut f = |c: u16| h = (h ^ c as u64).wrapping_mul(0x100_0000_01B3); match self { Sr::L(s) => for &c in s { f(c as u16) }, Sr::W(s) => for &c in s { f(c) } } h }
}

// ---------- objetos ----------
pub const W: u8 = 1; pub const E: u8 = 2; pub const CF: u8 = 4; pub const ACC: u8 = 8;
pub const WEC: u8 = W | E | CF; pub const WC: u8 = W | CF;
/// Marcas de un objeto: no ampliable, elementos congelados, elementos sellados, función con `name`/`length`/`prototype` sin crear.
pub const NOEXT: u8 = 1; pub const FROZEN: u8 = 2; pub const SEALED: u8 = 4; pub const LAZY: u8 = 8; /** lista de nodos: por dentro es un array, pero no lo parece */ pub const LIST: u8 = 16; /** función del sistema que se puede llamar con `new` */ pub const NEWS: u8 = 32; /** bloque grande de datos: se cuenta aparte */ pub const BIG: u8 = 64; /** un array cuyos huecos hay que escribir mirando sus prototipos; en un objeto corriente, el que da `JSON.rawJSON` */ pub const ODD: u8 = 128; const BULK: usize = 1 << 20;
/// Función del sistema: recibe `this` y los argumentos.
pub type Nf = fn(&mut super::Vm, V, super::A) -> R;
pub struct Obj { pub shape: u32, pub fl: u8, mark: bool, /** `length` de una función del sistema */ pub len: u8, pub slots: Vals, pub k: Kind }
pub enum Kind {
    Plain, Free, Array(Vals), /** un array raro: cuánto mide y si se puede cambiar; sus elementos son propiedades corrientes (ver `Vm::slow`) */ Slow(u32, bool), /** `arguments`; en las funciones de antes, cada elemento enlazado con su parámetro */ Args(Box<[Option<C>]>), /** con dónde se hizo, para `stack` */ Error(V), Date(f64), Prim(V),
    Func(Box<Fun>), Native { f: Nf, name: K, magic: K }, Bound(Box<(V, V, Vec<V>)>), /** función del sistema con datos propios */ Data(Box<(Nf, Box<[V]>)>),
    /** captador y definidor de una propiedad */ Acc(P, P),
    Re(Box<super::regexp::Re>), Map(Box<Table>), Set(Box<Table>), /** WeakMap (0), WeakSet (1) o FinalizationRegistry (2), con la clave invisible con que guardan */ Weak(K, u8), WRef(V), Promise(Box<super::promise::Prom>), Co(Box<super::run::Co>), Iter(Box<Iter>), Proxy(P, P),
    Buf(Box<super::bytes::Block>), Typed { buf: O, ty: u8, off: u32, len: u32 }, Node(Id), Host(Box<super::dom::Host>), /** el contexto de un lienzo, un trayecto o un tinte */ Draw(Box<super::draw::Draw>), /** un mezclador de sonido, una pieza suya o un sonido */ Snd(Box<super::tune::Snd>), /** DisposableStack o, con `true`, AsyncDisposableStack: lo que tiene que cerrar, hasta que lo hace */ Pile(P, bool), /** se expone como lista de solo lectura, calculada al leerla */ Live(Box<super::dom::Live>), Wasm(Box<super::wasm::W>),
}
pub fn accessor(g: V, s: V) -> Kind { Kind::Acc(P::new(g), P::new(s)) }
pub fn proxied(t: V, h: V) -> Kind { Kind::Proxy(P::new(t), P::new(h)) }
const _: () = assert!(size_of::<Obj>() <= 56 && size_of::<Fun>() <= 56);   // hay cientos de miles: cada byte cuenta
/// Función escrita en JavaScript.
pub struct Fun { pub s: Rc<Script>, pub id: u32, pub code: Option<Rc<Code>>, pub ups: Box<[C]>, pub home: Option<O>, /** en las clases: campos de cada objeto y de la propia clase */ pub cls: Option<Box<(Vec<Field>, Vec<Field>)>> }
#[derive(Clone, Copy)] pub struct Field { pub key: V, pub val: V, /** 0 inicializador, 1 método privado, 2 get, 3 set, 4 bloque */ pub kind: u8 }
pub enum Iter { /** objeto iterador, su `next`, terminado */ Gen(V, V, bool), /** array, posición, qué devuelve (0 clave, 1 valor, 2 ambos) */ Arr(O, usize, u8), Keys(O, Vec<K>, usize), Tab(O, usize, u8), Str(S, usize), /** expresión, texto, si es `g` (1) y `u` (2), terminado */ Re(O, S, u8, bool), /** asíncrono hecho con uno que no lo es: el objeto y su `next` */ Async(V, V), /** los de `map`, `filter`… `st`: 0 sin empezar, 1 parado, 2 en marcha, 3 terminado */ Help { m: u8, st: u8, it: V, f: V, inner: V, n: f64 } }
/// Map y Set: en orden de inserción; lo borrado deja hueco para no romper los recorridos en curso.
#[derive(Default)]
pub struct Table { v: Vec<(P, P)>, ix: Map<u64, Vec<u32>>, pub n: usize }

/// Qué propiedades tiene un objeto y en qué orden. La comparten los que se crean igual, salvo las `unique`.
#[derive(Default)]
pub struct Shape { pub proto: u32, pub keys: Vec<(K, u8)>, ix: Map<u32, u32>, trans: Vec<(K, u8, u32)>, pub unique: bool, watched: bool, mark: bool, free: bool, dead: u32 }
impl Shape {
    pub fn find(&self, k: K) -> Option<usize> { if self.ix.is_empty() { self.keys.iter().position(|e| e.0 == k) } else { self.ix.get(&k.0).map(|&i| i as usize) } }
}
struct Atom { s: S, sym: u8, next: u32 }
pub struct CellC { v: P, mark: bool }

pub struct Heap {
    pub objs: Vec<Obj>, pub strs: Vec<StrC>, pub cells: Vec<CellC>, pub shapes: Vec<Shape>, atoms: Vec<Atom>, amap: Map<u64, u32>, roots: Map<u32, u32>, free_o: Vec<u32>, free_s: Vec<u32>, free_c: Vec<u32>, free_h: Vec<u32>,
    chars: Vec<S>, pub empty: S,
    /// Bytes en uso (aproximados), cuándo toca recoger y máximo por página.
    pub bytes: usize, /** los de los bloques grandes de datos, que tienen su propio tope: `most` */ pub big: usize, /** cuántas veces lo habitual puede crecer antes de volver a recoger */ pub slack: usize, pub gc_at: usize, pub max: usize,
    /// Lo creado por funciones del sistema en curso: no se recoge hasta que terminan.
    pub temps: Vec<V>, pub native: bool,
    /// Cambia cuando una propiedad ya memorizada puede haber dejado de valer.
    pub epoch: u32, /** alguien ha puesto un elemento numerado en los prototipos de todo: escribir en un array deja de ser directo */ pub spiky: bool, grey: Vec<V>, pub gcs: u32, /** pruebas: cuántas veces más se recoge en el primer sitio posible */ #[cfg(test)] pub stress: u32,
}

/// Nombres que usa el propio motor: `k::length` es una constante. Los primeros son palabras reservadas.
macro_rules! atoms { ($($id:ident $s:literal)*) => {
    #[allow(non_camel_case_types, clippy::upper_case_acronyms)] #[repr(u32)] enum Ix { $($id),* }
    #[allow(non_upper_case_globals, dead_code)] pub mod k { use super::{K, Ix}; $(pub const $id: K = K(Ix::$id as u32);)* }
    const NAMES: &[&str] = &[$($s),*];
} }
atoms! {
    break_ "break" case "case" catch "catch" class "class" const_ "const" continue_ "continue" debugger "debugger" default "default" delete "delete" do_ "do" else_ "else" enum_ "enum" export "export" extends "extends" false_ "false" finally "finally" for_ "for" function "function" if_ "if" import "import" in_ "in"
    instanceof "instanceof" new "new" null "null" return_ "return" super_ "super" switch "switch" this "this" throw "throw" true_ "true" try_ "try" typeof_ "typeof" var "var" void "void" while_ "while" with "with"
    /* hasta aquí, reservadas */ yield_ "yield" let_ "let" static_ "static" async_ "async" await_ "await" of "of" get "get" set "set" from "from" as_ "as" target "target" meta "meta" using "using" use_strict "use strict"
    empty "" new_target "new.target" home "%home" callee_ "%callee" def_ "*default*" arguments "arguments" constructor "constructor" prototype "prototype" proto "__proto__" length "length" name "name" message "message" stack "stack" cause "cause" errors "errors" value "value" done "done" next "next" raw "raw" undefined "undefined" NaN "NaN" Infinity "Infinity" eval "eval"
    toString "toString" valueOf "valueOf" toJSON "toJSON" writable "writable" enumerable "enumerable" configurable "configurable" index "index" input "input" groups "groups" indices "indices" lastIndex "lastIndex" implements "implements" interface "interface" package "package" private "private" protected "protected" public "public" source "source" flags "flags" then "then" resolve "resolve" reject "reject" promise "promise" status "status" reason "reason" join "join" exec "exec" add "add" has "has" size "size" callee "callee"
    apply "apply" call "call" construct "construct" defineProperty "defineProperty" deleteProperty "deleteProperty" getOwnPropertyDescriptor "getOwnPropertyDescriptor" getPrototypeOf "getPrototypeOf" isExtensible "isExtensible" ownKeys "ownKeys" preventExtensions "preventExtensions" setPrototypeOf "setPrototypeOf"
    object "object" string "string" number "number" boolean "boolean" symbol "symbol" bigint "bigint" global "global" ignoreCase "ignoreCase" multiline "multiline" dotAll "dotAll" unicode "unicode" sticky "sticky" hasIndices "hasIndices" unicodeSets "unicodeSets"
    s_iterator "Symbol.iterator" s_asyncIterator "Symbol.asyncIterator" s_hasInstance "Symbol.hasInstance" s_toPrimitive "Symbol.toPrimitive" s_toStringTag "Symbol.toStringTag" s_species "Symbol.species" s_unscopables "Symbol.unscopables" s_isConcatSpreadable "Symbol.isConcatSpreadable" s_match "Symbol.match" s_matchAll "Symbol.matchAll" s_replace "Symbol.replace" s_search "Symbol.search" s_split "Symbol.split" s_dispose "Symbol.dispose" s_asyncDispose "Symbol.asyncDispose" s_last_ "%"
    // eventos y página
    type_ "type" bubbles "bubbles" cancelable "cancelable" composed "composed" detail "detail" capture "capture" once "once" passive "passive" signal "signal" handleEvent "handleEvent" document "document" window "window" location "location" history "history" navigator "navigator" screen "screen" localStorage "localStorage" sessionStorage "sessionStorage" href "href"
    id "id" className "className" classList "classList" style "style" dataset "dataset" checked "checked" selected "selected" disabled "disabled" hidden "hidden" method "method" headers "headers" body "body" mode "mode" credentials "credentials" childList "childList" attributes "attributes" characterData "characterData" subtree "subtree" cssText "cssText" width "width" height "height" key "key" code "code"
    left "left" top "top" behavior "behavior" root "root" rootMargin "rootMargin" threshold "threshold" timeout "timeout" clientX "clientX" clientY "clientY" button "button" relatedTarget "relatedTarget" pathname "pathname" search "search" hash "hash" host "host" hostname "hostname" port "port" protocol "protocol" origin "origin" data "data" attributeFilter "attributeFilter" attributeOldValue "attributeOldValue" text "text"
}
pub const LAST_KW: u32 = Ix::with as u32;
const SYM0: u32 = Ix::s_iterator as u32; const SYM1: u32 = Ix::s_last_ as u32;

const OBJ_SZ: usize = size_of::<Obj>(); const STR_SZ: usize = size_of::<StrC>(); const VSZ: usize = size_of::<P>();
impl Heap {
    pub fn new(max: usize) -> Heap {
        let mut h = Heap { objs: vec![], strs: vec![], cells: vec![], shapes: vec![], atoms: Vec::with_capacity(2000), amap: Map::default(), roots: Map::default(), free_o: vec![], free_s: vec![], free_c: vec![], free_h: vec![], chars: vec![], empty: S(0), bytes: 0, big: 0, slack: 1, gc_at: 4 << 20, max, temps: vec![], native: false, epoch: 1, spiky: false, grey: vec![], gcs: 0, #[cfg(test)] stress: 0 };
        for (i, n) in NAMES.iter().enumerate() { let i = i as u32; if (SYM0..SYM1).contains(&i) { let s = h.lat(n.as_bytes()); h.atoms.push(Atom { s, sym: 1, next: NIL }); } else { let a = h.intern(Sr::L(n.as_bytes())); debug_assert_eq!(a.0, i, "{n}"); } }
        h.empty = h.kstr(k::empty); for c in 0..=255u8 { let s = h.lat(&[c]); h.chars.push(s); } h
    }

    // ---------- cadenas ----------
    fn put_str(&mut self, s: Str, len: usize) -> S {
        self.bytes += STR_SZ + len; let c = StrC { s, atom: NOK, mark: false };
        let r = if let Some(i) = self.free_s.pop() { self.strs[i as usize] = c; S(i) } else { grow(&mut self.strs); self.strs.push(c); S(self.strs.len() as u32 - 1) }; if self.native { self.temps.push(V::Str(r)); } r
    }
    pub fn lat(&mut self, s: &[u8]) -> S { if s.len() == 1 && !self.chars.is_empty() && self.chars.len() > s[0] as usize { return self.chars[s[0] as usize]; } if s.is_empty() && self.empty != S(0) { return self.empty; } self.put_str(Str::L(s.into()), s.len()) }
    pub fn units(&mut self, s: &[u16]) -> S { if s.iter().all(|&c| c < 256) { let b: Vec<u8> = s.iter().map(|&c| c as u8).collect(); return self.lat(&b); } self.put_str(Str::W(s.into()), s.len() * 2) }
    pub fn str(&mut self, s: &str) -> S { if s.is_ascii() { return self.lat(s.as_bytes()); } let u: Vec<u16> = s.encode_utf16().collect(); self.units(&u) }
    pub fn bstr(&mut self, s: &[u8]) -> S { if s.is_ascii() { return self.lat(s); } let t = String::from_utf8_lossy(s); self.str(&t) }
    pub fn from_sr(&mut self, s: Sr) -> S { match s { Sr::L(b) => self.lat(b), Sr::W(u) => self.units(u) } }
    pub fn slen(&self, s: S) -> usize { match &self.strs[s.0 as usize].s { Str::L(b) => b.len(), Str::W(b) => b.len(), Str::Cat(.., n) => *n as usize, Str::Free => { debug_assert!(false, "texto ya recogido"); 0 } } }
    /// Junta una suma pendiente. Hay que llamarla antes de `sr`.
    pub fn flat(&mut self, s: S) {
        let Str::Cat(a, b, n) = self.strs[s.0 as usize].s else { return }; let mut wide = false; let mut parts = vec![]; let mut todo = vec![b, a];
        while let Some(x) = todo.pop() { match &self.strs[x.0 as usize].s { Str::Cat(a, b, _) => { todo.push(*b); todo.push(*a); } Str::W(_) => { wide = true; parts.push(x); } _ => parts.push(x) } }
        let r = if wide { let mut o: Vec<u16> = Vec::with_capacity(n as usize); for p in parts { match self.sr(p) { Sr::L(b) => o.extend(b.iter().map(|&c| c as u16)), Sr::W(b) => o.extend_from_slice(b) } } Str::W(o.into()) } else { let mut o = Vec::with_capacity(n as usize); for p in parts { if let Sr::L(b) = self.sr(p) { o.extend_from_slice(b); } } Str::L(o.into()) };
        self.bytes += n as usize * if wide { 2 } else { 1 }; self.strs[s.0 as usize].s = r;
    }
    pub fn sr(&self, s: S) -> Sr<'_> { match &self.strs[s.0 as usize].s { Str::L(b) => Sr::L(b), Str::W(b) => Sr::W(b), _ => { debug_assert!(false, "cadena sin juntar"); Sr::L(b"") } } }
    pub fn fsr(&mut self, s: S) -> Sr<'_> { self.flat(s); self.sr(s) }
    pub fn text(&mut self, s: S) -> String { self.fsr(s).text() }
    pub fn cat(&mut self, a: S, b: S) -> S {
        let (n, m) = (self.slen(a), self.slen(b)); if n == 0 { return b; } if m == 0 { return a; }
        if n + m < 24 { self.flat(a); self.flat(b); let r = if let (Sr::L(x), Sr::L(y)) = (self.sr(a), self.sr(b)) { let mut t = [0u8; 24]; t[..n].copy_from_slice(x); t[n..n + m].copy_from_slice(y); Ok(t) } else { Err(self.sr(a).iter().chain(self.sr(b).iter()).collect::<Vec<u16>>()) }; return match r { Ok(t) => self.lat(&t[..n + m]), Err(u) => self.units(&u) }; }
        self.put_str(Str::Cat(a, b, (n + m) as u32), 0)
    }
    pub fn sub(&mut self, s: S, a: usize, b: usize) -> S {
        if a >= b { return self.empty; } self.flat(s); if a == 0 && b == self.slen(s) { return s; }
        match self.sr(s) { Sr::L(x) => { if b - a == 1 { return self.chars[x[a] as usize]; } let t: Box<[u8]> = x[a..b].into(); self.put_str(Str::L(t), b - a) } Sr::W(x) => { let t = x[a..b].to_vec(); self.units(&t) } }
    }

    // ---------- nombres ----------
    pub fn intern(&mut self, s: Sr) -> K {
        if let Some(i) = index(s) { return K(i | IDX); } let h = s.hash(); let mut a = self.amap.get(&h).copied().unwrap_or(NIL); let first = a;
        while a != NIL { let e = &self.atoms[a as usize]; if self.sr(e.s).same(s) { return K(a); } a = e.next; }
        let n = self.native; self.native = false; let st = self.from_sr(s); self.native = n; let i = self.atoms.len() as u32; self.atoms.push(Atom { s: st, sym: 0, next: first }); self.amap.insert(h, i); self.bytes += 40; self.strs[st.0 as usize].atom = K(i); K(i)
    }
    /// ¿Se ha usado alguna vez este nombre?
    pub fn known(&self, s: &str) -> bool { let s = Sr::L(s.as_bytes()); let mut a = self.amap.get(&s.hash()).copied().unwrap_or(NIL); while a != NIL { let x = &self.atoms[a as usize]; if x.sym == 0 && self.sr(x.s) == s { return true; } a = x.next; } false }
    pub fn atom(&mut self, s: &str) -> K { if s.is_ascii() { return self.intern(Sr::L(s.as_bytes())); } let u: Vec<u16> = s.encode_utf16().collect(); self.intern(if u.iter().all(|&c| c < 256) { return self.intern(Sr::L(&u.iter().map(|&c| c as u8).collect::<Vec<_>>())); } else { Sr::W(&u) }) }
    pub fn skey(&mut self, s: S) -> K {
        let a = self.strs[s.0 as usize].atom; if a != NOK { return a; } self.flat(s);
        // `intern` necesita la cadena prestada y a la vez poder guardar otra: se saca un momento
        let t = std::mem::replace(&mut self.strs[s.0 as usize].s, Str::Free); let r = self.intern(match &t { Str::L(b) => Sr::L(b), Str::W(b) => Sr::W(b), _ => Sr::L(b"") }); let c = &mut self.strs[s.0 as usize]; c.s = t; c.atom = r; r
    }
    /// `kind`: 1 símbolo, 2 nombre privado de clase (invisible).
    pub fn symbol(&mut self, desc: S, kind: u8) -> K { self.atoms.push(Atom { s: desc, sym: kind, next: NIL }); self.bytes += 24; K(self.atoms.len() as u32 - 1) }
    /// El texto de un nombre, si no es un símbolo ni un índice.
    pub fn name_of(&self, k: K) -> Option<Sr<'_>> { let a = self.atoms.get(k.0 as usize)?; if a.sym != 0 { return None; } match &self.strs[a.s.0 as usize].s { Str::L(b) => Some(Sr::L(b)), _ => None } }
    pub fn is_sym(&self, k: K) -> bool { k.0 & IDX == 0 && self.atoms[k.0 as usize].sym != 0 }
    /// ¿Es un símbolo hecho sin decir cómo se llama?
    pub fn nameless(&self, k: K) -> bool { k.0 & IDX == 0 && self.atoms[k.0 as usize].sym == 3 }
    /// El nombre que da una clave a una función.
    pub fn title(&self, k: K) -> String { if !self.is_sym(k) || self.is_priv(k) { self.ktext(k) } else if self.nameless(k) { String::new() } else { format!("[{}]", self.ktext(k)) } }
    pub fn is_priv(&self, k: K) -> bool { k.0 & IDX == 0 && self.atoms[k.0 as usize].sym == 2 }
    pub fn kstr(&mut self, k: K) -> S { match k.idx() { Some(i) => self.lat(i.to_string().as_bytes()), None => self.atoms[k.0 as usize].s } }
    /// Las letras de un nombre, con las mitades sueltas que tenga.
    pub fn kunits(&self, k: K) -> Vec<u16> { match k.idx() { Some(i) => i.to_string().encode_utf16().collect(), None => self.sr(self.atoms[k.0 as usize].s).iter().collect() } }
    pub fn ktext(&self, k: K) -> String { match k.idx() { Some(i) => i.to_string(), None if k == NOK => String::new(), None => self.sr(self.atoms[k.0 as usize].s).text() } }
    /// La clave como valor de JavaScript.
    pub fn kval(&mut self, k: K) -> V { if self.is_sym(k) { V::Sym(k) } else { V::Str(self.kstr(k)) } }

    // ---------- objetos ----------
    pub fn o(&self, o: O) -> &Obj { let x = &self.objs[o.0 as usize]; debug_assert!(!matches!(x.k, Kind::Free), "objeto ya recogido"); x }
    pub fn m(&mut self, o: O) -> &mut Obj { let x = &mut self.objs[o.0 as usize]; debug_assert!(!matches!(x.k, Kind::Free), "objeto ya recogido"); x }
    pub fn k(&self, o: O) -> &Kind { &self.o(o).k }
    /// Forma vacía para los objetos con ese prototipo.
    pub fn root(&mut self, proto: Option<O>) -> u32 {
        let p = proto.map_or(NIL, |p| p.0); if let Some(&s) = self.roots.get(&p) { return s; } if let Some(p) = proto { self.make_unique(p); }
        let s = self.new_shape(Shape { proto: p, ..Default::default() }); self.roots.insert(p, s); s
    }
    fn new_shape(&mut self, s: Shape) -> u32 { self.bytes += size_of::<Shape>() + s.keys.len() * 8; if let Some(i) = self.free_h.pop() { self.shapes[i as usize] = s; i } else { grow(&mut self.shapes); self.shapes.push(s); self.shapes.len() as u32 - 1 } }
    pub fn alloc(&mut self, k: Kind, proto: Option<O>) -> O { let s = self.root(proto); self.alloc_sh(k, s, 0) }
    pub fn alloc_sh(&mut self, k: Kind, shape: u32, cap: usize) -> O {
        self.bytes += OBJ_SZ + cap * VSZ + match &k { Kind::Array(v) => v.capacity() * VSZ, Kind::Buf(b) => { let n = b.capacity(); if n >= BULK { self.big += n; } n.min(8 << 20) } Kind::Plain => 0, _ => 48 }; let fl = if matches!(&k, Kind::Buf(b) if b.capacity() >= BULK) { BIG } else { 0 }; let o = Obj { shape, fl, mark: false, len: 0, slots: Vals::with_capacity(cap), k };
        let r = if let Some(i) = self.free_o.pop() { self.objs[i as usize] = o; O(i) } else { grow(&mut self.objs); self.objs.push(o); O(self.objs.len() as u32 - 1) }; if self.native { self.temps.push(V::Obj(r)); } r
    }
    /// Destino y trampas de un `Proxy`; captador y definidor de una propiedad.
    pub fn proxy(&self, o: O) -> Option<(V, V)> { if let Kind::Proxy(t, h) = self.k(o) { Some((t.v(), h.v())) } else { None } }
    pub fn acc(&self, o: O) -> Option<(V, V)> { if let Kind::Acc(g, s) = self.k(o) { Some((g.v(), s.v())) } else { None } }
    pub fn proto(&self, o: O) -> Option<O> { let p = self.shapes[self.o(o).shape as usize].proto; (p != NIL).then_some(O(p)) }
    pub fn set_proto(&mut self, o: O, p: Option<O>) {
        if self.proto(o) == p { return; } if self.o(o).slots.is_empty() && !self.shapes[self.o(o).shape as usize].unique { self.m(o).shape = self.root(p); return; }
        if let Some(p) = p { self.make_unique(p); } self.make_unique(o); let s = self.o(o).shape as usize; self.shapes[s].proto = p.map_or(NIL, |p| p.0); self.epoch += 1;
    }
    pub fn make_unique(&mut self, o: O) { let s = self.o(o).shape; let x = &self.shapes[s as usize]; if x.unique { return; } let mut n = Shape { proto: x.proto, keys: x.keys.clone(), unique: true, ..Default::default() }; n.reindex(); self.m(o).shape = self.new_shape(n); }
    pub fn own(&self, o: O, k: K) -> Option<(usize, u8)> { let x = self.o(o); let s = &self.shapes[x.shape as usize]; s.find(k).map(|i| (i, s.keys[i].1)) }
    /// Añade una propiedad que no existe todavía.
    pub fn add(&mut self, o: O, k: K, fl: u8, v: V) {
        if o.0 < 3 && k.idx().is_some() { self.spiky = true; } let id = self.o(o).shape; self.bytes += VSZ + 4; let s = &mut self.shapes[id as usize];
        if s.unique { if s.watched { self.epoch += 1; } s.push(k, fl); }
        else if let Some(t) = s.trans.iter().find(|t| t.0 == k && t.1 == fl) { let t = t.2; self.m(o).shape = t; }
        else if s.keys.len() >= 64 || s.trans.len() >= 128 { self.make_unique(o); let i = self.o(o).shape as usize; self.shapes[i].push(k, fl); }
        else { let mut keys = Vec::with_capacity(s.keys.len() + 1); keys.extend_from_slice(&s.keys); keys.push((k, fl)); let proto = s.proto; let n = self.new_shape(Shape { proto, keys, ..Default::default() }); self.shapes[id as usize].trans.push((k, fl, n)); self.m(o).shape = n; }
        self.m(o).slots.push(v);
    }
    /// Deja un objeto sin nada.
    pub fn renew(&mut self, o: O) { self.make_unique(o); let x = &mut self.objs[o.0 as usize]; x.slots = Vals::default(); let s = &mut self.shapes[x.shape as usize]; self.epoch += s.watched as u32; s.keys.clear(); s.dead = 0; s.reindex(); }
    pub fn set_flags(&mut self, o: O, i: usize, fl: u8) { let s = self.o(o).shape as usize; if self.shapes[s].keys[i].1 == fl { return; } self.make_unique(o); let s = self.o(o).shape as usize; self.shapes[s].keys[i].1 = fl; self.epoch += self.shapes[s].watched as u32; }
    pub fn remove(&mut self, o: O, i: usize) {
        self.make_unique(o); let x = &mut self.objs[o.0 as usize]; let s = &mut self.shapes[x.shape as usize]; self.epoch += s.watched as u32; let k = s.keys[i].0; s.ix.remove(&k.0);
        if i + 1 == s.keys.len() { s.keys.pop(); x.slots.pop(); if s.ix.is_empty() { s.reindex(); } return; } s.keys[i] = (NOK, 0); x.slots.set(i, V::Empty); s.dead += 1;
        if s.dead > 32 && s.dead as usize > s.keys.len() / 2 { let mut it = s.keys.iter(); x.slots.retain(|_| it.next().unwrap().0 != NOK); s.keys.retain(|k| k.0 != NOK); s.dead = 0; s.reindex(); } else if s.ix.is_empty() { s.reindex(); }
    }
    /// Crea o cambia una propiedad de datos sin mirar permisos.
    pub fn put(&mut self, o: O, k: K, v: V, fl: u8) { match self.own(o, k) { Some((i, _)) => { self.set_flags(o, i, fl); self.m(o).slots.set(i, v); } None => self.add(o, k, fl, v) } }
    /// Avisa de que hay código que recuerda que esta propiedad no estaba aquí.
    pub fn watch(&mut self, o: O) { let s = self.o(o).shape as usize; self.shapes[s].watched = true; }

    pub fn cell(&mut self, v: V) -> C { self.bytes += 16; let c = CellC { v: P::new(v), mark: false }; if let Some(i) = self.free_c.pop() { self.cells[i as usize] = c; C(i) } else { grow(&mut self.cells); self.cells.push(c); C(self.cells.len() as u32 - 1) } }
    pub fn cv(&self, c: C) -> V { self.cells[c.0 as usize].v.v() }
    pub fn set_cv(&mut self, c: C, v: V) { self.cells[c.0 as usize].v = P::new(v); }

    // ---------- recolector ----------
    pub fn mark(&mut self, v: V) {
        match v {
            V::Obj(o) => { let x = &mut self.objs[o.0 as usize]; if !x.mark { x.mark = true; self.grey.push(v); } }
            V::Str(s) | V::Big(s) => { let x = &mut self.strs[s.0 as usize]; if !x.mark { x.mark = true; if matches!(x.s, Str::Cat(..)) { self.grey.push(v); } } }
            V::Cell(c) => { let x = &mut self.cells[c.0 as usize]; if !x.mark { x.mark = true; match x.v.v() { v @ V::Cell(_) => self.grey.push(v), v => self.mark(v) } } }
            _ => {}
        }
    }
    /// Marca lo que podrían ser estos 8 bytes: un valor de JavaScript o la función de un programa (el objeto, en la mitad alta).
    pub fn mark_maybe(&mut self, v: u64) {
        match P(v).v() { V::Obj(o) if v >= TAG => if self.objs.get(o.0 as usize).is_some_and(|x| !matches!(x.k, Kind::Free)) { self.mark(V::Obj(o)); }, V::Str(s) | V::Big(s) => if self.strs.get(s.0 as usize).is_some_and(|x| !matches!(x.s, Str::Free)) { self.mark(V::Str(s)); }, _ => {} }
        if self.objs.get((v >> 32) as usize).is_some_and(|x| matches!(x.k, Kind::Wasm(_))) { self.mark(V::Obj(O((v >> 32) as u32))); }
    }
    /// Marca todo lo alcanzable desde lo ya marcado.
    pub fn trace(&mut self) {
        while let Some(v) = self.grey.pop() {
            match v {
                V::Str(s) => if let Str::Cat(a, b, _) = self.strs[s.0 as usize].s { self.mark(V::Str(a)); self.mark(V::Str(b)); },
                V::Obj(o) => {
                    let (sh, slots) = { let x = &mut self.objs[o.0 as usize]; (x.shape, std::mem::take(&mut x.slots)) }; for v in slots.iter() { self.mark(v); } self.objs[o.0 as usize].slots = slots;
                    if !self.shapes[sh as usize].mark { self.shapes[sh as usize].mark = true; } let p = self.shapes[sh as usize].proto; if p != NIL { self.mark(V::Obj(O(p))); }
                    let k = std::mem::replace(&mut self.objs[o.0 as usize].k, Kind::Free); self.kids(&k); self.objs[o.0 as usize].k = k;
                }
                v => self.mark(v),
            }
        }
    }
    fn kids(&mut self, k: &Kind) {
        match k {
            Kind::Array(v) => for x in v.iter() { self.mark(x); }, Kind::Prim(v) | Kind::WRef(v) | Kind::Error(v) => self.mark(*v), Kind::Pile(v, _) => self.mark(v.v()), Kind::Acc(a, b) | Kind::Proxy(a, b) => { self.mark(a.v()); self.mark(b.v()); }
            Kind::Func(f) => { for &c in &f.ups { self.mark(V::Cell(c)); } if let Some(h) = f.home { self.mark(V::Obj(h)); } if let Some(c) = &f.cls { for x in c.0.iter().chain(&c.1) { self.mark(x.key); self.mark(x.val); } } }
            Kind::Bound(b) => { self.mark(b.0); self.mark(b.1); for &x in &b.2 { self.mark(x); } } Kind::Data(d) => for &x in d.1.iter() { self.mark(x); },
            Kind::Map(t) | Kind::Set(t) => for (a, b) in t.iter() { self.mark(a); self.mark(b); }, Kind::Promise(p) => p.each(&mut |v| self.mark(v)), Kind::Co(c) => c.each(&mut |v| self.mark(v)), Kind::Host(h) => h.each(&mut |v| self.mark(v)), Kind::Draw(d) => d.each(&mut |v| self.mark(v)), Kind::Live(l) => l.each(&mut |v| self.mark(v)), Kind::Wasm(w) => w.each(&mut |v| self.mark(v)),
            Kind::Iter(i) => match &**i { Iter::Gen(a, b, _) => { self.mark(*a); self.mark(*b); } Iter::Arr(o, ..) | Iter::Keys(o, ..) | Iter::Tab(o, ..) => self.mark(V::Obj(*o)), Iter::Str(s, _) => self.mark(V::Str(*s)), Iter::Re(o, s, ..) => { self.mark(V::Obj(*o)); self.mark(V::Str(*s)); } Iter::Async(a, b) => { self.mark(*a); self.mark(*b); } Iter::Help { it, f, inner, .. } => { self.mark(*it); self.mark(*f); self.mark(*inner); } },
            Kind::Typed { buf, .. } => self.mark(V::Obj(*buf)), Kind::Args(m) => for c in m.iter().flatten() { self.mark(V::Cell(*c)); }, _ => {}
        }
    }
    pub fn marked(&self, o: O) -> bool { self.objs[o.0 as usize].mark }
    pub fn keep_shape(&mut self, s: u32) { if let Some(s) = self.shapes.get_mut(s as usize) { s.mark = true; } }
    /// Con tanto en uso, cuándo volver a recoger: pronto, para que la tabla de objetos no se llene de huecos.
    pub fn plan(&mut self, bytes: usize) { self.bytes = bytes; self.gc_at = (bytes + bytes.clamp(2 << 20, 8 << 20) * self.slack).min(self.max + 1); #[cfg(test)] if self.stress > 0 { self.gc_at = 0; } }
    /// Libera lo no marcado y calcula cuándo volver a recoger.
    pub fn sweep(&mut self) {
        #[cfg(test)] { self.stress = self.stress.saturating_sub(1); }
        for i in 0..self.atoms.len() { let s = self.atoms[i].s; self.mark(V::Str(s)); } for i in 0..self.chars.len() { let s = self.chars[i]; self.mark(V::Str(s)); } self.trace(); let mut bytes = self.atoms.len() * 40; self.big = 0;
        for x in self.objs.iter_mut() {
            if x.mark { x.mark = false; let n = x.k.bytes(); bytes += OBJ_SZ + x.slots.capacity() * VSZ; if x.fl & BIG != 0 { self.big += n; } else { bytes += n; } }
            else if !matches!(x.k, Kind::Free) { x.k = Kind::Free; x.slots = Vals::default(); let s = &mut self.shapes[x.shape as usize]; if s.unique && !s.mark { *s = Shape { free: true, ..Default::default() }; self.free_h.push(x.shape); } }
        }
        for x in self.strs.iter_mut() { if x.mark { x.mark = false; bytes += STR_SZ + match &x.s { Str::L(b) => b.len(), Str::W(b) => b.len() * 2, _ => 0 }; } else if !matches!(x.s, Str::Free) { x.s = Str::Free; x.atom = NOK; } }
        for x in self.cells.iter_mut() { if x.mark { x.mark = false; bytes += 16; } else if x.v.v() != V::Cell(C(NIL)) { x.v = P::new(V::Cell(C(NIL))); } }
        let live: Vec<bool> = self.shapes.iter().map(|s| s.mark).collect(); self.roots.retain(|_, s| live[*s as usize]);
        for (i, s) in self.shapes.iter_mut().enumerate() { if s.free { continue; } if !s.mark { *s = Shape { free: true, ..Default::default() }; self.free_h.push(i as u32); continue; } s.mark = false; s.trans.retain(|t| live[t.2 as usize]); bytes += size_of::<Shape>() + s.keys.capacity() * 8 + s.ix.capacity() * 12; }
        holes(&mut self.objs, &mut self.free_o, |x| matches!(x.k, Kind::Free)); holes(&mut self.strs, &mut self.free_s, |x| matches!(x.s, Str::Free)); holes(&mut self.cells, &mut self.free_c, |x| x.v.v() == V::Cell(C(NIL)));
        self.epoch += 1; self.plan(bytes); self.gcs += 1; self.grey = vec![];
    }
}
/// Las tablas crecen de cuarto en cuarto, no al doble: en una página pesada son decenas de MB.
fn grow<T>(v: &mut Vec<T>) { if v.len() == v.capacity() { v.reserve_exact((v.len() / 4).max(256)); } }
/// Rehace la lista de huecos para usar antes los más bajos, y devuelve lo que sobra al final de la tabla.
fn holes<T>(v: &mut Vec<T>, free: &mut Vec<u32>, f: impl Fn(&T) -> bool) {
    let n = v.iter().rposition(|x| !f(x)).map_or(0, |i| i + 1); v.truncate(n); if v.capacity() > n + n / 2 + 1024 { v.shrink_to(n + n / 4); }
    free.clear(); free.extend(v.iter().enumerate().rev().filter(|x| f(x.1)).map(|x| x.0 as u32)); if free.capacity() > free.len() * 2 + 1024 { free.shrink_to_fit(); }
}
impl Shape {
    fn push(&mut self, k: K, fl: u8) { self.keys.push((k, fl)); if !self.ix.is_empty() { self.ix.insert(k.0, self.keys.len() as u32 - 1); } else if self.keys.len() > 8 { self.reindex(); } }
    fn reindex(&mut self) { self.ix.clear(); if self.keys.len() > 8 { for (i, k) in self.keys.iter().enumerate() { if k.0 != NOK { self.ix.insert(k.0.0, i as u32); } } } }
}
impl Kind {
    fn bytes(&self) -> usize { match self { Kind::Array(v) => v.capacity() * VSZ, Kind::Buf(b) => b.capacity(), Kind::Func(f) => size_of::<Fun>() + f.ups.len() * 4 + f.cls.as_ref().map_or(0, |c| 48 + c.0.len() * 40), Kind::Map(t) | Kind::Set(t) => t.v.capacity() * 32, Kind::Bound(b) => 56 + b.2.len() * VSZ, Kind::Co(c) => 120 + c.stack.len() * VSZ, Kind::Plain | Kind::Native { .. } | Kind::Node(_) => 0, Kind::Snd(s) => s.bytes(), Kind::Wasm(w) => 24 + w.bytes(), _ => 48 } }
}
/// "0", "17"... pero no "017" ni "1.0".
pub fn index(s: Sr) -> Option<u32> {
    let n = s.len(); if n == 0 || n > 10 || !(48..58).contains(&s.at(0)) || (n > 1 && s.at(0) == 48) { return None; } let mut v = 0u64; for c in s.iter() { if !(48..58).contains(&c) { return None; } v = v * 10 + (c - 48) as u64; } (v <= MAX_IX as u64).then_some(v as u32)
}
impl Table {
    fn hash(h: &Heap, v: V) -> u64 { match v { V::Num(n) => if n == 0. { 1 } else if n.is_nan() { 2 } else { n.to_bits().wrapping_mul(0x9E37_79B9_7F4A_7C15) }, V::Str(s) | V::Big(s) => h.sr(s).hash(), V::Obj(o) => (o.0 as u64 + 7).wrapping_mul(0x9E37_79B9_7F4A_7C15), V::Sym(k) => (k.0 as u64).wrapping_mul(0xD6E8_FEB8_6659_FD93), V::Bool(b) => 10 + b as u64, V::Null => 20, _ => 21 } }
    fn same(h: &Heap, a: V, b: V) -> bool { match (a, b) { (V::Num(x), V::Num(y)) => x == y || (x.is_nan() && y.is_nan()), (V::Str(x), V::Str(y)) | (V::Big(x), V::Big(y)) => x == y || h.sr(x).same(h.sr(y)), _ => a == b } }
    /// Las cadenas deben llegar ya juntadas (`flat`).
    pub fn find(&self, h: &Heap, k: V) -> Option<usize> { self.ix.get(&Table::hash(h, k))?.iter().map(|&i| i as usize).find(|&i| Table::same(h, self.v[i].0.v(), k)) }
    pub fn insert(&mut self, h: &Heap, k: V, v: V) { match self.find(h, k) { Some(i) => self.v[i].1 = P::new(v), None => { self.ix.entry(Table::hash(h, k)).or_default().push(self.v.len() as u32); self.v.push((P::new(if k == V::Num(0.) { V::Num(0.) } else { k }), P::new(v))); self.n += 1; } } }
    pub fn remove(&mut self, h: &Heap, k: V) -> bool { let Some(i) = self.find(h, k) else { return false }; if let Some(l) = self.ix.get_mut(&Table::hash(h, k)) { l.retain(|&x| x as usize != i); if l.is_empty() { self.ix.remove(&Table::hash(h, k)); } } self.v[i] = (P::new(V::Empty), P::new(V::Undef)); self.n -= 1; true }
    /** La entrada en esa posición (con la clave vacía si se borró) */ pub fn at(&self, i: usize) -> Option<(V, V)> { self.v.get(i).map(|e| (e.0.v(), e.1.v())) }
    pub fn val(&self, i: usize) -> V { self.v[i].1.v() }
    pub fn iter(&self) -> impl Iterator<Item = (V, V)> + '_ { self.v.iter().map(|e| (e.0.v(), e.1.v())).filter(|e| e.0 != V::Empty) }
    pub fn clear(&mut self) { self.ix.clear(); for e in &mut self.v { *e = (P::new(V::Empty), P::new(V::Undef)); } self.n = 0; }
}
