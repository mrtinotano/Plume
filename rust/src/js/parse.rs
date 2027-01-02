//! Analizador de JavaScript. La primera pasada recorre todo el texto y apunta dónde está cada función y qué variables
//! de fuera usa; su cuerpo solo se vuelve a leer y se compila si alguien la llama. Así lo que no se usa casi no ocupa.
use super::comp::Code;
use super::heap::{self, Heap, K, NIL, NOK, Sr, k};
use crate::util::Map;
use std::cell::RefCell;
use std::rc::Rc;

pub type Nid = u32;
#[derive(Clone, Copy, Debug, Default, PartialEq)] pub struct L { pub s: u32, pub n: u32 }
/// Cada signo, como número: sus letras seguidas. (Van escritos uno a uno porque Rust no deja calcularlos dentro de un `match`.)
#[macro_export] macro_rules! p { ("(") => { 40 }; (")") => { 41 }; ("[") => { 91 }; ("]") => { 93 }; ("{") => { 123 }; ("}") => { 125 }; (";") => { 59 }; (",") => { 44 }; (":") => { 58 }; ("~") => { 126 }; (".") => { 46 }; ("...") => { 3026478 }; ("=>") => { 15933 }; ("?.") => { 11839 }; ("?") => { 63 }; ("??") => { 16191 }; ("??=") => { 4013887 }; ("!") => { 33 }; ("!=") => { 15649 }; ("!==") => { 4013345 }; ("+") => { 43 }; ("++") => { 11051 }; ("+=") => { 15659 }; ("-") => { 45 }; ("--") => { 11565 }; ("-=") => { 15661 }; ("*") => { 42 }; ("**") => { 10794 }; ("*=") => { 15658 }; ("**=") => { 4008490 }; ("/") => { 47 }; ("/=") => { 15663 }; ("%") => { 37 }; ("%=") => { 15653 }; ("&") => { 38 }; ("&&") => { 9766 }; ("&=") => { 15654 }; ("&&=") => { 4007462 }; ("|") => { 124 }; ("||") => { 31868 }; ("|=") => { 15740 }; ("||=") => { 4029564 }; ("^") => { 94 }; ("^=") => { 15710 }; ("<") => { 60 }; ("<<") => { 15420 }; ("<=") => { 15676 }; ("<<=") => { 4013116 }; (">") => { 62 }; (">>") => { 15934 }; (">>>") => { 4079166 }; (">=") => { 15678 }; (">>=") => { 4013630 }; (">>>=") => { 1027489342 }; ("=") => { 61 }; ("==") => { 15677 }; ("===") => { 4013373 }; ("in") => { 28265 }; ("inst") => { 1953721961 }; ("type") => { 1701869940 }; ("void") => { 1684631414 }; ("del") => { 7103844 }; }

#[derive(Clone, Copy, Debug)]
pub enum N {
    Num(f64), Str(K), /** el texto del número */ Big(K), Null, True, False, Hole, Id(K, u32), Re(K, K), /** texto, valor, texto... */ Tpl(L), /** etiqueta y [leído, literal, valor]... */ Tag(Nid, L),
    Arr(L), Obj(L), /** 0 valor, 1 método, 2 get, 3 set, 4 `...x`, 5 abreviada, 6 `__proto__` */ Prop { key: Nid, val: Nid, kind: u8, comp: bool }, Fn(u32, L), Class { sc: u32, name: K, sup: Nid, ctor: Nid, mem: L },
    /** 1 método, 2 get, 3 set, 4 campo, 5 bloque `static` */ Member { key: Nid, val: Nid, kind: u8, stat: bool, comp: bool },
    Un(u32, Nid), Upd { inc: bool, pre: bool, t: Nid }, Bin(u32, Nid, Nid), Logic(u32, Nid, Nid), Asg(u32, Nid, Nid), Cond(Nid, Nid, Nid), Call(Nid, L, bool), New(Nid, L), Dot(Nid, K, bool), Idx(Nid, Nid, bool), Priv(Nid, Nid, bool), PrivIn(Nid, Nid),
    /** clave y nodos de `%home` y `this` */ SupDot(K, Nid), SupIdx(Nid, Nid), SupCall(L, Nid), Chain(Nid), Seq(L), Spread(Nid), Yield(Nid, bool), Await(Nid), Import(Nid), Meta, Paren(Nid), Params(L),
    PArr(L), PObj(L), PDef(Nid, Nid), Rest(Nid),
    /** 0 var, 1 let, 2 const, 3 using, 4 await using */ Var(u8, L), /** lo de un bloque que declara algo con `using`, y si es con `await` */ Using(L, bool), Decl(Nid, Nid), Expr(Nid), Block(u32, L), If(Nid, Nid, Nid), For { sc: u32, init: Nid, test: Nid, upd: Nid, body: Nid }, /** 0 in, 1 of, 2 await of; el tipo de declaración o 9 */ ForIn { sc: u32, kind: u8, decl: u8, t: Nid, e: Nid, body: Nid },
    /** `eval(...)` que ve lo de su alrededor: la función, un cierre con las variables a la vista, y lo que se le pasa */ Eval(Nid, Nid, L), While(Nid, Nid), Do(Nid, Nid), Ret(Nid), Break(K), Cont(K), Throw(Nid), Try { b: Nid, sc: u32, param: Nid, h: Nid, f: Nid }, Switch(u32, Nid, L), Case(Nid, L), Label(K, Nid), /** nombre y número de la variable con el objeto */ With(K, u32, Nid), Empty, ClassDecl(Nid, Nid), ExpDef(Nid),
}
#[derive(Clone, Copy, Debug)] pub struct Node { pub k: N, pub p: u32 }

pub const ARROW: u16 = 1; pub const ASYNC: u16 = 2; pub const GEN: u16 = 4; pub const STRICT: u16 = 8; pub const METHOD: u16 = 16; pub const CTOR: u16 = 32; pub const DERIVED: u16 = 64;
/// Inicializador de campo, bloque `static`, cuerpo sin llaves, expresión con nombre propio, y constructor que nadie escribió.
pub const FIELD: u16 = 128; pub const SBLOCK: u16 = 256; pub const EXPR: u16 = 512; pub const NAMED: u16 = 1024; pub const AUTO: u16 = 2048; pub const TOP: u16 = 4096; pub const MODULE: u16 = 8192; pub const ACCESSOR: u16 = 16384; /** `arguments` va enlazado con los parámetros */ pub const LINKED: u16 = 32768;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Vk { Var, Let, Const, Fn, Param, Catch, Import, This, Args, NewTarget, Home, Callee }
impl Vk { pub fn lexical(self) -> bool { matches!(self, Vk::Let | Vk::Const | Vk::Import) } pub fn konst(self) -> bool { matches!(self, Vk::Const | Vk::Import) } }
#[derive(Clone, Copy, Debug)] pub struct Var { pub name: K, pub kind: Vk, /** la usa otra función */ pub cap: bool, /** hay que comprobar que ya tiene valor */ pub tdz: bool, dpos: u32, pub slot: u32, /** cuántos ámbitos tiene por fuera */ pub deep: u32 }
const VKS: [Vk; 12] = [Vk::Var, Vk::Let, Vk::Const, Vk::Fn, Vk::Param, Vk::Catch, Vk::Import, Vk::This, Vk::Args, Vk::NewTarget, Vk::Home, Vk::Callee];
fn pack(u: Up, k: Vk) -> u32 { let (t, i) = match u { Up::Global => (0, 0), Up::Loc(i) => (1, i), Up::Up(i) => (2, i) }; i << 6 | (k as u32) << 2 | t }
pub fn unpack(x: u32) -> (Up, Vk) { (match x & 3 { 0 => Up::Global, 1 => Up::Loc(x >> 6), _ => Up::Up(x >> 6) }, VKS[(x >> 2 & 15) as usize]) }
/// De dónde sale una variable de fuera.
#[derive(Clone, Copy, Debug, PartialEq)] pub enum Up { Global, Loc(u32), Up(u32) }
pub struct FnInfo { pub start: u32, pub ps: u32, pub end: u32, /** fin del texto que enseña `toString` */ pub tend: u32, pub name: K, pub fl: u16, pub len: u16, /** variables de fuera que usa: cuántas, dónde empiezan sus nombres en `Script::pool` y, si ya se sabe, de dónde sale cada una */ pub nfree: u32, pub free: u32, pub ups: u32, pub code: Option<Rc<Code>> }
/// Un `eval(...)` escrito tal cual: qué vale en ese sitio (`C_…`), qué variables son de su función, con cuáles choca un `var` suyo y dónde van los `var` nuevos (NOK: son globales).
#[derive(Default, Clone)] pub struct Sight { pub ctx: u16, pub own: Vec<K>, pub clash: Vec<K>, pub bag: Option<K> }
pub struct Script { /** para que los nombres ocultos de un texto no se confundan con los de otro */ uid: u32, pub sights: RefCell<Map<u32, Sight>>, /** funciones con un `eval(...)` dentro: la variable oculta con el objeto de lo que declare */ pub bags: RefCell<Map<u32, K>>, pub src: Box<[u8]>, pub url: String, pub line: u32, pub fns: RefCell<Vec<FnInfo>>, pub pool: RefCell<Vec<u32>>, by: RefCell<Map<u32, u32>>, lines: RefCell<Vec<u32>>, pub module: bool }
impl Script {
    pub fn new(src: Vec<u8>, url: &str, line: u32, module: bool) -> Script {
        // Solo en compilaciones de prueba: cambia trozos del código mientras carga (líneas «viejo»→«nuevo» del archivo NAV_PARCHE).
        let src = if option_env!("NAV_LAB").is_some() && let Some(l) = std::env::var_os("NAV_PARCHE").and_then(|f| std::fs::read_to_string(f).ok()) { let mut t = String::from_utf8_lossy(&src).into_owned(); for (a, b) in l.lines().filter_map(|l| l.split_once('→')) { if t.contains(a) { eprintln!("!! parche en {url}"); t = t.replacen(a, b, 1); } } t.into_bytes() } else { src };
        if option_env!("NAV_LAB").is_some() && let Some(d) = std::env::var_os("NAV_GUARDA") { let n: String = url.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect(); let _ = std::fs::write(std::path::Path::new(&d).join(format!("{}_{line}.js", &n[n.len().saturating_sub(90)..])), &src); }   // y los guarda
        let src = if std::str::from_utf8(&src).is_ok() { src } else { String::from_utf8_lossy(&src).into_owned().into_bytes() }; static N: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); let uid = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed); Script { uid, sights: RefCell::default(), bags: RefCell::default(), src: src.into(), url: url.into(), line, fns: RefCell::default(), pool: RefCell::default(), by: RefCell::default(), lines: RefCell::default(), module } }
    /// Apunta una función. Hay decenas de miles por página: sus listas van todas juntas en `pool`.
    pub fn add_fn(&self, (start, ps, end): (u32, u32, u32), name: K, fl: u16, len: u16, free: &[K]) -> u32 { let mut p = self.pool.borrow_mut(); let at = p.len() as u32; p.extend(free.iter().map(|k| k.0)); let mut f = self.fns.borrow_mut(); f.push(FnInfo { start, ps, end, tend: end, name, fl, len, nfree: free.len() as u32, free: at, ups: NIL, code: None }); f.len() as u32 - 1 }
    /// Una función que usa más variables de fuera de las que se vieron al leerla.
    fn add_free(&self, id: u32, more: &[K]) { let mut l = self.free(id); let n = l.len(); for &k in more { if !l.contains(&k) { l.push(k); } } if l.len() == n { return; } let mut p = self.pool.borrow_mut(); let f = &mut self.fns.borrow_mut()[id as usize]; f.free = p.len() as u32; f.nfree = l.len() as u32; p.extend(l.iter().map(|k| k.0)); }
    fn part(&self, at: u32, n: u32) -> std::cell::Ref<'_, [u32]> { std::cell::Ref::map(self.pool.borrow(), |p| &p[at as usize..(at + n) as usize]) }
    pub fn free(&self, id: u32) -> Vec<K> { let f = &self.fns.borrow()[id as usize]; self.part(f.free, f.nfree).iter().map(|&k| K(k)).collect() }
    pub fn ups(&self, id: u32) -> std::cell::Ref<'_, [u32]> { let f = &self.fns.borrow()[id as usize]; if f.ups == NIL { self.part(0, 0) } else { self.part(f.ups, f.nfree) } }
    pub fn set_ups(&self, id: u32, l: impl Iterator<Item = (Up, Vk)>) { let mut p = self.pool.borrow_mut(); let at = p.len() as u32; p.extend(l.map(|x| pack(x.0, x.1))); self.fns.borrow_mut()[id as usize].ups = at; }
    pub fn line_col(&self, p: u32) -> (u32, u32) { let mut l = self.lines.borrow_mut(); if l.is_empty() { l.push(0); l.extend(self.src.iter().enumerate().filter(|c| *c.1 == b'\n').map(|c| c.0 as u32 + 1)); } let i = l.partition_point(|&s| s <= p) - 1; (i as u32 + self.line, p - l[i] + 1) }
}
/// Lo que un módulo pide y ofrece. `*` es el módulo entero.
#[derive(Default)] pub struct Mod { pub reqs: Vec<K>, /** módulo, nombre allí (NOK: todo), nombre aquí */ pub imports: Vec<(K, K, K)>, /** nombre fuera, nombre aquí */ pub exports: Vec<(K, K)>, /** nombre fuera, módulo, nombre allí */ pub re: Vec<(K, K, K)>, pub stars: Vec<K>, pub env: Vec<(K, Vk)>, pub tla: bool }

#[derive(Clone, Copy, PartialEq, Debug)] enum T { Eof, Id, Num, Str, Tpl, Priv, P }
#[derive(Clone, Copy, Debug)] struct Tok { t: T, v: u32, raw: u32, n: f64, s: u32, e: u32, nl: bool, esc: bool }
impl Tok { fn p(&self, p: u32) -> bool { self.t == T::P && self.v == p } fn w(&self, w: K) -> bool { self.t == T::Id && self.v == w.0 && !self.esc } fn reserved(&self) -> bool { self.t == T::Id && self.v <= heap::LAST_KW } fn name(&self) -> bool { self.t == T::Id && self.v > heap::LAST_KW } }

pub type P<T> = Result<T, (String, u32)>;
struct Scope { func: bool, sw: bool, r0: usize, names: Vec<(K, u32)>, map: Map<u32, u32>, fns: Vec<Nid>, /** el bloque de un `catch` */ catch: bool, /** funciones que no son corrientes (generadoras, asíncronas) */ odd: Vec<K>, /** los `var` que lo atraviesan */ thru: Vec<K>, /** 1 si declara algo con `using`, 2 con `await using` */ using: u8, /** cuántos `eval` había al abrirlo */ s0: usize }
/// Un `eval(...)` cuyo alrededor se está leyendo: su cierre y las funciones ya cerradas que lo envuelven, lo que ya ve, si está en unos parámetros y si ya se sabe de qué función es.
pub struct Look { ids: Vec<u32>, seen: Map<u32, ()>, par: bool, done: bool, s: Sight }
#[derive(Clone, Copy)] struct Ref { name: K, node: Nid, cap: bool }
/// Para el texto de un `eval`: las variables que ve, lo que se sabe del sitio donde está y el ámbito de lo que declara para él solo.
#[derive(Default, Clone)] pub struct Eye { pub env: Vec<(K, Vk)>, pub s: Sight, pub strict: bool, pub sc: u32 }
/// Una función ya leída, lista para compilar.
pub struct FnAst { pub params: L, pub body: L, pub sc: u32, pub len: u16, pub simple: bool, /** ámbito del cuerpo, si los parámetros llevan expresiones */ pub inner: u32, /** parámetro y variable del cuerpo que empieza valiendo lo mismo, por parejas */ pub copy: L, /** la variable oculta de los `eval` */ pub bag: u32 }

