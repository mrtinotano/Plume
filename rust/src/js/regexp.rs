//! Expresiones regulares propias: se compilan a pasos sencillos y se prueban con vuelta atrás, sin usar la pila del sistema y con límite de tiempo.
use super::heap::*;
use super::obj::Er;
use super::uni::{self, Rs, fold, upper as canon};
use super::{A, Vm};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub const G: u16 = 1; pub const I: u16 = 2; pub const M: u16 = 4; const DOT: u16 = 8; pub const U: u16 = 16; const Y: u16 = 32; const D: u16 = 64; const VV: u16 = 128;
const FLAGS: [(char, u16); 8] = [('d', D), ('g', G), ('i', I), ('m', M), ('s', DOT), ('u', U), ('v', VV), ('y', Y)];
const INF: u32 = u32::MAX;

pub struct Re { pub p: Rc<Compiled>, /** de una clase que hereda de RegExp: no tiene `compile` */ sub: bool }
/// Expresión compilada; la comparten todos los objetos con el mismo texto y banderas.
pub struct Prog { ops: Vec<Op>, sets: Vec<Set>, /** textos de varias letras de una clase, en orden, y si da igual mayúscula que minúscula */ strs: Vec<(Vec<Vec<u32>>, bool)>, ncap: u32, nreg: u32, names: Vec<(String, u32)>, first: Option<Box<[bool; 256]>>, pub flags: u16, src: Box<[u16]> }
#[derive(Clone, Copy, Debug)]
enum Op { Char(u32), /** sin distinguir mayúsculas: por `canon` o, con las banderas `u` y `v`, por `fold` */ CharI(u32), CharF(u32), Any, Dot, Set(u32), Strs(u32), Split(u32), Jmp(u32), Save(u32), Reset(u32, u32), Bol(bool), Eol(bool), /** el final, o un salto de línea y el final */ End, /** si debe estar en un borde de palabra, y si cuentan la ſ y la K de kelvin */ Word(bool, bool), /** grupo, y 1 o 2 para comparar como `CharI` o `CharF` */ Back(u32, u8), Init(u32), Loop(u32), Mark(u32), Next(u32), /** repite la operación siguiente, que gasta justo una letra */ Run(u32), Look { neg: bool, back: bool, end: u32 }, Match }
/// Una clase de letras, con la respuesta ya calculada para las primeras.
#[derive(Default)] struct Set { bm: [u64; 4], rs: Rs }
impl Set {
    fn new(rs: Rs) -> Set { let mut bm = [0; 4]; for &(a, b) in rs.iter().take_while(|r| r.0 < 256) { for c in a..=b.min(255) { bm[c as usize >> 6] |= 1 << (c & 63); } } Set { bm, rs } }
    #[inline] fn has(&self, c: u32) -> bool { if c < 256 { self.bm[c as usize >> 6] >> (c & 63) & 1 != 0 } else { uni::has(&self.rs, c) } }
}
const DIGIT: &[(u32, u32)] = &[(48, 57)]; const WORD: &[(u32, u32)] = &[(48, 57), (65, 90), (95, 95), (97, 122)]; const WORD_I: &[(u32, u32)] = &[(48, 57), (65, 90), (95, 95), (97, 122), (0x17F, 0x17F), (0x212A, 0x212A)]; const SPACE: &[(u32, u32)] = &[(9, 13), (32, 32), (160, 160), (0x1680, 0x1680), (0x2000, 0x200A), (0x2028, 0x2029), (0x202F, 0x202F), (0x205F, 0x205F), (0x3000, 0x3000), (0xFEFF, 0xFEFF)];

