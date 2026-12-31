//! De las órdenes de un programa de dibujo (`lanes.rs`) a las que entienden las tarjetas gráficas en Windows (DXBC, de Direct3D 11): casi una a una, y sin el compilador de Microsoft.
//! Aquí ya no queda nada escrito por la página: solo órdenes nuestras, con cada número comprobado.
use crate::gl::Linked;
use crate::glsl::{B, Shader};
use crate::lanes::{O, Op, Tex};

const NONE: u32 = u32::MAX;
/// Dónde está un número: de trabajo, fijo, de los que manda la página, de los de cada dibujo, de lo que entra, de lo que sale, o en una lista.
#[derive(Clone, Copy, PartialEq, Debug)]
enum P { T(u32), K(u32), C(u32), D(u32), In(u32), Out(u32), X(u32, u32), /** con índice: (lista, desde, índice) */ Xr(u32, u32, u32), /** lo que manda la página, con índice de cuatro en cuatro: (desde, cuál de los cuatro, índice) */ Cr(u32, u32, u32), Cv(u32), /** de la lista de fijos */ Ir(u32, u32), /** cuatro seguidos, y cuáles se escriben */ V(u32, u32), Res(u32), /** lo mismo, pero solo su primer número */ One(u32), Smp(u32), Nil, Depth, No }
use P::*;
/// Una textura que mira el programa: el número que dice en qué sitio está puesta, y de qué clase tiene que ser.
#[derive(Clone, Copy, PartialEq, Debug)] pub struct Slot { pub uni: u32, pub dim: u8, pub shadow: bool, pub kind: u8 }
pub struct Made { pub code: Vec<u8>, pub slots: Vec<Slot> }
/// Cómo viene un dato de cada vértice. `every`: 0 uno por vértice, 1 por copia, 2 cada varias copias. `tight`: siempre en direcciones múltiplos de 4.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Default, Debug)] pub struct From { pub on: bool, pub ty: u32, pub n: u8, pub norm: bool, pub int: bool, pub every: u8, pub tight: bool }
/// Desde dónde se cuentan las texturas con los datos de los vértices, y la de los índices de los puntos.
pub const FEED: u32 = 16; pub const LIST: u32 = 32; /** si lo que manda la página no cabe donde siempre, aquí */ pub const BULK: u32 = 33; pub const CB: u32 = 4096 * 4;
/// Las vueltas que puede dar un punto, sumando todos sus bucles.
const LAPS: u32 = 1 << 15;
#[derive(Clone, Copy)] enum Tab { /** en la lista de fijos */ Fix(u32), /** en una lista de trabajo: cuál, desde, cada cuántos */ List(u32, u32, u32), /** uno a uno */ Slow }

