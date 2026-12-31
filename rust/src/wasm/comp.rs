//! De la máquina de pila de WebAssembly a instrucciones de registros, comprobando los tipos por el camino.
//! Cada función ve una ventana de registros: primero sus parámetros y variables y luego su pila. Leer una variable o una constante no
//! cuesta nada: se apunta en la pila de mentira de aquí y la usa directamente quien la gasta.
use super::*;

/// 8 bytes por instrucción. `a` suele ser dónde se deja el resultado; `b` y `c`, de dónde se lee (juntos, un número de 32 bits).
#[derive(Clone, Copy, Debug)] pub struct Op { pub o: Oc, pub a: u16, pub b: u16, pub c: u16 }
impl Op { #[inline(always)] pub fn w(self) -> u32 { self.b as u32 | (self.c as u32) << 16 } }
#[rustfmt::skip] #[derive(Clone, Copy, PartialEq, Eq, Debug)] #[repr(u16)]
pub enum Oc {
    /** datos de la anterior */ Arg, Bad, Jmp, Jz, Jnz, BrT, Ret0, Ret1, RetN, Call, CallI, CallInd, Mov, Mov2, K32, KP, Sel, Sel2,
    Gget, Gget2, Gset, Gset2, RefF, Tget, Tset, Tsize, Tgrow, Tfill, Tcopy, Tinit, Edrop, Msize, Mgrow, Mcopy, Mfill, Minit, Ddrop, Throw, Rethrow, /** las de 128 bits, con `Arg` detrás */ Simd,
    /** dirección con un desplazamiento grande */ Ea, L8u, L8s, L8sl, L16u, L16s, L16sl, L32, L32sl, L64, /** la dirección es la suma de dos registros */ X8u, X16u, X32, X64, XS32, XS64, /** o de un registro y un número, dando la vuelta */ W8u, W32, W64, WS32, WS64, /** la dirección ya se sabe */ K8u, K32m, K64m, S8, S16, S32, S64, SK8, SK32, SK64,
    // comparaciones: con registro o constante, y las mismas saltando
    EqW, NeW, LtSW, LtUW, GtSW, GtUW, LeSW, LeUW, GeSW, GeUW, EqWI, NeWI, LtSWI, LtUWI, GtSWI, GtUWI, LeSWI, LeUWI, GeSWI, GeUWI,
    EqL, NeL, LtSL, LtUL, GtSL, GtUL, LeSL, LeUL, GeSL, GeUL, EqLI, NeLI, LtSLI, LtULI, GtSLI, GtULI, LeSLI, LeULI, GeSLI, GeULI,
    JEqW, JNeW, JLtSW, JLtUW, JGtSW, JGtUW, JLeSW, JLeUW, JGeSW, JGeUW, JEqWI, JNeWI, JLtSWI, JLtUWI, JGtSWI, JGtUWI, JLeSWI, JLeUWI, JGeSWI, JGeUWI,
    JEqL, JNeL, JLtSL, JLtUL, JGtSL, JGtUL, JLeSL, JLeUL, JGeSL, JGeUL, JEqLI, JNeLI, JLtSLI, JLtULI, JGtSLI, JGtULI, JLeSLI, JLeULI, JGeSLI, JGeULI,
    EqF, NeF, LtF, LeF, EqD, NeD, LtD, LeD, JEqF, JNeF, JLtF, JLeF, JNltF, JNleF, JEqD, JNeD, JLtD, JLeD, JNltD, JNleD,
    ClzW, CtzW, PopW, AddW, SubW, MulW, DivSW, DivUW, RemSW, RemUW, AndW, OrW, XorW, ShlW, ShrSW, ShrUW, RotlW, RotrW, AddWI, MulWI, AndWI, OrWI, XorWI, ShlWI, ShrSWI, ShrUWI,
    ClzL, CtzL, PopL, AddL, SubL, MulL, DivSL, DivUL, RemSL, RemUL, AndL, OrL, XorL, ShlL, ShrSL, ShrUL, RotlL, RotrL, AddLI, MulLI, AndLI, OrLI, XorLI, ShlLI, ShrSLI, ShrULI,
    AbsF, NegF, CeilF, FloorF, TruncF, NearF, SqrtF, AddF, SubF, MulF, DivF, MinF, MaxF, CopyF, AbsD, NegD, CeilD, FloorD, TruncD, NearD, SqrtD, AddD, SubD, MulD, DivD, MinD, MaxD, CopyD,
    Wrap, TWsF, TWuF, TWsD, TWuD, ExtS, TLsF, TLuF, TLsD, TLuD, CFsW, CFuW, CFsL, CFuL, Demo, CDsW, CDuW, CDsL, CDuL, Prom, E8W, E16W, E8L, E16L, E32L,
    QWsF, QWuF, QWsD, QWuD, QLsF, QLuF, QLsD, QLuD,
}
use Oc::*;
use T::*;
const CW: [Oc; 10] = [EqW, NeW, LtSW, LtUW, GtSW, GtUW, LeSW, LeUW, GeSW, GeUW]; const CWI: [Oc; 10] = [EqWI, NeWI, LtSWI, LtUWI, GtSWI, GtUWI, LeSWI, LeUWI, GeSWI, GeUWI];
const CL: [Oc; 10] = [EqL, NeL, LtSL, LtUL, GtSL, GtUL, LeSL, LeUL, GeSL, GeUL]; const CLI: [Oc; 10] = [EqLI, NeLI, LtSLI, LtULI, GtSLI, GtULI, LeSLI, LeULI, GeSLI, GeULI];
const JW: [Oc; 10] = [JEqW, JNeW, JLtSW, JLtUW, JGtSW, JGtUW, JLeSW, JLeUW, JGeSW, JGeUW]; const JWI: [Oc; 10] = [JEqWI, JNeWI, JLtSWI, JLtUWI, JGtSWI, JGtUWI, JLeSWI, JLeUWI, JGeSWI, JGeUWI];
const JL: [Oc; 10] = [JEqL, JNeL, JLtSL, JLtUL, JGtSL, JGtUL, JLeSL, JLeUL, JGeSL, JGeUL]; const JLI: [Oc; 10] = [JEqLI, JNeLI, JLtSLI, JLtULI, JGtSLI, JGtULI, JLeSLI, JLeULI, JGeSLI, JGeULI];
/// La comparación contraria, y la misma con los dos lados cambiados.
const NOT: [usize; 10] = [1, 0, 8, 9, 6, 7, 4, 5, 2, 3]; const FLIP: [usize; 10] = [0, 1, 4, 5, 2, 3, 8, 9, 6, 7];
/// Si `o` es una comparación, el salto que hace lo mismo cuando sale `when`.
fn fused(o: Oc, when: bool) -> Option<Oc> {
    for (c, j) in [(&CW, &JW), (&CWI, &JWI), (&CL, &JL), (&CLI, &JLI)] { if let Some(i) = c.iter().position(|x| *x == o) { return Some(j[if when { i } else { NOT[i] }]); } }
    Some(match (o, when) { (EqF, true) | (NeF, false) => JEqF, (NeF, true) | (EqF, false) => JNeF, (LtF, true) => JLtF, (LeF, true) => JLeF, (LtF, false) => JNltF, (LeF, false) => JNleF, (EqD, true) | (NeD, false) => JEqD, (NeD, true) | (EqD, false) => JNeD, (LtD, true) => JLtD, (LeD, true) => JLeD, (LtD, false) => JNltD, (LeD, false) => JNleD, _ => return None })
}
fn negated(o: Oc) -> Option<Oc> { for c in [&CW, &CWI, &CL, &CLI] { if let Some(i) = c.iter().position(|x| *x == o) { return Some(c[NOT[i]]); } } Some(match o { EqF => NeF, NeF => EqF, EqD => NeD, NeD => EqD, _ => return None }) }
/// Las cuentas, en el orden de sus códigos desde 0x67.
#[rustfmt::skip] const NUM: [Oc; 0x5E] = [
    ClzW, CtzW, PopW, AddW, SubW, MulW, DivSW, DivUW, RemSW, RemUW, AndW, OrW, XorW, ShlW, ShrSW, ShrUW, RotlW, RotrW, ClzL, CtzL, PopL, AddL, SubL, MulL, DivSL, DivUL, RemSL, RemUL, AndL, OrL, XorL, ShlL, ShrSL, ShrUL, RotlL, RotrL,
    AbsF, NegF, CeilF, FloorF, TruncF, NearF, SqrtF, AddF, SubF, MulF, DivF, MinF, MaxF, CopyF, AbsD, NegD, CeilD, FloorD, TruncD, NearD, SqrtD, AddD, SubD, MulD, DivD, MinD, MaxD, CopyD,
    Wrap, TWsF, TWuF, TWsD, TWuD, ExtS, Mov, TLsF, TLuF, TLsD, TLuD, CFsW, CFuW, CFsL, CFuL, Demo, CDsW, CDuW, CDsL, CDuL, Prom, Mov, Mov, Mov, Mov, E8W, E16W, E8L, E16L, E32L,
];
/// Las que pueden llevar una constante corta al lado.
const IMM: [(Oc, Oc); 16] = [(AddW, AddWI), (MulW, MulWI), (AndW, AndWI), (OrW, OrWI), (XorW, XorWI), (ShlW, ShlWI), (ShrSW, ShrSWI), (ShrUW, ShrUWI), (AddL, AddLI), (MulL, MulLI), (AndL, AndLI), (OrL, OrLI), (XorL, XorLI), (ShlL, ShlLI), (ShrSL, ShrSLI), (ShrUL, ShrULI)];
fn swaps(o: Oc) -> bool { matches!(o, AddW | MulW | AndW | OrW | XorW | AddL | MulL | AndL | OrL | XorL) }

