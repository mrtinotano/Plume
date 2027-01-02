//! De árbol a instrucciones de una máquina de pila. No genera código máquina: el proceso lo tiene prohibido y así seguirá.
use super::heap::{Heap, K, NIL, NOK, V, k};
use super::parse::*;
use crate::p;
use crate::util::Map;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// 8 bytes por instrucción. Los comentarios enseñan la pila antes → después.
#[derive(Clone, Copy, Debug)]
pub enum Op {
    Undef, Null, True, False, Empty, Int(i32), Num(u32), Str(K), Re(u32), Pop, Dup, Dup2, Dup3, Swap, /** a b c d e → e a b c d */ Rot5, /** a b c → c a b */ Rot3, /** a b c d → d a b c */ Rot4,
    Get(u32), Set(u32), GetCk(u32), Inc1(u32), Dec1(u32), /** caja vacía */ CellE(u32), /** mete en una caja lo que haya */ CellU(u32), GetC(u32), SetC(u32), InitC(u32), CopyC(u32), GetU(u32), SetU(u32), InitU(u32), /** sin mirar si ya tiene valor */ GetR(u32), GetUR(u32),
    This, ThisG, NewT, Home, Callee, Glob(K, u16), GlobT(K), SetG(K, u16), InitG(K), /** `true`: la declara un `eval`, y se puede borrar */ DeclV(K, bool), DeclF(K, bool), DeclL(K, bool), /** ¿se puede declarar? 0 `let`, 1 `var`, 2 función */ DeclQ(K, u8), /** objeto nuevo para lo que declaren los `eval` */ Bag, /** objeto → ; le pone la variable si no la tiene */ DeclW(K),
    Dot(K, u16), /** o → f o */ Dot2(K, u16), /** o v → v */ SetDot(K, u16), Idx, Idx2, /** o clave → o clave v, con la clave ya calculada */ IdxK, SetIdx, DelDot(K), DelIdx, /** casa → de quién hereda */ SupBase, /** this base clave → v */ SupGet, /** this base [clave] v → v */ SupSet(K), PrivGet, PrivGet2, PrivSet, PrivIn, PrivSym(K),
    Obj, Arr(u32), Push, PushHole, Spread, /** o fuente → o */ CopyObj, /** fuente claves... → o */ ObjRest(u32), /** o v → o */ Prop(K, u16), PropK, Proto, /** o clave f → o */ DefO(u8), Fn(u32), /** padre f → f prototipo */ Class, /** C P clave v → C P */ DefM(u8, bool), Statics, InitF, /** función → la clase madre */ SupOf, /** madre new.target args → objeto */ SupCall(u32), SupCallA, /** lo de arriba tiene que estar vacío; lo quita */ Unbound, /** objeto clase → objeto, con los campos que pone esa clase */ InitS,
    /** f this args → r */ Call(u32), CallA, New(u32), NewA, Ret, RetD, Throw, ThrowK(K), Sub(u32), RetSub(u32), Tpl(u32), Tag(u32), ToKey, ToNum, /** f this args cierre → f this args: si es el `eval` de verdad, `f` pasa a ser su texto ya compilado */ Eval(u32), /** ¿tiene esa propiedad el objeto de arriba? (para `with`) */ HasW(K), /** objeto → v */ GetW(K), /** objeto v → v */ SetW(K), ToObj, /** enlaza `arguments` con las cajas de los parámetros */ LinkArgs, /** `+x`, que no admite BigInt */ Plus, Big(K), NeedObj, Import, Meta,
    Jmp(u32), Jt(u32), Jf(u32), /** saltan dejando el valor; si no, lo quitan */ Jtk(u32), Jfk(u32), Jnn(u32), /** quita lo de arriba y salta si estaba vacío */ JEmp(u32), /** salta si no es undefined */ Jdef(u32), /** si es nulo lo quita y salta */ Jnul(u32), Jnul2(u32), JLt(u32), JGe(u32),
    Not, Neg, BitNot, Typeof, Inc, Dec, Add, Sub_, Mul, Div, Mod, Exp, Shl, Shr, UShr, And, Or, Xor, Lt, Gt, Le, Ge, Eq, Ne, SEq, SNe, In, InstOf,
    /** 0 claves, 1 valores, 2 asíncrono */ Iter(u8), ForOf(u16, u32), NextV(u32), RestV(u32), IterClose(u32), IterCloseQ(u32), NextA(u32), ResDone(u32), /** llama a `return` y deja lo que dé, o salta si no lo tiene */ CloseA(u16, u32), /** lo de arriba tiene que ser un objeto; lo quita */ NeedRes, Gen, Yield, YieldS(u32), /** los pasos de `yield*` en un generador asíncrono: valor modo → lo que hay que esperar, qué hacer → valor, cómo sigue */ DelA(u32), DelB, /** al seguir dejan el valor y el modo, sin lanzar nada */ YieldD, AwaitD, /** los de `using`, que se cierran al salir: 0 lista nueva, 1 apunta lo de arriba, 2 con `await`, 3 quita lo de arriba, que ha fallado, 4 los cierra, 5 cierra hasta que toque esperar algo → v sí, o no */ Disp(u8, u32), /** quita el modo si es `return`; si no, salta */ JNext(u32), Await, /** un rato de un programa de WebAssembly */ Wasm,
}
#[derive(Clone, Copy, Default)] pub struct Ic { pub shape: u32, pub stamp: u32, pub a: u32, pub b: u32 }
pub struct Code { pub ops: Box<[Op]>, pub nums: Box<[f64]>, pub pos: Box<[(u32, u32)]>, /** desde, hasta, a dónde */ pub hs: Box<[(u32, u32, u32)]>, pub nloc: u32, pub npar: u32, /** huecos para `...resto` y `arguments` */ pub rest: u32, pub args: u32, pub fl: u16, pub ics: Box<[Cell<Ic>]>, pub id: u32, pub res: Box<[(K, K)]>, pub tpl: Box<[(Vec<K>, Vec<K>)]>, pub tpc: RefCell<Vec<V>> }

/// Una llamada con una sola instrucción.
pub fn stub(o: Op) -> Rc<Code> { Rc::new(Code { ops: Box::new([o]), nums: Box::new([]), pos: Box::new([]), hs: Box::new([]), nloc: 0, npar: 0, rest: NIL, args: NIL, fl: 0, ics: Box::new([]), id: 0, res: Box::new([]), tpl: Box::new([]), tpc: Default::default() }) }

#[derive(Clone, Copy, PartialEq)] enum Loc { Local(u32), Cell(u32), Up(u32), Glob, /** no se guarda: se lee de la llamada */ Direct }
enum Ctl { Loop { labels: Vec<K>, brk: Vec<usize>, cont: Vec<usize>, /** iterador que hay que cerrar al salir, y si hay que esperarlo */ iter: u32, asy: bool }, Block { labels: Vec<K>, brk: Vec<usize> }, /** saltos al `finally`, sitio donde espera el valor de un `return` que pasa por él y trozos que ya están fuera */ Fin(Vec<usize>, u32, Holes), /** un `try` con `catch` */ Try(Holes) }
/// Instrucciones que quedan en medio de un `try` pero son de lo que se cierra al salir de él.
type Holes = Vec<(u32, u32)>;
/// Cómo se guarda lo que se desestructura.
#[derive(Clone, Copy, PartialEq)] enum Bk { Assign, Var, Init }

struct Cg<'a> { p: Parser<'a>, ops: Vec<Op>, nums: Vec<f64>, pos: Vec<(u32, u32)>, hs: Vec<(u32, u32, u32)>, slot: u32, max: u32, ctl: Vec<Ctl>, chain: Vec<Vec<usize>>, nic: u32, res: Vec<(K, K)>, tpl: Vec<(Vec<K>, Vec<K>)>, fl: u16, labels: Vec<K>, /** objetos de los `with` abiertos, con su variable si es de esta función */ withs: Vec<(K, u32)>, /** en un `eval`: las variables de quien lo llama y dónde van las nuevas */ evl: Option<(std::collections::HashSet<u32>, Option<K>)>, /** saltos al final de un constructor de clase hija */ outs: Vec<usize>, ups: Map<u32, (Loc, Vk)>, this: u32, last: u32, /** dónde se apuntan los de `using` */ disp: u32, /** el `for` con `using` en la cabecera ya va dentro de lo que los cierra */ inside: bool, lim: usize }