// ---------- análisis ----------
enum N { Op(Op), Seq(Vec<N>), Alt(Vec<N>), Cap(u32, Box<N>), Rep { n: Box<N>, min: u32, max: u32, greedy: bool, caps: (u32, u32) }, Named(String, u8), Look(Box<N>, bool, bool) }
/// Lo que encaja con una clase: letras y, con la bandera `v`, también textos de varias (o de ninguna).
#[derive(Default)] struct Cls { rs: Rs, strs: Vec<Vec<u32>>, /** por cómo está escrita, podría tener textos */ can: bool }
struct P<'a> { s: &'a [u32], i: usize, fl: u16, u: bool, cap: u32, total: u32, named: bool, names: Vec<(String, u32)>, /** nombres que pueden valer a la vez que lo que se está leyendo */ live: Vec<String>, sets: Vec<Set>, strs: Vec<(Vec<Vec<u32>>, bool)>, depth: u32, /** lo último leído no es algo que se pueda repetir */ bare: bool }
type E<T> = Result<T, &'static str>;
const NO_PROP: &str = "Invalid property name"; const NO_ESC: &str = "Invalid escape"; const NO_CLASS: &str = "Invalid character class"; const NO_OP: &str = "Invalid set operation in character class"; const NO_END: &str = "Unterminated character class"; const LARGE: &str = "Regular expression too large"; const NO_NAME: &str = "Invalid capture group name";
impl P<'_> {
    fn peek(&self) -> Option<char> { self.s.get(self.i).map(|&c| char::from_u32(c).unwrap_or('\u{FFFD}')) }
    fn eat(&mut self, c: char) -> bool { let r = self.s.get(self.i) == Some(&(c as u32)); self.i += r as usize; r }
    fn sees(&self, t: &str) -> bool { t.chars().enumerate().all(|(j, c)| self.s.get(self.i + j) == Some(&(c as u32))) }
    fn looking(&mut self, t: &str) -> bool { let r = self.sees(t); if r { self.i += t.len(); } r }
    /// Cómo se comparan las letras aquí: tal cual, en mayúsculas o con la tabla de Unicode.
    fn how(&self) -> u8 { if self.fl & I == 0 { 0 } else { 1 + self.u as u8 } }
    fn shut(&self, r: Rs) -> Rs { let r = uni::join(r); if self.how() > 0 { uni::close(r, self.u) } else { r } }
    fn set(&mut self, rs: Rs) -> N { let i = self.sets.iter().position(|s| s.rs == rs).unwrap_or_else(|| { self.sets.push(Set::new(rs)); self.sets.len() - 1 }); N::Op(Op::Set(i as u32)) }
    fn ch(&self, c: u32) -> N { N::Op(match self.how() { 1 if uni::cased(c, false) => Op::CharI(canon(c)), 2 if uni::cased(c, true) => Op::CharF(fold(c)), _ => Op::Char(c) }) }
    /// Cuenta grupos antes de empezar: `\3` depende de cuántos hay en total.
    fn count(&mut self) { let (mut i, mut class) = (0, 0); while i < self.s.len() { match char::from_u32(self.s[i]).unwrap_or(' ') { '\\' => i += 1, '[' if class == 0 || self.fl & VV != 0 => class += 1, ']' if class > 0 => class -= 1, '(' if class == 0 => { let g = |j: usize| self.s.get(i + j).and_then(|&c| char::from_u32(c)); if g(1) != Some('?') { self.total += 1; } else if g(2) == Some('<') && !matches!(g(3), Some('=' | '!')) { self.total += 1; self.named = true; } } _ => {} } i += 1; } }
    fn deeper(&mut self) -> E<()> { self.depth += 1; if self.depth > 400 { Err(LARGE) } else { Ok(()) } }
    fn alt(&mut self) -> E<N> {
        self.deeper()?; let base = self.live.len(); let mut all = vec![]; let mut l = vec![self.seq()?]; while self.eat('|') { all.extend(self.live.drain(base..)); l.push(self.seq()?); } self.live.extend(all); self.depth -= 1; Ok(if l.len() == 1 { l.pop().unwrap() } else { N::Alt(l) })
    }
    fn seq(&mut self) -> E<N> { let mut l = vec![]; while let Some(c) = self.peek() { if c == '|' || c == ')' { break; } let from = self.cap; let n = self.atom()?; l.push(self.quant(n, from)?); } Ok(if l.len() == 1 { l.pop().unwrap() } else { N::Seq(l) }) }
    fn number(&mut self) -> Option<u32> { let s = self.i; let mut v = 0u32; while let Some(d) = self.peek().and_then(|c| c.to_digit(10)) { v = v.saturating_mul(10).saturating_add(d); self.i += 1; } (self.i > s).then_some(v) }
    fn braces(&mut self) -> Option<(u32, u32)> { let s = self.i; self.i += 1; let r = (|| { let a = self.number()?; let b = if self.eat(',') { self.number().unwrap_or(INF) } else { a }; self.eat('}').then_some((a, b)) })(); if r.is_none() { self.i = s; } r }
    fn quant(&mut self, n: N, from: u32) -> E<N> {
        let (min, max) = match self.peek() { Some('*') => { self.i += 1; (0, INF) } Some('+') => { self.i += 1; (1, INF) } Some('?') => { self.i += 1; (0, 1) } Some('{') => match self.braces() { Some(x) => x, None if self.u => return Err("Incomplete quantifier"), None => return Ok(n) }, _ => return Ok(n) }; if min > max { return Err("numbers out of order in {} quantifier"); }
        if self.bare { return Err("Nothing to repeat"); } let greedy = !self.eat('?'); Ok(N::Rep { n: Box::new(n), min, max, greedy, caps: (from, self.cap) })
    }
    fn group_name(&mut self) -> E<String> {
        let mut s = String::new(); loop {
            let Some(&c) = self.s.get(self.i) else { return Err(NO_NAME) }; self.i += 1; if c == 62 && !s.is_empty() { return Ok(s); }
            let c = if c == 92 { if !self.eat('u') { return Err(NO_NAME); } self.hex_u(true).ok_or("Invalid Unicode escape")? } else if c & 0xFC00 == 0xD800 && let Some(l) = self.s.get(self.i).filter(|l| *l & 0xFC00 == 0xDC00) { self.i += 1; 0x10000 + ((c & 0x3FF) << 10 | l & 0x3FF) } else { c };
            s.push(char::from_u32(c).filter(|_| uni::id(c, s.is_empty())).ok_or(NO_NAME)?);
        }
    }
    /// Lo que va detrás de `(?` cuando cambia banderas: `i-m:`.
    fn modifiers(&mut self) -> E<()> {
        let (mut on, mut off, mut minus) = (0, 0, false); loop { let f = match self.peek() { Some('i') => I, Some('m') => M, Some('s') => DOT, Some('-') if !minus => { minus = true; self.i += 1; continue; } Some(':') if !minus || on | off != 0 => { self.i += 1; break; } _ => return Err("Invalid group") }; if (on | off) & f != 0 { return Err("Invalid flags in group"); } self.i += 1; if minus { off |= f; } else { on |= f; } } self.fl = (self.fl | on) & !off; Ok(())
    }
    fn atom(&mut self) -> E<N> {
        let c = self.s[self.i]; self.i += 1; let mut bare = false;
        let n = match char::from_u32(c).unwrap_or('\u{FFFD}') {
            '.' => N::Op(if self.fl & DOT != 0 { Op::Any } else { Op::Dot }), '^' => { bare = true; N::Op(Op::Bol(self.fl & M != 0)) } '$' => { bare = true; N::Op(Op::Eol(self.fl & M != 0)) } '[' => self.class()?, '\\' => { let n = self.escape()?; bare = matches!(n, N::Op(Op::Word(..) | Op::Bol(_) | Op::Eol(_) | Op::End)); n }
            '(' => {
                let n = if let Some((_, neg, back)) = [("?=", false, false), ("?!", true, false), ("?<=", false, true), ("?<!", true, true)].into_iter().find(|x| self.looking(x.0)) { bare = back || self.u; N::Look(Box::new(self.alt()?), neg, back) }
                else if self.looking("?<") { let s = self.group_name()?; if self.live.contains(&s) { return Err("Duplicate capture group name"); } self.live.push(s.clone()); self.cap += 1; let i = self.cap; self.names.push((s, i)); N::Cap(i, Box::new(self.alt()?)) }
                else if self.eat('?') { let was = self.fl; self.modifiers()?; let n = self.alt()?; self.fl = was; n }
                else { self.cap += 1; let i = self.cap; N::Cap(i, Box::new(self.alt()?)) }; if !self.eat(')') { return Err("Unterminated group"); } n
            }
            ')' => return Err("Unmatched ')'"), '*' | '+' | '?' => return Err("Nothing to repeat"), '{' => { self.i -= 1; if self.u || self.braces().is_some() { return Err("Nothing to repeat"); } self.i += 1; self.ch(c) } ']' | '}' if self.u => return Err("Lone quantifier brackets"), _ => self.ch(c),
        }; self.bare = bare; Ok(n)
    }
    fn hex(&mut self, n: usize) -> Option<u32> { let mut v = 0; for j in 0..n { v = v * 16 + self.s.get(self.i + j).and_then(|&c| char::from_u32(c))?.to_digit(16)?; } self.i += n; Some(v) }
    /// Lo que sigue a `\u`.
    fn hex_u(&mut self, braces: bool) -> Option<u32> { let s = self.i; if braces && self.eat('{') { let mut v = 0u32; while let Some(d) = self.peek().and_then(|c| c.to_digit(16)) { v = v.saturating_mul(16).saturating_add(d); self.i += 1; } if self.eat('}') && v <= 0x10FFFF && self.i > s + 2 { return Some(v); } self.i = s; return None; } let a = self.hex(4)?; if braces && a & 0xFC00 == 0xD800 { let s = self.i; if self.looking("\\u") { if let Some(b) = self.hex(4) { if b & 0xFC00 == 0xDC00 { return Some(0x10000 + ((a & 0x3FF) << 10 | b & 0x3FF)); } } } self.i = s; } Some(a) }
    /// Clases como `\d` o `\p{L}`. Salen sin cerrar, salvo las negadas con `v`, que se niegan ya cerradas.
    fn class_esc(&mut self, c: char) -> E<Option<Cls>> {
        let word = if self.how() == 2 { WORD_I } else { WORD }; let rs = match c { 'd' => DIGIT.to_vec(), 'D' => uni::not(DIGIT), 'w' => word.to_vec(), 'W' => uni::not(word), 's' => SPACE.to_vec(), 'S' => uni::not(SPACE),
            'p' | 'P' if self.u => {
                if !self.eat('{') { return Err(NO_PROP); } let mut n = String::new(); loop { let x = self.peek().ok_or(NO_PROP)?; self.i += 1; if x == '}' { break; } n.push(x); }
                if self.fl & VV != 0 && let Some(l) = uni::strings(&n) { if c == 'P' { return Err(NO_PROP); } let (one, strs): (Vec<_>, _) = l.into_iter().partition(|s| s.len() == 1); return Ok(Some(Cls { rs: uni::join(one.into_iter().map(|s| (s[0], s[0])).collect()), strs, can: true })); }
                let r = uni::prop(&n).ok_or(NO_PROP)?; if c == 'p' { r } else if self.fl & VV != 0 { uni::not(&self.shut(r)) } else { uni::not(&r) }
            }
            _ => return Ok(None) }; Ok(Some(Cls { rs, ..Default::default() }))
    }
    /// Letra escapada, válida dentro y fuera de `[...]`.
    fn char_esc(&mut self, c: u32) -> E<u32> {
        Ok(match char::from_u32(c).unwrap_or('\u{FFFD}') {
            't' => 9, 'n' => 10, 'v' => 11, 'f' => 12, 'r' => 13, 'c' => match self.peek() { Some(l) if l.is_ascii_alphabetic() => { self.i += 1; l as u32 % 32 } _ if self.u => return Err("Invalid unicode escape"), _ => { self.i -= 1; 92 } }, 'x' => match self.hex(2) { Some(v) => v, None if self.u => return Err(NO_ESC), None => 120 }, 'u' => match self.hex_u(self.u) { Some(v) => v, None if self.u => return Err("Invalid Unicode escape"), None => 117 },
            '0'..='7' if !self.u => { let mut v = c - 48; for _ in 0..2 { match self.peek().and_then(|c| c.to_digit(8)) { Some(d) if v * 8 + d < 256 => { v = v * 8 + d; self.i += 1; } _ => break } } v } '0' if !self.peek().is_some_and(|c| c.is_ascii_digit()) => 0,
            x if self.u && !"^$\\.*+?()[]{}|/".contains(x) => return Err(NO_ESC), 'k' if self.named => return Err(NO_ESC), _ => c,
        })
    }
    fn escape(&mut self) -> E<N> {
        let Some(&c) = self.s.get(self.i) else { return Err("\\ at end of pattern") }; self.i += 1; let x = char::from_u32(c).unwrap_or('\u{FFFD}'); if let Some(r) = self.class_esc(x)? { let rs = self.shut(r.rs); return Ok(self.any_of(Cls { rs, ..r })); } let how = self.how();
        match x { 'b' | 'B' => return Ok(N::Op(Op::Word(x == 'b', how == 2))), 'A' if self.u => return Ok(N::Op(Op::Bol(false))), 'z' if self.u => return Ok(N::Op(Op::Eol(false))), 'Z' if self.u => return Ok(N::Op(Op::End)), 'k' if self.u || self.named => { if !self.eat('<') { return Err("Invalid named reference"); } return Ok(N::Named(self.group_name()?, how)); } '1'..='9' => { let s = self.i; self.i -= 1; let n = self.number().unwrap_or(0); if n <= self.total { return Ok(N::Op(Op::Back(n, how))); } if self.u { return Err(NO_ESC); } self.i = s; } _ => {} } let c = self.char_esc(c)?; Ok(self.ch(c))
    }

    // ---------- clases ----------
    fn class(&mut self) -> E<N> { if self.fl & VV != 0 { let c = self.class_v()?; return Ok(self.any_of(c)); } let neg = self.eat('^'); let r = self.class_body()?; let r = self.shut(r); Ok(self.set(if neg { uni::not(&r) } else { r })) }
    /// Primero los textos de varias letras, del más largo al más corto; luego las letras sueltas y, al final, el texto vacío.
    fn any_of(&mut self, c: Cls) -> N {
        if c.strs.is_empty() { return self.set(c.rs); } let how = self.how(); let n = c.strs.len(); let mut l = vec![]; let mut t: Vec<_> = c.strs.into_iter().filter(|s| !s.is_empty()).map(|s| if how > 0 { s.into_iter().map(fold).collect() } else { s }).collect(); let empty = t.len() < n; t.sort_unstable(); t.dedup();
        if !t.is_empty() { self.strs.push((t, how > 0)); l.push(N::Op(Op::Strs(self.strs.len() as u32 - 1))); } if !c.rs.is_empty() { l.push(self.set(c.rs)); } if empty { l.push(N::Seq(vec![])); } N::Alt(l)
    }
    /// Sin la bandera `v`: letras, rangos y clases escapadas.
    fn class_body(&mut self) -> E<Rs> {
        let mut rs = vec![]; loop {
            let Some(&c) = self.s.get(self.i) else { return Err(NO_END) }; self.i += 1; if c == 93 { return Ok(rs); } let a = self.member(c)?; let mut l = vec![a];
            if self.peek() == Some('-') && self.s.get(self.i + 1).is_some_and(|&c| c != 93) {
                let c = self.s[self.i + 1]; self.i += 2; let b = self.member(c)?;
                if let (Ok(a), Ok(b)) = (&l[0], &b) { if b < a { return Err("Range out of order in character class"); } rs.push((*a, *b)); continue; } if self.u { return Err(NO_CLASS); } l.extend([Ok(45), b]);   // `[\d-a]`: el guion es un guion
            } for x in l { match x { Ok(c) => rs.push((c, c)), Err(r) => rs.extend(r) } }
        }
    }
    /// Una letra de la clase, o una clase escapada.
    fn member(&mut self, c: u32) -> E<Result<u32, Rs>> {
        if c != 92 { return Ok(Ok(c)); } let Some(&e) = self.s.get(self.i) else { return Err("\\ at end of pattern") }; self.i += 1; let x = char::from_u32(e).unwrap_or('\u{FFFD}'); if let Some(c) = self.class_esc(x)? { return Ok(Err(c.rs)); }
        match x { 'b' => Ok(Ok(8)), '-' if self.u => Ok(Ok(45)), 'c' if !self.u && let Some(d) = self.peek().filter(|d| d.is_ascii_digit() || *d == '_') => { self.i += 1; Ok(Ok(d as u32 % 32)) } _ => self.char_esc(e).map(Ok) }
    }
    /// Con la bandera `v`, ya leído el `[`: clases dentro de clases, textos, `&&` y `--`. Sale ya cerrada, porque las cuentas se hacen sin distinguir mayúsculas.
    fn class_v(&mut self) -> E<Cls> {
        self.deeper()?; let neg = self.eat('^'); let (mut r, mut first) = (Cls::default(), true);
        while !self.eat(']') {
            let (x, range) = self.operand()?; if first { let op = ["&&", "--"].into_iter().find(|o| self.sees(o)); r = x; first = false; let Some(op) = op else { continue }; if range { return Err(NO_OP); }
                r.rs = self.shut(r.rs); loop { if self.eat(']') { self.i -= 1; break; } if !self.looking(op) || op == "&&" && self.peek() == Some('&') { return Err(NO_OP); } let (b, range) = self.operand()?; if range { return Err(NO_OP); } let bs = self.shut(b.rs); if op == "&&" { r.rs = uni::and(&r.rs, &bs); r.strs.retain(|s| b.strs.contains(s)); r.can &= b.can; } else { r.rs = uni::and(&r.rs, &uni::not(&bs)); r.strs.retain(|s| !b.strs.contains(s)); } } continue; }
            r.rs.extend(x.rs); r.strs.extend(x.strs); r.can |= x.can;
        }
        self.depth -= 1; if neg && r.can { return Err("Negated character class may contain strings"); } r.rs = self.shut(r.rs); if neg { r.rs = uni::not(&r.rs); } Ok(r)
    }
    /// Una clase, un `\q{...}`, una letra o un rango (y entonces `true`).
    fn operand(&mut self) -> E<(Cls, bool)> {
        if self.eat('[') { return Ok((self.class_v()?, false)); }
        if self.looking("\\q{") { let mut r = Cls::default(); let mut s = vec![]; loop { let end = self.peek().ok_or(NO_ESC)?; if end != '|' && end != '}' { s.push(self.set_char()?); continue; } self.i += 1; let t = std::mem::take(&mut s); if t.len() == 1 { r.rs.push((t[0], t[0])); } else { r.can = true; r.strs.push(if self.how() > 0 { t.into_iter().map(fold).collect() } else { t }); } if end == '}' { return Ok((r, false)); } } }
        if self.peek() == Some('\\') && let Some(x) = self.s.get(self.i + 1).and_then(|&c| char::from_u32(c)) { self.i += 2; if let Some(mut c) = self.class_esc(x)? { if self.how() > 0 { for s in &mut c.strs { for x in s { *x = fold(*x); } } } return Ok((c, false)); } self.i -= 2; }
        let a = self.set_char()?; if self.peek() != Some('-') || self.sees("--") { return Ok((Cls { rs: vec![(a, a)], ..Default::default() }, false)); } self.i += 1; let b = self.set_char()?; if b < a { return Err("Range out of order in character class"); } Ok((Cls { rs: vec![(a, b)], ..Default::default() }, true))
    }
    fn set_char(&mut self) -> E<u32> {
        let Some(&c) = self.s.get(self.i) else { return Err(NO_END) }; self.i += 1; let x = char::from_u32(c).unwrap_or('\u{FFFD}');
        if c == 92 { let Some(&e) = self.s.get(self.i) else { return Err("\\ at end of pattern") }; self.i += 1; let x = char::from_u32(e).unwrap_or('\u{FFFD}'); return if x == 'b' { Ok(8) } else if "&-!#%,:;<=>@`~".contains(x) { Ok(e) } else { self.char_esc(e) }; }
        if "()[]{}/-|".contains(x) { return Err("Invalid character in character class"); } if self.peek() == Some(x) && "&!#$%*+,.:;<=>?@^`~".contains(x) { return Err(NO_OP); } Ok(c)
    }
}