pub struct Parser<'a> {
    pub h: &'a mut Heap, pub s: &'a Script, src: &'a [u8], pos: usize, tok: Tok, pe: u32, lim: usize,
    pub n: Vec<Node>, pub ls: Vec<Nid>, tmp: Vec<Nid>, pub vars: Vec<Var>, pub scs: Vec<(L, L)>, scopes: Vec<Scope>, ns: usize, refs: Vec<Ref>,
    pub fl: u16, no_in: bool, cover: u32, again: bool, pub free: Vec<K>, /** objetos de los `with` abiertos */ pub withs: Vec<K>, pub m: Mod, pub eye: Option<Eye>,
    /** lo que vale en este sitio, que las flechas heredan: ver `C_…` */ ctx: u16, /** se están leyendo parámetros */ inpar: bool, /** hay un parámetro repetido */ dup: bool, /** se está convirtiendo una expresión en parámetros */ strictly: bool, /** etiquetas abiertas; las de un bucle admiten `continue` */ labels: Vec<(K, bool)>, /** bucles abiertos, y bucles o `switch` */ loops: u32, breaks: u32, /** el `(` de la última función */ lp: u32, /** el último texto tenía escapes octales */ oct: bool, /** se declara una función que no es corriente */ odd: bool, /** lo que se lee es un `get`, no un `set` */ getter: bool, /** el último cuerpo leído empieza por 'use strict' */ own_strict: bool, /** dónde empiezan las listas con una coma después de `...x` */ trail: Vec<u32>, /** `f() = 1` se lee, y falla al ejecutarse */ calls: bool, /** se lee la cabecera de un `for` */ for_head: bool, /** el último `await` usado como nombre */ awp: u32, /** la función que se lee, y su número si es la segunda vez */ key: u32, cur: u32, /** los `eval` de dentro */ pub looks: Vec<Look>, /** la variable oculta de la función que se acaba de cerrar */ bag: Option<K>,
}
/// Dónde valen `new.target`, `super.x` y `super()`, y dónde no valen `arguments` ni `await`.
const C_NT: u16 = 1; const C_SP: u16 = 2; const C_SC: u16 = 4; const C_NOARGS: u16 = 8; const C_NOAWAIT: u16 = 16;
/// Cuánta pila queda, mirando dónde está una variable local.
#[inline(never)] pub fn here() -> usize { let x = 0u8; std::hint::black_box(&x) as *const u8 as usize }
fn id_start(c: u8) -> bool { c.is_ascii_alphabetic() || c == b'_' || c == b'$' || c >= 0x80 || c == b'\\' }
/// ¿Puede ir esta letra en un nombre, o empezarlo?
fn idc(ch: char, start: bool) -> bool { if ch.is_ascii() { return id_start(ch as u8) && ch != '\\' || !start && ch.is_ascii_digit(); } if matches!(ch, '\u{2E2F}' | '\u{180E}' | '\u{FEFF}' | '\u{3000}' | '\u{FFFD}') { return false; } ch.is_alphabetic() || ch as u32 > 0x2E7F || matches!(ch, '\u{2118}' | '\u{212E}' | '\u{309B}' | '\u{309C}' | '\u{1885}' | '\u{1886}') || !start && (ch.is_alphanumeric() || super::regexp::mark(ch) || matches!(ch, '\u{200C}' | '\u{200D}' | '\u{B7}' | '\u{387}' | '\u{19DA}' | '\u{30FB}' | '\u{FF65}') || ('\u{1369}'..='\u{1371}').contains(&ch)) }
fn id_part(c: u8) -> bool { c.is_ascii_alphanumeric() || c == b'_' || c == b'$' }
fn prec(p: u32) -> u8 { match p { p!("??") => 1, p!("||") => 2, p!("&&") => 3, p!("|") => 4, p!("^") => 5, p!("&") => 6, p!("==") | p!("!=") | p!("===") | p!("!==") => 7, p!("<") | p!(">") | p!("<=") | p!(">=") | p!("in") | p!("inst") => 8, p!("<<") | p!(">>") | p!(">>>") => 9, p!("+") | p!("-") => 10, p!("*") | p!("/") | p!("%") => 11, p!("**") => 12, _ => 0 } }