/// Compila una función la primera vez que se la llama.
pub fn func(h: &mut Heap, s: &Script, id: u32, lim: usize) -> P<Rc<Code>> {
    let fl = { let f = &s.fns.borrow()[id as usize]; if let Some(c) = &f.code { return Ok(c.clone()); } f.fl }; let (free, ups): (_, Vec<_>) = (s.free(id), s.ups(id).iter().map(|&x| unpack(x)).collect());
    let mut g = Cg::new(Parser::new(h, s, lim), fl, lim); let (mut rest, mut args, mut npar) = (NIL, NIL, 0); let mut n = 0; for (i, name) in free.iter().enumerate() { let (u, kind) = ups.get(i).copied().unwrap_or((Up::Global, Vk::Var)); g.ups.insert(name.0, (if u == Up::Global { Loc::Glob } else { n += 1; Loc::Up(n - 1) }, kind)); }
    g.p.withs = Parser::bags(g.p.h, free.iter().copied()); g.withs = g.p.withs.iter().map(|w| (*w, NIL)).collect();
    if fl & AUTO != 0 { if fl & DERIVED != 0 { rest = 0; g.slot = 1; g.max = 1; g.ops.extend([Op::Callee, Op::SupOf, Op::NewT, Op::Get(0), Op::SupCallA, Op::Callee, Op::InitS, Op::Ret]); } else { g.ops.extend([Op::InitF, Op::Undef, Op::Ret]); } }
    else {
        let ast = g.p.one(id)?; g.fl = g.p.fl; let ps: Vec<Nid> = g.p.ls[g.p.l(ast.params)].to_vec(); npar = ps.len() as u32; g.slot = npar; g.max = npar;
        for (i, &x) in ps.iter().enumerate() { let (x, r) = match g.p.n[x as usize].k { N::Rest(t) => { rest = i as u32; (t, true) } _ => (x, false) }; if let N::Id(_, v) = g.p.n[x as usize].k { let v = &mut g.p.vars[v as usize]; if ast.simple || !(v.tdz || v.cap) { v.slot = i as u32; } } if r { break; } }
        // en las funciones de antes, `arguments[0]` y el primer parámetro son lo mismo: cada parámetro va en su caja
        let link = fl & (STRICT | ARROW) == 0 && g.fl & STRICT == 0 && ast.sc != NIL && ps.iter().all(|&x| matches!(g.p.n[x as usize].k, N::Id(..))) && g.p.l(g.p.scs[ast.sc as usize].0).any(|i| g.p.vars[g.p.ls[i] as usize].kind == Vk::Args);
        if link { g.fl |= LINKED; for i in g.p.l(g.p.scs[ast.sc as usize].0) { let v = g.p.ls[i] as usize; if g.p.vars[v].kind == Vk::Param { g.p.vars[v].cap = true; } } }
        g.enter_fn(ast.sc, &mut args)?; if link && npar > 0 && args != NIL { g.emit(Op::LinkArgs); }
        if ast.bag != NIL { let w = g.p.vars[ast.bag as usize].name; g.withs.push((w, ast.bag)); g.emit(Op::Bag); g.set(w, ast.bag, Bk::Init); }
        for (i, &x) in ps.iter().enumerate() { let x = match g.p.n[x as usize].k { N::Rest(t) => t, _ => x }; if !matches!(g.p.n[x as usize].k, N::Id(_, v) if g.p.vars[v as usize].slot == i as u32) { g.emit(Op::Get(i as u32)); g.pat(x, Bk::Init)?; } }
        if fl & GEN != 0 { g.emit(Op::Gen); } if fl & (CTOR | DERIVED) == CTOR { g.emit(Op::InitF); } g.enter_fn(ast.inner, &mut 0)?; for c in g.list(ast.copy).chunks(2) { if let (N::Id(a, x), N::Id(b, y)) = (g.n(c[0]), g.n(c[1])) { g.get_raw(a, x); g.set_raw(b, y, Bk::Var); } } g.fns(ast.sc)?; g.fns(ast.inner)?;
        if g.fl & EXPR != 0 { let e = g.p.ls[ast.body.s as usize]; g.ex(e)?; g.emit(Op::Ret); } else { g.stmts(ast.body)?; g.end_ret()?; }
    }
    let c = g.done(id, npar, rest, args); let mut f = s.fns.borrow_mut(); f[id as usize].code = Some(c.clone()); Ok(c)
}
/// Compila un programa entero; con `value` devuelve el valor de la última expresión (como `eval`).
pub fn program(h: &mut Heap, s: &Script, value: bool, lim: usize, eye: Option<Eye>) -> P<(u32, Mod)> {
    let mut p = Parser::new(h, s, lim); p.eye = eye.clone(); let mut ast = p.program()?;
    // con un `eval(...)` dentro, hasta el final no se sabe qué ve cada función: se vuelve a leer lo de arriba con todo apuntado
    if !p.looks.is_empty() { p = Parser::new(h, s, lim); p.eye = eye; ast = p.program()?; }
    let m = std::mem::take(&mut p.m); let eye = p.eye.take(); let fl = p.fl; let free = p.free.clone(); let env: Map<u32, Vk> = m.env.iter().chain(eye.iter().flat_map(|e| &e.env)).map(|e| (e.0.0, e.1)).collect();
    if let Some(x) = free.iter().filter(|x| !env.contains_key(&x.0)).map(|&x| p.h.ktext(x)).find(|x| x.starts_with('#')) { return Err((format!("Private field '{x}' must be declared in an enclosing class"), 0)); } let mut g = Cg::new(p, fl, lim); let mut ups = vec![]; let mut n = 0;
    for (i, name) in free.iter().enumerate() { let u = env.get(&name.0).copied(); g.ups.insert(name.0, (if u.is_some() { n += 1; Loc::Up(n - 1) } else { Loc::Glob }, u.unwrap_or(Vk::Var))); ups.push((if u.is_some() { Up::Up(i as u32) } else { Up::Global }, u.unwrap_or(Vk::Var))); }
    g.withs = g.p.withs.iter().map(|w| (*w, NIL)).collect(); g.evl = eye.as_ref().filter(|_| fl & STRICT == 0).map(|e| (e.s.own.iter().map(|k| k.0).collect(), e.s.bag)); let (vars, _) = g.p.scs[ast.sc as usize];
    if !s.module {
        let l: Vec<_> = g.p.l(vars).map(|i| g.p.vars[g.p.ls[i] as usize]).filter(|v| !g.mine(v.name)).collect(); let bag = g.evl.as_ref().and_then(|e| e.1); let ev = g.evl.is_some();
        if let Some(w) = bag { for v in l.iter() { g.get_raw(w, NIL); g.emit(Op::DeclW(v.name)); } }
        else { for (q, lex) in [(0, true), (1, false), (2, false)] { for v in l.iter().filter(|v| v.kind.lexical() == lex && (q < 2 || v.kind == Vk::Fn)) { g.emit(Op::DeclQ(v.name, q)); } } for v in l { if v.kind.lexical() { g.emit(Op::DeclL(v.name, v.kind.konst())); } else if v.kind != Vk::Fn { g.emit(Op::DeclV(v.name, ev)); } } }
    }
    if value { g.this = 0; g.slot = 1; g.max = 1; g.last = 0; } if let Some(e) = eye { g.enter_fn(e.sc, &mut 0)?; g.fns(ast.sc)?; g.fns(e.sc)?; } else { g.fns(ast.sc)?; } g.stmts(ast.body)?; g.emit(if value { Op::Get(0) } else { Op::Undef }); g.emit(Op::Ret);
    let id = s.add_fn((0, 0, s.src.len() as u32), NOK, fl, 0, &free); s.set_ups(id, ups.into_iter()); let c = g.done(id, 0, NIL, NIL); s.fns.borrow_mut()[id as usize].code = Some(c); Ok((id, m))
}