/// Dónde va a parar lo que se lanza desde `from..to`. `tag`: solo ese tipo. Deja los datos en `at` y lo lanzado en `x`, si lo quieren.
pub struct Hand { pub from: u32, pub to: u32, pub tag: Option<u32>, pub go: u32, pub at: u16, pub x: Option<u16>, /** qué bloque es, por orden de apertura */ pub seq: u32, /** `delegate`: que siga buscando desde ese bloque */ pub skip: Option<u32> }
/// Una función traducida: registros de parámetros, de parámetros y variables, y en total.
pub struct Body { pub ops: Box<[Op]>, pub k: Box<[u64]>, pub np: u16, pub nl: u16, pub nr: u16, pub hs: Box<[Hand]> }
impl Body { pub fn bytes(&self) -> usize { size_of::<Body>() + self.ops.len() * 8 + self.k.len() * 8 + self.hs.len() * size_of::<Hand>() } }

/// Dónde está un valor de la pila: en su sitio, en una variable o es una constante.
#[derive(Clone, Copy, PartialEq, Debug)] enum Val { S, L(u16), K(u64) }
#[derive(Clone, Copy, Debug)] struct It { t: T, v: Val, at: u16 }
/// Lo que recibe y lo que deja un bloque.
#[derive(Clone, Copy)] enum Bt { None, One(T), Sig(u32) }
#[derive(Clone, Copy, PartialEq)] enum Ck { Block, Loop, If, Else, Try, Catch, Table }
struct Ctl { k: Ck, bt: Bt, /** pila al empezar y registro donde empieza */ h: usize, at: u16, /** pila sin fondo: aquí ya no se llega */ open: bool, was: bool, start: u32, fix: Vec<u32>, els: Option<u32>, seq: u32, hs: Vec<Hand>, /** lo que atrapa un `try_table`: tipo, si quiere lo lanzado y a qué bloque va */ catches: Vec<(Option<u32>, bool, u32)> }
const REL: u32 = 1 << 31; const TOP: usize = 60_000;
/// Marca de que un salto corto no llega: se repite con saltos largos.
const FAR: &str = "%lejos";

struct Cx<'a> { m: &'a Module, r: Rd<'a>, loc: Vec<(T, u16)>, nl: u16, max: usize, st: Vec<It>, ctl: Vec<Ctl>, ops: Vec<Op>, k: Vec<u64>, hs: Vec<Hand>, /** aquí no se llega: se comprueba, pero no se escribe */ dead: bool, /** última etiqueta y última instrucción que deja un resultado */ fence: usize, wr: usize, wide: bool, seq: u32 }

pub fn func(m: &Module, f: u32) -> E<Body> {
    let (a, b) = m.code[(f - m.nimp) as usize]; let r = match one(m, f, a, b, false) { Err(e) if e == FAR => one(m, f, a, b, true), r => r }; r.map_err(|e| format!("Compiling function #{f} failed: {e}"))
}
fn one(m: &Module, f: u32, a: u32, b: u32, wide: bool) -> E<Body> {
    let mut r = Rd { b: &m.src[..b as usize], p: a as usize }; let sig = m.sig(f); let (mut loc, mut at) = (Vec::with_capacity(sig.p.len() + 8), 0usize); for &t in &sig.p { loc.push((t, at as u16)); at += t.wide() as usize; } let np = at as u16;
    for _ in 0..r.u32()? { let n = r.u32()? as usize; let t = r.ty()?; if loc.len() + n > 50_000 { return bad("local count too large"); } for _ in 0..n { loc.push((t, at as u16)); at += t.wide() as usize; } } if at > TOP { return bad("function too large"); }
    let Some(ti) = m.fsig.get(f as usize) else { return bad("no such function") }; let mut c = Cx { m, r, loc, nl: at as u16, max: at.max(width(&sig.r)), st: vec![], ctl: vec![], ops: Vec::with_capacity((b - a) as usize / 2), k: vec![], hs: vec![], dead: false, fence: 0, wr: usize::MAX, wide, seq: 0 };
    c.open(Ck::Block, Bt::Sig(*ti), 0, at as u16); while !c.ctl.is_empty() { c.step().map_err(|e| if e == FAR { e } else { format!("{e} @+{}", c.r.p) })?; } if c.r.p != b as usize { return bad("operators remaining after end of function"); }
    Ok(Body { ops: c.ops.into(), k: c.k.into(), np, nl: c.nl, nr: (c.max + 4).min(65535) as u16, hs: c.hs.into() })
}
const fn single(t: T) -> &'static [T] { match t { I32 => &[I32], I64 => &[I64], F32 => &[F32], F64 => &[F64], V128 => &[V128], Func => &[Func], Ext => &[Ext], Exn => &[Exn], Any => &[Any] } }