impl<'a> Parser<'a> {
    pub fn new(h: &'a mut Heap, s: &'a Script, lim: usize) -> Parser<'a> {
        let t = Tok { t: T::Eof, v: 0, raw: 0, n: 0., s: 0, e: 0, nl: true, esc: false }; let again = !s.by.borrow().is_empty();
        Parser { h, s, src: &s.src, pos: 0, tok: t, pe: 0, lim, n: vec![], ls: vec![], tmp: vec![], vars: vec![], scs: vec![], scopes: vec![], ns: 0, refs: vec![], fl: 0, no_in: false, cover: NIL, again, free: vec![], withs: vec![], m: Mod::default(), eye: None, ctx: 0, inpar: false, dup: false, strictly: false, labels: vec![], loops: 0, breaks: 0, lp: 0, oct: false, odd: false, getter: false, own_strict: false, trail: vec![], calls: false, for_head: false, awp: 0, key: 0, cur: NIL, looks: vec![], bag: None }
    }
    fn err<X>(&self, m: &str) -> P<X> { Err((m.into(), self.tok.s)) }
    fn unexp<X>(&self) -> P<X> { let t = &self.src[self.tok.s as usize..(self.tok.e as usize).min(self.tok.s as usize + 30)]; Err((if self.tok.t == T::Eof { "Unexpected end of input".into() } else { format!("Unexpected token '{}'", String::from_utf8_lossy(t)) }, self.tok.s)) }
    fn guard(&self) -> P<()> { if here() < self.lim { return Err(("Maximum nesting depth exceeded".into(), NIL)); } Ok(()) }

    // ---------- texto a piezas ----------
    fn at(&self, i: usize) -> u8 { self.src.get(i).copied().unwrap_or(0) }
    fn cp(&self, i: usize) -> (char, usize) { let e = (i + 4).min(self.src.len()); let s = &self.src[i.min(e)..e]; let n = match s.first() { Some(0..=0x7F) => 1, Some(0..=0xDF) => 2, Some(0..=0xEF) => 3, Some(_) => 4, None => return ('\0', 1) }; (std::str::from_utf8(s.get(..n).unwrap_or(b"")).ok().and_then(|s| s.chars().next()).unwrap_or('\u{FFFD}'), n) }
    fn space(&mut self) -> P<bool> {
        let mut nl = false;
        loop {
            let c = self.at(self.pos);
            match c {
                b' ' | b'\t' | 11 | 12 => self.pos += 1, b'\n' | b'\r' => { nl = true; self.pos += 1; }
                b'/' if self.at(self.pos + 1) == b'/' => self.line_end(),
                b'/' if self.at(self.pos + 1) == b'*' => { let Some(e) = self.src[self.pos + 2..].windows(2).position(|w| w == b"*/") else { return Err(("Invalid or unexpected token".into(), self.pos as u32)) }; let b = &self.src[self.pos..self.pos + e + 2]; nl |= b.iter().any(|&c| c == b'\n' || c == b'\r') || (!b.is_ascii() && b.windows(3).any(|w| w == b"\xE2\x80\xA8" || w == b"\xE2\x80\xA9")); self.pos += e + 4; }
                b'<' if !self.s.module && self.src[self.pos..].starts_with(b"<!--") => self.line_end(),
                b'-' if !self.s.module && (nl || self.pos == 0 || self.tok.e == 0) && self.src[self.pos..].starts_with(b"-->") => self.line_end(),
                b'#' if self.pos == 0 && self.at(1) == b'!' => self.line_end(),
                0xC2 | 0xE1..=0xE3 | 0xEF => { let (ch, n) = self.cp(self.pos); if ch == '\u{2028}' || ch == '\u{2029}' { nl = true; } else if !(ch.is_whitespace() && ch != '\u{85}' || ch == '\u{FEFF}') { return Ok(nl); } self.pos += n; }
                _ => return Ok(nl),
            }
        }
    }
    fn line_end(&mut self) { while self.pos < self.src.len() { match self.src[self.pos] { b'\n' | b'\r' => return, 0xE2 if matches!(self.cp(self.pos).0, '\u{2028}' | '\u{2029}') => return, _ => self.pos += 1 } } }
    fn next(&mut self) -> P<()> {
        self.pe = self.tok.e; let nl = self.space()?; let s = self.pos; let c = self.at(s); let mut t = Tok { t: T::Eof, v: 0, raw: 0, n: 0., s: s as u32, e: s as u32, nl, esc: false };
        if s >= self.src.len() {} else if id_start(c) { self.ident(&mut t)?; }
        else if c.is_ascii_digit() || (c == b'.' && self.at(s + 1).is_ascii_digit()) { self.number(&mut t)?; }
        else if c == b'"' || c == b'\'' { t.t = T::Str; self.pos += 1; self.oct = false; t.v = self.quoted(c, &mut t.esc)?.0; if self.oct { if self.fl & STRICT != 0 { return Err(("Octal escape sequences are not allowed in strict mode.".into(), s as u32)); } t.raw = 1; } }
        else if c == b'`' { self.pos += 1; self.template(&mut t)?; }
        else if c == b'#' && id_start(self.at(s + 1)) { self.pos += 1; self.ident(&mut t)?; let n = format!("#{}", self.h.ktext(K(t.v))); t.v = self.h.atom(&n).0; t.t = T::Priv; }
        else {
            let x = self.at(s + 1);
            let n = match c {
                b'(' | b')' | b'[' | b']' | b'{' | b'}' | b';' | b',' | b':' | b'~' => 1,
                b'.' => if x == b'.' && self.at(s + 2) == b'.' { 3 } else { 1 }, b'=' if x == b'>' => 2, b'?' if x == b'.' && !self.at(s + 2).is_ascii_digit() => 2,
                b'!' => if x == b'=' { if self.at(s + 2) == b'=' { 3 } else { 2 } } else { 1 },
                b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^' | b'<' | b'>' | b'=' | b'?' => {
                    let mut n = 1; if x == c && !b"/%^".contains(&c) { n = 2; if c == b'>' && self.at(s + 2) == b'>' { n = 3; } }
                    if self.at(s + n) == b'=' && !(n == 2 && (c == b'+' || c == b'-')) && !(n == 1 && c == b'?') { n += 1; } n
                }
                _ => { self.tok = t; self.tok.e += 1; return self.unexp(); }
            };
            t.t = T::P; for i in 0..n { t.v |= (self.at(s + i) as u32) << (8 * i); } self.pos += n;
        }
        t.e = self.pos as u32; self.tok = t; Ok(())
    }
    fn ident(&mut self, t: &mut Tok) -> P<()> {
        t.t = T::Id; let s = self.pos; while id_part(self.at(self.pos)) { self.pos += 1; } let c = self.at(self.pos); if c < 0x80 && c != b'\\' { t.v = self.h.intern(Sr::L(&self.src[s..self.pos])).0; return Ok(()); }
        let mut o = String::from_utf8_lossy(&self.src[s..self.pos]).into_owned();
        loop {
            let c = self.at(self.pos);
            if c == b'\\' { if self.at(self.pos + 1) != b'u' { return self.err("Identificador no válido"); } self.pos += 2; t.esc = true; let Some(ch) = self.uni().and_then(char::from_u32).filter(|&c| idc(c, o.is_empty())) else { return self.err("Identificador no válido") }; o.push(ch); }
            else if id_part(c) { o.push(c as char); self.pos += 1; } else if c >= 0x80 { let (ch, n) = self.cp(self.pos); if !idc(ch, o.is_empty()) { if self.pos == s { self.tok = *t; self.tok.e += n as u32; return self.unexp(); } break; } o.push(ch); self.pos += n; } else { break; }
        }
        t.v = self.h.atom(&o).0; Ok(())
    }
    /// Lo que sigue a `\u`.
    fn uni(&mut self) -> Option<u32> {
        let hex = |c: u8| (c as char).to_digit(16);
        if self.at(self.pos) == b'{' { self.pos += 1; let mut v = 0; let s = self.pos; while let Some(d) = hex(self.at(self.pos)) { v = v * 16 + d; if v > 0x10FFFF { return None; } self.pos += 1; } if self.at(self.pos) != b'}' || s == self.pos { return None; } self.pos += 1; return Some(v); }
        let mut v = 0; for i in 0..4 { v = v * 16 + hex(self.at(self.pos + i))?; } self.pos += 4; Some(v)
    }
    fn number(&mut self, t: &mut Tok) -> P<()> {
        t.t = T::Num; let s = self.pos; let c = self.at(s + 1) | 32; let radix = if self.at(s) == b'0' { match c { b'x' => 16, b'o' => 8, b'b' => 2, _ => 0 } } else { 0 };
        if radix > 0 {
            self.pos += 2; let b = self.pos; let mut v = 0f64; loop { let c = self.at(self.pos); if c == b'_' { if b == self.pos || !self.at(self.pos + 1).is_ascii_alphanumeric() { return self.err("Numeric separators are not allowed here"); } self.pos += 1; continue; } let Some(d) = (c as char).to_digit(radix) else { break }; v = v * radix as f64 + d as f64; self.pos += 1; } if b == self.pos { return self.err("Número no válido"); } t.n = v;
        } else if self.at(s) == b'0' && self.at(s + 1).is_ascii_digit() && { if self.fl & STRICT != 0 { return self.err("Octal literals are not allowed in strict mode."); } self.src[s..].iter().take_while(|c| c.is_ascii_digit()).all(|c| *c < b'8') } {
            while self.at(self.pos).is_ascii_digit() { self.pos += 1; } if self.at(self.pos) == b'n' { return self.err("Invalid BigInt syntax"); } let d = &self.src[s..self.pos]; t.n = d.iter().fold(0., |v, &c| v * 8. + (c - b'0') as f64);
        } else {
            let dig = |p: &mut Self| while p.at(p.pos).is_ascii_digit() || p.at(p.pos) == b'_' { p.pos += 1; }; dig(self); if self.at(self.pos) == b'.' { self.pos += 1; dig(self); }
            if self.at(self.pos) | 32 == b'e' { let q = self.pos; self.pos += 1; if matches!(self.at(self.pos), b'+' | b'-') { self.pos += 1; } if self.at(self.pos).is_ascii_digit() { dig(self); } else { self.pos = q; } }
            let w = &self.src[s..self.pos]; if w.contains(&b'_') && (w[0] == b'0' && w.len() > 1 && (w[1].is_ascii_digit() || w[1] == b'_') || w.iter().enumerate().any(|(i, c)| *c == b'_' && !(i > 0 && w[i - 1].is_ascii_digit() && w.get(i + 1).is_some_and(|c| c.is_ascii_digit())))) { return self.err("Numeric separators are not allowed here"); } let d: String = w.iter().filter(|&&c| c != b'_').map(|&c| c as char).collect(); t.n = d.parse().unwrap_or(f64::NAN);
        }
        if self.at(self.pos) == b'n' { let d: Vec<u8> = self.src[s..self.pos].iter().copied().filter(|&c| c != b'_').collect(); if radix == 0 && (d.iter().any(|c| !c.is_ascii_digit()) || (d.len() > 1 && d[0] == b'0')) { return self.err("Invalid BigInt syntax"); } self.pos += 1; t.v = self.h.intern(heap::Sr::L(&d)).0; t.esc = true; }
        let c = self.at(self.pos); if c.is_ascii_digit() || if c < 0x80 { id_start(c) } else { idc(self.cp(self.pos).0, true) } { return self.err("Número no válido"); } Ok(())
    }
    /// Texto entre comillas (o trozo de plantilla) hasta `q`.
    fn quoted(&mut self, q: u8, esc: &mut bool) -> P<K> {
        let s = self.pos; while { let c = self.at(self.pos); c != q && c != b'\\' && c < 0x80 && c != b'\n' && c != b'\r' && self.pos < self.src.len() && !(q == b'`' && c == b'$') } { self.pos += 1; }
        if self.at(self.pos) == q && self.pos < self.src.len() { let r = self.h.intern(Sr::L(&self.src[s..self.pos])); self.pos += 1; return Ok(r); }
        let mut o: Vec<u16> = self.src[s..self.pos].iter().map(|&c| c as u16).collect(); let mut bad = false;
        loop {
            if self.pos >= self.src.len() { return Err(("Invalid or unexpected token".into(), s as u32)); } let c = self.src[self.pos];
            if c == q { self.pos += 1; break; } if q == b'`' && c == b'$' && self.at(self.pos + 1) == b'{' { break; }
            if c == b'\\' {
                *esc = true; self.pos += 2; let e = self.at(self.pos - 1);
                match e {
                    b'n' => o.push(10), b't' => o.push(9), b'r' => o.push(13), b'b' => o.push(8), b'f' => o.push(12), b'v' => o.push(11), b'\n' => {} b'\r' => if self.at(self.pos) == b'\n' { self.pos += 1; },
                    b'x' => match ((self.at(self.pos) as char).to_digit(16), (self.at(self.pos + 1) as char).to_digit(16)) { (Some(a), Some(b)) => { o.push((a * 16 + b) as u16); self.pos += 2; } _ => bad = true },
                    b'u' => match self.uni() { Some(v) if v > 0xFFFF => { let v = v - 0x10000; o.push(0xD800 + (v >> 10) as u16); o.push(0xDC00 + (v & 0x3FF) as u16); } Some(v) => o.push(v as u16), None => bad = true },
                    b'0' if !self.at(self.pos).is_ascii_digit() => o.push(0),
                    b'8' | b'9' if q != b'`' => { self.oct = true; o.push(e as u16); } b'0'..=b'7' if q != b'`' => { self.oct = true; let mut v = (e - b'0') as u32; while v < 32 && matches!(self.at(self.pos), b'0'..=b'7') { v = v * 8 + (self.at(self.pos) - b'0') as u32; self.pos += 1; } o.push(v as u16); } b'0'..=b'9' if q == b'`' => bad = true,
                    0x80.. => { let (ch, n) = self.cp(self.pos - 1); self.pos += n - 1; if !matches!(ch, '\u{2028}' | '\u{2029}') { o.extend_from_slice(ch.encode_utf16(&mut [0; 2])); } } e => o.push(e as u16),
                }
                if bad && q != b'`' { return Err(("Escape no válido".into(), self.pos as u32)); } continue;
            }
            if c == b'\n' || c == b'\r' { if q != b'`' { return Err(("Invalid or unexpected token".into(), s as u32)); } o.push(10); self.pos += 1; if c == b'\r' && self.at(self.pos) == b'\n' { self.pos += 1; } continue; }
            if c < 0x80 { o.push(c as u16); self.pos += 1; } else { let (ch, n) = self.cp(self.pos); o.extend_from_slice(ch.encode_utf16(&mut [0; 2])); self.pos += n; }
        }
        if bad { return Ok(NOK); } Ok(self.atom16(&o))
    }
    fn atom16(&mut self, o: &[u16]) -> K { if o.iter().all(|&c| c < 256) { let b: Vec<u8> = o.iter().map(|&c| c as u8).collect(); self.h.intern(Sr::L(&b)) } else { self.h.intern(Sr::W(o)) } }
    /// Trozo de plantilla: `n` vale 1 si es el último.
    fn template(&mut self, t: &mut Tok) -> P<()> {
        let s = self.pos; t.t = T::Tpl; t.v = self.quoted(b'`', &mut t.esc)?.0; let last = !(self.at(self.pos) == b'$' && self.at(self.pos + 1) == b'{'); t.n = last as i32 as f64;
        let e = if last { self.pos - 1 } else { self.pos }; t.raw = if t.esc { let r = String::from_utf8_lossy(&self.src[s..e]).replace("\r\n", "\n").replace('\r', "\n"); self.h.atom(&r).0 } else { t.v }; if !last { self.pos += 2; } Ok(())
    }
    fn eol(&self, i: usize) -> bool { matches!(self.at(i), b'\n' | b'\r') || self.at(i) == 0xE2 && matches!(self.cp(i).0, '\u{2028}' | '\u{2029}') }
    fn regex(&mut self) -> P<Nid> {
        let s = self.tok.s; self.pos = s as usize + 1; let mut set = false;
        loop { let c = self.at(self.pos); if self.pos >= self.src.len() || self.eol(self.pos) { return self.err("Invalid regular expression: missing /"); } match c { b'\\' => { self.pos += 1; if self.eol(self.pos) { return self.err("Invalid regular expression: missing /"); } } b'[' => set = true, b']' => set = false, b'/' if !set => break, _ => {} } self.pos += 1; }
        let b = self.h.atom(&String::from_utf8_lossy(&self.src[s as usize + 1..self.pos])); self.pos += 1; let f = self.pos; while id_part(self.at(self.pos)) { self.pos += 1; } if self.at(self.pos) == b'\\' { return self.err("Invalid regular expression flags"); } let f = self.h.intern(Sr::L(&self.src[f..self.pos])); if !self.again { let (t, fl) = (self.h.ktext(b), self.h.ktext(f)); if let Err(e) = super::regexp::valid(&t, &fl) { return Err((e, s)); } } self.tok.e = self.pos as u32; self.next()?; Ok(self.add(N::Re(b, f), s))
    }

    // ---------- ayudas ----------
    pub fn add(&mut self, k: N, p: u32) -> Nid { self.n.push(Node { k, p }); self.n.len() as u32 - 1 }
    fn list(&mut self, t0: usize) -> L { let s = self.ls.len() as u32; self.ls.extend(self.tmp.drain(t0..)); L { s, n: self.ls.len() as u32 - s } }
    pub fn l(&self, l: L) -> std::ops::Range<usize> { l.s as usize..(l.s + l.n) as usize }
    fn eat(&mut self, p: u32) -> P<bool> { if self.tok.p(p) { self.next()?; Ok(true) } else { Ok(false) } }
    fn need(&mut self, p: u32) -> P<()> { if self.eat(p)? { Ok(()) } else { self.unexp() } }
    fn eat_w(&mut self, w: K) -> P<bool> { if self.tok.w(w) { self.next()?; Ok(true) } else { Ok(false) } }
    fn semi(&mut self) -> P<()> { if self.tok.p(p!(";")) { self.next() } else if self.tok.nl || self.tok.p(p!("}")) || self.tok.t == T::Eof { Ok(()) } else { self.unexp() } }
    fn save(&self) -> (Tok, usize, u32) { (self.tok, self.pos, self.pe) }
    fn back(&mut self, s: (Tok, usize, u32)) { self.tok = s.0; self.pos = s.1; self.pe = s.2; }
    fn peek(&mut self) -> P<Tok> { let s = self.save(); self.next()?; let t = self.tok; self.back(s); Ok(t) }
    /// Nombre de variable permitido aquí.
    fn bindable(&self) -> bool { self.tok.name() && self.nameable(K(self.tok.v), self.fl) }
    fn nameable(&self, n: K, fl: u16) -> bool { match n { k::yield_ => fl & (GEN | STRICT) == 0, k::await_ => !self.awaits() && fl & ASYNC == 0 && !self.s.module && self.ctx & C_NOAWAIT == 0, k::let_ | k::static_ | k::implements | k::interface | k::package | k::private | k::protected | k::public => fl & STRICT == 0, _ => n.0 > heap::LAST_KW } }
    fn awaits(&self) -> bool { self.fl & ASYNC != 0 || (self.fl & (TOP | MODULE)) == TOP | MODULE }

    // ---------- ámbitos ----------
    fn open(&mut self, func: bool) { let r0 = self.refs.len(); if self.ns == self.scopes.len() { self.scopes.push(Scope { func, sw: false, r0, names: vec![], map: Map::default(), fns: vec![], catch: false, odd: vec![], thru: vec![], using: 0, s0: self.looks.len() }); } else { let s0 = self.looks.len(); let s = &mut self.scopes[self.ns]; s.func = func; s.sw = false; s.r0 = r0; s.names.clear(); s.map.clear(); s.fns.clear(); s.catch = false; s.odd.clear(); s.thru.clear(); s.using = 0; s.s0 = s0; } self.ns += 1; }
    fn look(&self, s: usize, n: K) -> Option<u32> { let s = &self.scopes[s]; if s.map.is_empty() { s.names.iter().find(|x| x.0 == n).map(|x| x.1) } else { s.map.get(&n.0).copied() } }
    fn new_var(&mut self, s: usize, name: K, kind: Vk) -> u32 {
        let v = self.vars.len() as u32; self.vars.push(Var { name, kind, cap: false, tdz: false, dpos: if kind.lexical() { NIL } else { 0 }, slot: NIL, deep: s as u32 }); let s = &mut self.scopes[s]; s.names.push((name, v)); if !s.map.is_empty() { s.map.insert(name.0, v); } else if s.names.len() > 12 { s.map = s.names.iter().map(|x| (x.0.0, x.1)).collect(); } v
    }
    fn func_scope(&self) -> usize { (0..self.ns).rev().find(|&i| self.scopes[i].func).unwrap_or(0) }
    fn declare(&mut self, n: K, kind: Vk) -> P<u32> {
        let cur = self.ns - 1; let f = self.func_scope(); let own = cur == f; let f = if self.goes_out(n) { 0 } else { f }; let dup = |p: &Self| Err((format!("Identifier '{}' has already been declared", p.h.ktext(n)), p.tok.s)); if f == 0 && self.clashes(n) && (kind == Vk::Var || kind == Vk::Fn && own) { return dup(self); } let modfn = own && self.s.module && cur == 0;
        if kind == Vk::Var || (kind == Vk::Fn && own) {
            for i in (f..=cur).rev() { if let Some(v) = self.look(i, n) { let o = self.vars[v as usize].kind; if o.lexical() || (i > f && o == Vk::Fn) || modfn && (kind == Vk::Fn || o == Vk::Fn) { return dup(self); } if i == f { if kind == Vk::Fn { self.vars[v as usize].kind = if o == Vk::Param { o } else { Vk::Fn }; } for s in &mut self.scopes[f + 1..=cur] { s.thru.push(n); } return Ok(v); } } }
            for s in &mut self.scopes[f + 1..=cur] { s.thru.push(n); } return Ok(self.new_var(f, n, kind));
        }
        if let Some(v) = self.look(cur, n) { let o = self.vars[v as usize].kind; if kind == Vk::Param { self.dup = true; } if (kind == Vk::Param && self.fl & (STRICT | ARROW) == 0) || (kind == Vk::Fn && o == Vk::Fn && self.fl & STRICT == 0 && !self.odd && !self.scopes[cur].odd.contains(&n)) { return Ok(v); } return dup(self); }
        // `catch (e) { let e }`: el bloque va en su propio ámbito, pero choca con el del parámetro; y `{ { var x } let x }`, con lo que pasa por él
        if kind != Vk::Param && self.scopes[cur].thru.contains(&n) { return dup(self); } if kind != Vk::Param && cur > 0 && self.scopes[cur].catch && self.look(cur - 1, n).is_some() { return dup(self); } if kind == Vk::Fn && self.odd { self.scopes[cur].odd.push(n); }
        Ok(self.new_var(cur, n, kind))
    }
    /// En un `eval` los `var` son de quien lo llama (o globales), no de aquí.
    fn goes_out(&self, _n: K) -> bool { self.fl & (TOP | STRICT) == TOP && self.eye.is_some() }
    /// ¿Ese `var` de un `eval` choca con un `let` de quien lo llama?
    fn clashes(&self, n: K) -> bool { self.goes_out(n) && self.eye.as_ref().is_some_and(|e| e.s.clash.contains(&n)) }
    /// Las variables a la vista, cogidas por una función que nunca se llama: con ellas compila su texto un `eval(...)`.
    /// Aquí solo se apunta lo que no es una variable corriente; las demás se le añaden al cerrarse cada ámbito (ver `looked`).
    fn sight(&mut self, at: u32) -> Nid {
        let id = match self.cached(at * 2) { Some(id) => id, None => {
            let c = self.ctx; let mut l = vec![k::this]; if c & C_NOARGS == 0 { l.push(k::arguments); } if c & (C_NT | C_SC) != 0 { l.push(k::new_target); } if c & C_SP != 0 { l.push(k::home); } if c & C_SC != 0 { l.push(k::callee_); } if let Some(e) = &self.eye { for x in &e.env { if !l.contains(&x.0) { l.push(x.0); } } }
            let id = self.s.add_fn((at, at, at), NOK, self.fl & STRICT, 0, &l); self.s.by.borrow_mut().insert(at * 2, id); self.looks.push(Look { ids: vec![id], seen: l.iter().map(|k| (k.0, ())).collect(), par: self.inpar, done: false, s: Sight { ctx: c & (C_NT | C_SP | C_SC | C_NOARGS), ..Default::default() } }); id } };
        self.stub(id, at)
    }
    /// Se cierra un ámbito con algún `eval` dentro: lo que hay en él también lo ven, y todas las funciones que queden en medio.
    fn looked(&mut self, si: usize) {
        let (s0, func) = (self.scopes[si].s0, self.scopes[si].func); let names = self.scopes[si].names.clone(); let args = func && self.fl & (ARROW | TOP) == 0;
        for x in &mut self.looks[s0..] {
            let new: Vec<K> = names.iter().map(|n| n.0).filter(|n| x.seen.insert(n.0, ()).is_none()).collect(); for &id in &x.ids { self.s.add_free(id, &new); } if x.done { continue; }
            for &(n, v) in &names { let kind = self.vars[v as usize].kind; if matches!(kind, Vk::Catch | Vk::This | Vk::NewTarget | Vk::Home | Vk::Callee) || self.h.ktext(n).starts_with(['%', '#']) { continue; } if x.par || kind.lexical() || !func && kind == Vk::Fn { x.s.clash.push(n); } else if func { x.s.own.push(n); } }
            if args { if x.par { x.s.clash.push(k::arguments); } else { x.s.own.push(k::arguments); } }
        }
    }
    /// Se cierra una función: los `eval` que eran suyos ya saben dónde van sus `var`. Devuelve la variable oculta que hace falta.
    fn settle(&mut self, si: usize) -> Option<K> {
        let s0 = self.scopes[si].s0; if self.looks[s0..].iter().all(|x| x.done) { return None; } let top = self.fl & TOP != 0; let bag = if top { self.eye.as_ref().and_then(|e| e.s.bag) } else if self.fl & STRICT != 0 { None } else { Some(self.hidden('v', self.key)) };
        let e = if top { self.eye.as_ref().map(|e| e.s.clone()) } else { None }; for x in self.looks[s0..].iter_mut().filter(|x| !x.done) { x.done = true; x.s.bag = bag; if let Some(e) = &e { x.s.own.extend(&e.own); x.s.clash.extend(&e.clash); } self.s.sights.borrow_mut().insert(x.ids[0], x.s.clone()); } if top { None } else { bag }
    }
    /// Nombre de una variable que no se puede escribir. Ordenados por letras van del de fuera al de dentro.
    fn hidden(&mut self, c: char, at: u32) -> K { let n = format!("%{c}{:08x}{at:08x}", self.s.uid); self.h.atom(&n) }
    /// Los objetos de los `with` y de los `eval` que hay entre estos nombres, del de fuera al de dentro.
    pub fn bags(h: &Heap, l: impl Iterator<Item = K>) -> Vec<K> { let mut l: Vec<(String, K)> = l.map(|k| (h.ktext(k), k)).filter(|x| x.0.starts_with("%w") || x.0.starts_with("%v")).collect(); l.sort_by(|a, b| a.0[2..].cmp(&b.0[2..])); l.into_iter().map(|x| x.1).collect() }
    /// Un nombre usado. Dentro de un `with` se apuntan también sus objetos, para que las funciones de dentro los alcancen.
    fn refer(&mut self, name: K, p: u32) -> Nid { if name == k::await_ { self.awp = p + 1; } for i in 0..self.withs.len() { let name = self.withs[i]; let node = self.add(N::Id(name, NIL), p); self.refs.push(Ref { name, node, cap: false }); } let node = self.add(N::Id(name, NIL), p); self.refs.push(Ref { name, node, cap: false }); node }
    fn bind(&mut self, r: Ref, v: u32, sw: bool) { let p = self.n[r.node as usize].p; self.n[r.node as usize].k = N::Id(r.name, v); let x = &mut self.vars[v as usize]; if r.cap { x.cap = true; } else if p < x.dpos || (sw && x.kind.lexical()) { x.tdz = true; } }
    /// Cierra un ámbito: une cada uso con su variable; lo que no es de aquí pasa al de fuera.
    fn close(&mut self) -> u32 {
        let si = self.ns - 1; let (r0, sw) = (self.scopes[si].r0, self.scopes[si].sw);
        if !self.scopes[si].names.is_empty() { let mut w = r0; for i in r0..self.refs.len() { let r = self.refs[i]; match self.look(si, r.name) { Some(v) => self.bind(r, v, sw), None => { self.refs[w] = r; w += 1; } } } self.refs.truncate(w); }
        if self.looks.len() > self.scopes[si].s0 { self.looked(si); } self.ns -= 1; let s = &self.scopes[si]; if s.names.is_empty() && s.fns.is_empty() { return NIL; }
        let a = self.ls.len() as u32; self.ls.extend(s.names.iter().map(|x| x.1)); let b = self.ls.len() as u32; self.ls.extend_from_slice(&s.fns); self.scs.push((L { s: a, n: b - a }, L { s: b, n: self.ls.len() as u32 - b })); self.scs.len() as u32 - 1
    }
    fn close_fn(&mut self, name: K) -> u32 {
        let si = self.ns - 1; let r0 = self.scopes[si].r0;
        if self.fl & TOP != 0 {   // las variables de arriba son globales (o del módulo): se buscan por nombre
            if self.looks.len() > self.scopes[si].s0 { if self.fl & MODULE != 0 { self.looked(si); } self.settle(si); } if self.fl & MODULE != 0 { self.m.env = self.scopes[si].names.iter().map(|x| (x.0, self.vars[x.1 as usize].kind)).collect(); for i in 0..self.m.env.len() { let name = self.m.env[i].0; self.refer(name, 0); } }
        } else if self.fl & ARROW == 0 {
            if let Some(v) = self.look(si, k::arguments) && self.vars[v as usize].kind == Vk::Var { self.vars[v as usize].kind = Vk::Args; }   // `var arguments` no quita el de verdad
            for (n, kind) in [(k::this, Vk::This), (k::arguments, Vk::Args), (k::new_target, Vk::NewTarget), (k::home, Vk::Home), (k::callee_, Vk::Callee)] { if self.look(si, n).is_none() && self.refs[r0..].iter().any(|r| r.name == n) { let v = self.new_var(si, n, kind); if kind == Vk::This && self.fl & DERIVED != 0 { self.vars[v as usize].tdz = true; } } }
        }
        if self.fl & NAMED != 0 && self.look(si, name).is_none() && (self.looks.len() > self.scopes[si].s0 || self.refs[r0..].iter().any(|r| r.name == name)) { self.new_var(si, name, Vk::Callee); }
        let sc = if self.fl & TOP == 0 { let sc = self.close(); self.bag = self.settle(si); sc } else { self.ns -= 1; let a = self.ls.len() as u32; self.ls.extend(self.scopes[si].names.iter().map(|x| x.1)); let b = self.ls.len() as u32; self.ls.extend_from_slice(&self.scopes[si].fns); self.scs.push((L { s: a, n: b - a }, L { s: b, n: self.ls.len() as u32 - b })); self.scs.len() as u32 - 1 };
        self.free.clear(); let mut seen: Map<u32, ()> = Map::default(); let big = self.refs.len() - r0 > 16;
        for i in r0..self.refs.len() { let n = self.refs[i].name; if big { if seen.insert(n.0, ()).is_none() { self.free.push(n); } } else if !self.free.contains(&n) { self.free.push(n); } } self.refs.truncate(r0); sc
    }

    // ---------- funciones ----------
    fn cached(&self, key: u32) -> Option<u32> { if self.again { self.s.by.borrow().get(&key).copied() } else { None } }
    fn stub(&mut self, id: u32, p: u32) -> Nid {
        let free = self.s.free(id); let t = self.tmp.len(); for &name in free.iter() { let node = self.add(N::Id(name, NIL), p); self.refs.push(Ref { name, node, cap: true }); self.tmp.push(node); } let l = self.list(t); self.add(N::Fn(id, l), p)
    }
    /// Se salta una función que ya se leyó en la primera pasada.
    fn skip(&mut self, id: u32, p: u32) -> P<Nid> { let e = self.s.fns.borrow()[id as usize].end; self.pos = e as usize; self.tok.e = e; self.tok.t = T::Eof; self.next()?; Ok(self.stub(id, p)) }
    /// Lee una función. `ps` es donde empiezan los parámetros; con `cover` ya se leyeron como si fueran una expresión.
    fn func(&mut self, start: u32, key: u32, fl: u16, name: K, cover: Option<(L, usize, [usize; 6])>) -> P<Nid> {
        if cover.is_none() { if let Some(id) = self.cached(key) { return self.skip(id, start); } } self.guard()?;
        let ps = if cover.is_some() { start } else { self.tok.s }; let marks = cover.map_or(self.marks(), |c| c.2); let sk = std::mem::replace(&mut self.key, key); let (sf, si, sc) = (self.fl, self.no_in, if cover.is_some() && self.cover >= start { NIL } else { self.cover }); self.cover = NIL; self.fl = fl | sf & STRICT; self.no_in = false;
        let held = (self.ctx, self.inpar, self.dup, std::mem::take(&mut self.labels), self.loops, self.breaks); self.loops = 0; self.breaks = 0; self.dup = false; self.inpar = false; self.lp = self.tok.s;
        self.ctx = if fl & ARROW != 0 { held.0 } else { C_NT | if fl & METHOD != 0 { C_SP } else { 0 } | if fl & (CTOR | DERIVED) == CTOR | DERIVED { C_SC } else { 0 } | if fl & (FIELD | SBLOCK) != 0 { C_NOARGS } else { 0 } | if fl & SBLOCK != 0 { C_NOAWAIT } else { 0 } };
        let ast = self.fn_rest(cover.map(|c| (c.0, c.1, c.2[4])), name)?; let fl = self.fl; self.key = sk; (self.ctx, self.inpar, self.dup, self.labels, self.loops, self.breaks) = held; self.fl = sf; self.no_in = si; self.cover = sc;
        let ps = if cover.is_some() && fl & ASYNC != 0 { ps + 5 } else { ps };
        self.n.truncate(marks[0]); self.ls.truncate(marks[1]); self.vars.truncate(marks[2]); self.scs.truncate(marks[3]);
        let id = self.s.add_fn((start, ps, self.pe), name, fl, ast.len, &self.free); self.s.by.borrow_mut().insert(key, id);
        if self.looks.len() > marks[4] { if let Some(w) = self.bag.take() { self.s.bags.borrow_mut().insert(id, w); for i in marks[5] as u32..id { self.s.add_free(i, &[w]); } } for x in &mut self.looks[marks[4]..] { x.ids.push(id); } } Ok(self.stub(id, start))
    }
    /// Parámetros y cuerpo. `self.fl` ya son las marcas de esta función.
    fn fn_rest(&mut self, cover: Option<(L, usize, usize)>, name: K) -> P<FnAst> {
        self.open(true); let pi = self.ns - 1; if let Some((_, r0, s0)) = cover { self.scopes[pi].r0 = r0; self.scopes[pi].s0 = s0; for x in &mut self.looks[s0..] { x.par = true; } } let bag = self.s.bags.borrow().get(&self.cur).copied(); let mut a = FnAst { params: L::default(), body: L::default(), sc: NIL, len: 0, simple: true, inner: NIL, copy: L::default(), bag: NIL }; let t = self.tmp.len(); let mut open = true; if let Some(w) = bag { a.bag = self.new_var(pi, w, Vk::Let); self.vars[a.bag as usize].dpos = 0; self.withs.push(w); }
        if let Some((l, ..)) = cover { self.strictly = true; for i in self.l(l) { let p = self.ls[i]; let p = self.to_pat(p)?; self.param(p, &mut a, &mut open)?; } self.strictly = false; }
        else if self.fl & (FIELD | SBLOCK) != 0 {}
        else if self.fl & ARROW != 0 && self.tok.t == T::Id { let p = self.binding(Vk::Param)?; self.tmp.push(p); a.len = 1; }
        else { self.need(p!("("))?; self.inpar = true; while !self.tok.p(p!(")")) { let p = if self.eat(p!("..."))? { let s = self.tok.s; let b = self.binding(Vk::Param)?; self.add(N::Rest(b), s) } else { self.bind_def(Vk::Param)? }; self.count(p, &mut a, &mut open); self.tmp.push(p); if matches!(self.n[p as usize].k, N::Rest(_)) || !self.eat(p!(","))? { break; } } self.inpar = false; self.need(p!(")"))?; }
        if self.fl & ACCESSOR != 0 && !(match a.len as usize { _ if self.getter => self.tmp.len() == t, _ => self.tmp.len() == t + 1 && !matches!(self.n[self.tmp[t] as usize].k, N::Rest(_)) }) { return self.err(if self.getter { "Getter must not have any formal parameters." } else { "Setter must have exactly one formal parameter." }); }
        a.params = self.list(t); let split = !a.simple && self.l(a.params).any(|i| self.exprs(self.ls[i]));
        // los parámetros con expresiones no se pueden mirar unos a otros antes de tiempo, y el cuerpo lleva sus propias variables
        if split { for i in self.l(a.params) { let e = if i + 1 < self.l(a.params).end { self.n[self.ls[i + 1] as usize].p } else { self.tok.s }; self.ready(self.ls[i], e); } } if self.fl & ARROW != 0 { self.need(p!("=>"))?; }
        if self.dup && (!a.simple || self.fl & (STRICT | ARROW | METHOD) != 0) { return self.err("Duplicate parameter name not allowed in this context"); } if self.fl & FIELD != 0 || (self.fl & ARROW != 0 && !self.tok.p(p!("{"))) { self.fl |= EXPR; if split { self.open(true); } let e = self.assign()?; self.no_cover()?; if self.fl & FIELD != 0 { self.name_it(e, name); } self.tmp.push(e); a.body = self.list(t); }
        else {
            if !self.tok.p(p!("{")) { return self.unexp(); } self.next()?; let was = self.fl; self.directives()?; if (self.fl ^ was) & STRICT != 0 { if self.dup { return self.err("Duplicate parameter name not allowed in this context"); } self.strict_names(name)?; } if self.fl & STRICT != 0 && !a.simple && self.own_strict { return self.err("Illegal 'use strict' directive in function with non-simple parameter list"); } if split { self.open(true); self.scopes[pi + 1].catch = true; } while !self.tok.p(p!("}")) { let s = self.stmt()?; self.tmp.push(s); } let l = self.list(t); a.body = self.guarded(l); if split { self.split(&mut a, pi); }
            // El `}` de una función no se lee con las reglas de fuera hasta haber cerrado su ámbito
            self.pe = self.tok.e; let e = self.tok.e; a.sc = self.close_fn(name); self.next()?; self.pe = e; return Ok(a);
        }
        let e = self.pe; if split { self.split(&mut a, pi); } a.sc = self.close_fn(name); self.pe = e; Ok(a)
    }
    /// ¿Lleva este parámetro alguna expresión (un valor de repuesto o una clave calculada)?
    fn exprs(&self, p: Nid) -> bool { match self.n[p as usize].k { N::PDef(..) => true, N::Rest(t) => self.exprs(t), N::PArr(l) => self.l(l).any(|i| self.exprs(self.ls[i])), N::PObj(l) => self.l(l).any(|i| match self.n[self.ls[i] as usize].k { N::Prop { val, comp, .. } => comp || self.exprs(val), _ => self.exprs(self.ls[i]) }), _ => false } }
    /// Las variables de un parámetro tienen valor a partir de `e`.
    fn ready(&mut self, p: Nid, e: u32) { match self.n[p as usize].k { N::Id(_, v) => if let Some(x) = self.vars.get_mut(v as usize) { x.dpos = e; }, N::PDef(t, _) | N::Rest(t) => self.ready(t, e), N::PArr(l) => for i in self.l(l) { self.ready(self.ls[i], e); }, N::PObj(l) => for i in self.l(l) { match self.n[self.ls[i] as usize].k { N::Prop { val, .. } => self.ready(val, e), _ => self.ready(self.ls[i], e) } }, _ => {} } }
    /// Cierra el ámbito del cuerpo, que va aparte del de los parámetros: un `var` con el nombre de uno empieza valiendo lo que él.
    fn split(&mut self, a: &mut FnAst, pi: usize) {
        let l: Vec<(K, u32)> = self.scopes[pi + 1].names.iter().copied().filter(|&(n, v)| self.vars[v as usize].kind == Vk::Var && (self.look(pi, n).is_some() || n == k::arguments && self.fl & ARROW == 0)).collect(); a.inner = self.close();
        let t = self.tmp.len(); let p = self.tok.s; for (n, v) in l { let x = self.refer(n, p); let y = self.add(N::Id(n, v), p); self.tmp.push(x); self.tmp.push(y); } a.copy = self.list(t);
    }
    fn count(&mut self, p: Nid, a: &mut FnAst, open: &mut bool) { match self.n[p as usize].k { N::Id(..) => if *open { a.len += 1; }, N::PDef(..) | N::Rest(_) => { *open = false; a.simple = false; } _ => { a.simple = false; if *open { a.len += 1; } } } }
    fn param(&mut self, p: Nid, a: &mut FnAst, open: &mut bool) -> P<()> { self.count(p, a, open); self.declare_pat(p, Vk::Param)?; self.tmp.push(p); Ok(()) }
    /// Una función que se pone estricta a sí misma: su nombre y sus parámetros también tienen que valer.
    fn strict_names(&mut self, name: K) -> P<()> { let bad = |p: &Self, n: K| matches!(n, k::eval | k::arguments) || !p.nameable(n, STRICT) && n != k::await_; let i = self.ns - 1; if (name != NOK && self.fl & (METHOD | ARROW | FIELD) == 0 && bad(self, name)) || self.scopes[i].names.iter().any(|x| bad(self, x.0)) { return self.err("Unexpected eval, arguments or reserved word in strict mode"); } Ok(()) }
    fn directives(&mut self) -> P<()> {
        self.own_strict = false; let mut oct = false; let s = self.save(); while self.tok.t == T::Str { let t = self.tok; self.next()?; if !(self.tok.p(p!(";")) || self.tok.p(p!("}")) || self.tok.nl || self.tok.t == T::Eof) { break; } oct |= t.raw == 1; if t.v == k::use_strict.0 && !t.esc { self.fl |= STRICT; self.own_strict = true; } if oct && self.own_strict { return self.err("Octal escape sequences are not allowed in strict mode."); } if self.tok.p(p!(";")) { self.next()?; } } self.back(s); Ok(())
    }
    /// Programa entero (primera pasada).
    pub fn program(&mut self) -> P<FnAst> {
        self.fl = TOP | if self.s.module { MODULE | STRICT | ASYNC } else { 0 }; self.open(true); if self.eye.as_ref().is_some_and(|e| e.strict) { self.fl |= STRICT; } if let Some(e) = &self.eye { self.ctx = e.s.ctx; self.withs = Self::bags(self.h, e.env.iter().map(|x| x.0)); if let Some(w) = e.s.bag { self.refer(w, 0); } } self.next()?; self.directives()?; if self.eye.is_some() { self.open(true); } let t = self.tmp.len(); while self.tok.t != T::Eof { let s = self.stmt()?; self.tmp.push(s); } let body = self.list(t); let body = self.guarded(body); if self.eye.is_some() { let sc = self.close(); self.eye.as_mut().unwrap().sc = sc; }
        if self.s.module && !self.m.tla { self.fl &= !ASYNC; } let sc = self.close_fn(NOK); Ok(FnAst { params: L::default(), body, sc, len: 0, simple: true, inner: NIL, copy: L::default(), bag: NIL })
    }
    /// Segunda lectura de una función concreta.
    pub fn one(&mut self, id: u32) -> P<FnAst> {
        self.cur = id;         let (ps, fl, name) = { let f = &self.s.fns.borrow()[id as usize]; (f.ps, f.fl, f.name) }; self.pos = ps as usize; self.tok.nl = true; self.tok.e = 1; self.fl = fl & !EXPR; self.ctx = C_NT | C_SP | C_SC; self.getter = self.src[self.s.fns.borrow()[id as usize].start as usize..].starts_with(b"get") || self.src[self.s.fns.borrow()[id as usize].start as usize..ps as usize].windows(3).any(|w| w == b"get") && fl & ACCESSOR != 0 && self.src[ps as usize + 1..].iter().find(|c| !c.is_ascii_whitespace()) == Some(&b')'); self.next()?; self.fn_rest(None, name)
    }
    /// Nombre de una función o clase anónima: el de la variable o propiedad donde se guarda.
    fn name_it(&mut self, v: Nid, name: K) { if v == NIL { return; } match self.n[v as usize].k { N::Fn(id, _) => { let f = &mut self.s.fns.borrow_mut()[id as usize]; if f.name == NOK { f.name = name; } } N::Class { sc, name: NOK, sup, ctor, mem } => { self.n[v as usize].k = N::Class { sc, name, sup, ctor, mem }; self.name_it(ctor, name); } N::Paren(x) if !matches!(self.n[x as usize].k, N::Seq(_)) => self.name_it(x, name), _ => {} } }

    // ---------- patrones ----------
    fn binding(&mut self, kind: Vk) -> P<Nid> {
        let s = self.tok.s; self.guard()?;
        if self.eat(p!("["))? { let t = self.tmp.len(); while !self.tok.p(p!("]")) { let e = if self.tok.p(p!(",")) { self.add(N::Hole, s) } else if self.eat(p!("..."))? { let b = self.binding(kind)?; self.add(N::Rest(b), s) } else { self.bind_def(kind)? }; self.tmp.push(e); if !self.tok.p(p!("]")) { if matches!(self.n[e as usize].k, N::Rest(_)) { return self.err("Rest element must be last element"); } self.need(p!(","))?; } } self.next()?; let l = self.list(t); return Ok(self.add(N::PArr(l), s)); }
        if self.eat(p!("{"))? {
            let t = self.tmp.len();
            while !self.tok.p(p!("}")) {
                let s = self.tok.s; if self.eat(p!("..."))? { if !self.bindable() { return self.unexp(); } let b = self.binding(kind)?; let r = self.add(N::Rest(b), s); self.tmp.push(r); if !self.tok.p(p!("}")) { return self.err("Rest element must be last element"); } } else {
                    if self.tok.t == T::Priv { return self.unexp(); } let short = self.bindable(); let nm = self.tok.v; let (key, comp) = self.prop_key()?;
                    let val = if self.eat(p!(":"))? { self.bind_def(kind)? } else if short { let v = self.bound(K(nm), kind, s)?; if self.eat(p!("="))? { let d = self.assign_in()?; self.name_it(d, K(nm)); self.add(N::PDef(v, d), s) } else { v } } else { return self.unexp() }; let p = self.add(N::Prop { key, val, kind: 0, comp }, s); self.tmp.push(p);
                }
                if !self.tok.p(p!("}")) { self.need(p!(","))?; }
            }
            self.next()?; let l = self.list(t); return Ok(self.add(N::PObj(l), s));
        }
        if !self.bindable() { return self.unexp(); } let n = K(self.tok.v); self.next()?; self.bound(n, kind, s)
    }
    fn assign_in(&mut self) -> P<Nid> { let i = std::mem::replace(&mut self.no_in, false); let r = self.assign(); self.no_in = i; r }
    fn bind_def(&mut self, kind: Vk) -> P<Nid> { let s = self.tok.s; let b = self.binding(kind)?; if self.eat(p!("="))? { let d = self.assign_in()?; if let N::Id(n, _) = self.n[b as usize].k { self.name_it(d, n); } return Ok(self.add(N::PDef(b, d), s)); } Ok(b) }
    fn bound(&mut self, n: K, kind: Vk, s: u32) -> P<Nid> { if n == k::await_ { self.awp = s + 1; } if self.fl & STRICT != 0 && (n == k::eval || n == k::arguments) { return self.err("Unexpected eval or arguments in strict mode"); } if n == k::let_ && kind.lexical() { return self.err("let is disallowed as a lexically bound name"); } let v = self.declare(n, kind)?; let top = self.fl & TOP != 0 && self.look(0, n) == Some(v); if kind == Vk::Var { if let Some(c) = (self.func_scope()..self.ns).rev().find_map(|i| self.look(i, n).filter(|&c| self.vars[c as usize].kind == Vk::Catch)) { return Ok(self.add(N::Id(n, c), s)); } } if top && self.eye.is_some() { return Ok(self.refer(n, s)); } Ok(self.add(N::Id(n, if top { NIL } else { v }), s)) }
    fn declare_pat(&mut self, p: Nid, kind: Vk) -> P<()> {
        match self.n[p as usize].k {
            N::Id(n, _) => { let v = self.declare(n, kind)?; self.n[p as usize].k = N::Id(n, v); }
            N::PDef(t, _) | N::Rest(t) => self.declare_pat(t, kind)?, N::PArr(l) => for i in self.l(l) { let e = self.ls[i]; self.declare_pat(e, kind)?; }, N::PObj(l) => for i in self.l(l) { let e = self.ls[i]; match self.n[e as usize].k { N::Prop { val, .. } => self.declare_pat(val, kind)?, _ => self.declare_pat(e, kind)? } }, N::Hole => {} _ => return self.err("Parámetro no válido"),
        } Ok(())
    }
    /// Convierte una expresión ya leída en destino de asignación.
    fn to_pat(&mut self, e: Nid) -> P<Nid> {
        self.guard()?; let Node { k: x, p } = self.n[e as usize]; if self.cover != NIL && self.cover >= p { self.cover = NIL; }
        match x {
            N::Id(n, _) => if self.fl & STRICT != 0 && (n == k::eval || n == k::arguments) || n == k::this || n == k::new_target { return Err(("Invalid assignment target".into(), p)); }, N::Dot(_, _, false) | N::Idx(_, _, false) | N::Priv(_, _, false) | N::SupDot(..) | N::SupIdx(..) | N::Hole | N::PArr(_) | N::PObj(_) | N::PDef(..) | N::Rest(_) => {}
            N::Paren(i) if !self.strictly && matches!(self.n[i as usize].k, N::Id(..) | N::Dot(..) | N::Idx(..) | N::Priv(..) | N::SupDot(..) | N::SupIdx(..) | N::Paren(_)) => return self.to_pat(i), N::Call(_, _, false) if self.fl & STRICT == 0 && !self.strictly && self.calls => {}
            N::Arr(l) => { let r = self.l(l); for i in r.clone() { let q = self.ls[i]; if matches!(self.n[q as usize].k, N::Spread(x) if i + 1 < r.end || matches!(self.n[x as usize].k, N::Asg(..))) || i + 1 == r.end && matches!(self.n[q as usize].k, N::Spread(_)) && self.trail.contains(&p) { return Err(("Rest element must be last element".into(), p)); } let q = self.to_pat(q)?; self.ls[i] = q; } self.n[e as usize].k = N::PArr(l); }
            N::Obj(l) => { for i in self.l(l) { let q = self.ls[i]; match self.n[q as usize].k { N::Prop { key, val, kind: 0 | 5 | 6, comp } => { let val = self.to_pat(val)?; self.n[q as usize].k = N::Prop { key, val, kind: 0, comp }; } N::Prop { val, kind: 4, .. } => { if i + 1 < self.l(l).end || self.trail.contains(&p) || matches!(self.n[val as usize].k, N::Arr(_) | N::Obj(_) | N::Asg(..)) { return Err(("`...` must be followed by an assignable reference in assignment contexts".into(), p)); } let t = self.to_pat(val)?; self.n[q as usize].k = N::Rest(t); } _ => return Err(("Invalid destructuring assignment target".into(), p)) } } self.n[e as usize].k = N::PObj(l); }
            N::Asg(p!("="), t, v) => { let t = self.to_pat(t)?; self.n[e as usize].k = N::PDef(t, v); } N::Spread(t) => { let t = self.to_pat(t)?; self.n[e as usize].k = N::Rest(t); }
            _ => return Err(("Invalid assignment target".into(), p)),
        } Ok(e)
    }
    fn no_cover(&mut self) -> P<()> { if self.cover != NIL { return Err(("Invalid shorthand property initializer".into(), self.cover)); } Ok(()) }

    // ---------- expresiones ----------
    pub fn expr(&mut self) -> P<Nid> { let s = self.tok.s; let e = self.assign()?; if !self.tok.p(p!(",")) { self.no_cover()?; return Ok(e); } let t = self.tmp.len(); self.tmp.push(e); while self.eat(p!(","))? { let e = self.assign()?; self.tmp.push(e); } self.no_cover()?; let l = self.list(t); Ok(self.add(N::Seq(l), s)) }
    fn expr_in(&mut self) -> P<Nid> { let i = std::mem::replace(&mut self.no_in, false); let r = self.expr(); self.no_in = i; r }
    fn assign(&mut self) -> P<Nid> {
        self.guard()?; let t = self.tok;
        if t.t == T::Id || t.p(p!("(")) {
            if let Some(id) = self.cached(t.s * 2) { return self.skip(id, t.s); }
            if t.w(k::yield_) && self.fl & GEN != 0 { if self.inpar { return self.err("Yield expression not allowed in formal parameter"); } self.next()?; let star = !self.tok.nl && self.eat(p!("*"))?; let e = if star || !(self.tok.nl || self.tok.t == T::Eof || [p!(")"), p!("]"), p!("}"), p!(","), p!(";"), p!(":")].iter().any(|&c| self.tok.p(c)) || self.tok.w(k::in_) || self.tok.w(k::of)) { self.assign()? } else { NIL }; return Ok(self.add(N::Yield(e, star), t.s)); }
            if t.w(k::async_) { let x = self.peek()?; if x.name() && !x.nl && !(x.v == k::of.0 && self.for_head) { let sv = self.save(); let (m, r0) = (self.marks(), self.refs.len()); self.next()?; let e = self.refer(K(self.tok.v), self.tok.s); let aw = self.tok.v == k::await_.0; self.next()?; if self.tok.p(p!("=>")) && !self.tok.nl { if aw { return self.err("Unexpected reserved word"); } let i = self.tmp.len(); self.tmp.push(e); let l = self.list(i); return self.func(t.s, t.s * 2, ARROW | ASYNC, NOK, Some((l, r0, m))); } self.back(sv); self.refs.truncate(r0); } }
        }
        let (m, r0) = (self.marks(), self.refs.len()); let e = self.cond()?;
        if self.tok.p(p!("=>")) && !self.tok.nl {
            let i = self.tmp.len(); let mut fl = ARROW;
            let near = !self.broken(t.s as usize + 5); let l = match self.n[e as usize].k { N::Id(n, _) if n.0 > heap::LAST_KW => { self.tmp.push(e); self.list(i) } N::Params(l) => l, N::Paren(x) => match self.n[x as usize].k { N::Seq(l) => l, _ => { self.tmp.push(x); self.list(i) } }, N::Call(f, l, false) if matches!(self.n[f as usize].k, N::Id(k::async_, _)) && self.src[t.s as usize..].starts_with(b"async") && near => { fl |= ASYNC; l } _ => return self.unexp() };
            if self.n[m[0]..].iter().any(|n| matches!(n.k, N::Yield(..) | N::Await(_))) || (fl & ASYNC != 0 || self.ctx & C_NOAWAIT != 0) && self.awp > t.s || fl & ASYNC != 0 && self.trail.contains(&(NIL - l.s)) { return self.err("Yield or await expression not allowed in formal parameter"); }
            return self.func(t.s, t.s * 2, fl, NOK, Some((l, r0, m)));
        }
        if matches!(self.n[e as usize].k, N::Params(_)) { return self.unexp(); }
        if self.tok.t == T::P && (self.tok.v == p!("=") || (self.tok.v >> (8 * (self.tok.e - self.tok.s - 1)) == b'=' as u32 && !matches!(self.tok.v, p!("==") | p!("===") | p!("!=") | p!("!==") | p!("<=") | p!(">=")))) {
            let op = self.tok.v; let bare = matches!(self.n[e as usize].k, N::Id(..)); let target = if op == p!("=") { self.calls = matches!(self.n[e as usize].k, N::Call(..)); let r = self.to_pat(e); self.calls = false; r? } else { match self.n[e as usize].k { N::Arr(_) | N::Obj(_) => return Err(("Invalid left-hand side in assignment".into(), t.s)), _ => { self.calls = !matches!(op, p!("&&=") | p!("||=") | p!("??=")); let r = self.to_pat(e); self.calls = false; r? } } };
            self.next()?; let cv = std::mem::replace(&mut self.cover, NIL); let v = self.assign()?; self.no_cover()?; self.cover = cv; if let N::Id(n, _) = self.n[target as usize].k && bare { self.name_it(v, n); } return Ok(self.add(N::Asg(op, target, v), t.s));
        }
        Ok(e)
    }
    /// ¿Hay un salto de línea entre `i` y la siguiente pieza?
    fn broken(&mut self, i: usize) -> bool { let p = std::mem::replace(&mut self.pos, i); let r = self.space().unwrap_or(false); self.pos = p; r }
    fn marks(&self) -> [usize; 6] { [self.n.len(), self.ls.len(), self.vars.len(), self.scs.len(), self.looks.len(), self.s.fns.borrow().len()] }
    fn cond(&mut self) -> P<Nid> { let s = self.tok.s; let c = self.binary(1)?; if !self.eat(p!("?"))? { return Ok(c); } let a = self.assign_in()?; self.need(p!(":"))?; let b = self.assign()?; Ok(self.add(N::Cond(c, a, b), s)) }
    fn binary(&mut self, min: u8) -> P<Nid> {
        let s = self.tok.s; let un = matches!(self.tok.t, T::P) && matches!(self.tok.v, p!("-") | p!("+") | p!("~") | p!("!")) || self.tok.w(k::typeof_) || self.tok.w(k::void) || self.tok.w(k::delete) || self.tok.w(k::await_) && self.awaits(); let mut first = true; let mut a = if self.tok.t == T::Priv { if min > 8 { return self.unexp(); } let n = self.refer(K(self.tok.v), s); self.next()?; if !self.tok.w(k::in_) || self.no_in { return self.unexp(); } self.next()?; let b = self.binary(9)?; self.add(N::PrivIn(n, b), s) } else { self.unary()? };
        loop {
            let op = if self.tok.t == T::P { self.tok.v } else if self.tok.w(k::in_) && !self.no_in { p!("in") } else if self.tok.w(k::instanceof) { p!("inst") } else { 0 }; let pr = prec(op); if pr == 0 || pr < min { return Ok(a); }
            if pr == 12 && un && first { return self.unexp(); } first = false; let at = self.tok.s; self.next()?; let b = self.binary(if pr == 12 { 12 } else { pr + 1 })?; if pr <= 3 && [a, b].iter().any(|&x| matches!(self.n[x as usize].k, N::Logic(o, ..) if (o == p!("??")) != (op == p!("??")))) { return self.unexp(); } a = self.add(if pr <= 3 { N::Logic(op, a, b) } else { N::Bin(op, a, b) }, if pr <= 3 { s } else { at });
        }
    }
    fn unary(&mut self) -> P<Nid> {
        let t = self.tok; let op = if t.t == T::P { match t.v { p!("!") | p!("-") | p!("+") | p!("~") => t.v, p!("++") | p!("--") => { self.guard()?; self.next()?; let e = self.unary()?; let e = self.simple(e)?; return Ok(self.add(N::Upd { inc: t.v == p!("++"), pre: true, t: e }, t.s)); } _ => 0 } } else if t.w(k::typeof_) { p!("type") } else if t.w(k::void) { p!("void") } else if t.w(k::delete) { p!("del") } else { 0 };
        if op != 0 { self.guard()?; self.next()?; let e = self.unary()?; if let (p!("-"), N::Num(n)) = (op, self.n[e as usize].k) { return Ok(self.add(N::Num(-n), t.s)); } if op == p!("del") && self.fl & STRICT != 0 && matches!(self.n[self.bare(e) as usize].k, N::Id(n, _) if n != k::this && n != k::new_target) { return self.err("Delete of an unqualified identifier in strict mode."); } if op == p!("del") && matches!(self.n[self.bare(e) as usize].k, N::Priv(..)) { return self.err("Private fields can not be deleted"); } return Ok(self.add(N::Un(op, e), t.s)); }
        if t.w(k::await_) && self.awaits() { if self.inpar { return self.err("Illegal await-expression in formal parameters of async function"); } self.guard()?; self.next()?; let e = self.unary()?; if self.fl & TOP != 0 { self.m.tla = true; } return Ok(self.add(N::Await(e), t.s)); }
        let e = self.postfix()?; if !self.tok.nl && (self.tok.p(p!("++")) || self.tok.p(p!("--"))) { let inc = self.tok.p(p!("++")); let e = self.simple(e)?; self.next()?; return Ok(self.add(N::Upd { inc, pre: false, t: e }, t.s)); } Ok(e)
    }
    /// Sin los paréntesis ni el `?.` que lo envuelven.
    fn bare(&self, mut e: Nid) -> Nid { while let N::Paren(x) | N::Chain(x) = self.n[e as usize].k { e = x; } e }
    /// El nombre que hay dentro de unos paréntesis; si no es un nombre, lo mismo que llega.
    pub fn bare_id(&self, e: Nid) -> Nid { let mut x = e; while let N::Paren(y) = self.n[x as usize].k { x = y; } if matches!(self.n[x as usize].k, N::Id(..)) { x } else { e } }
    fn simple(&mut self, e: Nid) -> P<Nid> { if matches!(self.n[e as usize].k, N::Arr(_) | N::Obj(_)) { return self.err("Invalid left-hand side expression"); } self.calls = true; let r = self.to_pat(e); self.calls = false; r }
    fn args(&mut self) -> P<L> { let mut more = false; let i = std::mem::replace(&mut self.no_in, false); self.next()?; let t = self.tmp.len(); while !self.tok.p(p!(")")) { let s = self.tok.s; let e = if self.eat(p!("..."))? { let e = self.assign()?; self.add(N::Spread(e), s) } else { self.assign()? }; self.tmp.push(e); if !self.tok.p(p!(")")) { self.need(p!(","))?; } more = matches!(self.n[e as usize].k, N::Spread(_)) && self.src[..self.tok.s as usize].trim_ascii_end().ends_with(b","); } self.no_in = i; self.next()?; let l = self.list(t); if more { self.trail.push(NIL - l.s); } Ok(l) }
    fn prop_name(&mut self) -> P<K> { if self.tok.t != T::Id { return self.unexp(); } let k = K(self.tok.v); self.next()?; Ok(k) }
    fn postfix(&mut self) -> P<Nid> {
        let s = self.tok.s; let mut e = if self.tok.w(k::new) { self.new_expr()? } else { self.primary()? }; let mut chain = false; if matches!(self.n[e as usize].k, N::Params(_)) { return Ok(e); }
        loop {
            let t = self.tok; if t.t == T::Tpl { if chain { return self.unexp(); } e = self.tagged(e)?; continue; } if t.t != T::P { break; }
            match t.v {
                p!(".") => { self.next()?; if self.tok.t == T::Priv { let n = self.refer(K(self.tok.v), self.tok.s); self.next()?; e = self.add(N::Priv(e, n, false), t.s); } else { let at = self.tok.s; let k = self.prop_name()?; e = self.add(N::Dot(e, k, false), at); } }
                p!("?.") => { chain = true; self.next()?; if self.tok.p(p!("(")) { let l = self.args()?; e = self.add(N::Call(e, l, true), t.s); } else if self.eat(p!("["))? { let i = self.expr_in()?; self.need(p!("]"))?; e = self.add(N::Idx(e, i, true), t.s); } else if self.tok.t == T::Priv { let n = self.refer(K(self.tok.v), self.tok.s); self.next()?; e = self.add(N::Priv(e, n, true), t.s); } else { let k = self.prop_name()?; e = self.add(N::Dot(e, k, true), t.s); } }
                p!("[") => { self.next()?; let i = self.expr_in()?; self.need(p!("]"))?; e = self.add(N::Idx(e, i, false), t.s); }
                p!("(") => { if !chain && matches!(self.n[e as usize].k, N::Id(k::eval, _)) { let i = self.sight(t.s); let l = self.args()?; e = self.add(N::Eval(e, i, l), s); continue; } let l = self.args()?; e = self.add(N::Call(e, l, false), if self.n[e as usize].p > s { self.n[e as usize].p } else { t.s }); if self.tok.p(p!("=>")) { break; } }
                _ => break,
            }
        }
        if chain { e = self.add(N::Chain(e), s); } Ok(e)
    }
    fn new_expr(&mut self) -> P<Nid> {
        let s = self.tok.s; self.guard()?; self.next()?; if self.eat(p!("."))? { if !self.tok.w(k::target) { return self.unexp(); } if self.ctx & C_NT == 0 { return self.err("new.target expression is not allowed here"); } self.next()?; return Ok(self.refer(k::new_target, s)); }
        let mut e = if self.tok.w(k::new) { self.new_expr()? } else if self.tok.w(k::import) { return self.unexp() } else { self.primary()? };
        loop {
            let t = self.tok; if t.t == T::Tpl { e = self.tagged(e)?; continue; } if t.p(p!(".")) { self.next()?; if self.tok.t == T::Priv { let n = self.refer(K(self.tok.v), self.tok.s); self.next()?; e = self.add(N::Priv(e, n, false), t.s); } else { let k = self.prop_name()?; e = self.add(N::Dot(e, k, false), t.s); } continue; }
            if t.p(p!("[")) { self.next()?; let i = self.expr_in()?; self.need(p!("]"))?; e = self.add(N::Idx(e, i, false), t.s); continue; } if t.p(p!("?.")) { return self.err("Invalid optional chain from new expression"); } break;
        }
        let l = if self.tok.p(p!("(")) { self.args()? } else { L::default() }; Ok(self.add(N::New(e, l), s))
    }
    fn tpl_next(&mut self) -> P<()> { if !self.tok.p(p!("}")) { return self.unexp(); } self.pos = self.tok.s as usize + 1; let mut t = self.tok; t.esc = false; self.template(&mut t)?; t.e = self.pos as u32; self.tok = t; Ok(()) }
    fn tagged(&mut self, tag: Nid) -> P<Nid> {
        let (s, t) = (self.tok.s, self.tmp.len());
        loop { let x = self.tok; let c = self.add(if x.v == NIL { N::Hole } else { N::Str(K(x.v)) }, s); let r = self.add(N::Str(K(x.raw)), s); self.tmp.push(c); self.tmp.push(r); if x.n == 1. { break; } self.next()?; let e = self.expr_in()?; self.tmp.push(e); self.tpl_next()?; }
        self.next()?; let l = self.list(t); Ok(self.add(N::Tag(tag, l), s))
    }
    fn primary(&mut self) -> P<Nid> {
        let t = self.tok; let s = t.s;
        let k = match t.t {
            T::Num => if t.esc { N::Big(K(t.v)) } else { N::Num(t.n) }, T::Str => N::Str(K(t.v)),
            T::Tpl => { let i = self.tmp.len(); loop { let x = self.tok; if x.v == NIL { return self.err("Invalid escape sequence in template"); } let c = self.add(N::Str(K(x.v)), s); self.tmp.push(c); if x.n == 1. { break; } self.next()?; let e = self.expr_in()?; self.tmp.push(e); self.tpl_next()?; } self.next()?; let l = self.list(i); return Ok(self.add(N::Tpl(l), s)); }
            T::P => return match t.v {
                p!("(") => self.paren(), p!("[") => { let i = std::mem::replace(&mut self.no_in, false); self.next()?; let b = self.tmp.len(); while !self.tok.p(p!("]")) { let q = self.tok.s; let e = if self.tok.p(p!(",")) { self.add(N::Hole, q) } else if self.eat(p!("..."))? { let e = self.assign()?; self.add(N::Spread(e), q) } else { self.assign()? }; self.tmp.push(e); if !self.tok.p(p!("]")) { if matches!(self.n[e as usize].k, N::Spread(_)) && self.tok.p(p!(",")) { self.trail.push(s); } self.need(p!(","))?; } } self.no_in = i; self.next()?; let l = self.list(b); Ok(self.add(N::Arr(l), s)) }
                p!("{") => self.object(), p!("/") | p!("/=") => self.regex(), _ => self.unexp(),
            },
            T::Id if t.esc && t.reserved() => return self.unexp(),
            T::Id => match K(t.v) {
                k::function => return self.function(s, 0, false), k::class => return self.class(false), k::null => N::Null, k::true_ => N::True, k::false_ => N::False, k::this => { self.next()?; return Ok(self.refer(k::this, s)); }
                k::super_ => {
                    self.next()?; if self.tok.p(p!("(")) { if self.ctx & C_SC == 0 { return self.err("'super' keyword unexpected here"); } let l = self.args()?; let a = self.refer(k::callee_, s); self.refer(k::new_target, s); self.refer(k::this, s); return Ok(self.add(N::SupCall(l, a), s)); }
                    if self.ctx & C_SP == 0 { return self.err("'super' keyword unexpected here"); }
                    if self.eat(p!("."))? { let k = self.prop_name()?; let h = self.refer(k::home, s); self.refer(k::this, s); return Ok(self.add(N::SupDot(k, h), s)); } if !self.eat(p!("["))? { return self.unexp(); } let i = self.expr_in()?; self.need(p!("]"))?; let h = self.refer(k::home, s); self.refer(k::this, s); return Ok(self.add(N::SupIdx(i, h), s));
                }
                k::import => { self.next()?; if self.eat(p!("."))? { if !self.tok.w(k::meta) || !self.s.module { return self.err("Cannot use 'import.meta' outside a module"); } self.next()?; return Ok(self.add(N::Meta, s)); } self.need(p!("("))?; let e = self.assign_in()?; if self.eat(p!(","))? && !self.tok.p(p!(")")) { self.assign_in()?; self.eat(p!(","))?; } self.need(p!(")"))?; return Ok(self.add(N::Import(e), s)); }
                k::async_ if !t.esc => { let x = self.peek()?; if x.w(k::function) && !x.nl { self.next()?; return self.function(s, ASYNC, false); } self.next()?; return Ok(self.refer(k::async_, s)); }
                _ if self.bindable() => { if t.v == k::arguments.0 && self.ctx & C_NOARGS != 0 { return self.err("'arguments' is not allowed in class field initializer or static initialization block"); } self.next()?; return Ok(self.refer(K(t.v), s)); } _ => return self.unexp(),
            },
            _ => return self.unexp(),
        };
        self.next()?; Ok(self.add(k, s))
    }
    /// Paréntesis: una expresión o los parámetros de una flecha.
    fn paren(&mut self) -> P<Nid> {
        let s = self.tok.s; let i = std::mem::replace(&mut self.no_in, false); self.next()?; let t = self.tmp.len(); let mut params = self.tok.p(p!(")"));
        while !self.tok.p(p!(")")) { let q = self.tok.s; if self.eat(p!("..."))? { let b = self.rest_cover()?; let r = self.add(N::Rest(b), q); self.tmp.push(r); params = true; break; } let e = self.assign()?; self.tmp.push(e); if !self.tok.p(p!(")")) { self.need(p!(","))?; params = self.tok.p(p!(")")); } }
        self.no_in = i; self.need(p!(")"))?; let l = self.list(t); if params { return Ok(self.add(N::Params(l), s)); } if !self.tok.p(p!("=>")) { self.no_cover()?; }
        let e = if l.n == 1 { self.ls[l.s as usize] } else { self.add(N::Seq(l), s) }; Ok(self.add(N::Paren(e), s))
    }
    fn rest_cover(&mut self) -> P<Nid> { let e = if self.tok.p(p!("[")) || self.tok.p(p!("{")) { self.primary()? } else { if !self.bindable() { return self.unexp(); } let e = self.refer(K(self.tok.v), self.tok.s); self.next()?; e }; self.to_pat(e) }
    /// Nombre de propiedad: el nodo y si se calcula. Los números se pasan a texto como manda el lenguaje.
    fn prop_key(&mut self) -> P<(Nid, bool)> {
        let t = self.tok; match t.t { T::Id | T::Str => { self.next()?; Ok((self.add(N::Str(K(t.v)), t.s), false)) } T::Num => { self.next()?; let s = if t.esc { super::big::B::parse(&self.h.ktext(K(t.v))).map_or(String::new(), |b| b.text(10)) } else { super::num::to_str(t.n, 10) }; let a = self.h.atom(&s); Ok((self.add(N::Str(a), t.s), false)) } T::Priv => { self.next()?; Ok((self.refer(K(t.v), t.s), true)) } _ => { self.need(p!("["))?; let e = self.assign_in()?; self.need(p!("]"))?; Ok((e, true)) } }
    }
    /// ¿Lo que hay tras `get`, `set`, `async` o `static` es un nombre, o esa palabra es el nombre?
    fn is_mod(&mut self) -> P<bool> { let x = self.peek()?; Ok(!(x.t == T::Eof || (x.t == T::P && !matches!(x.v, p!("[") | p!("*") | p!("{"))))) }
    /// Prefijos de un método: marcas de función y tipo (1 método, 2 get, 3 set; 0 si no hay prefijo).
    fn mods(&mut self) -> P<(u16, u8)> {
        let (mut fl, mut kind) = (0, 0); if self.tok.w(k::async_) && self.is_mod()? { let x = self.peek()?; if !x.nl && !x.p(p!("{")) { fl |= ASYNC; kind = 1; self.next()?; } }
        if self.eat(p!("*"))? { fl |= GEN; kind = 1; } if kind == 0 && (self.tok.w(k::get) || self.tok.w(k::set)) { let x = self.peek()?; if self.is_mod()? && !x.p(p!("*")) && !x.p(p!("{")) { kind = if self.tok.w(k::get) { 2 } else { 3 }; fl |= ACCESSOR; self.getter = kind == 2; self.next()?; } } Ok((fl, kind))
    }
    fn method(&mut self, start: u32, key: Nid, comp: bool, fl: u16) -> P<Nid> { let name = match self.n[key as usize].k { N::Str(k) if !comp => k, N::Id(k, _) if self.h.ktext(k).starts_with('#') => k, _ => NOK }; if !self.tok.p(p!("(")) { return self.unexp(); } let key = self.tok.s * 2; self.func(start, key, fl | METHOD, name, None) }
    fn object(&mut self) -> P<Nid> {
        let s = self.tok.s; let i = std::mem::replace(&mut self.no_in, false); self.next()?; let t = self.tmp.len(); let mut proto = false;
        while !self.tok.p(p!("}")) {
            let q = self.tok.s; if self.eat(p!("..."))? { let e = self.assign()?; let x = self.add(N::Prop { key: NIL, val: e, kind: 4, comp: false }, q); self.tmp.push(x); if !self.tok.p(p!("}")) { self.trail.push(s); self.need(p!(","))?; } continue; }
            let (fl, mut kind) = self.mods()?; let short = kind == 0 && self.bindable_ref(); let nt = self.tok; if nt.t == T::Priv { return self.unexp(); } let (key, comp) = self.prop_key()?;
            let val = if kind != 0 || self.tok.p(p!("(")) { if kind == 0 { kind = 1; } self.method(q, key, comp, fl)? }
                else if self.eat(p!(":"))? { let v = self.assign()?; if let (N::Str(n), false) = (self.n[key as usize].k, comp) { if n == k::proto { kind = 6; if std::mem::replace(&mut proto, true) && self.cover == NIL { self.cover = q; } } else { self.name_it(v, n); } } v }
                else if short { kind = 5; let r = self.refer(K(nt.v), q); if self.tok.p(p!("=")) { if self.cover == NIL { self.cover = self.tok.s; } let c = self.cover; self.next()?; self.cover = NIL; let d = self.assign()?; self.no_cover()?; self.cover = c; self.name_it(d, K(nt.v)); self.add(N::Asg(p!("="), r, d), q) } else { r } } else { return self.unexp() };
            let x = self.add(N::Prop { key, val, kind, comp }, q); self.tmp.push(x); if !self.tok.p(p!("}")) { self.need(p!(","))?; }
        }
        self.no_in = i; self.next()?; let l = self.list(t); Ok(self.add(N::Obj(l), s))
    }
    fn bindable_ref(&self) -> bool { self.bindable() && !(self.tok.v == k::arguments.0 && self.ctx & C_NOARGS != 0) }
    /// `function` como expresión o declaración (en ese caso el nombre ya se ha leído y declarado fuera).
    fn function(&mut self, start: u32, mut fl: u16, decl: bool) -> P<Nid> {
        self.next()?; if self.eat(p!("*"))? { fl |= GEN; } let mut name = NOK;
        if self.tok.t == T::Id && !self.tok.reserved() { name = K(self.tok.v); if !decl { fl |= NAMED; let c = std::mem::replace(&mut self.ctx, 0); let f = self.fl; self.fl = f & (STRICT | MODULE) | fl; let ok = self.bindable() && !(self.fl & STRICT != 0 && matches!(name, k::eval | k::arguments)); self.ctx = c; self.fl = f; if !ok { return self.unexp(); } } else if self.fl & STRICT != 0 && matches!(name, k::eval | k::arguments) { return self.unexp(); } self.next()?; } else if decl { return self.unexp(); }
        if !self.tok.p(p!("(")) { return self.unexp(); } let key = self.tok.s * 2; self.func(start, key, fl, name, None)
    }
    fn class(&mut self, decl: bool) -> P<Nid> {
        let s = self.tok.s; self.next()?; let strict = self.fl; self.fl |= STRICT; let mut name = NOK; self.open(false); let mut own = NIL;
        if self.bindable() { name = K(self.tok.v); if matches!(name, k::eval | k::arguments) { return self.unexp(); } self.next()?; own = self.declare(name, Vk::Const)?; } else if decl { return self.unexp(); }
        let rs = self.refs.len(); let sup = if self.eat_w(k::extends)? { self.postfix()? } else { NIL }; let (held, rest): (Vec<Ref>, Vec<Ref>) = self.refs[rs..].iter().partition(|r| self.h.ktext(r.name).starts_with('#')); if !held.is_empty() { self.refs.truncate(rs); self.refs.extend(rest); } /* en `extends` no valen los nombres privados de dentro */ let end_h = self.tok.s; self.need(p!("{"))?; let (mut ctor, t) = (NIL, self.tmp.len()); let mut privs: Vec<(K, u8, bool)> = vec![];
        while !self.tok.p(p!("}")) {
            if self.eat(p!(";"))? { continue; } let mut q = self.tok.s; let mut stat = false;
            if self.tok.w(k::static_) && self.is_mod()? { let x = self.peek()?; self.next()?; stat = true; if x.p(p!("{")) { let key = self.tok.s * 2 + 1; let f = self.func(self.tok.s, key, SBLOCK | METHOD, NOK, None)?; let m = self.add(N::Member { key: NIL, val: f, kind: 5, stat, comp: false }, q); self.tmp.push(m); continue; } q = self.tok.s; }
            let (fl, mut kind) = self.mods()?; let kt = self.tok; let (key, comp) = self.prop_key()?; if kt.t == T::Priv { let n = K(kt.v); if self.h.ktext(n) == "#constructor" { return self.err("Classes may not have a private field named '#constructor'"); } let kd = if kind >= 2 { kind } else { 9 }; if privs.iter().any(|&(p, d, s)| p == n && !(d >= 2 && kd >= 2 && d < 4 && kd < 4 && d != kd && s == stat)) { return self.err("Identifier has already been declared"); } if !privs.iter().any(|p| p.0 == n) { let v = self.declare(n, Vk::Const)?; self.vars[v as usize].dpos = 0; } privs.push((n, kd, stat)); }
            if !comp && kt.t != T::Priv { let call = kind != 0 || self.tok.p(p!("(")); match self.n[key as usize].k { N::Str(k::constructor) if !call || !stat && (kind != 0 || fl != 0) => return self.err("Classes may not have a field named 'constructor'"), N::Str(k::prototype) if stat => return self.err("Classes may not have a static property named 'prototype'"), _ => {} } }
            let is_ctor = !comp && !stat && matches!(self.n[key as usize].k, N::Str(k::constructor)) && self.tok.p(p!("("));
            if is_ctor && kind == 0 { if ctor != NIL { return self.err("A class may only have one constructor"); } let key = self.tok.s * 2; ctor = self.func(s, key, CTOR | METHOD | if sup != NIL { DERIVED } else { 0 }, name, None)?; continue; }
            let val = if kind != 0 || self.tok.p(p!("(")) { if kind == 0 { kind = 1; } self.method(q, key, comp, fl)? } else {
                kind = 4; let v = if self.eat(p!("="))? { let at = self.tok.s; let sv = (self.save(), self.refs.len(), self.marks()); let sfl = self.fl; self.fl = sfl & STRICT | FIELD | METHOD;
                    // Un literal suelto no necesita su propia función
                    let lit = if matches!(self.tok.t, T::Num | T::Str) || self.tok.w(k::null) || self.tok.w(k::true_) || self.tok.w(k::false_) || self.tok.p(p!("!")) || self.tok.p(p!("-")) { let e = self.assign()?; let e = match self.n[e as usize].k { N::Un(p!("!"), x) => match self.n[x as usize].k { N::Num(v) => { self.n[e as usize].k = if v == 0. { N::True } else { N::False }; e } _ => e }, _ => e }; matches!(self.n[e as usize].k, N::Num(_) | N::Str(_) | N::Null | N::True | N::False).then_some(e) } else { None }; self.fl = sfl;
                    match lit { Some(e) => e, None => { self.back(sv.0); self.refs.truncate(sv.1); self.n.truncate(sv.2[0]); self.ls.truncate(sv.2[1]); let nm = match self.n[key as usize].k { N::Str(k) if !comp => k, N::Id(k, _) if kt.t == T::Priv => k, _ => NOK }; let f = self.func(at, at * 2 + 1, FIELD | METHOD, nm, None)?; f } } } else { NIL };
                self.semi()?; v
            };
            let m = self.add(N::Member { key, val, kind, stat, comp }, q); self.tmp.push(m);
        }
        let e = self.tok.e; if ctor == NIL {
            let key = end_h * 2 + 1; let id = match self.cached(key) { Some(id) => id, None => { let id = self.s.add_fn((s, end_h, e), name, CTOR | METHOD | AUTO | STRICT | if sup != NIL { DERIVED } else { 0 }, 0, &[]); self.s.by.borrow_mut().insert(key, id); id } }; ctor = self.stub(id, s);
        } else if let N::Fn(id, _) = self.n[ctor as usize].k { let mut f = self.s.fns.borrow_mut(); let f = &mut f[id as usize]; f.start = s; f.tend = e; if f.name == NOK { f.name = name; } }
        if own != NIL { self.vars[own as usize].dpos = e; } self.fl = strict; let mem = self.list(t); let sc = self.close(); self.refs.extend(held); self.next()?; Ok(self.add(N::Class { sc, name, sup, ctor, mem }, s))
    }

    // ---------- instrucciones ----------
    /// El cuerpo de un bucle.
    fn looped(&mut self) -> P<Nid> { self.loops += 1; self.breaks += 1; let r = self.sub()?; self.loops -= 1; self.breaks -= 1; Ok(r) }
    fn block(&mut self) -> P<Nid> { let s = self.tok.s; self.need(p!("{"))?; self.open(false); let b = self.block_rest()?; let sc = self.close(); Ok(self.add(N::Block(sc, b), s)) }
    fn block_rest(&mut self) -> P<L> { let t = self.tmp.len(); while !self.tok.p(p!("}")) { let x = self.stmt()?; self.tmp.push(x); } self.next()?; let l = self.list(t); Ok(self.guarded(l)) }
    /// Las instrucciones del ámbito abierto, envueltas si hay que cerrar algo al salir.
    fn guarded(&mut self, l: L) -> L { let u = self.scopes[self.ns - 1].using; if u == 0 { return l; } let t = self.tmp.len(); let x = self.add(N::Using(l, u > 1), 0); self.tmp.push(x); self.list(t) }
    /// 3 si aquí empieza una declaración con `using`, 4 si es con `await using`.
    fn using(&mut self) -> P<u8> {
        if self.tok.w(k::using) { let x = self.peek()?; return Ok(if x.name() && !x.nl { 3 } else { 0 }); } if !self.tok.w(k::await_) || !self.awaits() { return Ok(0); }
        let sv = self.save(); self.next()?; let r = self.tok.w(k::using) && !self.tok.nl && { let x = self.peek()?; x.name() && !x.nl }; self.back(sv); Ok(if r { 4 } else { 0 })
    }
    fn is_let(&mut self) -> P<bool> { if !self.tok.w(k::let_) { return Ok(false); } let x = self.peek()?; Ok(x.p(p!("[")) || x.p(p!("{")) || (x.name() || x.w(k::yield_))) }
    /// Declaraciones tras `var`, `let` o `const`, ya leída la palabra.
    fn decls(&mut self, kind: u8, first: Option<Nid>) -> P<L> {
        let vk = [Vk::Var, Vk::Let, Vk::Const, Vk::Const, Vk::Const][kind as usize]; let t = self.tmp.len(); let mut first = first;
        loop {
            let s = self.tok.s; let v0 = self.vars.len(); let b = match first.take() { Some(b) => b, None => { if kind > 2 && !self.bindable() { return self.unexp(); } self.binding(vk)? } }; let init = if self.eat(p!("="))? { let e = self.assign()?; self.no_cover()?; if let N::Id(n, _) = self.n[b as usize].k { self.name_it(e, n); } e } else { if kind > 1 || !matches!(self.n[b as usize].k, N::Id(..)) { return self.err("Missing initializer in declaration"); } NIL };
            self.inited(b, v0); let d = self.add(N::Decl(b, init), s); self.tmp.push(d); if !self.eat(p!(","))? { break; }
        }
        Ok(self.list(t))
    }
    /// A partir de aquí las variables del patrón ya tienen valor.
    fn inited(&mut self, b: Nid, _v0: usize) { let e = self.pe; match self.n[b as usize].k { N::Id(n, v) => { let v = if v == NIL { self.look(0, n).unwrap_or(NIL) } else { v }; if let Some(x) = self.vars.get_mut(v as usize) { if x.dpos == NIL { x.dpos = e; } } } N::PDef(t, _) | N::Rest(t) => self.inited(t, 0), N::PArr(l) => for i in self.l(l) { let q = self.ls[i]; self.inited(q, 0); }, N::PObj(l) => for i in self.l(l) { let q = self.ls[i]; match self.n[q as usize].k { N::Prop { val, .. } => self.inited(val, 0), _ => self.inited(q, 0) } }, _ => {} } }
    fn fn_decl(&mut self, start: u32, fl: u16) -> P<()> {
        // El nombre se declara fuera antes de leer el cuerpo
        let sv = self.save(); self.next()?; self.eat(p!("*"))?; if !self.bindable() { return self.unexp(); } let name = K(self.tok.v); let ns = self.tok.s; let block = self.ns - 1 != self.func_scope(); if self.fl & STRICT != 0 && matches!(name, k::eval | k::arguments) { return self.unexp(); } let v = self.declare(name, Vk::Fn)?; let odd = std::mem::replace(&mut self.odd, false); self.back(sv); let f = self.function(start, fl, true)?;
        let top = self.fl & TOP != 0 && self.look(0, name) == Some(v); let id = if top && self.eye.is_some() { self.refer(name, ns) } else { self.add(N::Id(name, if top { NIL } else { v }), ns) }; let t = self.tmp.len(); self.tmp.push(id); self.tmp.push(f); let mut outer = NIL;
        // Sin modo estricto, una función dentro de un bloque también se ve desde fuera de él
        if block && self.fl & STRICT == 0 && !odd { let fs = if self.goes_out(name) { 0 } else { self.func_scope() }; let par = |p: &Self, i: usize| p.look(i, name).is_some_and(|v| p.vars[v as usize].kind == Vk::Param); if !(fs..self.ns - 1).any(|i| self.look(i, name).is_some_and(|v| self.vars[v as usize].kind.lexical() || i > fs && self.vars[v as usize].kind == Vk::Fn)) && !par(self, fs) && !(fs > 0 && self.scopes[fs].catch && par(self, fs - 1)) && !self.clashes(name) { let w = match self.look(fs, name) { Some(w) => w, None => self.new_var(fs, name, Vk::Var) }; outer = if self.goes_out(name) { self.refer(name, ns) } else { self.add(N::Id(name, if self.fl & TOP != 0 && fs == 0 { NIL } else { w }), ns) }; } }
        if outer == NIL { outer = self.add(N::Empty, ns); } self.tmp.push(outer); let l = self.list(t); let d = self.add(N::Seq(l), start); let i = self.ns - 1; self.scopes[i].fns.push(d); Ok(())
    }
    fn stmt(&mut self) -> P<Nid> {
        self.guard()?; let t = self.tok; let s = t.s;
        if t.t == T::P { if t.v == p!("{") { return self.block(); } if t.v == p!(";") { self.next()?; return Ok(self.add(N::Empty, s)); } }
        if t.t == T::Id && !t.esc {
            match K(t.v) {
                k::var => { self.next()?; let l = self.decls(0, None)?; self.semi()?; return Ok(self.add(N::Var(0, l), s)); }
                k::const_ => { self.next()?; let l = self.decls(2, None)?; self.semi()?; return Ok(self.add(N::Var(2, l), s)); }
                k::let_ if self.is_let()? => { self.next()?; let l = self.decls(1, None)?; self.semi()?; return Ok(self.add(N::Var(1, l), s)); }
                k::function => { self.odd = self.peek()?.p(p!("*")); let r = self.fn_decl(s, 0); self.odd = false; r?; return Ok(self.add(N::Empty, s)); }
                k::async_ => { let x = self.peek()?; if x.w(k::function) && !x.nl { self.next()?; self.odd = true; let r = self.fn_decl(s, ASYNC); self.odd = false; r?; return Ok(self.add(N::Empty, s)); } }
                k::class => { let sv = self.save(); self.next()?; if !self.bindable() { return self.unexp(); } let n = K(self.tok.v); let id = self.bound(n, Vk::Let, s)?; self.back(sv); let c = self.class(true)?; self.inited(id, 0); return Ok(self.add(N::ClassDecl(id, c), s)); }
                k::if_ => { self.next()?; self.need(p!("("))?; let c = self.expr()?; self.need(p!(")"))?; let a = self.sub_if()?; let b = if self.eat_w(k::else_)? { self.sub_if()? } else { NIL }; return Ok(self.add(N::If(c, a, b), s)); }
                k::for_ => return self.for_stmt(),
                k::while_ => { self.next()?; self.need(p!("("))?; let c = self.expr()?; self.need(p!(")"))?; let b = self.looped()?; return Ok(self.add(N::While(c, b), s)); }
                k::do_ => { self.next()?; let b = self.looped()?; if !self.eat_w(k::while_)? { return self.unexp(); } self.need(p!("("))?; let c = self.expr()?; self.need(p!(")"))?; self.eat(p!(";"))?; return Ok(self.add(N::Do(b, c), s)); }
                k::return_ => { if self.fl & TOP != 0 || self.fl & SBLOCK != 0 { return self.err("Illegal return statement"); } self.next()?; let e = if self.tok.nl || self.tok.p(p!(";")) || self.tok.p(p!("}")) || self.tok.t == T::Eof { NIL } else { self.expr()? }; self.semi()?; return Ok(self.add(N::Ret(e), s)); }
                k::break_ | k::continue_ => { self.next()?; let l = if self.tok.name() && !self.tok.nl { let l = K(self.tok.v); self.next()?; l } else { NOK }; let br = t.v == k::break_.0; if l == NOK { if if br { self.breaks == 0 } else { self.loops == 0 } { return self.err(if br { "Illegal break statement" } else { "Illegal continue statement: no surrounding iteration statement" }); } } else if !self.labels.iter().any(|x| x.0 == l && (br || x.1)) { return Err((format!("Undefined label '{}'", self.h.ktext(l)), s)); } self.semi()?; return Ok(self.add(if t.v == k::break_.0 { N::Break(l) } else { N::Cont(l) }, s)); }
                k::throw => { self.next()?; if self.tok.nl { return self.err("Illegal newline after throw"); } let e = self.expr()?; self.semi()?; return Ok(self.add(N::Throw(e), s)); }
                k::try_ => {
                    self.next()?; let b = self.block()?; let (mut sc, mut param, mut h, mut f) = (NIL, NIL, NIL, NIL);
                    if self.eat_w(k::catch)? { self.open(false); if self.eat(p!("("))? { let simple = self.bindable(); param = self.binding(if simple { Vk::Catch } else { Vk::Let })?; self.inited(param, 0); self.need(p!(")"))?; } let q = self.tok.s; self.need(p!("{"))?; self.open(false); let i = self.ns - 1; self.scopes[i].catch = true; let b = self.block_rest()?; let c = self.close(); h = self.add(N::Block(c, b), q); sc = self.close(); }
                    if self.eat_w(k::finally)? { f = self.block()?; } if h == NIL && f == NIL { return self.err("Missing catch or finally after try"); } return Ok(self.add(N::Try { b, sc, param, h, f }, s));
                }
                k::switch => {
                    self.next()?; self.need(p!("("))?; let e = self.expr()?; self.need(p!(")"))?; self.need(p!("{"))?; self.open(false); let i = self.ns - 1; self.scopes[i].sw = true; let c0 = self.tmp.len(); self.breaks += 1; let mut def = false;
                    while !self.tok.p(p!("}")) { let q = self.tok.s; let test = if self.eat_w(k::case)? { self.expr()? } else if self.eat_w(k::default)? { if std::mem::replace(&mut def, true) { return self.err("More than one default clause in switch statement"); } NIL } else { return self.unexp() }; self.need(p!(":"))?; let b = self.tmp.len(); while !(self.tok.p(p!("}")) || self.tok.w(k::case) || self.tok.w(k::default)) { let x = self.stmt()?; self.tmp.push(x); } let l = self.list(b); let c = self.add(N::Case(test, l), q); self.tmp.push(c); }
                    self.breaks -= 1; self.next()?; let l = self.list(c0); let sc = self.close(); return Ok(self.add(N::Switch(sc, e, l), s));
                }
                k::debugger => { self.next()?; self.semi()?; return Ok(self.add(N::Empty, s)); }
                k::import => { let x = self.peek()?; if !x.p(p!("(")) && !x.p(p!(".")) { return self.import(); } }
                k::export => return self.export(),
                k::with => {
                    if self.fl & STRICT != 0 { return self.err("Strict mode code may not include a with statement"); } self.next()?; self.need(p!("("))?; let e = self.expr()?; self.need(p!(")"))?; self.open(false); let w = self.hidden('w', s * 2); let v = self.declare(w, Vk::Let)?;
                    let id = self.add(N::Id(w, v), s); let e = self.add(N::Un(0, e), s); let d = self.add(N::Decl(id, e), s); let l = self.tmp.len(); self.tmp.push(d); let l = self.list(l); let d = self.add(N::Var(1, l), s); self.inited(id, 0); self.withs.push(w); let b = self.sub(); self.withs.pop(); let b = self.add(N::With(w, v, b?), s); let l = self.tmp.len(); self.tmp.push(d); self.tmp.push(b); let l = self.list(l); let sc = self.close(); return Ok(self.add(N::Block(sc, l), s));
                }
                k::using | k::await_ => { let u = self.using()?; if u > 0 {
                    let i = self.ns - 1; if self.scopes[i].sw || self.scopes[i].func && self.fl & (TOP | MODULE) == TOP { return self.err("Using declarations are not allowed here"); } if u > 3 { self.next()?; if self.fl & TOP != 0 { self.m.tla = true; } } self.next()?;
                    self.scopes[i].using = self.scopes[i].using.max(u - 2); let l = self.decls(u, None)?; self.semi()?; return Ok(self.add(N::Var(u, l), s));
                } }
                _ => {}
            }
        }
        let c = self.ctx; if t.w(k::arguments) && c & C_NOARGS != 0 && self.peek()?.p(p!(":")) { self.ctx &= !C_NOARGS; } let e = self.expr(); self.ctx = c; let e = e?;
        if let N::Id(n, _) = self.n[e as usize].k { if self.tok.p(p!(":")) && n.0 > heap::LAST_KW && self.pe == t.e { self.refs.pop(); self.next()?; if self.labels.iter().any(|x| x.0 == n) { return Err((format!("Label '{}' has already been declared", self.h.ktext(n)), s)); }
            // La etiqueta es de un bucle si lo que hay detrás, pasadas otras etiquetas, es un bucle
            let sv = self.save(); while self.tok.name() && self.peek()?.p(p!(":")) { self.next()?; self.next()?; } let lp = self.tok.w(k::for_) || self.tok.w(k::while_) || self.tok.w(k::do_); self.back(sv);
            self.labels.push((n, lp)); let b = if self.tok.w(k::function) { if self.fl & STRICT != 0 || self.peek()?.p(p!("*")) { return self.unexp(); } self.sub_if() } else { self.sub() }; self.labels.pop(); return Ok(self.add(N::Label(n, b?), s)); } }
        self.semi()?; Ok(self.add(N::Expr(e), s))
    }
    /// Cuerpo de `if` y bucles: una función suelta ahí lleva su propio bloque.
    fn sub_if(&mut self) -> P<Nid> { if self.tok.w(k::function) && self.fl & STRICT == 0 && !self.peek()?.p(p!("*")) { let s = self.tok.s; self.open(false); self.fn_decl(s, 0)?; let sc = self.close(); return Ok(self.add(N::Block(sc, L::default()), s)); } self.sub() }
    /// Cualquier instrucción que no sea una declaración.
    fn sub(&mut self) -> P<Nid> {
        let t = self.tok; if t.w(k::function) || t.w(k::class) || t.w(k::const_) || t.w(k::let_) && self.peek()?.p(p!("[")) || t.w(k::async_) && { let x = self.peek()?; x.w(k::function) && !x.nl } || self.using()? > 0 { return self.unexp(); }
        if t.w(k::let_) { let e = self.expr()?; self.semi()?; return Ok(self.add(N::Expr(e), t.s)); } let r = self.stmt()?; let mut b = r; while let N::Label(_, x) = self.n[b as usize].k { b = x; } if b != r && matches!(self.n[b as usize].k, N::Block(sc, l) if l.n == 0 && sc != NIL && self.src[self.n[b as usize].p as usize] == b'f') && self.labels.is_empty() { return self.unexp(); } Ok(r)
    }
    fn for_stmt(&mut self) -> P<Nid> {
        let s = self.tok.s; self.next()?; let aw = self.tok.w(k::await_) && self.awaits() && { self.next()?; if self.fl & TOP != 0 { self.m.tla = true; } true }; self.need(p!("("))?; self.open(false); let q = self.tok.s; let (mut init, mut head) = (NIL, true); let mut decl = 9; let (is_let, is_async) = (self.tok.w(k::let_), self.tok.w(k::async_) && self.peek()?.w(k::of));
        if self.tok.p(p!(";")) {} else {
            decl = if self.tok.w(k::var) { 0 } else if self.tok.w(k::const_) { 2 } else if self.is_let()? { 1 } else { match self.using()? { 0 => 9, 3 if { let sv = self.save(); self.next()?; let r = self.tok.w(k::of) && !self.peek()?.p(p!("=")); self.back(sv); r } => 9, u => u } }; self.no_in = true;
            if decl < 9 { if decl == 4 { self.next()?; if self.fl & TOP != 0 { self.m.tla = true; } } self.next()?; if decl > 2 && !self.bindable() { return self.unexp(); } let v0 = self.vars.len(); let b = self.binding([Vk::Var, Vk::Let, Vk::Const, Vk::Const, Vk::Const][decl as usize])?; if self.tok.w(k::of) || self.tok.w(k::in_) && decl < 3 { init = b; let _ = v0; } else if decl == 0 && self.fl & STRICT == 0 && !aw && matches!(self.n[b as usize].k, N::Id(..)) && { let sv = (self.save(), self.refs.len(), self.marks(), self.s.fns.borrow().len()); self.eat(p!("="))? && { let e = self.assign()?; if self.tok.w(k::in_) { self.add(N::PDef(b, e), q); true } else { self.back(sv.0); self.refs.truncate(sv.1); self.n.truncate(sv.2[0]); self.ls.truncate(sv.2[1]); self.vars.truncate(sv.2[2]); self.scs.truncate(sv.2[3]); false } } } { init = self.n.len() as u32 - 1; } else { head = false; let l = self.decls(decl, Some(b))?; init = self.add(N::Var(decl, l), q); } }
            else { self.for_head = true; let e = self.expr_c(); self.for_head = false; let e = e?; init = if self.tok.w(k::of) || self.tok.w(k::in_) { if self.tok.w(k::of) && (is_let || is_async && !aw) || matches!(self.n[e as usize].k, N::Asg(..)) { return self.unexp(); } self.calls = self.tok.w(k::in_) || matches!(self.n[e as usize].k, N::Call(..)); let r = self.to_pat(e); self.calls = false; r? } else { self.no_cover()?; self.add(N::Expr(e), q) }; } self.no_in = false;
            if head && (self.tok.w(k::of) || self.tok.w(k::in_)) { let of = self.tok.w(k::of); self.next()?; let e = if of { self.assign()? } else { self.expr()? }; if decl < 9 { self.inited(init, 0); } self.need(p!(")"))?; let body = self.looped()?; let sc = self.close(); return Ok(self.add(N::ForIn { sc, kind: if aw { 2 } else { of as u8 }, decl, t: init, e, body }, s)); }
        }
        let _ = decl; self.need(p!(";"))?; let test = if self.tok.p(p!(";")) { NIL } else { self.expr()? }; self.need(p!(";"))?; let upd = if self.tok.p(p!(")")) { NIL } else { self.expr()? }; self.need(p!(")"))?; let body = self.looped()?; let sc = self.close(); Ok(self.add(N::For { sc, init, test, upd, body }, s))
    }
    /// Expresión que quizá acabe siendo un patrón (cabecera de `for`).
    fn expr_c(&mut self) -> P<Nid> { let s = self.tok.s; let e = self.assign()?; if !self.tok.p(p!(",")) { return Ok(e); } let t = self.tmp.len(); self.tmp.push(e); while self.eat(p!(","))? { let e = self.assign()?; self.tmp.push(e); } let l = self.list(t); Ok(self.add(N::Seq(l), s)) }

    // ---------- módulos ----------
    fn from(&mut self) -> P<K> { if !self.eat_w(k::from)? || self.tok.t != T::Str { return self.unexp(); } self.req() }
    fn req(&mut self) -> P<K> { let u = K(self.tok.v); self.next()?; if self.tok.w(k::with) && !self.tok.nl { self.next()?; self.object()?; } if !self.m.reqs.contains(&u) { self.m.reqs.push(u); } self.semi()?; Ok(u) }
    fn mod_name(&mut self) -> P<K> { if self.tok.t != T::Id && self.tok.t != T::Str { return self.unexp(); } let k = K(self.tok.v); self.next()?; Ok(k) }
    fn import(&mut self) -> P<Nid> {
        let s = self.tok.s; if !self.s.module || self.ns != 1 { return self.err("Cannot use import statement outside a module"); } self.next()?; let e = self.add(N::Empty, s); if self.tok.t == T::Str { self.req()?; return Ok(e); } let mut l: Vec<(K, K)> = vec![];
        if self.bindable() { l.push((k::default, K(self.tok.v))); self.next()?; if self.tok.p(p!(",")) { self.next()?; } else { return self.imp_end(l, e); } }
        if self.eat(p!("*"))? { if !self.eat_w(k::as_)? { return self.unexp(); } l.push((NOK, self.mod_name()?)); } else { self.need(p!("{"))?; while !self.tok.p(p!("}")) { let a = self.mod_name()?; let b = if self.eat_w(k::as_)? { self.mod_name()? } else { a }; l.push((a, b)); if !self.tok.p(p!("}")) { self.need(p!(","))?; } } self.next()?; } self.imp_end(l, e)
    }
    fn imp_end(&mut self, l: Vec<(K, K)>, e: Nid) -> P<Nid> { let u = self.from()?; for (a, b) in l { let v = self.declare(b, Vk::Import)?; self.vars[v as usize].dpos = 0; self.m.imports.push((u, a, b)); } Ok(e) }
    fn export(&mut self) -> P<Nid> {
        let s = self.tok.s; if !self.s.module || self.ns != 1 { return self.err("Unexpected token 'export'"); } self.next()?;
        if self.eat_w(k::default)? {
            let f = self.tok.w(k::function) || (self.tok.w(k::async_) && { let x = self.peek()?; x.w(k::function) && !x.nl }); let named = { let sv = self.save(); let mut n = NOK; if f || self.tok.w(k::class) { if self.tok.w(k::async_) { self.next()?; } self.next()?; self.eat(p!("*"))?; if self.bindable() { n = K(self.tok.v); } } self.back(sv); n };
            if named != NOK { self.m.exports.push((k::default, named)); return self.stmt(); } self.m.exports.push((k::default, k::def_)); self.declare(k::def_, Vk::Let)?; let e = self.assign()?; self.no_cover()?; self.name_it(e, k::default); if !f && !matches!(self.n[e as usize].k, N::Class { .. }) { self.semi()?; } return Ok(self.add(N::ExpDef(e), s));
        }
        if self.eat(p!("*"))? { let n = if self.eat_w(k::as_)? { self.mod_name()? } else { NOK }; let u = self.from()?; if n == NOK { self.m.stars.push(u); } else { self.m.re.push((n, u, NOK)); } return Ok(self.add(N::Empty, s)); }
        if self.eat(p!("{"))? { let mut l = vec![]; while !self.tok.p(p!("}")) { let a = self.mod_name()?; let b = if self.eat_w(k::as_)? { self.mod_name()? } else { a }; l.push((a, b)); if !self.tok.p(p!("}")) { self.need(p!(","))?; } } self.next()?; if self.tok.w(k::from) { let u = self.from()?; for (a, b) in l { self.m.re.push((b, u, a)); } } else { self.semi()?; for (a, b) in l { self.m.exports.push((b, a)); } } return Ok(self.add(N::Empty, s)); } if self.using()? > 0 { return self.unexp(); }
        let n0 = self.scopes[0].names.len(); let r = self.stmt()?; for i in n0..self.scopes[0].names.len() { let n = self.scopes[0].names[i].0; self.m.exports.push((n, n)); } Ok(r)
    }
}