// ---------- generación ----------
struct Reps { r: u32, min: u32, max: u32, greedy: bool, to: u32 }
struct Gen { ops: Vec<Op>, reps: Vec<Reps>, reg: u32, names: Vec<(String, u32)>, bad: bool }
impl Gen {
    fn here(&self) -> u32 { self.ops.len() as u32 }
    fn go(&mut self, n: &N, back: bool) {
        match n {
            N::Op(o) => self.ops.push(*o), N::Seq(l) => if back { for x in l.iter().rev() { self.go(x, back); } } else { for x in l { self.go(x, back); } },
            N::Alt(l) => { let mut ends = vec![]; for (i, x) in l.iter().enumerate() { if i + 1 == l.len() { self.go(x, back); break; } let s = self.ops.len(); self.ops.push(Op::Match); self.go(x, back); ends.push(self.ops.len()); self.ops.push(Op::Match); self.ops[s] = Op::Split(self.here()); } let e = self.here(); for i in ends { self.ops[i] = Op::Jmp(e); } }
            N::Cap(i, x) => { self.ops.push(Op::Save(i * 2 + back as u32)); self.go(x, back); self.ops.push(Op::Save(i * 2 + !back as u32)); }
            N::Named(s, ic) => { let l: Vec<u32> = self.names.iter().filter(|x| x.0 == *s).map(|x| x.1).collect(); if l.is_empty() { self.bad = true; } for i in l { self.ops.push(Op::Back(i, *ic)); } }
            N::Look(x, neg, bk) => { let s = self.ops.len(); self.ops.push(Op::Match); self.go(x, *bk); self.ops.push(Op::Match); self.ops[s] = Op::Look { neg: *neg, back: *bk, end: self.here() }; }
            N::Rep { n, min, max, greedy, caps } => {
                if *max == 0 { return; } let r = self.reps.len(); let one = !back && matches!(**n, N::Op(Op::Char(_) | Op::CharI(_) | Op::CharF(_) | Op::Any | Op::Dot | Op::Set(_))); self.reps.push(Reps { r: self.reg, min: *min, max: *max, greedy: *greedy, to: 0 });
                if one { self.ops.push(Op::Run(r as u32)); return self.go(n, back); } if (*min, *max) == (0, 1) && caps.0 == caps.1 && *greedy && !nullable(n) { let s = self.ops.len(); self.ops.push(Op::Match); self.go(n, back); self.ops[s] = Op::Split(self.here()); return; }
                self.reg += 2; self.ops.push(Op::Init(r as u32)); let l = self.here(); self.ops.push(Op::Loop(r as u32)); self.ops.push(Op::Mark(r as u32)); if caps.1 > caps.0 { self.ops.push(Op::Reset(caps.0 * 2 + 2, caps.1 * 2 + 2)); } self.go(n, back); self.ops.push(Op::Next(r as u32)); self.ops.push(Op::Jmp(l)); self.reps[r].to = self.here();
            }
        }
    }
}
fn nullable(n: &N) -> bool { match n { N::Op(o) => !matches!(o, Op::Strs(_) | Op::Char(_) | Op::CharI(_) | Op::CharF(_) | Op::Any | Op::Dot | Op::Set(_)), N::Seq(l) => l.iter().all(nullable), N::Alt(l) => l.iter().any(nullable), N::Cap(_, n) => nullable(n), N::Rep { n, min, .. } => *min == 0 || nullable(n), _ => true } }
pub struct Compiled { p: Prog, reps: Vec<Reps> }
/// ¿Es un patrón bien escrito? Si no, el mensaje del error.
pub fn valid(src: &[u16], flags: &str) -> Result<(), String> { let Some(f) = parse_flags(flags) else { return Err("Invalid regular expression flags".into()) }; match compile(src, f) { Err(e) if e != LARGE => Err(wrong(src, flags, e)), _ => Ok(()) } }
fn wrong(src: &[u16], flags: &str, e: &str) -> String { format!("Invalid regular expression: /{}/{flags}: {e}", String::from_utf16_lossy(src)) }
pub fn parse_flags(s: &str) -> Option<u16> { let mut f = 0; for c in s.chars() { let b = FLAGS.iter().find(|x| x.0 == c)?.1; if f & b != 0 { return None; } f |= b; } (f & (U | VV) != U | VV).then_some(f) }
fn compile(src: &[u16], flags: u16) -> E<Compiled> {
    let u = flags & (U | VV) != 0; let mut s = Vec::with_capacity(src.len()); let mut i = 0; while i < src.len() { let (c, n) = if u { Sr::W(src).cp(i) } else { (src[i] as u32, 1) }; s.push(c); i += n; }
    let mut p = P { s: &s, i: 0, fl: flags, u, cap: 0, total: 0, named: false, names: vec![], live: vec![], sets: vec![], strs: vec![], depth: 0, bare: false }; p.count(); let n = p.alt()?; if p.i < s.len() { return Err("Unmatched ')'"); }
    let mut g = Gen { ops: vec![], reps: vec![], reg: 0, names: p.names, bad: false }; g.go(&n, false); g.ops.push(Op::Match); if g.bad { return Err("Invalid named capture referenced"); } let ncap = p.cap + 1; for r in &mut g.reps { r.r += ncap * 2; }
    let mut q = Prog { ops: g.ops, sets: p.sets, strs: p.strs, ncap, nreg: g.reg + ncap * 2, names: g.names, first: None, flags, src: src.into() }; q.first = first(&q, &g.reps); Ok(Compiled { p: q, reps: g.reps })
}
/// Letras por las que puede empezar una coincidencia, para saltar rápido las demás.
fn first(p: &Prog, reps: &[Reps]) -> Option<Box<[bool; 256]>> {
    let mut m = Box::new([false; 256]); let mut seen = vec![false; p.ops.len()]; let mut todo = vec![0u32]; while let Some(i) = todo.pop() { if std::mem::replace(&mut seen[i as usize], true) { continue; } match p.ops[i as usize] { Op::Char(c) => if c < 256 { m[c as usize] = true; }, Op::CharI(c) => for x in 0..256 { m[x as usize] |= canon(x) == c; }, Op::CharF(c) => for x in 0..256 { m[x as usize] |= fold(x) == c; }, Op::Strs(k) => { let (l, ic) = &p.strs[k as usize]; for x in 0..256 { let c = if *ic { fold(x) } else { x }; m[x as usize] |= l.get(l.partition_point(|s| s[0] < c)).is_some_and(|s| s[0] == c); } } Op::Set(s) => for x in 0..256 { m[x as usize] |= p.sets[s as usize].has(x); }, Op::Any | Op::Dot | Op::Back(..) | Op::Match => return None, Op::Split(t) => { todo.push(i + 1); todo.push(t); } Op::Jmp(t) => todo.push(t), Op::Look { end, .. } => todo.push(end), Op::Run(r) => { todo.push(i + 1); if reps[r as usize].min == 0 { todo.push(i + 2); } } Op::Loop(r) => { todo.push(i + 1); if reps[r as usize].min == 0 { todo.push(reps[r as usize].to); } } Op::Next(r) => { todo.push(i + 1); todo.push(reps[r as usize].to); } _ => todo.push(i + 1) } } Some(m)
}