impl<'a> Cx<'a> {
    // ---------- pila ----------
    fn top(&self) -> u16 { self.st.last().map_or(self.nl, |i| i.at + i.t.wide()) }
    fn put(&mut self, t: T, v: Val) -> E<u16> { let at = self.top(); let n = at as usize + t.wide() as usize; if n > TOP { return bad("function too large"); } self.max = self.max.max(n); self.st.push(It { t, v, at }); Ok(at) }
    fn push(&mut self, t: T) -> E<u16> { self.put(t, Val::S) }
    fn pop(&mut self, want: T) -> E<It> {
        let c = self.ctl.last().ok_or("no block")?; if self.st.len() == c.h { return if c.open { Ok(It { t: want, v: Val::S, at: self.top() }) } else { bad(format!("not enough arguments on the stack, expected {}", want.name())) }; }
        let i = self.st.pop().ok_or("empty stack")?; if i.t != want && i.t != Any && want != Any { return bad(format!("type error, expected {}, got {}", want.name(), i.t.name())); } Ok(i)
    }
    fn pops(&mut self, l: &[T]) -> E<()> { for &t in l.iter().rev() { self.pop(t)?; } Ok(()) }
    fn pushes(&mut self, l: &[T]) -> E<()> { for &t in l { self.push(t)?; } Ok(()) }
    fn ins(&self, b: Bt) -> &'a [T] { match b { Bt::Sig(i) => &self.m.sigs[i as usize].p, _ => &[] } }
    fn outs(&self, b: Bt) -> &'a [T] { match b { Bt::Sig(i) => &self.m.sigs[i as usize].r, Bt::One(t) => single(t), Bt::None => &[] } }

    // ---------- escribir ----------
    fn e(&mut self, o: Oc, a: u16, b: u16, c: u16) { if !self.dead { self.ops.push(Op { o, a, b, c }); } }
    fn ew(&mut self, o: Oc, a: u16, w: u32) { self.e(o, a, w as u16, (w >> 16) as u16); }
    /// Una que solo escribe en `a`: si luego va a una variable, se le cambia el destino.
    fn ed(&mut self, o: Oc, a: u16, b: u16, c: u16) { if !self.dead { self.wr = self.ops.len(); self.ops.push(Op { o, a, b, c }); } }
    fn edw(&mut self, o: Oc, a: u16, w: u32) { self.ed(o, a, w as u16, (w >> 16) as u16); }
    /// ¿Acaba de escribir la última instrucción en `at`, sin que nadie pueda saltar en medio?
    fn fresh(&self, i: &It) -> bool { i.v == Val::S && !self.dead && self.wr != usize::MAX && self.wr + 1 == self.ops.len() && self.fence <= self.wr && self.ops[self.wr].a == i.at }
    fn konst(&mut self, at: u16, k: u64) { if k <= u32::MAX as u64 { self.ew(K32, at, k as u32); } else if !self.dead { let i = self.k.iter().rev().take(16).position(|x| *x == k).map(|i| self.k.len() - 1 - i); let i = i.unwrap_or_else(|| { self.k.push(k); self.k.len() - 1 }); self.ew(KP, at, i as u32); } }
    fn mov(&mut self, i: &It, to: u16) { let o = if i.t == V128 { Mov2 } else { Mov }; match i.v { Val::S if i.at == to => {} Val::S => self.e(o, to, i.at, 0), Val::L(r) if r == to => {} Val::L(r) => self.e(o, to, r, 0), Val::K(k) => self.konst(to, k) } }
    /// El registro donde está; una constante se escribe antes en su sitio.
    fn reg(&mut self, i: &It) -> u16 { match i.v { Val::S => i.at, Val::L(r) => r, Val::K(k) => { self.konst(i.at, k); i.at } } }
    fn settle(&mut self, i: usize) { let it = self.st[i]; if it.v != Val::S { self.mov(&it, it.at); self.st[i].v = Val::S; } }
    fn flush(&mut self, from: usize) { for i in from..self.st.len() { self.settle(i); } }
    /// Antes de cambiar una variable (o de un bloque, donde puede cambiar): lo pendiente que la use se copia a su sitio.
    fn spill(&mut self, r: Option<u16>) { for i in 0..self.st.len() { if let Val::L(x) = self.st[i].v && r.is_none_or(|r| r == x) { self.settle(i); } } }