impl<'a> Cg<'a> {
    fn new(p: Parser<'a>, fl: u16, lim: usize) -> Cg<'a> { Cg { p, ops: vec![], nums: vec![], pos: vec![], hs: vec![], slot: 0, max: 0, ctl: vec![], chain: vec![], nic: 0, res: vec![], tpl: vec![], fl, labels: vec![], withs: vec![], evl: None, outs: vec![], ups: Map::default(), this: NIL, last: NIL, disp: NIL, inside: false, lim } }
    fn done(self, id: u32, npar: u32, rest: u32, args: u32) -> Rc<Code> { Rc::new(Code { ops: self.ops.into(), nums: self.nums.into(), pos: self.pos.into(), hs: self.hs.into(), nloc: self.max, npar, rest, args, fl: self.fl, ics: (0..self.nic).map(|_| Cell::new(Ic { shape: NIL, ..Default::default() })).collect(), id, res: self.res.into(), tpc: RefCell::new(vec![V::Undef; self.tpl.len()]), tpl: self.tpl.into() }) }
    fn guard(&self) -> P<()> { if here() < self.lim { return Err(("Maximum nesting depth exceeded".into(), NIL)); } Ok(()) }
    fn emit(&mut self, o: Op) -> usize { self.ops.push(o); self.ops.len() - 1 }
    fn at(&mut self, n: Nid) { let e = (self.ops.len() as u32, self.p.n[n as usize].p); if self.pos.last().is_none_or(|l| l.1 != e.1) { self.pos.push(e); } }
    fn ic(&mut self) -> u16 { if self.nic >= 65535 { return 65535; } self.nic += 1; self.nic as u16 - 1 }
    fn tmp(&mut self) -> u32 { self.slot += 1; self.max = self.max.max(self.slot); self.slot - 1 }
    fn pc(&self) -> u32 { self.ops.len() as u32 }
    fn patch(&mut self, i: usize) { let t = self.pc(); self.patch_to(i, t); }
    fn patch_to(&mut self, i: usize, t: u32) { match &mut self.ops[i] { Op::Jmp(x) | Op::Jt(x) | Op::Jf(x) | Op::Jtk(x) | Op::Jfk(x) | Op::Jnn(x) | Op::Jdef(x) | Op::JEmp(x) | Op::Jnul(x) | Op::Jnul2(x) | Op::JLt(x) | Op::JGe(x) | Op::ForOf(_, x) | Op::CloseA(_, x) | Op::JNext(x) | Op::ResDone(x) | Op::Sub(x) => *x = t, _ => {} } }
    fn patches(&mut self, l: Vec<usize>) { for i in l { self.patch(i); } }
    fn n(&self, n: Nid) -> N { self.p.n[n as usize].k }
    fn list(&self, l: L) -> Vec<Nid> { self.p.ls[self.p.l(l)].to_vec() }

    // ---------- variables ----------
    fn loc(&self, name: K, v: u32) -> (Loc, Vk, bool) { if v != NIL { let x = &self.p.vars[v as usize]; return (if x.slot == NIL { Loc::Direct } else if x.cap { Loc::Cell(x.slot) } else { Loc::Local(x.slot) }, x.kind, x.tdz); } let (l, kind) = self.ups.get(&name.0).copied().unwrap_or((Loc::Glob, Vk::Var)); (l, kind, false) }
    /// ¿Es una variable que ya tiene quien llama a este `eval`?
    fn mine(&self, n: K) -> bool { self.evl.as_ref().is_some_and(|e| e.0.contains(&n.0)) }
    /// Los `with` que pueden cambiar lo que significa un nombre, del de dentro al de fuera.
    fn dynamic(&self, name: K, v: u32) -> Vec<(K, u32)> { if self.withs.is_empty() || matches!(name, k::this | k::new_target | k::home | k::callee_ | k::def_) || self.withs.iter().any(|w| w.0 == name) || self.p.h.ktext(name).starts_with('#') { return vec![]; } let deep = |v: u32| self.p.vars[v as usize].deep; self.withs.iter().rev().copied().filter(|w| v == NIL || (w.1 != NIL && deep(v) < deep(w.1))).collect() }
    /// Deja en la pila el objeto que tiene ese nombre, o vacío si es una variable corriente.
    fn seek(&mut self, name: K, v: u32) { let mut out = vec![]; for (w, i) in self.dynamic(name, v) { self.get_raw(w, i); self.emit(Op::HasW(name)); out.push(self.emit(Op::Jt(0))); self.emit(Op::Pop); } self.emit(Op::Empty); self.patches(out); }
    /// Prueba cada `with` abierto: `f` hace la operación con el objeto arriba de la pila; si no lo tiene, sigue por lo normal.
    fn in_with(&mut self, name: K, v: u32, f: &[Op]) -> Vec<usize> { let mut out = vec![]; for (w, i) in self.dynamic(name, v) { self.get_raw(w, i); self.emit(Op::HasW(name)); let j = self.emit(Op::Jf(0)); for o in f { self.emit(*o); } out.push(self.emit(Op::Jmp(0))); self.patch(j); self.emit(Op::Pop); } out }
    fn get(&mut self, name: K, v: u32) { let j = self.in_with(name, v, &[Op::GetW(name)]); self.get_raw(name, v); self.patches(j); }
    fn get_raw(&mut self, name: K, v: u32) {
        let (l, kind, tdz) = self.loc(name, v);
        let o = match l {
            Loc::Local(s) => if tdz { Op::GetCk(s) } else { Op::Get(s) }, Loc::Cell(s) => Op::GetC(s), Loc::Up(i) => Op::GetU(i), Loc::Direct => match kind { Vk::This => Op::This, Vk::NewTarget => Op::NewT, Vk::Home => Op::Home, _ => Op::Callee },
            Loc::Glob => match name { k::undefined => Op::Undef, k::this => if self.p.s.module { Op::Undef } else { Op::ThisG }, k::new_target => Op::Undef, _ => { let i = self.ic(); Op::Glob(name, i) } },
        }; self.emit(o);
    }
    /// Guarda lo de arriba de la pila y lo quita.
    fn set(&mut self, name: K, v: u32, b: Bk) { if self.withs.is_empty() || b == Bk::Init { return self.set_raw(name, v, b); } let j = self.in_with(name, v, &[Op::Swap, Op::SetW(name), Op::Pop]); self.set_raw(name, v, b); self.patches(j); }
    fn set_raw(&mut self, name: K, v: u32, b: Bk) {
        let (l, kind, tdz) = self.loc(name, v); let init = b == Bk::Init; if kind.konst() && !init { self.emit(Op::Pop); self.emit(Op::ThrowK(name)); return; }
        if kind == Vk::Callee && !init { if self.fl & STRICT != 0 { self.emit(Op::ThrowK(name)); } self.emit(Op::Pop); return; }
        let o = match l { Loc::Local(s) => { if tdz && !init { self.emit(Op::GetCk(s)); self.emit(Op::Pop); } Op::Set(s) } Loc::Cell(s) => if init { Op::InitC(s) } else { Op::SetC(s) }, Loc::Up(i) => if init { Op::InitU(i) } else { Op::SetU(i) }, Loc::Direct => Op::Pop, Loc::Glob => if init { Op::InitG(name) } else { let i = self.ic(); Op::SetG(name, i) } }; self.emit(o);
    }
    /// Da sitio a las variables de un ámbito que se abre.
    fn enter(&mut self, sc: u32) -> P<()> { if sc == NIL { return Ok(()); } let (vars, _) = self.p.scs[sc as usize]; for i in self.p.l(vars) { let v = self.p.ls[i] as usize; let s = self.tmp(); let x = &mut self.p.vars[v]; x.slot = s; if x.cap { self.emit(Op::CellE(s)); } else if x.tdz { self.emit(Op::Empty); self.emit(Op::Set(s)); } } self.fns(sc) }
    fn enter_fn(&mut self, sc: u32, args: &mut u32) -> P<()> {
        if sc == NIL { return Ok(()); } let (vars, _) = self.p.scs[sc as usize];
        for i in self.p.l(vars) {
            let v = self.p.ls[i]; let x = self.p.vars[v as usize]; if x.kind == Vk::Param && x.slot != NIL { if x.cap { self.emit(Op::CellU(x.slot)); } continue; }
            let derived = x.kind == Vk::This && self.fl & DERIVED != 0; if derived { self.this = v; } else if matches!(x.kind, Vk::This | Vk::NewTarget | Vk::Home | Vk::Callee) && !x.cap { continue; }
            let s = self.tmp(); self.p.vars[v as usize].slot = s; if x.kind == Vk::Args { *args = s; }
            let blank = x.kind.lexical() || x.kind == Vk::Param || derived; if x.cap { self.emit(if blank { Op::CellE(s) } else { Op::CellU(s) }); } else if x.tdz && blank || derived { self.emit(Op::Empty); self.emit(Op::Set(s)); }
            let o = match x.kind { Vk::This if !derived => Op::This, Vk::NewTarget => Op::NewT, Vk::Home => Op::Home, Vk::Callee => Op::Callee, _ => continue }; self.emit(o); self.emit(if x.cap { Op::InitC(s) } else { Op::Set(s) });
        } Ok(())
    }
    /// Las funciones declaradas existen desde el principio de su ámbito.
    fn fns(&mut self, sc: u32) -> P<()> {
        if sc == NIL { return Ok(()); } let (_, l) = self.p.scs[sc as usize];
        for i in self.p.l(l) { let N::Seq(q) = self.n(self.p.ls[i]) else { continue }; let q = self.list(q); self.ex(q[1])?; if let N::Id(n, v) = self.n(q[2]) { self.emit(Op::Dup); self.fn_out(n, v, false); } if let N::Id(n, v) = self.n(q[0]) { self.fn_out(n, v, true); } } Ok(())
    }
    /// Guarda una función declarada en su sitio: una variable de aquí, una de quien llama al `eval`, su objeto o lo global.
    fn fn_out(&mut self, n: K, v: u32, first: bool) { let bag = self.evl.as_ref().and_then(|e| e.1); if v == NIL && !self.mine(n) { if let Some(w) = bag { self.get_raw(w, NIL); self.emit(Op::Swap); let i = self.ic(); self.emit(Op::SetDot(n, i)); self.emit(Op::Pop); return; } if first && !self.p.s.module { self.emit(Op::DeclF(n, self.evl.is_some())); return; } } self.set_raw(n, v, if first { Bk::Init } else { Bk::Var }); }

    // ---------- expresiones ----------
    fn exs(&mut self, l: &[Nid]) -> P<()> { for &e in l { self.ex(e)?; } Ok(()) }
    fn num(&mut self, v: f64) { let o = if v as i32 as f64 == v && !(v == 0. && v.is_sign_negative()) { Op::Int(v as i32) } else { self.nums.push(v); Op::Num(self.nums.len() as u32 - 1) }; self.emit(o); }
    fn bin(&mut self, op: u32) { let o = match op { p!("+") | p!("+=") => Op::Add, p!("-") | p!("-=") => Op::Sub_, p!("*") | p!("*=") => Op::Mul, p!("/") | p!("/=") => Op::Div, p!("%") | p!("%=") => Op::Mod, p!("**") | p!("**=") => Op::Exp, p!("<<") | p!("<<=") => Op::Shl, p!(">>") | p!(">>=") => Op::Shr, p!(">>>") | p!(">>>=") => Op::UShr, p!("&") | p!("&=") => Op::And, p!("|") | p!("|=") => Op::Or, p!("^") | p!("^=") => Op::Xor, p!("<") => Op::Lt, p!(">") => Op::Gt, p!("<=") => Op::Le, p!(">=") => Op::Ge, p!("==") => Op::Eq, p!("!=") => Op::Ne, p!("===") => Op::SEq, p!("!==") => Op::SNe, p!("in") => Op::In, _ => Op::InstOf }; self.emit(o); }
    /// Evalúa sin querer el resultado.
    fn drop_ex(&mut self, e: Nid) -> P<()> { match self.n(e) { N::Asg(..) => self.asg(e, false), N::Upd { .. } => self.upd(e, false), N::Paren(x) => self.drop_ex(x), N::Seq(l) => { for e in self.list(l) { self.drop_ex(e)?; } Ok(()) } N::Logic(op @ (p!("&&") | p!("||")), a, b) => { let j = self.test(a, op == p!("||"))?; self.drop_ex(b)?; self.patches(j); Ok(()) } N::Cond(c, a, b) => { let j = self.test(c, false)?; self.drop_ex(a)?; let e = self.emit(Op::Jmp(0)); self.patches(j); self.drop_ex(b)?; self.patch(e); Ok(()) } _ => { self.ex(e)?; self.emit(Op::Pop); Ok(()) } } }
    /// Salta si la expresión es (o no es) cierta; devuelve los saltos por rellenar.
    fn test(&mut self, e: Nid, when: bool) -> P<Vec<usize>> {
        self.guard()?; Ok(match self.n(e) {
            N::Paren(x) => self.test(x, when)?, N::Un(p!("!"), x) => self.test(x, !when)?,
            N::Logic(op @ (p!("&&") | p!("||")), a, b) => { let and = op == p!("&&"); if and != when { let mut r = self.test(a, when)?; r.extend(self.test(b, when)?); r } else { let s = self.test(a, !when)?; let r = self.test(b, when)?; self.patches(s); r } }
            N::Bin(p!("<"), a, b) => { self.ex(a)?; self.ex(b)?; vec![self.emit(if when { Op::JLt(0) } else { Op::JGe(0) })] }
            _ => { self.ex(e)?; vec![self.emit(if when { Op::Jt(0) } else { Op::Jf(0) })] }
        })
    }
    fn ex(&mut self, e: Nid) -> P<()> {
        self.guard()?;
        match self.n(e) {
            N::Num(v) => self.num(v), N::Str(s) => { self.emit(Op::Str(s)); } N::Big(s) => { self.emit(Op::Big(s)); } N::Null => { self.emit(Op::Null); } N::True => { self.emit(Op::True); } N::False => { self.emit(Op::False); } N::Hole => { self.emit(Op::Undef); }
            N::Id(n, v) => { if self.loc(n, v).0 == Loc::Glob { self.at(e); } self.get(n, v); } N::Paren(x) => self.ex(x)?, N::Re(a, b) => { self.res.push((a, b)); let i = self.res.len() as u32 - 1; self.at(e); self.emit(Op::Re(i)); }
            N::Tpl(l) => { let l = self.list(l); let l: Vec<Nid> = l.into_iter().filter(|&x| !matches!(self.n(x), N::Str(k::empty))).collect(); self.exs(&l)?; self.emit(Op::Tpl(l.len() as u32)); }
            N::Tag(f, l) => { self.callee(f)?; let l = self.list(l); let ks = |g: &Self, o: usize| l.iter().skip(o).step_by(3).map(|&x| if let N::Str(k) = g.n(x) { k } else { NOK }).collect::<Vec<_>>(); let t = (ks(self, 0), ks(self, 1)); self.tpl.push(t); let i = self.tpl.len() as u32 - 1; self.emit(Op::Tag(i)); let mut n = 1; for &x in l.iter().skip(2).step_by(3) { self.ex(x)?; n += 1; } self.at(e); self.emit(Op::Call(n)); }
            N::Arr(l) => { let l = self.list(l); let n = l.iter().take_while(|&&x| !matches!(self.n(x), N::Hole | N::Spread(_))).count().min(64); self.exs(&l[..n])?; self.emit(Op::Arr(n as u32)); self.elems(&l[n..])?; }
            N::Obj(l) => { self.emit(Op::Obj); for x in self.list(l) { self.prop(x)?; } }
            N::Fn(id, caps) => {
                if self.p.s.ups(id).is_empty() { let u: Vec<(Up, Vk)> = self.p.l(caps).map(|i| { let N::Id(n, v) = self.n(self.p.ls[i]) else { return (Up::Global, Vk::Var) }; let (l, kind, _) = self.loc(n, v); (match l { Loc::Cell(s) => Up::Loc(s), Loc::Up(i) => Up::Up(i), _ => Up::Global }, kind) }).collect(); if !u.is_empty() { self.p.s.set_ups(id, u.into_iter()); } } self.emit(Op::Fn(id));
            }
            N::Class { sc, name, sup, ctor, mem } => self.class(sc, name, sup, ctor, mem)?,
            N::Un(0, x) => { self.ex(x)?; self.emit(Op::ToObj); }
            N::Un(op, x) => match (op, self.n(if op == p!("type") { self.p.bare_id(x) } else { x })) {
                (p!("!"), N::Num(v)) => { self.emit(if v == 0. || v.is_nan() { Op::True } else { Op::False }); } (p!("void"), N::Num(_)) => { self.emit(Op::Undef); } (p!("void"), _) => { self.drop_ex(x)?; self.emit(Op::Undef); }
                (p!("type"), N::Id(n, v)) if self.loc(n, v).0 == Loc::Glob && n != k::this && n != k::undefined => { let j = self.in_with(n, v, &[Op::GetW(n)]); self.emit(Op::GlobT(n)); self.patches(j); self.emit(Op::Typeof); }
                (p!("del"), _) => self.del(x)?, _ => { self.ex(x)?; self.emit(match op { p!("!") => Op::Not, p!("-") => Op::Neg, p!("+") => Op::Plus, p!("~") => Op::BitNot, _ => Op::Typeof }); }
            },
            N::Upd { .. } => self.upd(e, true)?, N::Asg(..) => self.asg(e, true)?,
            N::Bin(..) => {   // las sumas largas cuelgan todas de la izquierda: se bajan sin recursión
                let mut spine = vec![e]; let mut x = e; while let N::Bin(_, a, _) = self.n(x) { spine.push(a); x = a; } let first = spine.pop().unwrap(); self.ex(first)?; for &b in spine.iter().rev() { let N::Bin(op, _, r) = self.n(b) else { continue }; self.ex(r)?; if matches!(op, p!("in") | p!("inst")) { self.at(b); } self.bin(op); }
            }
            N::Logic(op, a, b) => { self.ex(a)?; let j = self.emit(match op { p!("&&") => Op::Jfk(0), p!("||") => Op::Jtk(0), _ => Op::Jnn(0) }); self.ex(b)?; self.patch(j); }
            N::Cond(c, a, b) => { let j = self.test(c, false)?; self.ex(a)?; let q = self.emit(Op::Jmp(0)); self.patches(j); self.ex(b)?; self.patch(q); }
            N::Call(f, l, opt) => { self.callee(f)?; if opt { let j = self.emit(Op::Jnul2(0)); self.chained(j); } let l = self.list(l); self.at(e); if self.args(&l)? { self.at(e); self.emit(Op::CallA); } else { self.at(e); self.emit(Op::Call(l.len() as u32)); } }
            N::Eval(f, i, l) => { self.callee(f)?; let l = self.list(l); self.at(e); if self.args(&l)? { self.ex(i)?; self.at(e); self.emit(Op::Eval(NIL)); self.emit(Op::CallA); } else { self.ex(i)?; self.at(e); self.emit(Op::Eval(l.len() as u32)); self.emit(Op::Call(l.len() as u32)); } }
            N::New(f, l) => { self.ex(f)?; let l = self.list(l); if self.args(&l)? { self.at(e); self.emit(Op::NewA); } else { self.at(e); self.emit(Op::New(l.len() as u32)); } }
            N::Dot(o, n, opt) => { self.ex(o)?; self.opt(opt); self.at(e); let i = self.ic(); self.emit(Op::Dot(n, i)); } N::Idx(o, i, opt) => { self.ex(o)?; self.opt(opt); self.ex(i)?; self.at(e); self.emit(Op::Idx); }
            N::Priv(o, n, opt) => { self.ex(o)?; self.opt(opt); self.ex(n)?; self.at(e); self.emit(Op::PrivGet); } N::PrivIn(n, o) => { self.ex(n)?; self.ex(o)?; self.emit(Op::PrivIn); }
            N::SupDot(n, h) => { self.ex(h + 1)?; self.ex(h)?; self.emit(Op::SupBase); self.emit(Op::Str(n)); self.at(e); self.emit(Op::SupGet); } N::SupIdx(x, h) => { self.ex(h + 1)?; self.ex(x)?; self.ex(h)?; self.emit(Op::SupBase); self.emit(Op::Swap); self.at(e); self.emit(Op::SupGet); }
            N::SupCall(l, a) => { self.ex(a)?; self.emit(Op::SupOf); self.ex(a + 1)?; let l = self.list(l); if self.args(&l)? { self.at(e); self.emit(Op::SupCallA); } else { self.at(e); self.emit(Op::SupCall(l.len() as u32)); } if let N::Id(n, v) = self.n(a + 2) { let o = match self.loc(n, v).0 { Loc::Local(s) | Loc::Cell(s) => Op::GetR(s), Loc::Up(i) => Op::GetUR(i), _ => Op::Empty }; self.emit(o); self.at(e); self.emit(Op::Unbound); self.emit(Op::Dup); self.set(n, v, Bk::Init); } self.ex(a)?; self.emit(Op::InitS); }
            N::Chain(x) => { self.chain.push(vec![]); self.ex(x)?; let j = self.emit(Op::Jmp(0)); let l = self.chain.pop().unwrap(); self.patches(l); self.emit(Op::Undef); self.patch(j); }
            N::Seq(l) => { let l = self.list(l); for &x in &l[..l.len() - 1] { self.drop_ex(x)?; } self.ex(l[l.len() - 1])?; }
            N::Yield(x, star) => {
                if x == NIL { self.emit(Op::Undef); } else { self.ex(x)?; } let ag = self.fl & ASYNC != 0;
                if star && ag {
                    let (s, c) = (self.tmp(), self.tmp()); self.at(e); for o in [Op::Iter(2), Op::Set(s), Op::Undef, Op::Int(0)] { self.emit(o); } let top = self.pc(); for o in [Op::DelA(s), Op::Set(c), Op::Await, Op::Get(c), Op::DelB, Op::Set(c), Op::Get(c)] { self.emit(o); }
                    let end = self.emit(Op::Jt(0)); self.emit(Op::YieldD); self.emit(Op::JNext(top)); self.emit(Op::AwaitD); self.emit(Op::Jmp(top)); self.patch(end); self.emit(Op::Get(c)); self.emit(Op::Int(2)); self.emit(Op::SEq); let j = self.emit(Op::Jf(0)); self.ret()?; self.patch(j); return Ok(());
                }
                if star { let s = self.tmp(); self.at(e); self.emit(Op::Iter(1)); self.emit(Op::Set(s)); self.emit(Op::Undef); self.emit(Op::Int(0)); self.emit(Op::YieldS(s)); } else { if ag { self.emit(Op::Await); } self.emit(Op::Yield); } self.after_yield()?;
            }
            N::Await(x) => { self.ex(x)?; self.at(e); self.emit(Op::Await); } N::Import(x) => { self.ex(x)?; self.emit(Op::Import); } N::Meta => { self.emit(Op::Meta); }
            _ => return Err(("Unexpected token".into(), self.p.n[e as usize].p)),
        } Ok(())
    }
    /// Tras reanudar un generador: si fue con `return(v)`, sale pasando por los `finally`.
    fn after_yield(&mut self) -> P<()> { let j = self.emit(Op::Jf(0)); if self.fl & ASYNC != 0 { self.emit(Op::Await); } self.ret()?; self.patch(j); Ok(()) }
    fn opt(&mut self, o: bool) { if o { let j = self.emit(Op::Jnul(0)); self.chained(j); } }
    fn chained(&mut self, j: usize) { if let Some(c) = self.chain.last_mut() { c.push(j); } }
    fn elems(&mut self, l: &[Nid]) -> P<()> { for &x in l { match self.n(x) { N::Hole => { self.emit(Op::PushHole); } N::Spread(y) => { self.ex(y)?; self.at(y); self.emit(Op::Spread); } _ => { self.ex(x)?; self.emit(Op::Push); } } } Ok(()) }
    /// Deja los argumentos en la pila, o en un array si hay `...` (y entonces devuelve `true`).
    fn args(&mut self, l: &[Nid]) -> P<bool> { if l.iter().any(|&x| matches!(self.n(x), N::Spread(_))) { self.emit(Op::Arr(0)); self.elems(l)?; return Ok(true); } self.exs(l)?; Ok(false) }
    /// Deja función y `this`.
    fn callee(&mut self, f: Nid) -> P<()> {
        self.guard()?; match self.n(f) {
            N::Paren(x) if matches!(self.n(x), N::Dot(..) | N::Idx(..) | N::Priv(..) | N::SupDot(..) | N::SupIdx(..) | N::Paren(_) | N::Chain(_)) => self.callee(x)?, N::Chain(x) => { self.chain.push(vec![]); self.callee(x)?; let j = self.emit(Op::Jmp(0)); let l = self.chain.pop().unwrap(); self.patches(l); self.emit(Op::Undef); self.emit(Op::Undef); self.patch(j); } N::Dot(o, n, opt) => { self.ex(o)?; self.opt(opt); self.at(f); let i = self.ic(); self.emit(Op::Dot2(n, i)); } N::Idx(o, i, opt) => { self.ex(o)?; self.opt(opt); self.ex(i)?; self.at(f); self.emit(Op::Idx2); }
            N::Priv(o, n, opt) => { self.ex(o)?; self.opt(opt); self.ex(n)?; self.at(f); self.emit(Op::PrivGet2); } N::Id(n, v) if !self.withs.is_empty() => {
                let mut out = vec![]; for (w, i) in self.dynamic(n, v) { self.get_raw(w, i); self.emit(Op::HasW(n)); let j = self.emit(Op::Jf(0)); let with = self.p.h.ktext(w).starts_with("%w"); if with { self.emit(Op::Dup); } self.emit(Op::GetW(n)); self.emit(if with { Op::Swap } else { Op::Undef }); out.push(self.emit(Op::Jmp(0))); self.patch(j); self.emit(Op::Pop); }
                self.get_raw(n, v); self.emit(Op::Undef); self.patches(out);
            } N::SupDot(_, h) | N::SupIdx(_, h) => { self.ex(f)?; self.ex(h + 1)?; } _ => { self.ex(f)?; self.emit(Op::Undef); }
        } Ok(())
    }
    fn del(&mut self, x: Nid) -> P<()> {
        match self.n(x) {
            N::Paren(y) => self.del(y)?, N::Dot(o, n, opt) => { self.ex(o)?; self.opt(opt); self.at(x); self.emit(Op::DelDot(n)); } N::Idx(o, i, opt) => { self.ex(o)?; self.opt(opt); self.ex(i)?; self.at(x); self.emit(Op::DelIdx); }
            N::Chain(y) => { self.chain.push(vec![]); self.del(y)?; let j = self.emit(Op::Jmp(0)); let l = self.chain.pop().unwrap(); self.patches(l); self.emit(Op::True); self.patch(j); }
            N::Id(k::this | k::new_target, _) => { self.emit(Op::True); } N::Id(n, v) => { let j = self.in_with(n, v, &[Op::DelDot(n)]); if self.loc(n, v).0 == Loc::Glob { self.emit(Op::ThisG); self.emit(Op::DelDot(n)); } else { self.emit(Op::False); } self.patches(j); }
            N::SupDot(_, h) => { self.ex(h + 1)?; self.emit(Op::ThrowK(k::super_)); } N::SupIdx(y, h) => { self.ex(h + 1)?; self.emit(Op::Pop); self.ex(y)?; self.emit(Op::ThrowK(k::super_)); } _ => { self.drop_ex(x)?; self.emit(Op::True); }
        } Ok(())
    }
    fn prop(&mut self, x: Nid) -> P<()> {
        let N::Prop { key, val, kind, comp } = self.n(x) else { return Ok(()) }; if kind == 4 { self.ex(val)?; self.emit(Op::CopyObj); return Ok(()); } if kind == 6 && !comp { self.ex(val)?; self.emit(Op::Proto); return Ok(()); }
        match (kind, comp, self.n(key)) { (0 | 5, false, N::Str(n)) => { self.ex(val)?; let i = self.ic(); self.emit(Op::Prop(n, i)); } (0 | 5 | 6, ..) => { self.ex(key)?; self.emit(Op::ToKey); self.ex(val)?; self.emit(Op::PropK); } _ => { self.ex(key)?; if comp { self.emit(Op::ToKey); } self.ex(val)?; self.emit(Op::DefO(kind)); } } Ok(())
    }
    fn class(&mut self, sc: u32, name: K, sup: Nid, ctor: Nid, mem: L) -> P<()> {
        let s0 = self.slot; self.enter(sc)?; let mut own = NIL; if sc != NIL { for i in self.p.l(self.p.scs[sc as usize].0) { let v = self.p.ls[i]; let n = self.p.vars[v as usize].name; if self.p.h.ktext(n).starts_with('#') { self.emit(Op::PrivSym(n)); self.set(n, v, Bk::Init); } else if n == name { own = v; } } }
        if sup == NIL { self.emit(Op::Empty); } else { self.ex(sup)?; } self.ex(ctor)?; self.at(if sup == NIL { ctor } else { sup }); self.emit(Op::Class);
        for m in self.list(mem) { let N::Member { key, val, kind, stat, comp } = self.n(m) else { continue }; if key == NIL { self.emit(Op::Undef); } else { self.ex(key)?; if comp { self.emit(Op::ToKey); } } if val == NIL { self.emit(Op::Undef); } else { self.ex(val)?; } self.emit(Op::DefM(if kind == 4 && (val == NIL || !matches!(self.n(val), N::Fn(..))) { 6 } else { kind }, stat)); }
        self.emit(Op::Pop); if own != NIL { self.emit(Op::Dup); self.set(name, own, Bk::Init); } self.emit(Op::Statics); self.slot = s0; Ok(())
    }
    fn asg(&mut self, e: Nid, want: bool) -> P<()> {
        let N::Asg(op, t, v) = self.n(e) else { return Ok(()) }; let tn = self.n(t);
        if op == p!("=") {
            match tn {
                N::Id(n, x) if self.dynamic(n, x).is_empty() => { self.ex(v)?; if want { self.emit(Op::Dup); } self.set_raw(n, x, Bk::Assign); return Ok(()); }
                N::PArr(_) | N::PObj(_) => { self.ex(v)?; if want { self.emit(Op::Dup); } return self.pat(t, Bk::Assign); }
                _ => { self.target(t)?; self.ex(v)?; self.at(t); self.store(tn)?; } }
        } else {
            let logic = matches!(op, p!("&&=") | p!("||=") | p!("??=")); let jump = match op { p!("&&=") => Op::Jfk(0), p!("||=") => Op::Jtk(0), _ => Op::Jnn(0) };
            if let N::Id(n, x) = tn && self.dynamic(n, x).is_empty() { self.get_raw(n, x); if logic { let j = self.emit(jump); self.ex(v)?; self.emit(Op::Dup); self.set(n, x, Bk::Assign); self.patch(j); if !want { self.emit(Op::Pop); } } else { self.ex(v)?; self.bin(op); if want { self.emit(Op::Dup); } self.set(n, x, Bk::Assign); } return Ok(()); }
            let two = self.target(t)?; self.load(tn, two)?; if logic { let j = self.emit(jump); self.ex(v)?; self.store(tn)?; let q = self.emit(Op::Jmp(0)); self.patch(j); for _ in 0..two { self.emit(Op::Swap); self.emit(Op::Pop); } self.patch(q); } else { self.ex(v)?; self.bin(op); self.at(t); self.store(tn)?; }
        }
        if !want { self.emit(Op::Pop); } Ok(())
    }
    /// Deja en la pila dónde se va a escribir (el objeto, la clave…); dice cuántos valores son.
    fn target(&mut self, t: Nid) -> P<usize> {
        Ok(match self.n(t) { N::Id(n, v) => { self.seek(n, v); 1 } N::Dot(o, ..) => { self.ex(o)?; 1 } N::Idx(o, i, _) => { self.ex(o)?; self.ex(i)?; 2 } N::Priv(o, n, _) => { self.ex(o)?; self.ex(n)?; 2 }
            N::SupDot(_, h) => { self.ex(h + 1)?; self.ex(h)?; self.emit(Op::SupBase); 2 } N::SupIdx(x, h) => { self.ex(h + 1)?; self.ex(x)?; self.ex(h)?; self.emit(Op::SupBase); self.emit(Op::Swap); 3 } N::Call(..) | N::Eval(..) => { self.drop_ex(t)?; self.emit(Op::ThrowK(NOK)); 1 } _ => return Err(("Invalid assignment target".into(), self.p.n[t as usize].p)) })
    }
    /// Lo que hay ahora en ese sitio, encima de él.
    fn load(&mut self, t: N, n: usize) -> P<()> {
        match t {
            N::Id(k, v) => { self.emit(Op::Dup); let j = self.emit(Op::JEmp(0)); self.emit(Op::Dup); self.emit(Op::GetW(k)); let q = self.emit(Op::Jmp(0)); self.patch(j); self.get_raw(k, v); self.patch(q); }
            N::Idx(..) => { self.emit(Op::IdxK); } N::SupDot(k, _) => { self.emit(Op::Dup2); self.emit(Op::Str(k)); self.emit(Op::SupGet); } N::SupIdx(..) => { self.emit(Op::ToKey); self.emit(Op::Dup3); self.emit(Op::SupGet); }
            N::Dot(_, k, _) => { self.emit(Op::Dup); let i = self.ic(); self.emit(Op::Dot(k, i)); } _ => { self.emit(if n == 2 { Op::Dup2 } else { Op::Dup }); self.emit(Op::PrivGet); }
        } Ok(())
    }
    /// Sitio y valor → valor, ya guardado.
    fn store(&mut self, t: N) -> P<()> {
        let o = match t {
            N::Id(k, v) => { self.emit(Op::Swap); self.emit(Op::Dup); let j = self.emit(Op::JEmp(0)); self.emit(Op::Swap); self.emit(Op::SetW(k)); let q = self.emit(Op::Jmp(0)); self.patch(j); self.emit(Op::Pop); self.emit(Op::Dup); self.set_raw(k, v, Bk::Assign); self.patch(q); return Ok(()); }
            N::SupDot(n, _) => Op::SupSet(n), N::SupIdx(..) => Op::SupSet(NOK), N::Dot(_, n, _) => { let i = self.ic(); Op::SetDot(n, i) } N::Priv(..) => Op::PrivSet, _ => Op::SetIdx }; self.emit(o); Ok(())
    }
    /// Baja lo de arriba por debajo de `n` valores y otro más.
    fn rot(n: usize) -> Op { [Op::Swap, Op::Rot3, Op::Rot4, Op::Rot5][n] }
    fn upd(&mut self, e: Nid, want: bool) -> P<()> {
        let N::Upd { inc, pre, t } = self.n(e) else { return Ok(()) }; let op = if inc { Op::Inc } else { Op::Dec }; let tn = self.n(t); let keep = want && !pre;
        if let N::Id(n, v) = tn && self.dynamic(n, v).is_empty() { let (l, kind, tdz) = self.loc(n, v); if let (Loc::Local(s), false, false, false, true) = (l, tdz, want, kind.konst(), true) { self.emit(if inc { Op::Inc1(s) } else { Op::Dec1(s) }); return Ok(()); } self.get(n, v); if keep { self.emit(Op::ToNum); self.emit(Op::Dup); } self.emit(op); if want && pre { self.emit(Op::Dup); } self.set(n, v, Bk::Assign); return Ok(()); }
        let two = self.target(t)?; self.at(t); self.load(tn, two)?; if keep { self.emit(Op::ToNum); self.emit(Op::Dup); self.emit(Self::rot(two)); } self.emit(op); self.store(tn)?; if !want || keep { self.emit(Op::Pop); } Ok(())
    }
    /// Si se asigna a `a.b` o `a[b]`: el sitio y el valor de repuesto.
    fn place(&self, x: Nid) -> Option<(Nid, Nid)> { let (t, d) = if let N::PDef(t, d) = self.n(x) { (t, d) } else { (x, NIL) }; if let N::Id(n, v) = self.n(t) { return (!self.dynamic(n, v).is_empty()).then_some((t, d)); } matches!(self.n(t), N::Dot(..) | N::Idx(..) | N::Priv(..) | N::SupDot(..) | N::SupIdx(..)).then_some((t, d)) }
    /// Con el sitio y el valor ya en la pila, lo guarda.
    fn fill(&mut self, t: Nid, d: Nid) -> P<()> { if d != NIL { let j = self.emit(Op::Jdef(0)); self.ex(d)?; self.patch(j); } self.at(t); let n = self.n(t); self.store(n)?; self.emit(Op::Pop); Ok(()) }
    /// Cierra el iterador sin hacer caso de lo que falle y vuelve a lanzar lo que había.
    fn rethrow(&mut self, s: u32, asy: bool) {
        let x = self.tmp(); self.emit(Op::Set(x)); if asy { let a = self.pc(); let j = self.emit(Op::CloseA(s as u16, 0)); self.emit(Op::Await); self.emit(Op::Pop); let q = self.emit(Op::Jmp(0)); let h = self.pc(); self.hs.push((a, h, h)); self.emit(Op::Pop); self.patch(j); self.patch(q); } else { self.emit(Op::IterCloseQ(s)); } self.emit(Op::Get(x)); self.emit(Op::Throw);
    }
    fn shut(&mut self, s: u32, asy: bool) { if !asy { self.emit(Op::IterClose(s)); return; } let j = self.emit(Op::CloseA(s as u16, 0)); self.emit(Op::Await); self.emit(Op::NeedRes); self.patch(j); }
    /// Reparte el valor de arriba de la pila según el patrón, y lo quita.
    fn pat(&mut self, t: Nid, b: Bk) -> P<()> {
        self.guard()?;
        match self.n(t) {
            N::Id(n, v) => self.set(n, v, b), N::PDef(x, d) => { let j = self.emit(Op::Jdef(0)); self.ex(d)?; self.patch(j); self.pat(x, b)?; }
            N::PObj(l) => {
                self.at(t); self.emit(Op::NeedObj); let l = self.list(l); let rest = l.iter().any(|&x| matches!(self.n(x), N::Rest(_))); let mut keys = vec![];
                let src = if b != Bk::Init && l.iter().any(|&x| match self.n(x) { N::Prop { val, .. } => self.place(val), N::Rest(y) => self.place(y), _ => None }.is_some()) { let s = self.tmp(); self.emit(Op::Dup); self.emit(Op::Set(s)); s } else { NIL };
                for x in l { match self.n(x) {
                    // `({ a: b.c } = o)`: primero se calcula dónde, y luego se lee
                    N::Prop { key, val, comp, .. } if src != NIL && self.place(val).is_some() => {
                        let (t, d) = self.place(val).unwrap(); let name = match self.n(key) { N::Str(n) if !comp => Err(n), _ => { self.ex(key)?; self.emit(Op::ToKey); let s = self.tmp(); self.emit(Op::Set(s)); Ok(s) } }; keys.push(name);
                        self.target(t)?; self.emit(Op::Get(src)); match name { Ok(s) => { self.emit(Op::Get(s)); self.emit(Op::Idx); } Err(n) => { let i = self.ic(); self.emit(Op::Dot(n, i)); } } self.fill(t, d)?;
                    }
                    N::Rest(y) if src != NIL && self.place(y).is_some() => { self.target(y)?; self.emit(Op::Get(src)); for q in &keys { self.emit(match q { Ok(s) => Op::Get(*s), Err(n) => Op::Str(*n) }); } self.emit(Op::ObjRest(keys.len() as u32)); self.fill(y, NIL)?; }
                    N::Prop { key, val, comp, .. } => { self.emit(Op::Dup); match self.n(key) { N::Str(n) if !comp => { let i = self.ic(); self.emit(Op::Dot(n, i)); keys.push(Err(n)); } _ => { self.ex(key)?; if rest { self.emit(Op::ToKey); self.emit(Op::Dup); let s = self.tmp(); self.emit(Op::Set(s)); keys.push(Ok(s)); } self.emit(Op::Idx); } } self.pat(val, b)?; }
                    N::Rest(y) => { self.emit(Op::Dup); for q in &keys { self.emit(match q { Ok(s) => Op::Get(*s), Err(n) => Op::Str(*n) }); } self.emit(Op::ObjRest(keys.len() as u32)); self.pat(y, b)?; } _ => {}
                } } self.emit(Op::Pop);
            }
            N::PArr(l) => {
                let s = self.tmp(); self.at(t); self.emit(Op::Iter(1)); self.emit(Op::Set(s)); let l = self.list(l); let calm = b != Bk::Assign && l.iter().all(|&x| { let y = if let N::Rest(y) = self.n(x) { y } else { x }; matches!(self.n(y), N::Hole | N::Id(..)) });
                // si algo falla a medias, o se sale de un `yield`, hay que cerrar el iterador
                let a = self.pc(); if !calm { self.ctl.push(Ctl::Loop { labels: vec![], brk: vec![], cont: vec![], iter: s, asy: false }); }
                for x in l { let (y, next) = match self.n(x) { N::Rest(y) => (y, Op::RestV(s)), _ => (x, Op::NextV(s)) }; if let N::Hole = self.n(x) { self.emit(next); self.emit(Op::Pop); } else if b != Bk::Init && let Some((t, d)) = self.place(y) { self.target(t)?; self.emit(next); self.fill(t, d)?; } else { self.emit(next); self.pat(y, b)?; } }
                if calm { self.emit(Op::IterClose(s)); return Ok(()); } self.ctl.pop(); let z = self.pc(); self.emit(Op::IterClose(s)); let j = self.emit(Op::Jmp(0)); let h = self.pc(); self.hs.push((a, z, h)); self.rethrow(s, false); self.patch(j);
            }
            _ => { let two = self.target(t)?; for _ in 0..two { self.emit(Self::rot(two - 1)); } let n = self.n(t); self.store(n)?; self.emit(Op::Pop); }
        } Ok(())
    }

    // ---------- instrucciones ----------
    fn stmts(&mut self, l: L) -> P<()> { for i in self.p.l(l) { let s = self.p.ls[i]; self.stmt(s)?; } Ok(()) }
    fn end_ret(&mut self) -> P<()> {
        self.emit(Op::Undef); if self.fl & DERIVED != 0 { let l = std::mem::take(&mut self.outs); self.patches(l); if self.this == NIL { self.emit(Op::Empty); } else { let s = self.p.vars[self.this as usize].slot; self.emit(Op::GetR(s)); } self.emit(Op::RetD); } self.emit(Op::Ret); Ok(())
    }
    /// `return` con el valor ya en la pila: antes pasa por los `finally` y cierra los iteradores abiertos.
    fn ret(&mut self) -> P<()> {
        let mut l = vec![]; if self.ctl.iter().any(|c| matches!(c, Ctl::Fin(..) | Ctl::Loop { iter: 0..=0xFFFF_FFFE, .. })) { let s = self.ctl.iter().find_map(|c| if let Ctl::Fin(_, v, _) = c { Some(*v) } else { None }).unwrap_or_else(|| self.tmp()); self.emit(Op::Set(s)); l = self.unwind(0); self.emit(Op::Get(s)); }
        if self.fl & DERIVED != 0 { let j = self.emit(Op::Jmp(0)); self.outs.push(j); } else { self.emit(Op::Ret); } self.holes(l); Ok(())
    }
    /// Cierra lo que haya que cerrar para salir hasta ahí. Devuelve los `try` que va dejando atrás y desde qué instrucción: lo que falle a partir de ella ya no es suyo.
    fn unwind(&mut self, down_to: usize) -> Vec<(usize, u32)> { let mut out = vec![]; for i in (down_to..self.ctl.len()).rev() { match &self.ctl[i] { Ctl::Try(_) => out.push((i, self.pc())), Ctl::Fin(..) => { let j = self.emit(Op::Sub(0)); if let Ctl::Fin(l, ..) = &mut self.ctl[i] { l.push(j); } out.push((i, self.pc())); } Ctl::Loop { iter, asy, .. } if *iter != NIL => { let (s, a) = (*iter, *asy); self.shut(s, a); } _ => {} } } out }
    fn holes(&mut self, l: Vec<(usize, u32)>) { let e = self.pc(); for (i, s) in l { if let Ctl::Try(h) | Ctl::Fin(_, _, h) = &mut self.ctl[i] { h.push((s, e)); } } }
    /// De `a` a `z`, menos los huecos, lo que falle va a `to`.
    fn region(&mut self, mut a: u32, z: u32, holes: Holes, to: u32) { for (s, e) in holes.into_iter().chain([(z, z)]) { if a < s { self.hs.push((a, s, to)); } a = e; } }
    fn jump(&mut self, label: K, cont: bool, p: u32) -> P<()> {
        let Some(i) = self.ctl.iter().rposition(|c| match c { Ctl::Loop { labels, .. } => label == NOK || labels.contains(&label), Ctl::Block { labels, .. } => !cont && if label == NOK { labels.is_empty() } else { labels.contains(&label) }, Ctl::Fin(..) | Ctl::Try(_) => false }) else { return Err((if cont { "Illegal continue statement" } else { "Illegal break statement" }.into(), p)) };
        let l = self.unwind(if cont { i + 1 } else { i }); let j = self.emit(Op::Jmp(0)); self.holes(l); match &mut self.ctl[i] { Ctl::Loop { brk, cont: c, .. } => if cont { c.push(j) } else { brk.push(j) }, Ctl::Block { brk, .. } => brk.push(j), _ => {} } Ok(())
    }
    fn open_loop(&mut self, iter: u32, asy: bool) { let labels = std::mem::take(&mut self.labels); self.ctl.push(Ctl::Loop { labels, brk: vec![], cont: vec![], iter, asy }); }
    fn conts(&mut self) { if let Some(Ctl::Loop { cont, .. }) = self.ctl.last_mut() { let l = std::mem::take(cont); self.patches(l); } }
    fn close_loop(&mut self) { match self.ctl.pop() { Some(Ctl::Loop { brk, .. }) | Some(Ctl::Block { brk, .. }) => self.patches(brk), _ => {} } }
    /// Lo que haya dentro puede declarar con `using`: al salir, sea como sea, se cierra todo del último al primero.
    fn disposing(&mut self, asy: bool, f: impl FnOnce(&mut Self) -> P<()>) -> P<()> {
        let (s, r, v) = (self.tmp(), self.tmp(), self.tmp()); self.emit(Op::Disp(0, s)); let old = std::mem::replace(&mut self.disp, s); self.ctl.push(Ctl::Fin(vec![], v, vec![])); let a = self.pc(); f(self)?; self.disp = old; let z = self.pc();
        let (mut l, gaps) = match self.ctl.pop() { Some(Ctl::Fin(l, _, h)) => (l, h), _ => Default::default() }; l.push(self.emit(Op::Sub(0))); let end = self.emit(Op::Jmp(0));
        // si algo falla se apunta, y cerrar acaba lanzándolo
        let t = self.pc(); self.region(a, z, gaps, t); self.emit(Op::Disp(3, s)); l.push(self.emit(Op::Sub(0))); self.patches(l); self.emit(Op::Set(r));
        if asy { let top = self.pc(); self.emit(Op::Disp(5, s)); let j = self.emit(Op::Jf(0)); let q = self.pc(); self.emit(Op::Await); self.emit(Op::Pop); self.emit(Op::Jmp(top)); let h = self.pc(); self.hs.push((q, h, h)); self.emit(Op::Disp(3, s)); self.emit(Op::Jmp(top)); self.patch(j); } else { self.emit(Op::Disp(4, s)); }
        self.emit(Op::RetSub(r)); self.patch(end); Ok(())
    }
    fn stmt(&mut self, s: Nid) -> P<()> {
        self.guard()?; let s0 = self.slot; let n = self.n(s); if !matches!(n, N::For { .. } | N::ForIn { .. } | N::While(..) | N::Do(..) | N::Label(..)) && !self.labels.is_empty() { let labels = std::mem::take(&mut self.labels); self.ctl.push(Ctl::Block { labels, brk: vec![] }); self.stmt(s)?; self.close_loop(); return Ok(()); }
        if self.last != NIL && matches!(n, N::If(..) | N::While(..) | N::Do(..) | N::For { .. } | N::ForIn { .. } | N::Switch(..) | N::Try { .. } | N::With(..)) { self.emit(Op::Undef); self.emit(Op::Set(self.last)); }
        match n {
            N::Empty => {} N::Expr(e) => { self.at(e); if self.last != NIL { self.ex(e)?; self.emit(Op::Set(self.last)); } else { self.drop_ex(e)?; } }
            N::Var(kind @ 3.., l) => for d in self.list(l) { let N::Decl(b, init) = self.n(d) else { continue }; self.at(init); self.ex(init)?; self.emit(Op::Disp(kind - 2, self.disp)); self.pat(b, Bk::Init)?; },
            N::Using(l, asy) => self.disposing(asy, |g| g.stmts(l))?,
            N::Var(kind, l) => for d in self.list(l) { let N::Decl(b, init) = self.n(d) else { continue }; if init == NIL { if kind != 0 { self.emit(Op::Undef); self.pat(b, Bk::Init)?; } } else if kind == 0 && let N::Id(n, v) = self.n(b) && !self.dynamic(n, v).is_empty() { self.seek(n, v); self.at(init); self.ex(init)?; self.store(N::Id(n, v))?; self.emit(Op::Pop); } else { self.at(init); self.ex(init)?; self.pat(b, if kind == 0 { Bk::Var } else { Bk::Init })?; } },
            N::Block(sc, l) => { self.enter(sc)?; self.stmts(l)?; }
            N::If(c, a, b) => { let j = self.test(c, false)?; self.stmt(a)?; if b == NIL { self.patches(j); } else { let e = self.emit(Op::Jmp(0)); self.patches(j); self.stmt(b)?; self.patch(e); } }
            N::While(c, b) => { self.open_loop(NIL, false); let top = self.pc(); let j = self.test(c, false)?; self.stmt(b)?; self.conts(); self.emit(Op::Jmp(top)); self.patches(j); self.close_loop(); }
            N::Do(b, c) => { self.open_loop(NIL, false); let top = self.pc(); self.stmt(b)?; self.conts(); let j = self.test(c, true)?; for x in j { self.patch_to(x, top); } self.close_loop(); }
            N::For { sc, init, test, upd, body } => {
                if init != NIL && let N::Var(k @ 3.., _) = self.n(init) && !std::mem::take(&mut self.inside) { let labels = std::mem::take(&mut self.labels); return self.disposing(k == 4, |g| { g.labels = labels; g.inside = true; g.stmt(s) }); }
                let labels = std::mem::take(&mut self.labels); self.enter(sc)?; if init != NIL { let l = std::mem::replace(&mut self.last, NIL); self.stmt(init)?; self.last = l; } self.labels = labels;
                let cells: Vec<u32> = if sc == NIL { vec![] } else { self.p.l(self.p.scs[sc as usize].0).map(|i| self.p.vars[self.p.ls[i] as usize]).filter(|v| v.cap && v.kind == Vk::Let).map(|v| v.slot).collect() };
                for &c in &cells { self.emit(Op::CopyC(c)); } self.open_loop(NIL, false); let top = self.pc(); let j = if test == NIL { vec![] } else { self.test(test, false)? }; self.stmt(body)?; self.conts(); for c in cells { self.emit(Op::CopyC(c)); } if upd != NIL { self.drop_ex(upd)?; } self.emit(Op::Jmp(top)); self.patches(j); self.close_loop();
            }
            N::ForIn { sc, kind, decl, t, e, body } => {
                let labels = std::mem::take(&mut self.labels); let t = if let N::PDef(x, d) = self.n(t) { self.ex(d)?; self.pat(x, Bk::Var)?; x } else { t }; self.enter(sc)?; self.ex(e)?; self.at(e); self.emit(Op::Iter(kind)); let it = self.tmp(); self.emit(Op::Set(it)); if it > 65535 { return Err(("Too many variables".into(), self.p.n[s as usize].p)); } self.labels = labels;
                self.open_loop(if kind == 0 { NIL } else { it }, kind == 2); let top = self.pc(); let j = if kind == 2 { self.emit(Op::NextA(it)); self.emit(Op::Await); self.emit(Op::ResDone(0)) } else { self.emit(Op::ForOf(it as u16, 0)) }; let a = self.pc();
                if sc != NIL { for i in self.p.l(self.p.scs[sc as usize].0) { let v = self.p.vars[self.p.ls[i] as usize]; if v.cap { self.emit(Op::CellE(v.slot)); } } }
                if decl > 2 && decl < 9 { self.disposing(decl == 4, |g| { g.emit(Op::Disp(decl - 2, g.disp)); g.pat(t, Bk::Init)?; g.stmt(body) })?; } else { self.pat(t, match decl { 0 => Bk::Var, 9 => Bk::Assign, _ => Bk::Init })?; self.stmt(body)?; } self.conts(); let b = self.pc(); self.emit(Op::Jmp(top));
                if kind != 0 { let h = self.pc(); self.hs.push((a, b, h)); self.rethrow(it, kind == 2); } self.patch(j); self.close_loop();
            }
            N::Ret(e) => { if e == NIL { self.emit(Op::Undef); } else { self.at(e); self.ex(e)?; if self.fl & (ASYNC | GEN) == ASYNC | GEN { self.emit(Op::Await); } } self.ret()?; }
            N::Break(l) => self.jump(l, false, self.p.n[s as usize].p)?, N::Cont(l) => self.jump(l, true, self.p.n[s as usize].p)?, N::Throw(e) => { self.ex(e)?; self.at(s); self.emit(Op::Throw); }
            N::With(w, v, b) => { self.withs.push((w, v)); let r = self.stmt(b); self.withs.pop(); r?; }
            N::Label(l, b) => { self.labels.push(l); self.stmt(b)?; self.labels.clear(); }
            N::Switch(sc, e, l) => {
                self.ex(e)?; self.enter(sc)?; let x = self.tmp(); self.emit(Op::Set(x)); self.ctl.push(Ctl::Block { labels: vec![], brk: vec![] }); let l = self.list(l); let mut js = vec![]; let mut def = NIL as usize;
                for (i, &c) in l.iter().enumerate() { let N::Case(t, _) = self.n(c) else { continue }; if t == NIL { def = i; js.push(0); continue; } self.emit(Op::Get(x)); self.ex(t)?; self.emit(Op::SEq); js.push(self.emit(Op::Jt(0))); }
                let d = self.emit(Op::Jmp(0)); for (i, &c) in l.iter().enumerate() { let N::Case(_, b) = self.n(c) else { continue }; if i == def { self.patch(d); } else { self.patch(js[i]); } self.stmts(b)?; } if def == NIL as usize { self.patch(d); } self.close_loop();
            }
            N::Try { b, sc, param, h, f } => {
                let (mut x, mut r) = (0, 0); if f != NIL { (x, r) = (self.tmp(), self.tmp()); let v = self.tmp(); self.ctl.push(Ctl::Fin(vec![], v, vec![])); } if h != NIL { self.ctl.push(Ctl::Try(vec![])); } let a = self.pc(); self.stmt(b)?; let z = self.pc(); let gaps = if h != NIL && let Some(Ctl::Try(l)) = self.ctl.pop() { l } else { vec![] }; let mut ends = vec![]; if h != NIL || f != NIL { if f != NIL { let j = self.emit(Op::Sub(0)); if let Some(Ctl::Fin(l, ..)) = self.ctl.last_mut() { l.push(j); } } ends.push(self.emit(Op::Jmp(0))); }
                let mut z2 = z; if h != NIL { let t = self.pc(); self.region(a, z, gaps, t); if self.last != NIL { self.emit(Op::Undef); self.emit(Op::Set(self.last)); } let c0 = self.slot; if sc != NIL { let x = self.tmp(); self.emit(Op::Set(x)); self.enter(sc)?; self.emit(Op::Get(x)); } if param != NIL { self.pat(param, Bk::Init)?; } else { self.emit(Op::Pop); } self.stmt(h)?; self.slot = c0; z2 = self.pc(); if f != NIL { let j = self.emit(Op::Sub(0)); if let Some(Ctl::Fin(l, ..)) = self.ctl.last_mut() { l.push(j); } } ends.push(self.emit(Op::Jmp(0))); }
                if f != NIL { let (subs, gaps) = match self.ctl.pop() { Some(Ctl::Fin(l, _, h)) => (l, h), _ => Default::default() }; let t = self.pc(); self.region(a, z2, gaps, t); self.emit(Op::Set(x)); let j = self.emit(Op::Sub(0)); self.emit(Op::Get(x)); self.emit(Op::Throw); self.patch(j); self.patches(subs); self.emit(Op::Set(r)); let l = self.last; let old = if l != NIL { self.tmp() } else { 0 }; if l != NIL { for o in [Op::Get(l), Op::Set(old), Op::Undef, Op::Set(l)] { self.emit(o); } } self.stmt(f)?; if l != NIL { self.emit(Op::Get(old)); self.emit(Op::Set(l)); } self.emit(Op::RetSub(r)); }
                self.patches(ends);
            }
            N::ClassDecl(id, c) => { self.ex(c)?; self.pat(id, Bk::Init)?; }
            N::ExpDef(e) => { self.ex(e)?; self.set(k::def_, NIL, Bk::Init); }
            _ => return Err(("Unexpected token".into(), self.p.n[s as usize].p)),
        }
        self.slot = s0; Ok(())
    }
}