// ---------- búsqueda ----------
#[derive(Clone, Copy)] enum B { Point(u32, u32), Undo(u32, u32), /** quedan entre `lo` y `hi` */ Range(u32, u32, u32), Lazy(u32, u32, u32) }
#[derive(Default)] pub struct Buf { st: Vec<B>, r: Vec<u32> }
struct Mt<'a, T> { p: &'a Prog, reps: &'a [Reps], s: &'a [T], b: &'a mut Buf, fuel: u32, stop: Instant, pair: bool, /** por dónde se sigue tras unos textos */ pc: u32 }
trait Unit: Copy { fn c(self) -> u32; } impl Unit for u8 { fn c(self) -> u32 { self as u32 } } impl Unit for u16 { fn c(self) -> u32 { self as u32 } }
fn wordy(c: u32, more: bool) -> bool { if c < 128 { (c as u8).is_ascii_alphanumeric() || c == 95 } else { more && matches!(c, 0x17F | 0x212A) } }
fn eol(c: u32) -> bool { matches!(c, 10 | 13 | 0x2028 | 0x2029) }
impl<T: Unit> Mt<'_, T> {
    #[inline] fn next(&self, i: u32, back: bool) -> Option<(u32, u32)> {
        if back { if i == 0 { return None; } let c = self.s[i as usize - 1].c(); if self.pair && c & 0xFC00 == 0xDC00 && i > 1 { let h = self.s[i as usize - 2].c(); if h & 0xFC00 == 0xD800 { return Some((0x10000 + ((h & 0x3FF) << 10 | c & 0x3FF), i - 2)); } } return Some((c, i - 1)); }
        let c = self.s.get(i as usize)?.c(); if self.pair && c & 0xFC00 == 0xD800 { if let Some(l) = self.s.get(i as usize + 1).map(|x| x.c()).filter(|l| l & 0xFC00 == 0xDC00) { return Some((0x10000 + ((c & 0x3FF) << 10 | l & 0x3FF), i + 2)); } } Some((c, i + 1))
    }
    #[inline] fn one(&self, o: Op, c: u32) -> bool { match o { Op::Char(x) => c == x, Op::CharI(x) => canon(c) == x, Op::CharF(x) => fold(c) == x, Op::Set(s) => self.p.sets[s as usize].has(c), Op::Dot => !eol(c), _ => true } }
    #[inline] fn put(&mut self, i: u32, v: u32) { let o = std::mem::replace(&mut self.b.r[i as usize], v); if !self.b.st.is_empty() { self.b.st.push(B::Undo(i, o)); } }
    fn tick(&mut self, n: u32) -> Result<(), u8> { if self.fuel > n { self.fuel -= n; return Ok(()); } self.fuel = 1 << 16; if self.b.st.len() > 4 << 20 { return Err(1); } if Instant::now() > self.stop { Err(2) } else { Ok(()) } }
    fn run(&mut self, mut pc: u32, mut i: u32, back: bool) -> Result<Option<u32>, u8> {
        let base = self.b.st.len(); let mut ok = true;
        loop {
            if !ok {
                self.tick(1)?;
                loop { if self.b.st.len() <= base { return Ok(None); } match self.b.st.pop().unwrap() { B::Undo(a, v) => self.b.r[a as usize] = v, B::Point(p, x) => { pc = p; i = x; break; }
                    B::Range(p, lo, mut hi) => { hi -= 1; if self.pair && hi > lo && self.s[hi as usize].c() & 0xFC00 == 0xDC00 && self.s[hi as usize - 1].c() & 0xFC00 == 0xD800 { hi -= 1; } if let Op::Char(c) = self.p.ops[p as usize] { let h = hi; while hi > lo && self.s[hi as usize].c() != c { hi -= 1; } self.tick((h - hi) / 8)?; } if hi > lo { self.b.st.push(B::Range(p, lo, hi)); } pc = p; i = hi; break; }
                    B::Lazy(p, x, left) => { let Some((c, n)) = self.next(x, false) else { continue }; if !self.one(self.p.ops[p as usize - 1], c) { continue; } if left > 1 { self.b.st.push(B::Lazy(p, n, if left == INF { INF } else { left - 1 })); } pc = p; i = n; break; } } } ok = true;
            }
            self.fuel = self.fuel.saturating_sub(1); if self.fuel == 0 { self.tick(0)?; } let op = self.p.ops[pc as usize]; pc += 1;
            match op {
                Op::Char(_) | Op::CharI(_) | Op::CharF(_) | Op::Set(_) | Op::Any | Op::Dot => match self.next(i, back) { Some((c, n)) if self.one(op, c) => i = n, _ => ok = false },
                Op::Split(t) => self.b.st.push(B::Point(t, i)), Op::Jmp(t) => pc = t, Op::Save(n) => self.put(n, i), Op::Reset(a, b) => for x in a..b { if self.b.r[x as usize] != INF { self.put(x, INF); } },
                Op::Bol(m) => ok = i == 0 || (m && eol(self.s[i as usize - 1].c())), Op::Eol(m) => ok = i as usize == self.s.len() || (m && eol(self.s[i as usize].c())), Op::Word(w, x) => ok = ((i > 0 && wordy(self.s[i as usize - 1].c(), x)) != self.s.get(i as usize).is_some_and(|c| wordy(c.c(), x))) == w,
                Op::End => ok = match &self.s[i as usize..] { [] => true, [a] => eol(a.c()), [a, b] => a.c() == 13 && b.c() == 10, _ => false }, Op::Strs(k) => match { self.pc = pc; self.strs(k, i, back)? } { Some(n) => i = n, None => ok = false },
                Op::Back(n, how) => { let (a, b) = (self.b.r[n as usize * 2], self.b.r[n as usize * 2 + 1]); if a == INF || b == INF { continue; } let l = b - a; let s = if back { if i < l { ok = false; continue; } i - l } else { i }; if s as usize + l as usize > self.s.len() { ok = false; continue; } ok = (0..l).all(|j| { let (x, y) = (self.s[(a + j) as usize].c(), self.s[(s + j) as usize].c()); x == y || match how { 0 => false, 1 => canon(x) == canon(y), _ => fold(x) == fold(y) } }); self.tick(l / 8)?; i = if back { s } else { s + l }; }
                Op::Init(r) => { let r = self.reps[r as usize].r; self.put(r, 0); } Op::Mark(r) => { let r = self.reps[r as usize].r; self.put(r + 1, i); }
                Op::Loop(r) => { let q = &self.reps[r as usize]; let c = self.b.r[q.r as usize]; if c >= q.max { pc = q.to; } else if c >= q.min { if q.greedy { self.b.st.push(B::Point(q.to, i)); } else { self.b.st.push(B::Point(pc, i)); pc = q.to; } } }
                Op::Next(r) => { let q = &self.reps[r as usize]; let c = self.b.r[q.r as usize]; if c >= q.min && self.b.r[q.r as usize + 1] == i { ok = false; } else { let r = q.r; self.put(r, if c >= INF - 1 { c } else { c + 1 }); } }
                Op::Run(r) => { let q = &self.reps[r as usize]; let o = self.p.ops[pc as usize]; pc += 1; let (min, max, greedy) = (q.min, q.max, q.greedy); let s = i; let mut n = 0; let mut lo = i; let lim = if greedy { max } else { min }; while n < lim { if n == min { lo = i; } match self.next(i, false) { Some((c, x)) if self.one(o, c) => i = x, _ => break } n += 1; } if n <= min { lo = i; } self.tick((i - s) / 8)?; if n < min { ok = false; } else if greedy { if i > lo { self.b.st.push(B::Range(pc, lo, i)); } } else if max > min { self.b.st.push(B::Lazy(pc, i, if max == INF { INF } else { max - min })); } }
                Op::Look { neg, back: bk, end } => { let h = self.b.st.len(); self.b.st.push(B::Undo(0, self.b.r[0])); let r = self.run(pc, i, bk)?; if neg { while self.b.st.len() > h { if let B::Undo(a, v) = self.b.st.pop().unwrap() { self.b.r[a as usize] = v; } } ok = r.is_none(); } else if r.is_none() { self.b.st.truncate(h); ok = false; } else { let mut w = h; for j in h..self.b.st.len() { if let u @ B::Undo(..) = self.b.st[j] { self.b.st[w] = u; w += 1; } } self.b.st.truncate(w); } pc = end; }
                Op::Match => return Ok(Some(i)),
            }
        }
    }
    /// Prueba los textos de una clase: sigue con el más largo y deja los demás para la vuelta atrás.
    fn strs(&mut self, k: u32, i: u32, back: bool) -> Result<Option<u32>, u8> {
        let p = self.p; let (l, ic) = &p.strs[k as usize]; let same = |c: u32| if *ic { fold(c) } else { c }; let Some((c, _)) = self.next(i, back) else { return Ok(None) }; let c = same(c);
        let l = if back { &l[..] } else { let a = l.partition_point(|s| s[0] < c); &l[a..a + l[a..].partition_point(|s| s[0] == c)] }; self.tick(l.len() as u32 / 8)?; let mut hits = vec![];
        for s in l { let mut at = i; if (0..s.len()).all(|j| { let want = s[if back { s.len() - 1 - j } else { j }]; self.next(at, back).is_some_and(|(c, n)| { at = n; same(c) == want }) }) { hits.push((s.len(), at)); } }
        hits.sort_unstable(); let best = hits.pop(); for h in hits { self.b.st.push(B::Point(self.pc, h.1)); } Ok(best.map(|h| h.1))
    }
    fn find(&mut self, at: usize, sticky: bool) -> Result<bool, u8> {
        // si empieza en mitad de una pareja, la letra es la pareja entera
        let n = self.s.len(); let mut i = at; if self.pair && i > 0 && i < n && self.s[i].c() & 0xFC00 == 0xDC00 && self.s[i - 1].c() & 0xFC00 == 0xD800 { i -= 1; } while i <= n { if !sticky { if let Some(f) = &self.p.first { while i < n && { let c = self.s[i].c(); c < 256 && !f[c as usize] } { i += 1; } if i >= n { return Ok(false); } } if self.pair && i > at && i < n && self.s[i].c() & 0xFC00 == 0xDC00 && self.s[i - 1].c() & 0xFC00 == 0xD800 { i += 1; continue; } } self.b.st.clear(); self.b.r.clear(); self.b.r.resize(self.p.nreg as usize, INF); if let Some(e) = self.run(0, i as u32, false)? { self.b.r[0] = i as u32; self.b.r[1] = e; return Ok(true); } if sticky { break; } self.tick(2)?; i += 1; } Ok(false)
    }
}