struct E<'a> { o: Vec<u32>, s: &'a Shader, frag: bool, map: Vec<P>, tabs: Vec<Option<Tab>>, xs: Vec<u32>, fixed: Vec<u32>, hold: u32, tmp: u32, top: u32, slots: Vec<Slot>, /** cuántas vueltas lleva entre todos los bucles */ laps: u32, bulk: bool, /** las texturas que mira guardan varios puntos en cada uno (solo para lo nuestro) */ many: bool, bad: Option<&'static str> }
fn neg(a: P) -> (P, u32) { (a, 0x41) } fn abs(a: P) -> (P, u32) { (a, 0x81) }
impl From { fn size(&self) -> u32 { match self.ty { 0x1400 | 0x1401 => 1, 0x1402 | 0x1403 | 0x140B => 2, _ => 4 } } }
impl<'a> E<'a> {
    fn new(s: &'a Shader, frag: bool) -> E<'a> {
        let mut e = E { o: vec![], s, frag, map: vec![No; s.code.nregs + 1], tabs: vec![], xs: vec![], fixed: vec![], hold: 0, tmp: 0, top: 0, slots: vec![], laps: 0, bulk: s.nuni > CB, many: false, bad: None };
        for &(r, v) in &s.code.ks { e.map[r as usize] = K(v); } for o in &s.code.pre { if o.o == O::Uni { e.map[o.d as usize] = C(o.x); } }
        // Las listas de registros que se leen con índice: las fijas van aparte; las demás, si nadie más las ordena de otra manera, a una lista de verdad.
        let mut on = vec![false; s.code.tabs.len()]; for o in &s.code.ops { if matches!(o.o, O::Idx | O::IdxSt) { on[o.x as usize] = true; } }
        for (t, on) in s.code.tabs.iter().zip(on) { e.tabs.push(on.then(|| {
            if t.iter().all(|&r| matches!(e.map[r as usize], K(_))) { let at = e.fixed.len() as u32; if at as usize + t.len() <= 4096 { e.fixed.extend(t.iter().map(|&r| if let K(v) = e.map[r as usize] { v } else { 0 })); return Tab::Fix(at); } }
            let mut seen = std::collections::HashSet::new(); if t.iter().all(|&r| e.map[r as usize] == No && seen.insert(r)) && e.xs.iter().sum::<u32>() + (t.len() as u32) < 3000 { let x = e.xs.len() as u32; e.xs.push(t.len() as u32); for (j, &r) in t.iter().enumerate() { e.map[r as usize] = X(x, j as u32); } return Tab::List(x, 0, 1); }
            if let (X(x, a), X(y, b)) = (e.map[t[0] as usize], e.map[t[1] as usize]) { let s = b.wrapping_sub(a); if x == y && t.iter().enumerate().all(|(k, &r)| e.map[r as usize] == X(x, a.wrapping_add(s.wrapping_mul(k as u32)))) && b > a { return Tab::List(x, a, s); } } Tab::Slow
        })); }
        e
    }
    // ---------- escribir órdenes ----------
    fn arg(o: &mut Vec<u32>, p: P, m: u32, to: bool) {
        let one = |i: u32| if to { 2 | 16 << (i & 3) } else { 10 | (i & 3) << 4 }; let ext = if m != 0 { 1u32 << 31 } else { 0 }; let mut put = |t: u32, l: &[u32]| { o.push(t | ext); if m != 0 { o.push(m); } o.extend(l); }; let rel = |t: u32| [0x10_000A | (t & 3) << 4, t / 4];
        match p {
            T(i) => put(0x10_0000 | one(i), &[i / 4]), K(v) => put(0x4001, &[v]), C(i) => put(0x20_8000 | one(i), &[0, i / 4]), D(i) => put(0x20_8000 | one(i), &[1, i / 4]), In(i) => put(0x10_1000 | one(i), &[i / 4]), Out(i) => put(0x10_2000 | one(i), &[i / 4]),
            X(x, j) => put(0x20_3000 | one(0), &[x, j]), Xr(x, b, t) => { let r = rel(t); put(0x620_3000 | one(0), &[x, b, r[0], r[1]]) } Cr(b, c, t) => { let r = rel(t); put(0x620_8000 | one(c), &[0, b, r[0], r[1]]) } Cv(t) => { let r = rel(t); put(0x420_8E46, &[0, r[0], r[1]]) } Ir(b, t) => { let r = rel(t); put(0xD0_900A, &[b, r[0], r[1]]) }
            V(r, m) => put(0x10_0000 | if to { 2 | m << 4 } else { 0xE46 }, &[r]), Res(t) => put(0x10_7E46, &[t]), One(t) => put(0x10_7006, &[t]), Smp(s) => put(0x10_6000, &[s]), Nil => put(0xD000, &[]), Depth => put(0xC001, &[]), No => put(0x4001, &[0]),
        }
    }
    fn put(&mut self, op: u32, ext: &[u32], to: &[P], from: &[(P, u32)]) {
        let at = self.o.len(); self.o.push(0); for (i, x) in ext.iter().enumerate() { self.o.push(x | if i + 1 < ext.len() { 1 << 31 } else { 0 }); } for &p in to { Self::arg(&mut self.o, p, 0, true); } for &(p, m) in from {
            // El signo de un número fijo va en el propio número: las tarjetas no hacen caso del de fuera.
            let (p, m) = match p { K(v) if m != 0 => { let int = matches!(op & 0x7FF, 30 | 32..=42); let v = if m & 0x80 == 0 { v } else if int { (v as i32).wrapping_abs() as u32 } else { v & !(1 << 31) }; (K(if m & 0x40 == 0 { v } else if int { v.wrapping_neg() } else { v ^ 1 << 31 }), 0) } p => (p, m) };
            Self::arg(&mut self.o, p, m, false);
        }
        self.o[at] = op | ((self.o.len() - at) as u32) << 24 | if ext.is_empty() { 0 } else { 1 << 31 };
    }
    fn i(&mut self, op: u32, to: P, from: &[P]) { let f: Vec<(P, u32)> = from.iter().map(|&p| (p, 0)).collect(); self.put(op, &[], &[to], &f); }
    /// Un número de trabajo para dentro de una orden; o cuatro seguidos.
    fn t(&mut self) -> P { self.tmp += 1; self.top = self.top.max(self.tmp); T(self.tmp - 1) }
    fn v(&mut self) -> u32 { self.tmp = self.tmp.next_multiple_of(4) + 4; self.top = self.top.max(self.tmp); self.tmp / 4 - 1 }
    fn n(&mut self, op: u32, from: &[P]) -> P { let t = self.t(); self.i(op, t, from); t }
    fn id(p: P) -> u32 { if let T(t) = p { t } else { 0 } }
    fn uni(&mut self, i: u32) -> P { if !self.bulk { return C(i); } let t = self.t(); self.put(165, &RAW, &[t], &[(K(i * 4), 0), (One(BULK), 0)]); t }
    fn src(&mut self, r: u32) -> P { if r == NONE { return K(0); } match self.map[r as usize] { X(x, j) => self.n(54, &[X(x, j)]), C(i) => self.uni(i), No => K(0), p => p } }
    fn set(&mut self, r: u32, f: impl FnOnce(&mut Self, P)) { match self.map[r as usize] { d @ T(_) => f(self, d), d @ X(..) => { let t = self.t(); f(self, t); self.i(54, d, &[t]); } _ => {} } }

    // ---------- el programa ----------
    /// Reparte los números de trabajo y pone a cero los que puedan leerse sin haberlos escrito.
    fn ready(&mut self) {
        let c = &self.s.code; let all: Vec<Op> = c.pre.iter().chain(&c.ops).copied().collect(); let mut next = 0; let mut give = |m: &mut P| if *m == No { *m = T(next); next += 1; };
        let mut set = vec![false; self.map.len()]; let mut zero = vec![]; let mut undo: Vec<(usize, Vec<u32>)> = vec![]; let shift = c.pre.len(); for r in 0..self.map.len() { set[r] = !matches!(self.map[r], No | X(..)); }
        let ends = |i: usize| c.ops.get(i).and_then(|o| match o.o { O::JNone => Some(o.x as usize), _ => None }); let mut tops: Vec<(usize, usize)> = c.ops.iter().enumerate().filter(|o| o.1.o == O::Jmp).map(|(i, o)| (o.x as usize, i + 1)).collect(); tops.sort(); let tops_all = tops.is_empty(); let mut tops = tops.into_iter().peekable();
        for (i, o) in all.iter().enumerate() {
            if o.o == O::Uni && i < shift { continue; } if i >= shift { let i = i - shift; while undo.last().is_some_and(|u| u.0 <= i) { for r in undo.pop().unwrap().1 { set[r as usize] = false; } } while tops.peek().is_some_and(|t| t.0 <= i) { undo.push((tops.next().unwrap().1, vec![])); } }
            srcs(o, &c.texs, &c.tabs, &mut |r| if !std::mem::replace(&mut set[r as usize], true) { zero.push(r); }); dsts(o, &c.texs, &c.tabs, &mut |r| { give(&mut self.map[r as usize]); if !std::mem::replace(&mut set[r as usize], true) { if let Some(u) = undo.last_mut() { u.1.push(r); } } }); if let Some(e) = i.checked_sub(shift).and_then(ends) { undo.push((e, vec![])); undo.sort_by(|a, b| b.0.cmp(&a.0)); }
        }
        for &r in &zero { give(&mut self.map[r as usize]); } for (k, l) in &self.s.sys { if !matches!(*k, "coord" | "front" | "dot") { for &r in l { if r != NONE { give(&mut self.map[r as usize]); } } } } for o in &self.s.outs { for &r in &o.regs { if r != NONE { give(&mut self.map[r as usize]); } } }
        self.laps = next; if !tops_all { next += 1; self.i(54, T(self.laps), &[K(0)]); } self.hold = next; self.tmp = next; self.top = next; for (k, l) in &self.s.sys { if matches!(*k, "pos" | "size" | "color" | "data" | "depth" | "alive") { zero.extend(l.iter().filter(|r| **r != NONE)); } } for o in &self.s.outs { zero.extend(o.regs.iter().filter(|r| **r != NONE)); } zero.sort(); zero.dedup(); let alive = self.s.sys.get("alive").map_or(NONE, |a| a[0]); for r in zero { let d = self.map[r as usize]; if matches!(d, T(_) | X(..)) { self.i(54, d, &[K(if r == alive { !0 } else { 0 })]); } }
    }
    fn run(&mut self) {
        let c = &self.s.code; for o in &c.pre { if o.o != O::Uni { self.op(o); } } let mut loops: Vec<(usize, usize)> = c.ops.iter().enumerate().filter(|o| o.1.o == O::Jmp).map(|(i, o)| (o.x as usize, i + 1)).collect(); loops.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.cmp(&a.1))); let mut next = loops.into_iter().peekable();
        // `open`: dónde acaba cada trozo abierto, y si es de los que se repiten.
        let mut open: Vec<(usize, bool)> = vec![]; for i in 0..=c.ops.len() {
            while open.last().is_some_and(|o| o.0 == i && !o.1) { open.pop(); self.o.push(0x100_0015); } if open.last().is_some_and(|o| o.0 < i) { return self.bad = Some("control flow"); } while next.peek().is_some_and(|l| l.0 == i) { open.push((next.next().unwrap().1, true)); self.o.push(0x100_0030); /* un bucle sin fin colgaría la tarjeta, y con ella la pantalla */ let n = T(self.laps); self.tmp = self.hold; self.i(30, n, &[n, K(1)]); let m = self.n(79, &[K(LAPS), n]); self.put(3 | 1 << 18, &[], &[], &[(m, 0)]); } let Some(o) = c.ops.get(i) else { break };
            match o.o {
                O::Jmp => { if open.pop() != Some((i + 1, true)) { return self.bad = Some("control flow"); } self.o.push(0x100_0016); }
                O::JNone => { self.tmp = self.hold; let a = self.src(o.a); let end = o.x as usize; if open.iter().rev().find(|l| l.1).is_some_and(|l| l.0 == end) { self.put(3, &[], &[], &[(a, 0)]); } else { self.put(31 | 1 << 18, &[], &[], &[(a, 0)]); open.push((end, false)); } }
                _ => self.op(o),
            }
        }
    }
    fn op(&mut self, o: &Op) {
        self.tmp = self.hold; let k = o.o.reads(); let a = if k > 0 { self.src(o.a) } else { No }; let b = if k > 1 { self.src(o.b) } else { No }; let c = if k > 2 { self.src(o.c) } else { No }; let d = o.d; let one = K(0x3F80_0000);
        macro_rules! go { ($op:expr, $($x:expr),*) => { self.set(d, |e, d| e.i($op, d, &[$($x),*])) } } macro_rules! mo { ($op:expr, $($x:expr),*) => { self.set(d, |e, d| e.put($op, &[], &[d], &[$($x),*])) } }
        match o.o {
            O::Mov | O::Uni => { let a = if o.o == O::Uni { self.uni(o.x) } else { a }; go!(54, a) } O::Neg => mo!(54, neg(a)), O::Abs => mo!(54, abs(a)), O::Floor => go!(65, a), O::Ceil => go!(66, a), O::Trunc => go!(67, a), O::Round => go!(64, a), O::Fract => go!(26, a), O::Sqrt => go!(75, a), O::Isqrt => go!(68, a), O::Rcp => go!(14, one, a), O::Exp2 => go!(25, a), O::Log2 => go!(47, a),
            O::Sign => { let p = self.n(49, &[K(0), a]); let m = self.n(49, &[a, K(0)]); let m = self.n(1, &[m, K(0xBF80_0000)]); go!(55, p, one, m) } O::Sin => self.set(d, |e, d| e.put(77, &[], &[d, Nil], &[(a, 0)])), O::Cos => self.set(d, |e, d| e.put(77, &[], &[Nil, d], &[(a, 0)])),
            O::Asin => { let x = self.asin(a); go!(54, x) } O::Atan => { let x = self.atan(a); go!(54, x) } O::Atan2 => { let x = self.atan2(a, b); go!(54, x) }
            O::Not => go!(59, a), O::INeg => go!(40, a), O::IAbs => mo!(36, (a, 0), neg(a)), O::ISign => { let t = self.n(36, &[a, K(!0)]); go!(37, t, K(1)) } O::FtoI => go!(27, a), O::FtoU => { let m = self.n(49, &[a, K(0)]); let i = self.n(27, &[a]); let u = self.n(28, &[a]); go!(55, m, i, u) } O::ItoF => go!(43, a), O::UtoF => go!(86, a),
            O::BtoF => go!(1, a, one), O::BtoI => go!(1, a, K(1)), O::FtoB => go!(57, a, K(0)), O::ItoB => go!(39, a, K(0)), O::Nan => { let t = self.n(1, &[a, K(0x7FFF_FFFF)]); go!(79, K(0x7F80_0000), t) } O::Inf => { let t = self.n(1, &[a, K(0x7FFF_FFFF)]); go!(32, t, K(0x7F80_0000)) } O::Dx | O::Dy => { let (k, a) = if !self.frag { (54, K(0)) } else { (if o.o == O::Dx { 123 } else { 125 }, a) }; go!(k, a) }
            O::Add => go!(0, a, b), O::Sub => mo!(0, (a, 0), neg(b)), O::Mul => go!(56, a, b), O::Div => go!(14, a, b), O::Min => go!(51, a, b), O::Max => go!(52, a, b), O::Mod => { let t = self.n(14, &[a, b]); let t = self.n(65, &[t]); mo!(50, neg(t), (b, 0), (a, 0)) }
            O::Pow => { let m = self.n(49, &[K(0), a]); let l = self.n(47, &[a]); let l = self.n(56, &[l, b]); let x = self.n(25, &[l]); let z = self.n(24, &[b, K(0)]); let z = self.n(1, &[z, one]); go!(55, m, x, z) } O::Step => { let m = self.n(49, &[b, a]); go!(55, m, K(0), one) }
            O::Lt => go!(49, a, b), O::Le => go!(29, b, a), O::Eq => go!(24, a, b), O::Ne => go!(57, a, b), O::IAdd => go!(30, a, b), O::ISub => mo!(30, (a, 0), neg(b)), O::IMul => self.set(d, |e, d| e.put(38, &[], &[Nil, d], &[(a, 0), (b, 0)])),
            O::IDiv | O::IRem => { let (x, y) = (self.t(), self.t()); self.put(36, &[], &[x], &[(a, 0), neg(a)]); self.put(36, &[], &[y], &[(b, 0), neg(b)]); let q = self.t(); let div = o.o == O::IDiv; self.put(78, &[], &if div { [q, Nil] } else { [Nil, q] }, &[(x, 0), (y, 0)]); let s = if div { self.n(87, &[a, b]) } else { a }; let m = self.n(34, &[s, K(0)]); let g = self.t(); self.put(40, &[], &[g], &[(q, 0)]); let q = self.n(55, &[m, g, q]); go!(55, b, q, K(0)) }
            O::UDiv | O::URem => { let q = self.t(); self.put(78, &[], &if o.o == O::UDiv { [q, Nil] } else { [Nil, q] }, &[(a, 0), (b, 0)]); go!(55, b, q, K(0)) }
            O::Shl => go!(41, a, b), O::Shr => go!(42, a, b), O::UShr => go!(85, a, b), O::And => go!(1, a, b), O::Or => go!(60, a, b), O::Xor => go!(87, a, b), O::AndNot => { let t = self.n(59, &[b]); go!(1, a, t) } O::ILt => go!(34, a, b), O::ILe => go!(33, b, a), O::ULt => go!(79, a, b), O::ULe => go!(80, b, a), O::IEq => go!(32, a, b), O::INe => go!(39, a, b), O::IMin => go!(37, a, b), O::IMax => go!(36, a, b), O::UMin => go!(84, a, b), O::UMax => go!(83, a, b),
            O::Mad => go!(50, a, b, c), O::Sel => go!(55, a, b, c), O::Mix => { let t = self.t(); self.put(0, &[], &[t], &[(b, 0), neg(a)]); go!(50, t, c, a) }
            O::MovM => { let old = self.src(d); go!(55, a, b, old) } O::Drop => { let old = self.src(d); go!(55, a, K(0), old) } O::Join => { let old = self.src(d); let t = self.n(1, &[a, b]); go!(60, old, t) }
            O::UIdx => { let r = self.s.code.arrs[o.x as usize]; let i = self.n(84, &[a, K(r.len - 1)]); let i = if r.step == 1 { i } else { let t = self.t(); self.put(38, &[], &[Nil, t], &[(i, 0), (K(r.step), 0)]); t };
                if self.bulk { let t = self.n(30, &[i, K(r.base)]); let t = self.n(41, &[t, K(2)]); self.set(d, |e, d| e.put(165, &RAW, &[d], &[(t, 0), (One(BULK), 0)])); } else if r.step % 4 == 0 { let t = self.n(85, &[i, K(2)]); go!(54, Cr(r.base / 4, r.base & 3, Self::id(t))) }
                else { let t = self.n(30, &[i, K(r.base)]); let k = self.n(1, &[t, K(3)]); let t = self.n(85, &[t, K(2)]); let v = self.v(); self.put(54, &[], &[V(v, 15)], &[(Cv(Self::id(t)), 0)]); let mut x = T(v * 4 + 3); for j in [2, 1, 0] { let m = self.n(32, &[k, K(j)]); x = self.n(55, &[m, T(v * 4 + j), x]); } go!(54, x) } }
            O::Idx => { let t = &self.s.code.tabs[o.x as usize]; let i = self.n(84, &[a, K(t.len() as u32 - 1)]); let tab = self.tabs[o.x as usize]; match tab { Some(Tab::Fix(at)) => go!(54, Ir(at, Self::id(i))), Some(Tab::List(x, at, s)) => { let i = if s == 1 { i } else { let t = self.t(); self.put(38, &[], &[Nil, t], &[(i, 0), (K(s), 0)]); t }; go!(54, Xr(x, at, Self::id(i))) } _ => { let mut x = self.src(t[0]); let hold = self.t(); self.i(54, hold, &[x]); x = hold; for (j, &r) in t.iter().enumerate().skip(1) { let keep = self.tmp; let v = self.src(r); let m = self.n(32, &[i, K(j as u32)]); self.i(55, x, &[m, v, x]); self.tmp = keep; } go!(54, x) } } }
            O::IdxSt => { let t = &self.s.code.tabs[o.x as usize]; let i = self.n(84, &[a, K(t.len() as u32 - 1)]); let tab = self.tabs[o.x as usize]; match tab { Some(Tab::List(x, at, s)) => { let i = if s == 1 { i } else { let t = self.t(); self.put(38, &[], &[Nil, t], &[(i, 0), (K(s), 0)]); t }; let to = Xr(x, at, Self::id(i)); let old = self.n(54, &[to]); let v = self.n(55, &[b, c, old]); self.i(54, to, &[v]); } _ => for (j, &r) in t.iter().enumerate() { let keep = self.tmp; let m = self.n(32, &[i, K(j as u32)]); let m = self.n(1, &[m, b]); let old = self.src(r); self.set(r, |e, d| e.i(55, d, &[m, c, old])); self.tmp = keep; } } }
            O::Tex => { let t = &self.s.code.texs[o.x as usize]; self.tex(t); } O::JNone | O::Jmp | O::Label => {}
        }
        if let P::V(..) = a { self.bad = Some("operand"); }
    }
    // Las mismas cuentas que hace el procesador en `lanes.rs`.
    fn poly(&mut self, z: P, k: &[f32]) -> P { let mut p = K(k[0].to_bits()); for v in &k[1..] { p = self.n(50, &[p, z, K(v.to_bits())]); } p }
    fn atan(&mut self, x: P) -> P {
        let f = |v: f32| K(v.to_bits()); let a = self.t(); self.put(54, &[], &[a], &[abs(x)]); let big = self.n(49, &[f(1.), a]); let i = self.n(14, &[f(1.), a]); let t = self.n(55, &[big, i, a]); let mid = self.n(49, &[f(0.414_213_57), t]); let (m, p) = (self.n(0, &[t, f(-1.)]), self.n(0, &[t, f(1.)])); let q = self.n(14, &[m, p]); let u = self.n(55, &[mid, q, t]); let z = self.n(56, &[u, u]);
        let k = self.poly(z, &[0.080_537_45, -0.138_776_85, 0.199_777_1, -0.333_329_5]); let k = self.n(56, &[k, z]); let p = self.n(50, &[k, u, u]); let q = self.n(1, &[mid, f(std::f32::consts::FRAC_PI_4)]); let p = self.n(0, &[p, q]); let r = self.t(); self.put(0, &[], &[r], &[neg(p), (f(std::f32::consts::FRAC_PI_2), 0)]); let p = self.n(55, &[big, r, p]); let s = self.n(1, &[x, K(1 << 31)]); self.n(87, &[p, s])
    }
    fn atan2(&mut self, y: P, x: P) -> P {
        let f = |v: f32| K(v.to_bits()); let (ax, ay) = (self.t(), self.t()); self.put(54, &[], &[ax], &[abs(x)]); self.put(54, &[], &[ay], &[abs(y)]); let sw = self.n(49, &[ax, ay]); let n = self.n(51, &[ax, ay]); let d = self.n(52, &[ax, ay]); let q = self.n(14, &[n, d]); let z = self.n(57, &[d, K(0)]); let q = self.n(1, &[q, z]); let r = self.atan(q);
        let t = self.t(); self.put(0, &[], &[t], &[neg(r), (f(std::f32::consts::FRAC_PI_2), 0)]); let r = self.n(55, &[sw, t, r]); let t = self.t(); self.put(0, &[], &[t], &[neg(r), (f(std::f32::consts::PI), 0)]); let m = self.n(49, &[x, K(0)]); let r = self.n(55, &[m, t, r]); let s = self.n(49, &[y, K(0)]); let s = self.n(1, &[s, K(1 << 31)]); self.n(87, &[r, s])
    }
    fn asin(&mut self, x: P) -> P {
        let f = |v: f32| K(v.to_bits()); let a = self.t(); self.put(54, &[], &[a], &[abs(x)]); let big = self.n(49, &[f(0.5), a]); let h = self.t(); self.put(50, &[], &[h], &[neg(a), (f(0.5), 0), (f(0.5), 0)]); let sq = self.n(56, &[a, a]); let z = self.n(55, &[big, h, sq]); let r = self.n(52, &[z, K(0)]); let r = self.n(75, &[r]); let s = self.n(55, &[big, r, a]);
        let k = self.poly(z, &[0.042_163_2, 0.024_181_311, 0.045_470_026, 0.074_953_01, 0.166_667_52]); let k = self.n(56, &[k, z]); let p = self.n(50, &[k, s, s]); let q = self.n(50, &[p, f(-2.), f(std::f32::consts::FRAC_PI_2)]); let p = self.n(55, &[big, q, p]); let s = self.n(1, &[x, K(1 << 31)]); self.n(87, &[p, s])
    }
    // ---------- texturas ----------
    fn slot(&mut self, w: Slot) -> u32 { if let Some(i) = self.slots.iter().position(|s| s.uni == w.uni) { return i as u32; } if self.slots.len() == 16 { self.bad = Some("too many texture units"); return 0; } self.slots.push(w); self.slots.len() as u32 - 1 }
    fn tex(&mut self, t: &Tex) {
        let mut l: Vec<Slot> = vec![]; let only = if let C(u) = self.map[t.s as usize] { Some(u) } else { None };
        for u in &self.s.unis { if let B::Samp(dim, shadow, kind) = u.b { if dim == t.dim && shadow == t.shadow { for i in u.off..u.off + u.n.max(1) { if only.is_none_or(|o| o == i) { l.push(Slot { uni: i, dim, shadow, kind }); } } } } }
        let o = self.v(); let last = K(if t.kind >= 4 { 0 } else { 0x3F80_0000 }); if only.is_none() || l.is_empty() { self.put(54, &[], &[V(o, 7)], &[(K(0), 0)]); self.put(54, &[], &[V(o, 8)], &[(last, 0)]); }
        for w in l { let keep = self.tmp; if only.is_none() { let s = self.src(t.s); let u = self.uni(w.uni); let m = self.n(32, &[s, u]); self.put(31 | 1 << 18, &[], &[], &[(m, 0)]); self.look(t, w, o); self.o.push(0x100_0015); } else { self.look(t, w, o); } self.tmp = keep; }
        for (k, &d) in t.d.iter().enumerate() { if d != NONE { self.set(d, |e, d| e.i(54, d, &[T(o * 4 + k as u32)])); } }
    }
    /// Junta números sueltos en cuatro seguidos.
    fn four(&mut self, l: &[u32]) -> u32 { let l: Vec<P> = l.iter().map(|&r| self.src(r)).collect(); let v = self.v(); for (k, p) in l.into_iter().enumerate() { self.i(54, T(v * 4 + k as u32), &[p]); } v }
    /// De una dirección, qué cara del cubo toca y dónde: con las seis puestas como una lista de imágenes.
    fn face(&mut self, co: u32) {
        let [x, y, z] = [0, 1, 2].map(|k| T(co * 4 + k)); let f = |v: f32| K(v.to_bits()); let mut un = |e: &mut Self, p: (P, u32)| { let t = e.t(); e.put(54, &[], &[t], &[p]); t }; let [ax, ay, az] = [x, y, z].map(|p| un(self, abs(p))); let [nx, ny, nz] = [x, y, z].map(|p| un(self, neg(p))); let [sx, sy, sz] = [x, y, z].map(|p| self.n(49, &[p, K(0)]));
        let (a, b) = (self.n(29, &[ax, ay]), self.n(29, &[ax, az])); let isx = self.n(1, &[a, b]); let isy = self.n(29, &[ay, az]); let mut pick = |e: &mut Self, l: [P; 6]| { let a = e.n(55, &[sx, l[1], l[0]]); let b = e.n(55, &[sy, l[3], l[2]]); let c = e.n(55, &[sz, l[5], l[4]]); let d = e.n(55, &[isy, b, c]); e.n(55, &[isx, a, d]) };
        let s = pick(self, [nz, z, x, x, x, nx]); let t = pick(self, [ny, ny, z, nz, ny, ny]); let m = pick(self, [ax, ax, ay, ay, az, az]); let i = pick(self, [0., 1., 2., 3., 4., 5.].map(f)); for (k, v) in [(0, s), (1, t)] { let q = self.n(14, &[v, m]); self.i(50, T(co * 4 + k), &[q, f(0.5), f(0.5)]); } self.i(54, T(co * 4 + 2), &[i]);
    }
    /// Cuánto se aleja una textura en este punto: lo que diga el programa, o lo que cambia el sitio de un punto al de al lado. `n`: lo que mide.
    fn lod(&mut self, t: &Tex, w: Slot, co: u32, n: u32) -> P {
        if t.kind == 2 { return self.src(t.l[0]); } if t.kind != 3 && !self.frag || t.kind == 3 && w.dim == 1 { return K(0); }
        let d = [0, 1].map(|j| { let mut sum = K(0); for k in 0..if w.dim == 2 { 3 } else { 2 } { let z = self.n(86, &[T(n * 4 + k)]); let x = if t.kind == 3 { self.src(t.l[j * 3 + k as usize]) } else { T(co * 4 + k) }; let x = self.n(56, &[x, z]); let x = if t.kind == 3 { x } else { self.n(123 + j as u32 * 2, &[x]) }; sum = self.n(50, &[x, x, sum]); } sum });
        let m = self.n(52, &d); let m = self.n(47, &[m]); let more = if t.kind == 1 { self.src(t.l[0]) } else { K(0) }; self.n(50, &[m, K(0.5f32.to_bits()), more])
    }
    fn look(&mut self, t: &Tex, w: Slot, o: u32) {
        let s = self.slot(w); let kind = if self.many { 9 } else { [3u32, if w.kind == 0 { 6 } else { 8 }, 5, 8][w.dim as usize] }; let ret = if w.kind == 0 { 0x5555u32 } else { 0x4444 }; let (ed, er) = (kind << 6 | 2, ret << 6 | 3); let off = t.off.iter().enumerate().fold(1, |a, (i, v)| a | (*v as u32 & 15) << (9 + i * 4)); let moved = t.off != [0; 3] && w.dim != 1; let ext: Vec<u32> = moved.then_some(off).into_iter().chain([ed, er]).collect();
        if t.kind == 5 { let l = self.src(t.l[0]); return self.put(61 | 2 << 11, &[ed, er], &[V(o, 7)], &[(l, 0), (Res(s), 0)]); } let co = self.four(&t.co);
        if t.kind == 4 { let l = self.src(t.l[0]); if self.many { return self.put(46, &ext, &[V(o, 15)], &[(V(co, 0), 0), (Res(s), 0), (K(0), 0)]); } self.i(54, T(co * 4 + 3), &[l]); return self.put(45, &ext, &[V(o, 15)], &[(V(co, 0), 0), (Res(s), 0)]); }
        // Las de enteros no se pueden mezclar: se mira el punto que toca, del nivel que toca. límite: sin repetir; casi todas usan `texelFetch`.
        if w.kind != 0 { if w.dim == 1 { self.face(co); } let size = |e: &mut Self, l: P| { let n = e.v(); e.put(61 | 2 << 11, &[ed, er], &[V(n, 15)], &[(l, 0), (Res(s), 0)]); n }; let n = size(self, K(0)); let lod = self.lod(t, w, co, n); let lod = self.n(0, &[lod, K(0.5f32.to_bits())]); let lod = self.n(66, &[lod]); let lod = self.n(27, &[lod]); let lod = self.n(30, &[lod, K(!0)]); let lod = self.n(36, &[lod, K(0)]); let top = self.n(30, &[T(n * 4 + 3), K(!0)]); let lod = self.n(37, &[lod, top]); let n = size(self, lod); for k in 0..if w.dim == 2 { 3 } else { 2 } { let (c, n) = (T(co * 4 + k), T(n * 4 + k)); let f = self.n(86, &[n]); let x = self.n(56, &[c, f]); let x = self.n(65, &[x]); let x = self.n(27, &[x]); let x = self.n(36, &[x, K(0)]); let m = self.t(); self.put(30, &[], &[m], &[(n, 0), (K(!0), 0)]); self.i(37, c, &[x, m]); } if w.dim & 1 == 1 { let x = self.n(64, &[T(co * 4 + 2)]); self.i(27, T(co * 4 + 2), &[x]); } self.i(54, T(co * 4 + 3), &[lod]); return self.put(45, &ext, &[V(o, 15)], &[(V(co, 0), 0), (Res(s), 0)]); }
        let base = [(V(co, 0), 0), (Res(s), 0), (Smp(s), 0)]; if t.shadow { let c = self.src(t.cmp); return self.put(if t.kind < 2 && self.frag { 70 } else { 71 }, &ext, &[V(o, 1)], &[base[0], base[1], base[2], (c, 0)]); }
        match t.kind { 0 if self.frag => self.put(69, &ext, &[V(o, 15)], &base), 1 if self.frag => { let l = self.src(t.l[0]); self.put(74, &ext, &[V(o, 15)], &[base[0], base[1], base[2], (l, 0)]) } 3 => { let (x, y) = (self.four(&t.l[..3]), self.four(&t.l[3..6])); self.put(73, &ext, &[V(o, 15)], &[base[0], base[1], base[2], (V(x, 0), 0), (V(y, 0), 0)]) } _ => { let l = if t.kind == 2 { self.src(t.l[0]) } else { K(0) }; self.put(72, &ext, &[V(o, 15)], &[base[0], base[1], base[2], (l, 0)]) } }
    }
    // ---------- el paquete ----------
    /// `ins` y `outs`: nombre, número, clase de Windows, con decimales o no, y sitio. `decl`: sus declaraciones.
    fn wrap(mut self, ins: &[Sig], outs: &[Sig], decl: &[u32], cbs: [u32; 2], raws: &[u32]) -> Result<Made, &'static str> {
        if let Some(b) = self.bad { return Err(b); } let temps = self.top.div_ceil(4); if temps + self.xs.iter().sum::<u32>() > 4096 { return Err("program too complex"); }
        let mut o = vec![if self.frag { 0x50 } else { 0x1_0050 }, 0, 0x100_086A]; if !self.fixed.is_empty() { o.extend([0x1835, self.fixed.len() as u32 * 4 + 2]); for &v in &self.fixed { o.extend([v, 0, 0, 0]); } }
        for (i, n) in cbs.into_iter().enumerate() { if n > 0 { o.extend([0x400_0859, 0x20_8E46, i as u32, n]); } } for (i, s) in self.slots.iter().enumerate() { if s.kind == 0 { o.extend([0x300_005A | (s.shadow as u32) << 11, 0x10_6000, i as u32]); } } for (i, s) in self.slots.iter().enumerate() { o.extend([0x400_0058 | if self.many { 9 << 11 | 4 << 16 } else { [3, 6, 5, 8][s.dim as usize] << 11 }, 0x10_7000, i as u32, if s.kind == 0 { 0x5555 } else { 0x4444 }]); } for &r in raws { o.extend([0x300_00A1, 0x10_7000, r]); }
        o.extend(decl); if temps > 0 { o.extend([0x200_0068, temps]); } for (i, &n) in self.xs.iter().enumerate() { o.extend([0x400_0069, i as u32, n, 4]); } o.append(&mut self.o); o.push(0x100_003E); o[1] = o.len() as u32; let sig = |l: &[Sig]| { let mut o: Vec<u8> = [l.len() as u32, 8].iter().flat_map(|v| v.to_le_bytes()).collect(); let mut names: Vec<u8> = vec![]; for s in l { let at = 8 + l.len() * 24 + names.len(); names.extend(s.0.as_bytes()); names.push(0); o.extend([at as u32, s.1, s.2, s.3, s.4].iter().flat_map(|v| v.to_le_bytes())); o.extend([s.5, if std::ptr::eq(l, ins) { s.5 } else { 0 }, 0, 0]); } o.extend(names); while o.len() % 4 != 0 { o.push(0xAB); } o };
        let parts: [(&[u8; 4], Vec<u8>); 3] = [(b"ISGN", sig(ins)), (b"OSGN", sig(outs)), (b"SHEX", o.iter().flat_map(|v| v.to_le_bytes()).collect())]; let mut b: Vec<u8> = b"DXBC".to_vec(); b.extend([0; 16]); let size: usize = 44 + parts.iter().map(|p| p.1.len() + 8).sum::<usize>(); b.extend([1, size as u32, 3].iter().flat_map(|v: &u32| v.to_le_bytes())); let mut at = 44; for p in &parts { b.extend((at as u32).to_le_bytes()); at += p.1.len() + 8; } for (n, p) in &parts { b.extend(*n); b.extend((p.len() as u32).to_le_bytes()); b.extend(p); }
        let h = stamp(&b[20..]); b[4..20].copy_from_slice(&h); Ok(Made { code: b, slots: self.slots })
    }
}
type Sig = (&'static str, u32, u32, u32, u32, u8);
const RAW: [u32; 2] = [0x2C2, 0x19_9983];
fn srcs(op: &Op, t: &[Tex], tabs: &[Box<[u32]>], f: &mut dyn FnMut(u32)) { let n = op.o.reads(); if n > 0 { f(op.a); } if n > 1 { f(op.b); } if n > 2 { f(op.c); } match op.o { O::Tex => { let t = &t[op.x as usize]; f(t.s); t.co.iter().chain(&t.l).for_each(|&r| f(r)); if t.cmp != NONE { f(t.cmp); } } O::Idx => tabs[op.x as usize].iter().for_each(|&r| f(r)), O::MovM | O::Drop | O::Join => f(op.d), _ => {} } }
fn dsts(op: &Op, t: &[Tex], tabs: &[Box<[u32]>], f: &mut dyn FnMut(u32)) { match op.o { O::Tex => t[op.x as usize].d.iter().filter(|&&r| r != NONE).for_each(|&r| f(r)), O::IdxSt => tabs[op.x as usize].iter().for_each(|&r| f(r)), O::JNone | O::Jmp | O::Label => {} _ => f(op.d) } }
/// La firma que Windows pide a un programa: como MD5, pero con el largo en otro sitio.
fn stamp(b: &[u8]) -> [u8; 16] {
    let mut h = [0x6745_2301u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476]; let mut eat = |c: &[u8]| { let w: Vec<u32> = c.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect(); let [mut a, mut b, mut c, mut d] = h; for i in 0..64usize { let (f, g) = match i / 16 { 0 => (b & c | !b & d, i), 1 => (d & b | !d & c, (5 * i + 1) % 16), 2 => (b ^ c ^ d, (3 * i + 5) % 16), _ => (c ^ (b | !d), 7 * i % 16) }; let k = ((i as f64 + 1.).sin().abs() * 4_294_967_296.) as u32; let s = [[7, 12, 17, 22], [5, 9, 14, 20], [4, 11, 16, 23], [6, 10, 15, 21]][i / 16][i % 4]; let x = a.wrapping_add(f).wrapping_add(k).wrapping_add(w[g]); (a, d, c, b) = (d, c, b, b.wrapping_add(x.rotate_left(s))); } for (h, v) in h.iter_mut().zip([a, b, c, d]) { *h = h.wrapping_add(v); } };
    let mut it = b.chunks_exact(64); for c in &mut it { eat(c); } let r = it.remainder(); let (bits, end) = (b.len() as u32 * 8, b.len() as u32 * 2 | 1); let mut l = vec![]; if r.len() < 56 { l.extend(bits.to_le_bytes()); l.extend(r); l.push(0x80); l.resize(60, 0); } else { l.extend(r); l.push(0x80); l.resize(64, 0); l.extend(bits.to_le_bytes()); l.resize(124, 0); } l.extend(end.to_le_bytes()); for c in l.chunks_exact(64) { eat(c); } let mut o = [0; 16]; for (o, h) in o.chunks_exact_mut(4).zip(h) { o.copy_from_slice(&h.to_le_bytes()); } o
}

/// En qué sitio pasa de los vértices a los puntos cada número (los que se mezclan primero), dónde va el sitio dentro de un punto gordo, y cuántos grupos de cuatro hay de cada clase.
fn lay(l: &Linked) -> (Vec<u32>, u32, [u32; 2]) { let soft = l.vary.iter().filter(|v| !v.2).count() as u32; let dot = 4 + soft; let n = (soft + if l.dot { 2 } else { 0 }).div_ceil(4); let (mut a, mut b) = (4, 4 + n * 4); let at = l.vary.iter().map(|v| { let k = if v.2 { &mut b } else { &mut a }; *k += 1; *k - 1 }).collect(); (at, dot, [n, (b - 4 - n * 4).div_ceil(4)]) }
fn cb(s: &Shader) -> u32 { if s.nuni > CB { 0 } else { s.nuni.div_ceil(4) } }

/// Lo que hay que guardar de cada vértice, de cuatro en cuatro números, y en qué memoria va cada grupo.
pub fn rows(l: &Linked) -> Vec<(u8, Vec<u32>)> { (0..l.steps.len()).flat_map(|k| { let r: Vec<u32> = l.save.iter().filter(|s| s.slot == k).flat_map(|s| s.regs.iter().copied()).collect(); r.chunks(4).map(|r| (k as u8, r.to_vec())).collect::<Vec<_>>() }).collect() }
/// La mitad que coloca los vértices. `kind`: 0 para triángulos y rayas, 1 para puntos gordos, 2 para guardar lo que calcula sin dibujar nada. De cada dibujo le llega: el primer vértice, cuántos puntos y con qué recortar su índice (0: sin índices), y desde qué byte; 0,5 con el signo de la profundidad, el tamaño de la vista y cuánto ocupa cada índice; y de cada dato, desde dónde, cada cuánto, cada cuántas copias, y su valor si no viene de ninguna lista.
pub fn vertex(l: &Linked, from: &[From; 16], kind: u8) -> Result<Made, &'static str> {
    let points = kind == 1; let s = &*l.vs; let mut e = E::new(s, false); let reg = |k: &str, i: usize| s.sys.get(k).and_then(|r| r.get(i)).copied().filter(|&r| r != NONE); e.ready(); let extra = e.top.next_multiple_of(4); e.tmp = extra; let (vid, iid) = (e.t(), e.t());   // estos dos valen hasta que empieza el programa, que ya los ha copiado
    if points { e.put(78, &[], &[iid, vid], &[(In(4), 0), (D(1), 0)]); let list = e.t(); let z = e.n(39, &[D(2), K(0)]); e.put(31 | 1 << 18, &[], &[], &[(z, 0)]); e.put(35, &[], &[list], &[(vid, 0), (D(7), 0), (D(3), 0)]); let w = e.n(1, &[list, K(!3)]); let w2 = e.t(); e.put(165, &RAW, &[w2], &[(w, 0), (One(LIST), 0)]); let sh = e.n(1, &[list, K(3)]); let sh = e.n(41, &[sh, K(3)]); let x = e.n(85, &[w2, sh]); e.i(1, vid, &[x, D(2)]); e.o.push(0x100_0015); } else { e.i(54, iid, &[In(4)]); e.i(54, vid, &[In(0)]); } e.i(30, vid, &[vid, D(0)]);
    let base = e.tmp; let mut raws = vec![]; for (_, ty, loc, regs) in &l.attrs { for c in 0..ty.c as u32 {
        let at = loc + c; let f = from[at as usize & 15]; let to = &regs[(c * ty.r as u32) as usize..][..ty.r as usize]; if to.iter().all(|&r| r == NONE) { continue; } e.tmp = base; let n = |e: &mut E, r: u32, p: P| if r != NONE { e.set(r, |e, d| e.i(54, d, &[p])); }; if !f.on { for (k, &r) in to.iter().enumerate() { n(&mut e, r, D(72 + at * 4 + k as u32)); } continue; }
        let t = FEED + at; raws.push(t); let i = match f.every { 0 => vid, 1 => iid, _ => { let q = e.t(); e.put(78, &[], &[q, Nil], &[(iid, 0), (D(8 + at * 4 + 2), 0)]); q } }; let a = e.t(); e.put(35, &[], &[a], &[(i, 0), (D(8 + at * 4 + 1), 0), (D(8 + at * 4), 0)]); let one = K(if f.int { 1 } else { 0x3F80_0000 }); let size = f.size(); let w = e.v(); let packed = matches!(f.ty, 0x8368 | 0x8D9F); let need = if packed { 1 } else { (f.n as u32 * size).div_ceil(4) }; if f.tight { e.put(165, &RAW, &[V(w, (1 << need) - 1)], &[(a, 0), (Res(t), 0)]); }
        for (k, &r) in to.iter().enumerate() { if r == NONE { continue; } let k = k as u32; if !packed && k >= f.n as u32 { n(&mut e, r, if k == 3 { one } else { K(0) }); continue; }
            // Suelto: cada parte puede empezar en cualquier byte.
            let (bits, shift) = if packed { (if k == 3 { 2 } else { 10 }, k * 10) } else { (size * 8, (k * size & 3) * 8) }; let whole = bits == 32; let signed = matches!(f.ty, 0x1400 | 0x1402 | 0x1404 | 0x8D9F);
            let v = if f.tight { let x = T(w * 4 + if packed { 0 } else { k * size / 4 }); if whole { x } else { e.n(if signed { 139 } else { 138 }, &[K(bits), K(shift), x]) } } else { let o = if packed { 0 } else { k * size }; let b = e.n(30, &[a, K(o)]); let b0 = e.n(1, &[b, K(!3)]); let p = e.v(); e.put(165, &RAW, &[V(p, 3)], &[(b0, 0), (Res(t), 0)]); let s = e.n(1, &[b, K(3)]); let s = e.n(41, &[s, K(3)]); let lo = e.n(85, &[T(p * 4), s]); let z = e.n(39, &[s, K(0)]); let up = e.t(); e.put(30, &[], &[up], &[neg(s), (K(32), 0)]); let hi = e.n(41, &[T(p * 4 + 1), up]); let hi = e.n(1, &[hi, z]); let x = e.n(60, &[lo, hi]); if whole { x } else { e.n(if signed { 139 } else { 138 }, &[K(bits), K(if packed { shift } else { 0 }), x]) } };
            let v = if f.int || f.ty == 0x1406 { v } else if f.ty == 0x140B { e.n(131, &[v]) } else { let x = e.n(if signed { 43 } else { 86 }, &[v]); if f.norm { let max = if signed { (1u64 << (bits - 1)) - 1 } else { (1u64 << bits) - 1 }; let x = e.n(56, &[x, K((1. / max as f32).to_bits())]); if signed { e.n(52, &[x, K((-1f32).to_bits())]) } else { x } } else { x } }; n(&mut e, r, v);
        }
    } }
    for (k, p) in [("vid", vid), ("iid", iid)] { if let Some(r) = reg(k, 0) { e.set(r, |e, d| e.i(54, d, &[p])); } } e.tmp = e.hold; e.run(); e.tmp = e.hold; const INS: [Sig; 2] = [("SV_VertexID", 0, 6, 1, 0, 1), ("SV_InstanceID", 0, 8, 1, 1, 1)]; let mut decl = vec![0x400_0060, 0x10_1012, 0, 6, 0x400_0060, 0x10_1012, 1, 8]; let (b, bulk) = (cb(s), s.nuni > CB); if points { raws.push(LIST); } if bulk { raws.push(BULK); }
    if kind == 2 { let mut outs = vec![]; for (i, (_, r)) in rows(l).iter().enumerate() { let i = i as u32; decl.extend([0x300_0065, 0x10_20F2, i]); outs.push(("TEXCOORD", i, 0, 1, i, 15)); for k in 0..4 { e.tmp = e.hold; let p = r.get(k).map_or(K(0), |&r| e.src(r)); e.i(54, Out(i * 4 + k as u32), &[p]); } } return e.wrap(&INS, &outs, &decl, [b, 34], &raws); }
    let (at, dot, [n, m]) = lay(l); let g = |e: &mut E, i: usize| reg("pos", i).map_or(K(if i == 3 { 0x3F80_0000 } else { 0 }), |r| e.src(r)); let p: [P; 4] = std::array::from_fn(|i| g(&mut e, i)); let mut xy = [p[0], p[1]];
    if points { let size = reg("size", 0).map_or(K(0x3F80_0000), |r| e.src(r)); let on = e.n(49, &[K(0), size]); let size = e.n(52, &[size, K(0x3F80_0000)]); let size = e.n(51, &[size, K(1024f32.to_bits())]); let size = e.n(1, &[size, on]); let size = e.n(56, &[size, p[3]]); let c = [e.n(1, &[In(0), K(1)]), e.n(85, &[In(0), K(1)])]; for k in 0..2 { let f = e.n(86, &[c[k]]); let f = e.n(50, &[f, K(2f32.to_bits()), K((-1f32).to_bits())]); let s = e.n(14, &[size, D(5 + k as u32)]); xy[k] = e.n(50, &[f, s, xy[k]]); } if l.dot { let u = e.n(86, &[c[0]]); e.i(54, Out(dot), &[u]); let v = e.n(86, &[c[1]]); e.put(0, &[], &[Out(dot + 1)], &[neg(v), (K(0x3F80_0000), 0)]); } } else if l.dot { for k in 0..2 { e.i(54, Out(dot + k), &[K(0)]); } }
    e.i(54, Out(0), &[xy[0]]); e.put(54, &[], &[Out(1)], &[neg(xy[1])]); let w = e.n(56, &[p[3], K(0.5f32.to_bits())]); e.i(50, Out(2), &[p[2], D(4), w]); e.i(54, Out(3), &[p[3]]);
    let mut left: Vec<u32> = (4..4 + (n + m) * 4).collect(); for (v, &a) in l.vary.iter().zip(&at) { let keep = e.tmp; let x = e.src(v.0); e.i(54, Out(a), &[x]); e.tmp = keep; left.retain(|&i| i != a); } if l.dot { left.retain(|&i| i != dot && i != dot + 1); } for i in left { e.i(54, Out(i), &[K(0)]); }
    decl.extend([0x400_0067, 0x10_20F2, 0, 1]); for i in 0..n + m { decl.extend([0x300_0065, 0x10_20F2, i + 1]); }
    e.wrap(&INS, &between(n, m), &decl, [b, 34], &raws)
}
fn between(n: u32, m: u32) -> Vec<Sig> { std::iter::once(("SV_Position", 0, 1, 3, 0, 15)).chain((0..n + m).map(|i| ("TEXCOORD", i, 0, if i < n { 3 } else { 1 }, i + 1, 15))).collect() }
/// La mitad que da color a los puntos. `on`: qué salidas van a algún sitio.
pub fn pixel(l: &Linked, on: u8, many: bool) -> Result<Made, &'static str> {
    let s = &*l.fs; let mut e = E::new(s, true); e.many = many; let (at, dot, [n, m]) = lay(l); let sys = |k: &str| s.sys.get(k).cloned().unwrap_or_default(); let mut copy = vec![]; let front = 4 + (n + m) * 4; let mut put = |e: &mut E, r: u32, p: P| if r != NONE { if e.map[r as usize] == No { e.map[r as usize] = p; } else { copy.push((r, p)); } };
    for (v, &a) in l.vary.iter().zip(&at) { put(&mut e, v.1, In(a)); } for (k, &r) in sys("dot").iter().enumerate() { put(&mut e, r, In(dot + k as u32)); } let co = sys("coord"); for (k, &r) in co.iter().enumerate().take(3) { put(&mut e, r, In(k as u32)); } let f = sys("front"); if let Some(&r) = f.first() { put(&mut e, r, In(front)); }
    e.ready(); for (r, p) in copy { e.set(r, |e, d| e.i(54, d, &[p])); } if let Some(&r) = co.get(3).filter(|r| **r != NONE) { if e.map[r as usize] == No { let h = e.hold; e.map[r as usize] = T(h); e.hold += 1; e.tmp = e.hold; e.top = e.top.max(e.hold); } e.set(r, |e, d| e.i(14, d, &[K(0x3F80_0000), In(3)])); }
    e.run(); e.tmp = e.hold; if let Some(a) = s.sys.get("alive") { let a = e.src(a[0]); e.put(13, &[], &[], &[(a, 0)]); } let mut decl = vec![0x400_2064, 0x10_10F2, 0, 1]; for i in 0..n + m { decl.extend([0x300_0062 | if i < n { 2 } else { 1 } << 11, 0x10_10F2, i + 1]); } let mut ins = between(n, m); if f.first().is_some_and(|r| *r != NONE) { if n + m > 30 { return Err("too many varyings"); } decl.extend([0x400_0863, 0x10_1012, n + m + 1, 9]); ins.push(("SV_IsFrontFace", 0, 9, 1, n + m + 1, 1)); }
    let mut outs = vec![]; for (i, r) in l.outs.iter().enumerate() { let (Some(r), true) = (r, on >> i & 1 != 0) else { continue }; let i = i as u32; let whole = s.outs.iter().any(|o| matches!(o.ty.b, B::Int | B::Uint) && o.regs.iter().any(|x| r.contains(x) && *x != NONE)); decl.extend([0x300_0065, 0x10_20F2, i]); outs.push(("SV_Target", i, 0, if whole { 1 } else { 3 }, i, 15)); for (k, &r) in r.iter().enumerate() { e.tmp = e.hold; let p = if r == NONE { K(if k == 3 && !whole { 0x3F80_0000 } else { 0 }) } else { e.src(r) }; e.i(54, Out(i * 4 + k as u32), &[p]); } }
    if let Some(z) = s.sys.get("depth") { e.tmp = e.hold; let z = e.src(z[0]); e.i(54, Depth, &[z]); decl.extend([0x200_0065, 0xC001]); outs.push(("SV_Depth", 0, 0, 3, NONE, 1)); } let bulk = s.nuni > CB; e.wrap(&ins, &outs, &decl, [cb(s), 0], if bulk { &[BULK] } else { &[] })
}