    // ---------- bloques y saltos ----------
    fn open(&mut self, k: Ck, bt: Bt, h: usize, at: u16) { self.seq += 1; self.ctl.push(Ctl { k, bt, h, at, open: false, was: self.dead, start: self.ops.len() as u32, fix: vec![], els: None, seq: self.seq, hs: vec![], catches: vec![] }); }
    fn bt(&mut self) -> E<Bt> { let b = *self.r.b.get(self.r.p).ok_or("unexpected end")?; if b == 0x40 { self.r.p += 1; return Ok(Bt::None); } if b & 0xC0 == 0x40 { return Ok(Bt::One(self.r.ty()?)); } let i = self.r.u32()?; self.m.types.get(i as usize).map(|&s| Bt::Sig(s)).ok_or_else(|| "block type index out of bounds".into()) }
    fn enter(&mut self, k: Ck, bt: Bt) -> E<()> {
        let l = self.ins(bt); let n = l.len(); let from = self.st.len().saturating_sub(n).max(self.ctl.last().ok_or("no block")?.h); self.flush(from); self.spill(None); self.pops(l)?; let (h, at) = (self.st.len(), self.top()); self.open(k, bt, h, at); self.pushes(l)?; if k == Ck::Loop { self.fence = self.ops.len(); } Ok(())
    }
    fn patch(&mut self, f: u32) -> E<()> { let to = self.ops.len(); let i = (f & !REL) as usize; if f & REL != 0 { let d = to as i64 - i as i64 - 1; self.ops[i].c = i16::try_from(d).map_err(|_| FAR)? as u16; } else { (self.ops[i].b, self.ops[i].c) = (to as u16, (to >> 16) as u16); } self.fence = to; Ok(()) }
    fn unreachable(&mut self) -> E<()> { let c = self.ctl.last_mut().ok_or("no block")?; c.open = true; self.st.truncate(c.h); self.dead = true; Ok(()) }
    fn label(&self, d: u32) -> E<usize> { self.ctl.len().checked_sub(d as usize + 1).ok_or_else(|| format!("invalid branch depth: {d}")) }
    /// Lo que hay que dejar al saltar a un bloque.
    fn wants(&self, l: usize) -> &'a [T] { let c = &self.ctl[l]; if c.k == Ck::Loop { self.ins(c.bt) } else { self.outs(c.bt) } }
    /// Comprueba que arriba de la pila está `w`. Devuelve desde dónde.
    fn ready(&mut self, w: &[T]) -> E<usize> {
        let c = self.ctl.last().ok_or("no block")?; let (h, open) = (c.h, c.open); if self.st.len() - h < w.len() && open { self.pops(w)?; let from = self.st.len(); self.pushes(w)?; return Ok(from); }
        let Some(from) = self.st.len().checked_sub(w.len()).filter(|&f| f >= h) else { return bad("not enough arguments on the stack for a branch") }; if let Some((i, t)) = self.st[from..].iter().zip(w).find(|(i, t)| i.t != **t && i.t != Any) { return bad(format!("type error in branch, expected {}, got {}", t.name(), i.t.name())); } Ok(from)
    }
    fn shifts(&self, l: usize, from: usize) -> bool { let mut to = self.ctl[l].at; self.st[from..].iter().any(|i| { let r = i.v != Val::S || i.at != to; to += i.t.wide(); r }) }
    /// Salta al bloque dejando sus valores donde los espera. Van a sitios más bajos, así que de abajo arriba no se pisan.
    fn leap(&mut self, l: usize, from: usize) { let mut to = self.ctl[l].at; for i in from..self.st.len() { let it = self.st[i]; self.mov(&it, to); to += it.t.wide(); } self.link(l, Jmp, 0); }
    fn link(&mut self, l: usize, o: Oc, a: u16) { if self.dead { return; } let c = &mut self.ctl[l]; if c.k == Ck::Loop { let s = c.start; self.ew(o, a, s); } else { c.fix.push(self.ops.len() as u32); self.ew(o, a, 0); } }
    /// Salta si la condición sale `when`. Devuelve qué hay que completar con el destino.
    fn when(&mut self, i: It, when: bool) -> u32 {
        if !self.wide && self.fresh(&i) && let Some(o) = fused(self.ops[self.wr].o, when) { let x = self.ops.pop().unwrap(); self.wr = usize::MAX; self.e(o, x.b, x.c, 0); return (self.ops.len() as u32 - 1) | REL; }
        let r = self.reg(&i); self.e(if when { Jnz } else { Jz }, r, 0, 0); (self.ops.len() as u32).wrapping_sub(1)
    }
    fn end(&mut self) -> E<()> {
        let l = self.ctl.len() - 1; let out = self.outs(self.ctl[l].bt); let from = self.ready(out)?; if from != self.ctl[l].h { return bad("expected fewer elements on the stack for fallthru"); }
        if l == 0 { if self.ctl[0].fix.is_empty() { self.ret(out)?; self.ctl.pop(); return Ok(()); } self.flush(0); for f in std::mem::take(&mut self.ctl[0].fix) { self.patch(f)?; } self.dead = false; self.st.clear(); self.pushes(out)?; self.ret(out)?; self.ctl.pop(); return Ok(()); }
        self.flush(from); let k = self.ctl[l].k; if k == Ck::If && self.ins(self.ctl[l].bt) != out { return bad("type error in fallthru: if without else"); }
        if k == Ck::Catch { let mut to = self.ctl[l].at; for i in from..self.st.len() { let it = self.st[i]; self.mov(&it, to); to += it.t.wide(); } }
        let end = self.ops.len() as u32; let mut c = self.ctl.pop().ok_or("no block")?; if k == Ck::Catch { c.h -= 1; } self.st.truncate(c.h);
        if k == Ck::Table && !c.was {
            // cada cosa que atrapa salta desde aquí a su bloque; quien llega bien, pasa de largo
            let over = (!self.dead && !c.catches.is_empty()).then(|| { self.e(Jmp, 0, 0, 0); self.ops.len() as u32 - 1 }); self.dead = false;
            for &(tag, want, to) in &c.catches { let go = self.ops.len() as u32; let h = self.st.len(); let at = self.top(); let l: &[T] = match tag { Some(t) => &self.m.sigs[self.m.tags[t as usize] as usize].p, None => &[] }; self.pushes(l)?; let x = if want { Some(self.push(Exn)?) } else { None }; self.fence = self.ops.len(); let l = self.ctl.len() - 1 - to as usize; self.leap(l, h); self.st.truncate(h); c.hs.push(Hand { from: c.start, to: end, tag, go, at, x, seq: c.seq, skip: None }); }
            if let Some(f) = over { self.patch(f)?; }
        }
        self.hs.append(&mut c.hs); if let Some(f) = c.els { self.dead = false; self.patch(f)?; } for f in c.fix { self.dead = false; self.patch(f)?; } self.dead = c.was; self.fence = self.ops.len(); self.pushes(out)
    }
    fn ret(&mut self, l: &'a [T]) -> E<()> { if let [t] = l && t.wide() == 1 { let i = self.pop(*t)?; let r = self.reg(&i); self.e(Ret1, r, 0, 0); return Ok(()); } if l.is_empty() { self.e(Ret0, 0, 0, 0); return Ok(()); } let from = self.st.len().saturating_sub(l.len()); self.flush(from); self.pops(l)?; let at = self.top(); self.e(RetN, at, width(l) as u16, 0); Ok(()) }

    // ---------- operaciones ----------
    fn small(i: &It, big: bool) -> Option<i16> { let Val::K(k) = i.v else { return None }; i16::try_from(if big { k as i64 } else { k as u32 as i32 as i64 }).ok() }
    fn bin(&mut self, o: Oc, t: T) -> E<()> {
        let (mut b, mut a) = (self.pop(t)?, self.pop(t)?); if swaps(o) && matches!(a.v, Val::K(_)) { std::mem::swap(&mut a, &mut b); } let at = a.at.min(b.at); let mut o = o;
        let k = Self::small(&b, t == I64); let k = if matches!(o, SubW | SubL) && let Some(k) = k.and_then(i16::checked_neg) { o = if o == SubW { AddW } else { AddL }; Some(k) } else { k };
        if let (Some(k), Some(x)) = (k, IMM.iter().find(|x| x.0 == o)) { let r = self.reg(&a); let d = self.push(t)?; debug_assert_eq!(d, at); self.ed(x.1, d, r, k as u16); return Ok(()); }
        let (rb, ra) = (self.reg(&b), self.reg(&a)); let d = self.push(t)?; self.ed(o, d, ra, rb); Ok(())
    }
    fn cmp(&mut self, i: usize, t: T) -> E<()> {
        let (mut b, mut a, mut i) = (self.pop(t)?, self.pop(t)?, i); if matches!(a.v, Val::K(_)) { std::mem::swap(&mut a, &mut b); i = FLIP[i]; } let (rr, ri) = if t == I64 { (&CL, &CLI) } else { (&CW, &CWI) };
        if let Some(k) = Self::small(&b, t == I64) { let r = self.reg(&a); let d = self.push(I32)?; self.ed(ri[i], d, r, k as u16); return Ok(()); } let (rb, ra) = (self.reg(&b), self.reg(&a)); let d = self.push(I32)?; self.ed(rr[i], d, ra, rb); Ok(())
    }
    fn fcmp(&mut self, i: u8, t: T) -> E<()> { let (b, a) = (self.pop(t)?, self.pop(t)?); let (rb, ra) = (self.reg(&b), self.reg(&a)); let d = self.push(I32)?; let o = if t == F32 { [EqF, NeF, LtF, LtF, LeF, LeF] } else { [EqD, NeD, LtD, LtD, LeD, LeD] }[i as usize]; if i == 3 || i == 5 { self.ed(o, d, rb, ra) } else { self.ed(o, d, ra, rb) } Ok(()) }
    fn un(&mut self, o: Oc, a: T, r: T) -> E<()> { let i = self.pop(a)?; let x = self.reg(&i); let d = self.push(r)?; self.ed(o, d, x, 0); Ok(()) }
    /// Solo cambia de nombre: los mismos bits en el mismo sitio.
    fn recast(&mut self, a: T, r: T) -> E<()> { let i = self.pop(a)?; self.put(r, i.v)?; Ok(()) }
    fn mem(&self) -> E<()> { if self.m.mem.is_some() { Ok(()) } else { bad("memory index 0 exceeds number of declared memories (0)") } }
    fn arg(&mut self, max: u32) -> E<u32> { self.mem()?; let a = self.r.u32()?; if a > max { return bad(format!("invalid alignment; expected maximum alignment is {max}, actual alignment is {a}")); } self.r.u32() }
    /// Dirección lista para usar: registro y desplazamiento corto.
    fn addr(&mut self, i: &It, off: u32) -> (u16, u16) {
        if let Val::K(k) = i.v { let s = k as u32 as u64 + off as u64; if s <= u32::MAX as u64 { self.konst(i.at, s); return (i.at, 0); } }
        let r = self.reg(i); if off <= 0xFFFF { return (r, off as u16); } self.e(Ea, i.at, r, 0); self.ew(Arg, 0, off); (i.at, 0)
    }
    fn fixed(i: &It, off: u32) -> Option<u32> { let Val::K(k) = i.v else { return None }; (k as u32).checked_add(off) }
    fn load(&mut self, o: Oc, t: T, align: u32) -> E<()> {
        let off = self.arg(align)?; let i = self.pop(I32)?;
        if let (Some(k), Some(x)) = (Self::fixed(&i, off), match o { L8u => Some(K8u), L32 => Some(K32m), L64 => Some(K64m), _ => None }) { let d = self.push(t)?; self.edw(x, d, k); return Ok(()); }
        if off == 0 && self.fresh(&i) && self.ops[self.wr].o == AddW && let Some(x) = match o { L8u => Some(X8u), L16u => Some(X16u), L32 => Some(X32), L64 => Some(X64), _ => None } { let p = self.ops.pop().unwrap(); let d = self.push(t)?; self.ed(x, d, p.b, p.c); return Ok(()); }
        if off == 0 && self.fresh(&i) && self.ops[self.wr].o == AddWI && let Some(x) = match o { L8u => Some(W8u), L32 => Some(W32), L64 => Some(W64), _ => None } { let p = self.ops.pop().unwrap(); let d = self.push(t)?; self.ed(x, d, p.b, p.c); return Ok(()); }
        let (r, off) = self.addr(&i, off); let d = self.push(t)?; self.ed(o, d, r, off); Ok(())
    }
    fn lane(&mut self, n: u8) -> E<u16> { let i = self.r.take(1)?[0]; if i < n { Ok(i as u16) } else { bad(format!("invalid lane index {i}")) } }
    fn simd(&mut self, o: u32) -> E<()> {
        use super::simd::Form; let Some(f) = super::simd::form(o) else { return bad(format!("invalid numeric opcode 0xfd{o:02x}")) };
        let ((a, b, c), (x, y)) = match f {
            Form::Load(n) => { let off = self.arg(n)?; let i = self.pop(I32)?; let (r, off) = self.addr(&i, off); ((self.push(V128)?, r, off), (0, 0)) }
            Form::Store(n) => { let off = self.arg(n)?; let (v, i) = (self.pop(V128)?, self.pop(I32)?); let rv = self.reg(&v); let (r, off) = self.addr(&i, off); ((rv, r, off), (0, 0)) }
            Form::LoadLane(n) | Form::StoreLane(n) => { let off = self.arg(n)?; let l = self.lane(16 >> n)?; let (v, i) = (self.pop(V128)?, self.pop(I32)?); let rv = self.reg(&v); let (r, off) = self.addr(&i, off); let d = if matches!(f, Form::LoadLane(_)) { self.push(V128)? } else { 0 }; ((d, r, off), (rv, l)) }
            Form::Const => { let (a, b) = (self.r.u64le()?, self.r.u64le()?); let d = self.push(V128)?; self.konst(d, a); self.konst(d + 1, b); return Ok(()); }
            Form::Shuffle => { for i in 0..16 { if self.r.b.get(self.r.p + i).is_none_or(|&x| x >= 32) { return bad("invalid shuffle mask"); } } let l = [self.r.u64le()?, self.r.u64le()?]; let (b, a) = (self.pop(V128)?, self.pop(V128)?); let (ra, rb) = (self.reg(&a), self.reg(&b)); let n = self.k.len(); if !self.dead { self.k.extend(l); } ((self.push(V128)?, ra, rb), (n as u16, (n >> 16) as u16)) }
            Form::Splat(t) => { let i = self.pop(t)?; let r = self.reg(&i); ((self.push(V128)?, r, 0), (0, 0)) } Form::Take(t, n) => { let l = self.lane(n)?; let i = self.pop(V128)?; let r = self.reg(&i); ((self.push(t)?, r, 0), (0, l)) }
            Form::Put(t, n) => { let l = self.lane(n)?; let (x, a) = (self.pop(t)?, self.pop(V128)?); let (ra, rx) = (self.reg(&a), self.reg(&x)); ((self.push(V128)?, ra, rx), (0, l)) }
            Form::One | Form::Test => { let i = self.pop(V128)?; let r = self.reg(&i); ((self.push(if let Form::One = f { V128 } else { I32 })?, r, 0), (0, 0)) }
            Form::Shift | Form::Two => { let (b, a) = (self.pop(if let Form::Two = f { V128 } else { I32 })?, self.pop(V128)?); let (ra, rb) = (self.reg(&a), self.reg(&b)); ((self.push(V128)?, ra, rb), (0, 0)) }
            Form::Three => { let (c, b, a) = (self.pop(V128)?, self.pop(V128)?, self.pop(V128)?); let (ra, rb, rc) = (self.reg(&a), self.reg(&b), self.reg(&c)); ((self.push(V128)?, ra, rb), (rc, 0)) }
        };
        self.e(Simd, a, b, c); self.e(Arg, o as u16, x, y); Ok(())
    }
    fn store(&mut self, o: Oc, t: T, align: u32) -> E<()> {
        let off = self.arg(align)?; let (v, i) = (self.pop(t)?, self.pop(I32)?);
        if off == 0 && let Val::L(rv) = v.v && self.fresh(&i) && let Some(x) = match (self.ops[self.wr].o, o) { (AddWI, S32) => Some(WS32), (AddWI, S64) => Some(WS64), (AddW, S32) => Some(XS32), (AddW, S64) => Some(XS64), _ => None } { let p = self.ops.pop().unwrap(); self.wr = usize::MAX; self.e(x, p.b, rv, p.c); return Ok(()); } let rv = self.reg(&v);
        if let (Some(k), Some(x)) = (Self::fixed(&i, off), match o { S8 => Some(SK8), S32 => Some(SK32), S64 => Some(SK64), _ => None }) { self.ew(x, rv, k); return Ok(()); } let (r, off) = self.addr(&i, off); self.e(o, r, rv, off); Ok(())
    }
    fn assign(&mut self, i: It, r: u16) { self.spill(Some(r)); if self.fresh(&i) { let w = self.wr; self.ops[w].a = r; self.wr = usize::MAX; } else { self.mov(&i, r); } }
    fn local(&mut self) -> E<(T, u16)> { let i = self.r.u32()?; self.loc.get(i as usize).copied().ok_or_else(|| format!("invalid local index: {i}")) }
    fn table(&mut self) -> E<(u16, T)> { let i = self.r.u32()?; match self.m.tabs.get(i as usize) { Some(t) if i < 65536 => Ok((i as u16, t.0)), _ => bad(format!("table index {i} out of bounds")) } }
    fn call(&mut self, s: u32) -> E<u16> { let s: &'a Sig = &self.m.sigs[s as usize]; let from = self.st.len().saturating_sub(s.p.len()).max(self.ctl.last().ok_or("no block")?.h); self.flush(from); self.pops(&s.p)?; let at = self.top(); self.pushes(&s.r)?; self.max = self.max.max(at as usize + width(&s.p)); Ok(at) }
    fn three(&mut self) -> E<[u16; 3]> { let (c, b, a) = (self.pop(I32)?, self.pop(I32)?, self.pop(I32)?); Ok([self.reg(&a), self.reg(&b), self.reg(&c)]) }
    /// Los datos de un tipo de excepción.
    fn tag(&mut self) -> E<(u32, &'a [T])> { let t = self.r.u32()?; let s = *self.m.tags.get(t as usize).ok_or("tag index out of bounds")?; Ok((t, &self.m.sigs[s as usize].p)) }

    fn step(&mut self) -> E<()> {
        let o = self.r.u8()?;
        match o {
            0x00 => { self.e(Bad, 0, 0, 0); self.unreachable()?; } 0x01 => {} 0x02 => { let b = self.bt()?; self.enter(Ck::Block, b)?; } 0x03 => { let b = self.bt()?; self.enter(Ck::Loop, b)?; }
            0x04 => { let b = self.bt()?; let i = self.pop(I32)?; let l = self.ins(b); let from = self.st.len().saturating_sub(l.len()).max(self.ctl.last().ok_or("no block")?.h); let i = if self.st[from..].iter().any(|i| i.v != Val::S) || self.st.iter().any(|i| matches!(i.v, Val::L(_))) { let r = self.reg(&i); self.flush(from); self.spill(None); It { v: if r == i.at { Val::S } else { Val::L(r) }, ..i } } else { i }; let f = self.when(i, false); let dead = self.dead; self.enter(Ck::If, b)?; if !dead { self.ctl.last_mut().unwrap().els = Some(f); } }
            0x05 => { let l = self.ctl.len() - 1; if self.ctl[l].k != Ck::If { return bad("else does not match an if"); } let from = self.ready(self.wants(l))?; if from != self.ctl[l].h { return bad("expected fewer elements on the stack for fallthru"); } self.flush(from); self.link(l, Jmp, 0); let c = &mut self.ctl[l]; c.k = Ck::Else; c.open = false; let (was, els, h, bt) = (c.was, c.els.take(), c.h, c.bt); self.dead = was; if let Some(f) = els { self.patch(f)?; } self.st.truncate(h); self.pushes(self.ins(bt))?; }
            0x0B => self.end()?,
            0x0C => { let d = self.r.u32()?; let l = self.label(d)?; let from = self.ready(self.wants(l))?; self.leap(l, from); self.unreachable()?; }
            0x0D => { let d = self.r.u32()?; let l = self.label(d)?; let i = self.pop(I32)?; let from = self.ready(self.wants(l))?;
                if self.shifts(l, from) { let f = self.when(i, false); let dead = self.dead; self.leap(l, from); if !dead { self.patch(f)?; } }
                else { let f = self.when(i, true); if !self.dead { if self.ctl[l].k == Ck::Loop { let s = self.ctl[l].start; let i = (f & !REL) as usize; if f & REL != 0 { self.ops[i].c = i16::try_from(s as i64 - i as i64 - 1).map_err(|_| FAR)? as u16; } else { (self.ops[i].b, self.ops[i].c) = (s as u16, (s >> 16) as u16); } } else { self.ctl[l].fix.push(f); } } } }
            0x0E => { let n = self.r.u32()? as usize; if n > 65_520 || n > self.r.b.len() - self.r.p { return bad("br_table too large"); } let l: Vec<usize> = (0..=n).map(|_| { let d = self.r.u32()?; self.label(d) }).collect::<E<_>>()?; let i = self.pop(I32)?; let r = self.reg(&i); let many = self.wants(l[n]).len(); self.ew(BrT, r, n as u32); let at = self.ops.len(); let mut stubs: Vec<(usize, Vec<usize>)> = vec![];
                for (j, &x) in l.iter().enumerate() { if self.wants(x).len() != many { return bad("br_table: label arity inconsistent with previous"); } let from = self.ready(self.wants(x))?; if self.dead { continue; } if self.shifts(x, from) { self.e(Jmp, 0, 0, 0); match stubs.iter_mut().find(|s| s.0 == x) { Some(s) => s.1.push(at + j), None => stubs.push((x, vec![at + j])) } } else { self.link(x, Jmp, 0); } }
                for (x, l) in stubs { for j in l { self.patch(j as u32)?; } let from = self.ready(self.wants(x))?; self.leap(x, from); } self.unreachable()?; }
            0x0F => { let l = self.outs(self.ctl[0].bt); self.ready(l)?; self.ret(l)?; self.unreachable()?; }
            0x10 => { let f = self.r.u32()?; let s = *self.m.fsig.get(f as usize).ok_or("function index out of bounds")?; let at = self.call(s)?; self.ew(if f < self.m.nimp { CallI } else { Call }, at, f); }
            0x11 => { let i = self.r.u32()?; let s = *self.m.types.get(i as usize).ok_or("type index out of bounds")?; let (t, k) = self.table()?; if k != Func { return bad("call_indirect: immediate table is not of function type"); } let i = self.pop(I32)?; let r = self.reg(&i); let at = self.call(s)?; self.e(CallInd, r, at, t); self.ew(Arg, 0, s); }
            0x1A => { self.pop(Any)?; }
            0x1B | 0x1C => { let want = if o == 0x1C { if self.r.u32()? != 1 { return bad("invalid number of types for select"); } Some(self.r.ty()?) } else { None }; let (c, b, a) = (self.pop(I32)?, self.pop(want.unwrap_or(Any))?, self.pop(want.unwrap_or(Any))?); let t = want.unwrap_or(if a.t == Any { b.t } else { a.t }); if want.is_none() && t.is_ref() || (b.t != t && b.t != Any && t != Any) { return bad("select without type is restricted to number and simd types of the same type"); }
                let (rc, rb) = (self.reg(&c), self.reg(&b)); self.mov(&a, a.at); let d = self.push(t)?; debug_assert!(self.dead || d == a.at); self.e(if t == V128 { Sel2 } else { Sel }, d, rc, rb); }
            0x20 => { let (t, r) = self.local()?; self.put(t, Val::L(r))?; } 0x21 => { let (t, r) = self.local()?; let i = self.pop(t)?; self.assign(i, r); } 0x22 => { let (t, r) = self.local()?; let i = self.pop(t)?; self.assign(i, r); self.put(t, Val::L(r))?; }
            0x23 => { let g = self.r.u32()?; let t = self.m.globs.get(g as usize).ok_or("invalid global index")?.0; let d = self.push(t)?; self.edw(if t == V128 { Gget2 } else { Gget }, d, g); }
            0x24 => { let g = self.r.u32()?; let (t, m) = *self.m.globs.get(g as usize).ok_or("invalid global index")?; if !m { return bad("immutable global cannot be assigned"); } let i = self.pop(t)?; let r = self.reg(&i); self.ew(if t == V128 { Gset2 } else { Gset }, r, g); }
            0x25 => { let (t, k) = self.table()?; let i = self.pop(I32)?; let r = self.reg(&i); let d = self.push(k)?; self.ed(Tget, d, r, t); } 0x26 => { let (t, k) = self.table()?; let (v, i) = (self.pop(k)?, self.pop(I32)?); let (v, i) = (self.reg(&v), self.reg(&i)); self.e(Tset, i, v, t); }
            0x28 => self.load(L32, I32, 2)?, 0x29 => self.load(L64, I64, 3)?, 0x2A => self.load(L32, F32, 2)?, 0x2B => self.load(L64, F64, 3)?, 0x2C => self.load(L8s, I32, 0)?, 0x2D => self.load(L8u, I32, 0)?, 0x2E => self.load(L16s, I32, 1)?, 0x2F => self.load(L16u, I32, 1)?,
            0x30 => self.load(L8sl, I64, 0)?, 0x31 => self.load(L8u, I64, 0)?, 0x32 => self.load(L16sl, I64, 1)?, 0x33 => self.load(L16u, I64, 1)?, 0x34 => self.load(L32sl, I64, 2)?, 0x35 => self.load(L32, I64, 2)?,
            0x36 => self.store(S32, I32, 2)?, 0x37 => self.store(S64, I64, 3)?, 0x38 => self.store(S32, F32, 2)?, 0x39 => self.store(S64, F64, 3)?, 0x3A => self.store(S8, I32, 0)?, 0x3B => self.store(S16, I32, 1)?, 0x3C => self.store(S8, I64, 0)?, 0x3D => self.store(S16, I64, 1)?, 0x3E => self.store(S32, I64, 2)?,
            0x3F | 0x40 => { if self.r.u8()? != 0 { return bad("invalid memory index"); } self.mem()?; if o == 0x3F { let d = self.push(I32)?; self.ed(Msize, d, 0, 0); } else { let i = self.pop(I32)?; let r = self.reg(&i); let d = self.push(I32)?; self.e(Mgrow, d, r, 0); } }
            0x41 => { let k = self.r.i32()? as u32 as u64; self.put(I32, Val::K(k))?; } 0x42 => { let k = self.r.i64()? as u64; self.put(I64, Val::K(k))?; } 0x43 => { let k = self.r.u32le()? as u64; self.put(F32, Val::K(k))?; } 0x44 => { let k = self.r.u64le()?; self.put(F64, Val::K(k))?; }
            0x45 | 0x50 => { let t = if o == 0x45 { I32 } else { I64 }; let i = self.pop(t)?; if o == 0x45 && self.fresh(&i) && let Some(n) = negated(self.ops[self.wr].o) { let w = self.wr; self.ops[w].o = n; self.push(I32)?; } else { let r = self.reg(&i); let d = self.push(I32)?; self.ed(if o == 0x45 { EqWI } else { EqLI }, d, r, 0); } }
            0x46..=0x4F => self.cmp((o - 0x46) as usize, I32)?, 0x51..=0x5A => self.cmp((o - 0x51) as usize, I64)?, 0x5B..=0x60 => self.fcmp(o - 0x5B, F32)?, 0x61..=0x66 => self.fcmp(o - 0x61, F64)?,
            0xAD => self.recast(I32, I64)?, 0xBC => self.recast(F32, I32)?, 0xBD => self.recast(F64, I64)?, 0xBE => self.recast(I32, F32)?, 0xBF => self.recast(I64, F64)?,
            0x67..=0xC4 => { let k = NUM[(o - 0x67) as usize]; match o {
                0x67..=0x69 => self.un(k, I32, I32)?, 0x6A..=0x78 => self.bin(k, I32)?, 0x79..=0x7B => self.un(k, I64, I64)?, 0x7C..=0x8A => self.bin(k, I64)?, 0x8B..=0x91 => self.un(k, F32, F32)?, 0x92..=0x98 => self.bin(k, F32)?, 0x99..=0x9F => self.un(k, F64, F64)?, 0xA0..=0xA6 => self.bin(k, F64)?,
                _ => { let (a, r) = match o { 0xA7 => (I64, I32), 0xA8 | 0xA9 => (F32, I32), 0xAA | 0xAB => (F64, I32), 0xAC => (I32, I64), 0xAE | 0xAF => (F32, I64), 0xB0 | 0xB1 => (F64, I64), 0xB2 | 0xB3 => (I32, F32), 0xB4 | 0xB5 => (I64, F32), 0xB6 => (F64, F32), 0xB7 | 0xB8 => (I32, F64), 0xB9 | 0xBA => (I64, F64), 0xBB => (F32, F64), 0xC0 | 0xC1 => (I32, I32), _ => (I64, I64) }; self.un(k, a, r)? } } }
            0xD0 => { let t = self.r.rf()?; self.put(t, Val::K(NULL))?; } 0xD1 => { let i = self.pop(Any)?; if !i.t.is_ref() && i.t != Any { return bad("ref.is_null: expected a reference type"); } let r = self.reg(&i); let d = self.push(I32)?; self.ed(EqLI, d, r, -1i16 as u16); }
            0xD2 => { let f = self.r.u32()?; if f as usize >= self.m.fsig.len() { return bad("function index out of bounds"); } let d = self.push(Func)?; self.edw(RefF, d, f); }
            0xFC => { let s = self.r.u32()?; self.misc(s)?; } 0xFD => { let s = self.r.u32()?; self.simd(s)?; }
            // ---------- excepciones: las de antes (try, catch) y las nuevas (try_table) ----------
            0x06 => { let b = self.bt()?; self.enter(Ck::Try, b)?; }
            0x07 | 0x19 => { let (tag, l): (_, &[T]) = if o == 7 { let (t, l) = self.tag()?; (Some(t), l) } else { (None, &[]) }; let i = self.ctl.len() - 1; if !matches!(self.ctl[i].k, Ck::Try | Ck::Catch) { return bad("catch does not match a try"); } let from = self.ready(self.wants(i))?; if from != self.ctl[i].h { return bad("expected fewer elements on the stack for fallthru"); } let end = self.ops.len() as u32; self.flush(from);
                let first = self.ctl[i].k == Ck::Try; if first && !self.ctl[i].was { self.ctl[i].hs.push(Hand { from: end, to: end, tag: None, go: 0, at: 0, x: None, seq: 0, skip: None }); } self.leap(i, from); let c = &mut self.ctl[i]; let h = if first { c.h } else { c.h - 1 }; c.k = Ck::Catch; c.open = false; c.h = h + 1; let (was, seq, start, at) = (c.was, c.seq, c.start, c.at); self.dead = was; self.st.truncate(h); let x = self.push(Exn)?; debug_assert_eq!(x, at);
                self.pushes(l)?; let go = self.ops.len() as u32; self.fence = go as usize; if !was { let c = &mut self.ctl[i]; let to = c.hs[0].to; c.hs.push(Hand { from: start, to, tag, go, at: x + 1, x: Some(x), seq, skip: None }); } }
            0x18 => { let d = self.r.u32()?; let i = self.ctl.len() - 1; if self.ctl[i].k != Ck::Try { return bad("delegate does not match a try"); } let l = (i.checked_sub(1).ok_or("delegate does not match a try")?).checked_sub(d as usize).ok_or("invalid branch depth")?; let (seq, skip) = (self.ctl[i].seq, self.ctl[l].seq); let (from, to) = (self.ctl[i].start, self.ops.len() as u32); if !self.ctl[i].was { self.ctl[i].hs.push(Hand { from, to, tag: None, go: 0, at: 0, x: None, seq, skip: Some(skip) }); } self.end()?; }
            0x08 => { let (t, l) = self.tag()?; let from = self.st.len().saturating_sub(l.len()).max(self.ctl.last().ok_or("no block")?.h); self.flush(from); self.pops(l)?; let at = self.top(); self.ew(Throw, at, t); self.unreachable()?; }
            0x09 => { let d = self.r.u32()?; let l = self.label(d)?; if self.ctl[l].k != Ck::Catch { return bad("rethrow not targeting catch or catch-all"); } let at = self.ctl[l].at; self.e(Rethrow, at, 0, 0); self.unreachable()?; }
            0x0A => { let i = self.pop(Exn)?; let r = self.reg(&i); self.e(Rethrow, r, 0, 0); self.unreachable()?; }
            0x1F => { let b = self.bt()?; let n = self.r.u32()?; if n > 10_000 { return bad("too many catch clauses"); } let mut l = vec![]; for _ in 0..n {
                let k = self.r.u8()?; if k > 3 { return bad("invalid catch kind in try table"); } let (tag, p): (_, &[T]) = if k < 2 { let (t, p) = self.tag()?; (Some(t), p) } else { (None, &[]) }; let d = self.r.u32()?; let x = self.label(d)?; let mut have = p.to_vec(); if k & 1 == 1 { have.push(Exn); } if have != self.wants(x) { return bad("type error in branch of a catch clause"); } l.push((tag, k & 1 == 1, d)); }
                self.enter(Ck::Table, b)?; self.ctl.last_mut().unwrap().catches = l; }
            _ => return bad(format!("invalid opcode 0x{o:x}")),
        } Ok(())
    }
    fn misc(&mut self, s: u32) -> E<()> {
        match s {
            0..=7 => { let o = [QWsF, QWuF, QWsD, QWuD, QLsF, QLuF, QLsD, QLuD][s as usize]; self.un(o, if s & 2 == 0 { F32 } else { F64 }, if s < 4 { I32 } else { I64 })?; }
            8 | 9 => { let i = self.r.u32()?; let Some(n) = self.m.data_known() else { return bad("data count section required") }; if i >= n || i > 65535 { return bad("invalid data segment index"); } if s == 9 { self.e(Ddrop, 0, i as u16, 0); return Ok(()); } if self.r.u8()? != 0 { return bad("invalid memory index"); } self.mem()?; let [a, b, c] = self.three()?; self.e(Minit, a, b, c); self.ew(Arg, 0, i); }
            10 => { if self.r.u8()? != 0 || self.r.u8()? != 0 { return bad("invalid memory index"); } self.mem()?; let [a, b, c] = self.three()?; self.e(Mcopy, a, b, c); } 11 => { if self.r.u8()? != 0 { return bad("invalid memory index"); } self.mem()?; let [a, b, c] = self.three()?; self.e(Mfill, a, b, c); }
            12 | 13 => { let i = self.r.u32()?; let Some(t) = self.m.elems.get(i as usize).filter(|_| i < 65536).map(|e| e.t) else { return bad("invalid element segment index") }; if s == 13 { self.e(Edrop, 0, i as u16, 0); return Ok(()); } let (x, k) = self.table()?; if k != t { return bad("table.init: type mismatch"); } let [a, b, c] = self.three()?; self.e(Tinit, a, b, c); self.e(Arg, 0, i as u16, x); }
            14 => { let ((d, a), (s, b)) = (self.table()?, self.table()?); if a != b { return bad("table.copy: type mismatch"); } let [x, y, z] = self.three()?; self.e(Tcopy, x, y, z); self.e(Arg, 0, d, s); }
            15 => { let (t, k) = self.table()?; let (n, v) = (self.pop(I32)?, self.pop(k)?); let (n, v) = (self.reg(&n), self.reg(&v)); let d = self.push(I32)?; self.e(Tgrow, d, v, n); self.e(Arg, 0, t, 0); } 16 => { let (t, _) = self.table()?; let d = self.push(I32)?; self.ed(Tsize, d, t, 0); }
            17 => { let (t, k) = self.table()?; let (n, v, i) = (self.pop(I32)?, self.pop(k)?, self.pop(I32)?); let (n, v, i) = (self.reg(&n), self.reg(&v), self.reg(&i)); self.e(Tfill, i, v, n); self.e(Arg, 0, t, 0); }
            _ => return bad(format!("invalid numeric opcode 0xfc{s:02x}")),
        } Ok(())
    }
}