// ---------- lo que ve la página ----------
pub fn is_re(vm: &mut Vm, v: V) -> R<bool> { let V::Obj(o) = v else { return Ok(false) }; let m = vm.geto(o, k::s_match)?; Ok(if m != V::Undef { vm.truthy(m) } else { matches!(vm.h.k(o), Kind::Re(_)) }) }
fn known(vm: &Vm, v: V) -> Option<(O, Rc<Compiled>)> { let V::Obj(o) = v else { return None }; let Kind::Re(r) = vm.h.k(o) else { return None }; Some((o, r.p.clone())) }
fn re(vm: &mut Vm, v: V) -> R<(O, Rc<Compiled>)> { match known(vm, v) { Some(r) => Ok(r), None => vm.te("Receiver is not a RegExp") } }
fn build(vm: &mut Vm, src: &[u16], flags: &str, proto: O) -> R {
    use std::hash::Hasher; let mut h = crate::util::IdHash::default(); for &c in src { h.write_u32(c as u32); } h.write(b"/"); h.write(flags.as_bytes()); let key = h.finish(); let p = match vm.regs.get(&key).filter(|p| *p.p.src == *src && parse_flags(flags) == Some(p.p.flags)) { Some(p) => p.clone(), None => {
        let Some(f) = parse_flags(flags) else { return Err(vm.err(Er::Syntax, &format!("Invalid flags supplied to RegExp constructor '{flags}'"))) }; let c = match compile(src, f) { Ok(c) => Rc::new(c), Err(m) => return Err(vm.err(Er::Syntax, &wrong(src, flags, m))) }; if vm.regs.len() > 2000 { vm.regs.clear(); } vm.regs.insert(key, c.clone()); vm.h.bytes += 200 + src.len() * 12; c } };
    let sub = proto != vm.p.regexp; let o = vm.h.alloc(Kind::Re(Box::new(Re { p, sub })), Some(proto)); vm.h.add(o, k::lastIndex, W, V::Num(0.)); Ok(V::Obj(o))
}
/// El texto de la expresión: el vacío se escribe `(?:)`.
fn source(vm: &mut Vm, v: V) -> R<Vec<u16>> { let s = if v == V::Undef { vm.h.empty } else { vm.to_str(v)? }; vm.h.flat(s); let s: Vec<u16> = vm.h.sr(s).iter().collect(); Ok(if s.is_empty() { "(?:)".encode_utf16().collect() } else { s }) }
/// Expresión a partir de un texto o de otra expresión.
pub fn from(vm: &mut Vm, v: V, flags: &str) -> R { let p = vm.p.regexp; if let Some((_, c)) = known(vm, v) { let f = flag_text(c.p.flags); return build(vm, &c.p.src, &f, p); } let s = source(vm, v)?; build(vm, &s, flags, p) }
fn flag_text(f: u16) -> String { FLAGS.iter().filter(|x| f & x.1 != 0).map(|x| x.0).collect() }
impl Vm {
    pub fn regex(&mut self, src: K, flags: K) -> R { let (s, f) = (self.h.kunits(src), self.h.ktext(flags)); let p = self.p.regexp; build(self, &s, &f, p) }
}
/// ¿Encaja un texto entero en el `pattern` de un campo? Si la expresión no vale o tarda demasiado, cuenta como que sí.
pub fn whole(src: &str, s: &str) -> bool {
    let src: Vec<u16> = format!("^(?:{src})$").encode_utf16().collect(); let Some(c) = [VV, U].into_iter().find_map(|f| compile(&src, f).ok()) else { return true }; let s: Vec<u16> = s.encode_utf16().collect(); let mut b = Buf::default(); Mt { p: &c.p, reps: &c.reps, s: s.as_slice(), b: &mut b, fuel: 1 << 16, stop: Instant::now() + Duration::from_millis(100), pair: true, pc: 0 }.find(0, true).unwrap_or(true)
}
/// Busca desde `at`. Las posiciones quedan en `vm.rb`: 2 por grupo.
fn search(vm: &mut Vm, c: &Compiled, s: S, at: usize, sticky: bool) -> R<Option<Vec<u32>>> {
    vm.h.flat(s); let mut b = std::mem::take(&mut vm.rb); let stop = vm.stop_at.min(Instant::now() + Duration::from_secs(2)); let pair = c.p.flags & (U | VV) != 0;
    let r = match vm.h.sr(s) { Sr::L(x) => Mt { p: &c.p, reps: &c.reps, s: x, b: &mut b, fuel: 1 << 16, stop, pair: false, pc: 0 }.find(at, sticky), Sr::W(x) => Mt { p: &c.p, reps: &c.reps, s: x, b: &mut b, fuel: 1 << 16, stop, pair, pc: 0 }.find(at, sticky) }; let out = b.r.get(..c.p.ncap as usize * 2).map(|x| x.to_vec()).unwrap_or_default(); if b.st.capacity() < 1 << 16 { vm.rb = b; }
    match r { Ok(true) => Ok(Some(out)), Ok(false) => Ok(None), Err(1) => vm.rg("Regular expression too complex"), Err(_) => { vm.fatal = "una expresión regular tardaba demasiado"; Err(V::Empty) } }
}
fn last(vm: &mut Vm, o: O) -> R<usize> { let v = vm.h.o(o).slots.at(0); if let V::Num(n) = v { if n >= 0. && n.fract() == 0. && n < 4e9 { return Ok(n as usize); } } vm.to_len(v) }
fn set_last(vm: &mut Vm, o: O, n: usize) -> R<()> { if vm.h.own(o, k::lastIndex).is_none_or(|x| x.1 & W == 0) { return vm.te("Cannot assign to read only property 'lastIndex'"); } vm.h.m(o).slots.set(0, V::from(n)); Ok(()) }
/// `exec` del sistema sin crear el array del resultado.
fn raw(vm: &mut Vm, o: O, s: S) -> R<Option<(Rc<Compiled>, Vec<u32>)>> {
    let at = last(vm, o)?; let (o, c) = re(vm, V::Obj(o))?; let gy = c.p.flags & (G | Y) != 0; let at = if gy { at } else { 0 }; if at > vm.h.slen(s) { set_last(vm, o, 0)?; return Ok(None); } let r = search(vm, &c, s, at, c.p.flags & Y != 0)?; if gy { set_last(vm, o, r.as_ref().map_or(0, |r| r[1] as usize))?; }
    Ok(r.map(|r| { seen(vm, s, &r); (c, r) }))
}
/// Apunta lo encontrado para `RegExp.$1` y compañía: dónde acaba el último grupo, y luego el texto y los nueve primeros.
fn seen(vm: &mut Vm, s: S, r: &[u32]) { vm.re_in = V::Str(s); vm.re_last.0 = V::Str(s); let l = &mut vm.re_last.1; l.clear(); l.extend_from_slice(if r.len() > 2 { &r[r.len() - 2..] } else { &[0, 0] }); l.extend_from_slice(&r[..r.len().min(20)]); }
/// `RegExp.$1` y compañía: un trozo del texto en el que se buscó por última vez.
fn legacy(vm: &mut Vm, this: V, f: impl Fn(&[u32], u32) -> Option<(u32, u32)>) -> R { if this != vm.p.re_c { return vm.te("RegExp static property accessed on an incompatible receiver"); } if let V::Str(s) = vm.re_last.0 { let n = vm.h.slen(s) as u32; if let Some((a, b)) = f(&vm.re_last.1, n).filter(|x| x.0 != INF && x.1 != INF) { return Ok(V::Str(vm.h.sub(s, a as usize, b as usize))); } } Ok(V::Str(vm.h.empty)) }
fn piece(vm: &mut Vm, s: S, r: &[u32], i: usize) -> V { if r[i * 2] == INF || r[i * 2 + 1] == INF { V::Undef } else { V::Str(vm.h.sub(s, r[i * 2] as usize, r[i * 2 + 1] as usize)) } }
fn groups(vm: &mut Vm, p: &Prog, l: &[V]) -> V { if p.names.is_empty() { return V::Undef; } let g = vm.h.alloc(Kind::Plain, None); for (n, i) in &p.names { let k = vm.h.atom(n); let v = l[*i as usize]; if vm.h.own(g, k).is_none() || v != V::Undef { vm.h.put(g, k, v, WEC); } } V::Obj(g) }
fn result(vm: &mut Vm, c: &Compiled, s: S, r: &[u32]) -> V {
    let l: Vec<V> = (0..c.p.ncap as usize).map(|i| piece(vm, s, r, i)).collect(); let g = groups(vm, &c.p, &l); let a = vm.array(l); let V::Obj(o) = a else { return a }; vm.h.add(o, k::index, WEC, V::from(r[0] as usize)); vm.h.add(o, k::input, WEC, V::Str(s)); vm.h.add(o, k::groups, WEC, g);
    if c.p.flags & D != 0 { let l: Vec<V> = (0..c.p.ncap as usize).map(|i| if r[i * 2] == INF { V::Undef } else { vm.array(vec![V::from(r[i * 2] as usize), V::from(r[i * 2 + 1] as usize)]) }).collect(); let g = groups(vm, &c.p, &l); let x = vm.array(l); if let V::Obj(x) = x { vm.h.add(x, k::groups, WEC, g); } vm.h.add(o, k::indices, WEC, x); } a
}
/// La expresión compilada, si ni el objeto ni su prototipo han cambiado desde fábrica: nadie puede notar que se va por el camino rápido.
fn pure(vm: &Vm, o: O) -> Option<Rc<Compiled>> { let Kind::Re(r) = vm.h.k(o) else { return None }; let p = vm.p.regexp; let (l, f) = (&vm.h.o(p).slots, &vm.p.re_own); (vm.h.o(o).slots.len() == 1 && matches!(vm.h.o(o).slots.at(0), V::Num(_)) && vm.h.proto(o) == Some(p) && l.len() == f.len() && l.iter().zip(f).all(|(a, b)| a == *b)).then(|| r.p.clone()) }
fn built_in(vm: &mut Vm, o: O, s: S) -> R { Ok(match raw(vm, o, s)? { Some((c, r)) => result(vm, &c, s, &r), None => V::Null }) }
fn exec(vm: &mut Vm, o: O, s: S) -> R { let f = vm.geto(o, k::exec)?; if f == vm.re_exec || !vm.callable(f) { re(vm, V::Obj(o))?; return built_in(vm, o, s); } let r = vm.call(f, V::Obj(o), &[V::Str(s)])?; if !matches!(r, V::Obj(_) | V::Null) { return vm.te("The result of exec is neither an object nor null"); } Ok(r) }
fn index(vm: &mut Vm, o: O) -> R<usize> { let v = vm.geto(o, k::lastIndex)?; vm.to_len(v) }
/// Tras encontrar un texto vacío hay que moverse a mano.
fn skip(vm: &mut Vm, o: O, s: S, u: bool) -> R<()> { let n = index(vm, o)?; let n = after(vm, s, n, u); vm.set(o, k::lastIndex, V::from(n)) }
fn after(vm: &Vm, s: S, i: usize, uni: bool) -> usize { if uni && i < vm.h.slen(s) { i + vm.h.sr(s).cp(i).1 } else { i + 1 } }
pub fn step(vm: &mut Vm, o: O) -> R<Option<V>> {
    let Kind::Iter(b) = vm.h.k(o) else { return Ok(None) }; let Iter::Re(r, s, global, done) = **b else { return Ok(None) }; if done { return Ok(None); } let m = exec(vm, r, s)?; let V::Obj(mo) = m else { stop(vm, o); return Ok(None) }; if global & 1 == 0 { stop(vm, o); return Ok(Some(m)); }
    let t = vm.geto(mo, K::of(0))?; let t = vm.to_str(t)?; if vm.h.slen(t) == 0 { skip(vm, r, s, global & 2 != 0)?; } Ok(Some(m))
}
fn stop(vm: &mut Vm, o: O) { if let Kind::Iter(b) = &mut vm.h.m(o).k { if let Iter::Re(.., d) = &mut **b { *d = true; } } }
/// Texto de sustitución: `$1`, `$&`, `$<nombre>`...
pub fn expand(vm: &mut Vm, s: S, a: usize, b: usize, caps: &[V], groups: V, t: S) -> R<S> {
    vm.h.flat(t); vm.h.flat(s); if !vm.h.sr(t).iter().any(|c| c == 36) { return Ok(t); } let n = vm.h.slen(t); let (mut out, mut from, mut i) = (vm.h.empty, 0, 0);
    while i + 1 < n { if vm.h.sr(t).at(i) != 36 { i += 1; continue; } let at = |vm: &Vm, j: usize| vm.h.sr(t).get(j).map_or('\0', |c| char::from_u32(c as u32).unwrap_or('\0')); let c = at(vm, i + 1); let (x, len) = match c { '$' => (vm.h.str("$"), 2), '&' => (vm.h.sub(s, a, b), 2), '`' => (vm.h.sub(s, 0, a), 2), '\'' => { let n = vm.h.slen(s); (vm.h.sub(s, b.min(n), n), 2) } '0'..='9' => { let d = c as usize - 48; let e = at(vm, i + 2).to_digit(10).map(|x| d * 10 + x as usize); let (k, l) = match e { Some(e) if e >= 1 && e <= caps.len() => (e, 3), _ => (d, 2) }; if k == 0 || k > caps.len() { i += 1; continue; } let v = caps[k - 1]; (if v == V::Undef { vm.h.empty } else { vm.to_str(v)? }, l) } '<' if groups != V::Undef => { let Some(e) = (i + 2..n).find(|&j| vm.h.sr(t).at(j) == 62) else { i += 1; continue }; let nm = vm.h.sub(t, i + 2, e); let k = vm.h.skey(nm); let v = vm.get(groups, k)?; (if v == V::Undef { vm.h.empty } else { vm.to_str(v)? }, e + 1 - i) } _ => { i += 1; continue } }; let p = vm.h.sub(t, from, i); out = vm.cat(out, p)?; out = vm.cat(out, x)?; i += len; from = i; } let p = vm.h.sub(t, from, n); vm.cat(out, p)
}
fn this_re(vm: &mut Vm, this: V) -> R<O> { match this { V::Obj(o) => Ok(o), _ => vm.te("RegExp method called on incompatible receiver") } }
fn arg(vm: &mut Vm, a: A, i: usize) -> R<S> { let v = vm.a(a, i); let s = vm.to_str(v)?; vm.h.flat(s); vm.root(V::Str(s)); Ok(s) }
fn flags_of(vm: &mut Vm, o: O) -> R<String> { if let Some(c) = pure(vm, o) { return Ok(flag_text(c.p.flags)); } let f = vm.geto(o, k::flags)?; vm.text(f) }
fn replace(vm: &mut Vm, this: V, a: A) -> R {
    let o = this_re(vm, this)?; let s = arg(vm, a, 0)?; let by = vm.a(a, 1); let f = vm.callable(by); let by = if f { by } else { V::Str(vm.to_str(by)?) }; vm.root(by); let n = vm.h.slen(s); let fl = flags_of(vm, o)?; let (g, u) = (fl.contains('g'), fl.contains(['u', 'v'])); if g { vm.set(o, k::lastIndex, V::Num(0.))?; } let mut parts: Vec<S> = vec![]; let mut from = 0; let fast = pure(vm, o);
    // Con la expresión de fábrica se sustituye sobre la marcha, con la cuenta aparte de `lastIndex`: la función puede usar la misma expresión (three.js lo hace) y para ella ya se ha buscado todo. Si no, se junta antes todo lo encontrado.
    let mut found = vec![]; if fast.is_none() { while let V::Obj(m) = exec(vm, o, s)? { vm.root(V::Obj(m)); found.push(m); vm.room(found.len() * 16)?; if !g { break; } let t = vm.geto(m, K::of(0))?; let t = vm.to_str(t)?; if vm.h.slen(t) == 0 { skip(vm, o, s, u)?; } } } let mut found = found.into_iter();
    let mut at = 0; loop {
        let (p, e, caps, gr) = if let Some(c) = &fast { let r = if !g { raw(vm, o, s)?.map(|r| r.1) } else if at > n { None } else { search(vm, c, s, at, c.p.flags & Y != 0)? }; let Some(r) = r else { break }; if g { seen(vm, s, &r); } at = if r[0] == r[1] { after(vm, s, r[1] as usize, u) } else { r[1] as usize }; let l: Vec<V> = (0..c.p.ncap as usize).map(|i| piece(vm, s, &r, i)).collect(); let gr = groups(vm, &c.p, &l); (r[0] as usize, r[1] as usize, l, gr) }
        else {
            let Some(m) = found.next() else { break }; let k = super::base::len(vm, m)?.max(1); let t = vm.geto(m, K::of(0))?; let t = vm.to_str(t)?; vm.root(V::Str(t)); let mut caps = vec![V::Str(t)]; let ix = vm.geto(m, k::index)?; let ix = vm.to_int(ix)?.clamp(0., n as f64) as usize;
            for i in 1..k { let v = vm.geto(m, K::of(i))?; let v = if v == V::Undef { v } else { V::Str(vm.to_str(v)?) }; vm.root(v); caps.push(v); vm.room(caps.len() * 16)?; } let mut gr = vm.geto(m, k::groups)?; if !f && gr != V::Undef { gr = V::Obj(vm.to_obj(gr)?); } (ix, (ix + vm.h.slen(t)).min(n), caps, gr)
        };
        let r = if f { let mut l = caps; l.push(V::from(p)); l.push(V::Str(s)); if gr != V::Undef { l.push(gr); } let v = vm.call(by, V::Undef, &l)?; vm.to_str(v)? } else { let V::Str(t) = by else { break }; expand(vm, s, p, e, &caps[1..], gr, t)? }; if p >= from { let x = vm.h.sub(s, from, p); parts.push(x); vm.root(V::Str(r)); parts.push(r); from = e; } vm.room(parts.len() * 32)?; if !g { break; }
    }
    if parts.is_empty() { return Ok(V::Str(s)); } let t = vm.h.sub(s, from, n); parts.push(t); for &p in &parts { vm.h.flat(p); } let size: usize = parts.iter().map(|p| vm.h.slen(*p)).sum(); vm.room(size)?; if parts.iter().all(|p| matches!(vm.h.sr(*p), Sr::L(_))) { let mut o = Vec::with_capacity(size); for p in parts { if let Sr::L(b) = vm.h.sr(p) { o.extend_from_slice(b); } } Ok(V::Str(vm.h.lat(&o))) } else { let mut o = Vec::with_capacity(size); for p in parts { o.extend(vm.h.sr(p).iter()); } Ok(V::Str(vm.h.units(&o))) }
}
fn split(vm: &mut Vm, this: V, a: A) -> R {
    let o = this_re(vm, this)?; let s = arg(vm, a, 0)?; let n = vm.h.slen(s); let d = vm.p.re_c; let ctor = vm.species_of(o, d)?; let limit = |vm: &mut Vm| -> R<usize> { let l = vm.a(a, 1); Ok(if l == V::Undef { u32::MAX } else { vm.to_i32(l)? as u32 } as usize) }; let mut out = vec![];
    let Some(c) = pure(vm, o).filter(|_| ctor == d) else {
        // como manda el estándar: otra expresión con `y`, probada letra a letra
        let f = flags_of(vm, o)?; let u = f.contains(['u', 'v']); let f = if f.contains('y') { f } else { f + "y" }; let f = vm.new_str(&f); let sp = vm.construct(ctor, &[this, f], ctor)?; let V::Obj(sp) = sp else { return Ok(sp) }; vm.root(V::Obj(sp)); let lim = limit(vm)?; if lim == 0 { return Ok(vm.array(vec![])); } if n == 0 { let r = exec(vm, sp, s)?; return Ok(if r == V::Null { vm.array(vec![V::Str(s)]) } else { vm.array(vec![]) }); }
        let (mut p, mut q) = (0, 0); while q < n { vm.set(sp, k::lastIndex, V::from(q))?; let V::Obj(z) = exec(vm, sp, s)? else { q = after(vm, s, q, u); continue }; vm.root(V::Obj(z)); let e = index(vm, sp)?.min(n); if e == p { q = after(vm, s, q, u); continue; } out.push(V::Str(vm.h.sub(s, p, q))); vm.root(out[out.len() - 1]); if out.len() >= lim { return Ok(vm.array(out)); } p = e; for i in 1..super::base::len(vm, z)?.max(1) { let x = vm.geto(z, K::of(i))?; vm.root(x); out.push(x); vm.room(out.len() * 16)?; if out.len() >= lim { return Ok(vm.array(out)); } } q = p; }
        out.push(V::Str(vm.h.sub(s, p, n))); return Ok(vm.array(out));
    };
    let lim = limit(vm)?; if lim == 0 { return Ok(vm.array(vec![])); } let u = c.p.flags & (U | VV) != 0; if n == 0 { return Ok(if search(vm, &c, s, 0, true)?.is_some() { vm.array(vec![]) } else { vm.array(vec![V::Str(s)]) }); }
    let (mut from, mut at) = (0, 0); while at < n { let Some(r) = search(vm, &c, s, at, false)? else { break }; seen(vm, s, &r); let (p, e) = (r[0] as usize, r[1] as usize); if p >= n { break; } if e == p && (p == from || p == n) { at = after(vm, s, p, u); continue; } out.push(V::Str(vm.h.sub(s, from, p))); if out.len() >= lim { return Ok(vm.array(out)); } from = e; at = if e == p { after(vm, s, e, u) } else { e }; for i in 1..c.p.ncap as usize { let x = piece(vm, s, &r, i); out.push(x); if out.len() >= lim { return Ok(vm.array(out)); } } } out.push(V::Str(vm.h.sub(s, from, n))); Ok(vm.array(out))
}
/// El texto escapado para meterlo tal cual en una expresión.
fn escape(vm: &mut Vm, _: V, a: A) -> R {
    let V::Str(s) = vm.a(a, 0) else { return vm.te("RegExp.escape: the argument is not a string") }; vm.h.flat(s); let (n, mut i, mut o) = (vm.h.slen(s), 0, vec![]); let put = |o: &mut Vec<u16>, t: &str| o.extend(t.encode_utf16());
    while i < n { let (c, k) = vm.h.sr(s).cp(i); let x = char::from_u32(c).unwrap_or('\u{FFFD}'); if i == 0 && x.is_ascii_alphanumeric() { put(&mut o, &format!("\\x{c:02x}")); } else if "^$\\.*+?()[]{}|/".contains(x) { o.extend([92, c as u16]); } else if (9..14).contains(&c) { o.extend([92, b"tnvfr"[c as usize - 9] as u16]); } else if ",-=<>#&!%:;@~'`\"".contains(x) || uni::has(SPACE, c) || (0xD800..0xE000).contains(&c) { if c < 256 { put(&mut o, &format!("\\x{c:02x}")); } else { put(&mut o, &format!("\\u{c:04x}")); } } else { for j in i..i + k { o.push(vm.h.sr(s).at(j)); } } i += k; }
    Ok(V::Str(vm.h.units(&o)))
}
fn flag(vm: &mut Vm, this: V, f: u16) -> R { if let V::Obj(o) = this { if o == vm.p.regexp { return Ok(V::Undef); } } let (_, c) = re(vm, this)?; Ok(V::Bool(c.p.flags & f != 0)) }
/// El grupo número `I` menos uno; 0 es el último que haya.
fn group<const I: usize>(vm: &mut Vm, this: V, _: A) -> R { legacy(vm, this, |r, _| Some((*r.get(I * 2)?, *r.get(I * 2 + 1)?))) }
fn input(vm: &mut Vm, this: V, _: A) -> R { if this != vm.p.re_c { return legacy(vm, this, |_, _| None); } Ok(vm.re_in) }
fn set_input(vm: &mut Vm, this: V, a: A) -> R { if this != vm.p.re_c { return legacy(vm, this, |_, _| None); } let s = arg(vm, a, 0)?; vm.re_in = V::Str(s); Ok(V::Undef) }
impl Vm {
    pub fn init_regexp(&mut self) {
        let (c, p) = self.class("RegExp", 2, |vm, _, a| {
            let (v, f) = (vm.a(a, 0), vm.a(a, 1)); let is = is_re(vm, v)?; if vm.nt == V::Undef && is && f == V::Undef { let c = vm.get(v, k::constructor)?; if c == V::Obj(vm.callee) { return Ok(v); } }
            let (s, f) = if let Some((_, c)) = known(vm, v) { (Ok(c.p.src.clone()), if f == V::Undef { let f = flag_text(c.p.flags); vm.new_str(&f) } else { f }) } else if is { let s = vm.get(v, k::source)?; vm.root(s); (Err(s), if f == V::Undef { vm.get(v, k::flags)? } else { f }) } else { (Err(v), f) }; vm.root(f);
            let d = vm.p.regexp; let p = vm.new_proto(d)?; let s = match s { Ok(s) => s, Err(v) => source(vm, v)?.into() }; let f = if f == V::Undef { String::new() } else { vm.text(f)? }; build(vm, &s, &f, p)
        }, None); self.p.regexp = p; self.p.re_c = V::Obj(c); self.species(c); self.defs(c, &[("escape", 1, escape)]); self.re_in = V::Str(self.h.empty);
        self.defs(c, &[("get $1", 0, group::<2>), ("get $2", 0, group::<3>), ("get $3", 0, group::<4>), ("get $4", 0, group::<5>), ("get $5", 0, group::<6>), ("get $6", 0, group::<7>), ("get $7", 0, group::<8>), ("get $8", 0, group::<9>), ("get $9", 0, group::<10>), ("get input", 0, input), ("set input", 1, set_input), ("get $_", 0, input), ("set $_", 1, set_input), ("get lastMatch", 0, group::<1>), ("get $&", 0, group::<1>), ("get lastParen", 0, group::<0>), ("get $+", 0, group::<0>)]);
        const LEFT: Nf = |vm, this, _| legacy(vm, this, |r, _| Some((0, *r.get(2)?))); const RIGHT: Nf = |vm, this, _| legacy(vm, this, |r, n| Some((*r.get(3)?, n))); self.defs(c, &[("get leftContext", 0, LEFT), ("get $`", 0, LEFT), ("get rightContext", 0, RIGHT), ("get $'", 0, RIGHT)]);
        self.defs(p, &[
            ("exec", 1, |vm, this, a| { let (o, _) = re(vm, this)?; let s = arg(vm, a, 0)?; built_in(vm, o, s) }), ("test", 1, |vm, this, a| { let o = this_re(vm, this)?; let s = arg(vm, a, 0)?; if pure(vm, o).is_some() { return Ok(V::Bool(raw(vm, o, s)?.is_some())); } Ok(V::Bool(exec(vm, o, s)? != V::Null)) }),
            ("toString", 0, |vm, this, _| { let o = this_re(vm, this)?; let s = vm.geto(o, k::source)?; let s = vm.to_str(s)?; vm.root(V::Str(s)); let f = vm.geto(o, k::flags)?; let f = vm.to_str(f)?; vm.root(V::Str(f)); let b = vm.h.str("/"); let r = vm.cat(b, s)?; let r = vm.cat(r, b)?; Ok(V::Str(vm.cat(r, f)?)) }),
            ("compile", 2, |vm, this, a| { let (o, _) = re(vm, this)?; if matches!(vm.h.k(o), Kind::Re(r) if r.sub) { return vm.te("RegExp.prototype.compile called on a subclass instance"); } let (s, f) = (vm.a(a, 0), vm.a(a, 1)); if f != V::Undef && known(vm, s).is_some() { return vm.te("Flags cannot be given when the pattern is already a RegExp"); } let n = if known(vm, s).is_some() { from(vm, s, "")? } else { let d = vm.p.regexp; let s = source(vm, s)?; let f = if f == V::Undef { String::new() } else { vm.text(f)? }; build(vm, &s, &f, d)? }; if let V::Obj(n) = n && let Kind::Re(r) = vm.h.k(n) { let p = r.p.clone(); vm.h.m(o).k = Kind::Re(Box::new(Re { p, sub: false })); } set_last(vm, o, 0)?; Ok(this) }),
            ("get source", 0, |vm, this, _| { if this == V::Obj(vm.p.regexp) { return Ok(vm.new_str("(?:)")); } let (_, c) = re(vm, this)?; let mut o: Vec<u16> = vec![]; let (mut esc, mut cl) = (false, false); for &x in &c.p.src { let t = match x { 10 => "n", 13 => "r", 0x2028 => "u2028", 0x2029 => "u2029", _ => "" }; if !t.is_empty() { if !esc { o.push(92); } o.extend(t.encode_utf16()); esc = false; continue; } match x { 47 if !esc && !cl => o.push(92), 91 if !esc => cl = true, 93 if !esc => cl = false, _ => {} } esc = x == 92 && !esc; o.push(x); } Ok(V::Str(vm.h.units(&o))) }),
            ("get flags", 0, |vm, this, _| { let o = this_re(vm, this)?; if let Some(c) = pure(vm, o) { let f = flag_text(c.p.flags); return Ok(vm.new_str(&f)); } let mut f = String::new(); for (k, c) in [(k::hasIndices, 'd'), (k::global, 'g'), (k::ignoreCase, 'i'), (k::multiline, 'm'), (k::dotAll, 's'), (k::unicode, 'u'), (k::unicodeSets, 'v'), (k::sticky, 'y')] { let v = vm.geto(o, k)?; if vm.truthy(v) { f.push(c); } } Ok(vm.new_str(&f)) }),
            ("get global", 0, |vm, this, _| flag(vm, this, G)), ("get ignoreCase", 0, |vm, this, _| flag(vm, this, I)), ("get multiline", 0, |vm, this, _| flag(vm, this, M)), ("get dotAll", 0, |vm, this, _| flag(vm, this, DOT)), ("get unicode", 0, |vm, this, _| flag(vm, this, U)), ("get unicodeSets", 0, |vm, this, _| flag(vm, this, VV)), ("get sticky", 0, |vm, this, _| flag(vm, this, Y)), ("get hasIndices", 0, |vm, this, _| flag(vm, this, D)),
            ("@match", 1, |vm, this, a| {
                let o = this_re(vm, this)?; let s = arg(vm, a, 0)?; let f = flags_of(vm, o)?; if !f.contains('g') { return exec(vm, o, s); } let u = f.contains(['u', 'v']); vm.set(o, k::lastIndex, V::Num(0.))?; let mut l = vec![];
                if pure(vm, o).is_some() { while let Some((_, r)) = raw(vm, o, s)? { if r[0] == r[1] { let n = after(vm, s, r[1] as usize, u); set_last(vm, o, n)?; } l.push(piece(vm, s, &r, 0)); vm.room(l.len() * 16)?; } } else { while let V::Obj(m) = exec(vm, o, s)? { let t = vm.geto(m, K::of(0))?; let t = vm.to_str(t)?; vm.root(V::Str(t)); if vm.h.slen(t) == 0 { skip(vm, o, s, u)?; } l.push(V::Str(t)); vm.room(l.len() * 16)?; } } Ok(if l.is_empty() { V::Null } else { vm.array(l) })
            }),
            ("@matchAll", 1, |vm, this, a| { let o = this_re(vm, this)?; let s = arg(vm, a, 0)?; let d = vm.p.re_c; let c = vm.species_of(o, d)?; let f = flags_of(vm, o)?; let fs = vm.new_str(&f); let c = vm.construct(c, &[this, fs], c)?; let V::Obj(co) = c else { return Ok(c) }; vm.root(c); let l = index(vm, o)?; vm.set(co, k::lastIndex, V::from(l))?; let p = vm.p.its[4]; let m = f.contains('g') as u8 | (f.contains(['u', 'v']) as u8) << 1; Ok(V::Obj(vm.h.alloc(Kind::Iter(Box::new(Iter::Re(co, s, m, false))), Some(p)))) }),
            ("@replace", 2, replace), ("@split", 2, split), ("@search", 1, |vm, this, a| { let o = this_re(vm, this)?; let s = arg(vm, a, 0)?; let was = vm.geto(o, k::lastIndex)?; vm.root(was); if !vm.same(was, V::Num(0.)) { vm.set(o, k::lastIndex, V::Num(0.))?; } let r = exec(vm, o, s)?; vm.root(r); let now = vm.geto(o, k::lastIndex)?; if !vm.same(now, was) { vm.set(o, k::lastIndex, was)?; } if let V::Obj(r) = r { vm.geto(r, k::index) } else { Ok(V::Num(-1.)) } }),
        ]); if let Some((i, _)) = self.h.own(p, k::exec) { self.re_exec = self.h.o(p).slots.at(i); } self.p.re_own = self.h.o(p).slots.to_vec();
    }
}
