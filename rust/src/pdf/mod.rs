//! PDF con código propio. Aquí, el archivo por dentro: objetos, índice, páginas y lo que va cifrado o comprimido.
//! Viene de webs hostiles: nada se reserva por lo que diga el archivo, todo lo que se repite tiene un tope, y de uno roto se enseña lo que se pueda.
use crate::pics::Inflate;
use crate::util::Map;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub mod draw;
pub mod face;
mod fax;
pub mod ink;
mod jbig;
mod jpx;
pub mod lock;
mod mesh;
mod names;
pub mod view;
#[cfg(test)] mod tests;

/// Lo más que puede ocupar algo ya descomprimido.
const BIG: usize = 160 << 20;

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Ob { #[default] Nil, Bool(bool), Num(f64), Name(Rc<[u8]>), Str(Rc<[u8]>), List(Rc<Vec<Ob>>), Dict(Rc<Dict>), Stream(Rc<Stream>), Ref(u32, u16) }
#[derive(Debug, PartialEq, Default)]
pub struct Dict(pub Vec<(Rc<[u8]>, Ob)>);
#[derive(Debug, PartialEq)]
pub struct Stream { pub d: Dict, /** dónde está en el archivo */ at: usize, len: usize, /** o sus bytes, si iba dentro de otra cosa */ own: Option<Vec<u8>>, id: (u32, u16) }
const NONE: &Ob = &Ob::Nil;
impl Dict { pub fn get(&self, k: &str) -> &Ob { self.0.iter().find(|x| &*x.0 == k.as_bytes()).map_or(NONE, |x| &x.1) } }
impl Ob {
    pub fn num(&self) -> Option<f32> { if let Ob::Num(n) = self { Some(*n as f32) } else { None } }
    pub fn int(&self) -> Option<i64> { if let Ob::Num(n) = self { Some(*n as i64) } else { None } }
    pub fn name(&self) -> &[u8] { if let Ob::Name(n) = self { n } else { &[] } }
    pub fn str(&self) -> &[u8] { if let Ob::Str(n) = self { n } else { &[] } }
    pub fn list(&self) -> &[Ob] { if let Ob::List(l) = self { l } else { &[] } }
    /// El diccionario, también el de un flujo.
    pub fn dict(&self) -> Option<&Dict> { match self { Ob::Dict(d) => Some(d), Ob::Stream(s) => Some(&s.d), _ => None } }
    pub fn is(&self, n: &str) -> bool { self.name() == n.as_bytes() }
    pub fn nil(&self) -> bool { matches!(self, Ob::Nil) }
}

// ---------- leer ----------
pub(crate) fn blank(c: u8) -> bool { matches!(c, 0 | 9 | 10 | 12 | 13 | 32) }
fn stops(c: u8) -> bool { blank(c) || b"()<>[]{}/%".contains(&c) }
/// Lo que se lee de una vez: un objeto entero, o una palabra suelta, que en el dibujo de una página es una orden.
pub enum Tok { Ob(Ob), Word(usize, usize), /** cierra una lista o un diccionario */ Shut(u8), End }
pub struct Lex<'a> { pub b: &'a [u8], pub i: usize, /** entiende `12 0 R`: en las páginas no los hay */ pub refs: bool }
impl<'a> Lex<'a> {
    pub fn new(b: &'a [u8], i: usize, refs: bool) -> Lex<'a> { Lex { b, i, refs } }
    fn at(&self, i: usize) -> u8 { self.b.get(i).copied().unwrap_or(0) }
    pub fn skip(&mut self) { while let Some(&c) = self.b.get(self.i) { if c == b'%' { while self.i < self.b.len() && !matches!(self.b[self.i], 10 | 13) { self.i += 1; } } else if blank(c) { self.i += 1; } else { break; } } }
    fn word(&mut self) -> &'a [u8] { let s = self.i; while self.i < self.b.len() && !stops(self.b[self.i]) { self.i += 1; } &self.b[s..self.i] }
    /// Un entero sin signo, y se queda detrás.
    fn uint(&mut self) -> Option<usize> { self.skip(); let s = self.i; let mut v = 0usize; while self.at(self.i).is_ascii_digit() { v = v.checked_mul(10)?.checked_add((self.b[self.i] - b'0') as usize)?; self.i += 1; } (self.i > s).then_some(v) }
    fn says(&mut self, w: &[u8]) -> bool { self.skip(); let ok = self.b[self.i.min(self.b.len())..].starts_with(w); if ok { self.i += w.len(); } ok }
    pub fn next(&mut self, deep: u32) -> Tok {
        self.skip(); let Some(&c) = self.b.get(self.i) else { return Tok::End };
        match c {
            b'/' => { self.i += 1; let w = self.word(); Tok::Ob(Ob::Name(if w.contains(&b'#') { let (mut o, mut k) = (vec![], 0); while k < w.len() { let h = |c: Option<&u8>| c.and_then(|c| (*c as char).to_digit(16)); if let (b'#', Some(a), Some(b)) = (w[k], h(w.get(k + 1)), h(w.get(k + 2))) { o.push((a * 16 + b) as u8); k += 3; } else { o.push(w[k]); k += 1; } } o.into() } else { w.into() })) }
            b'(' => Tok::Ob(Ob::Str(self.text().into())),
            b'<' if self.at(self.i + 1) == b'<' => {
                self.i += 2; let mut d = Dict::default(); if deep > 60 { return Tok::End; }
                loop {
                    let Tok::Ob(Ob::Name(k)) = (match self.next(deep + 1) { Tok::Shut(b'>') | Tok::End => break, t => t }) else { continue };
                    let was = self.i; match self.next(deep + 1) { Tok::Ob(v) => d.0.push((k, v)), Tok::Shut(b'>') | Tok::End => break, Tok::Word(a, z) if matches!(&self.b[a..z], b"endobj" | b"stream" | b"endstream") => { self.i = was; break; } _ => {} }   // uno sin cerrar no se come lo que viene
                } Tok::Ob(Ob::Dict(Rc::new(d)))
            }
            b'<' => { self.i += 1; let (mut o, mut half) = (vec![], None); while let Some(&c) = self.b.get(self.i) { self.i += 1; if c == b'>' { break; } if let Some(v) = (c as char).to_digit(16) { half = match half { None => Some(v), Some(h) => { o.push((h * 16 + v) as u8); None } }; } } if let Some(h) = half { o.push((h * 16) as u8); } Tok::Ob(Ob::Str(o.into())) }
            b'>' => { self.i += 1 + (self.at(self.i + 1) == b'>') as usize; Tok::Shut(b'>') }
            b'[' => { self.i += 1; let mut l = vec![]; if deep > 60 { return Tok::End; } loop { match self.next(deep + 1) { Tok::Ob(o) => l.push(o), Tok::Shut(_) | Tok::End => break, Tok::Word(a, z) => if matches!(&self.b[a..z], b"endobj" | b"endstream") { self.i = a; break; } } } Tok::Ob(Ob::List(Rc::new(l))) }
            b']' => { self.i += 1; Tok::Shut(b']') }
            b'{' | b'}' | b')' => { self.i += 1; Tok::Word(self.i - 1, self.i) }
            b'0'..=b'9' | b'+' | b'-' | b'.' => {
                let s = self.i; let n = self.number(); if self.refs && c.is_ascii_digit() && n >= 0. && n.fract() == 0. && n < 1e9 && blank(self.at(self.i)) { let was = self.i; if let Some(g) = self.uint().filter(|&g| g < 65536) { if blank(self.at(self.i)) { self.skip(); if self.at(self.i) == b'R' && stops(self.b.get(self.i + 1).copied().unwrap_or(b' ')) { self.i += 1; return Tok::Ob(Ob::Ref(n as u32, g as u16)); } } } self.i = was; }
                if self.i == s { self.i += 1; } Tok::Ob(Ob::Num(n))
            }
            _ => { let s = self.i; let w = self.word(); match w { b"true" => Tok::Ob(Ob::Bool(true)), b"false" => Tok::Ob(Ob::Bool(false)), b"null" => Tok::Ob(Ob::Nil), _ => { if w.is_empty() { self.i += 1; } Tok::Word(s, self.i) } } }
        }
    }
    /// Con signos repetidos o puntos de más, como los escriben algunos programas.
    fn number(&mut self) -> f64 {
        let (mut neg, mut v, mut k, mut dot) = (false, 0f64, 1f64, false); while matches!(self.at(self.i), b'+' | b'-') { neg |= self.b[self.i] == b'-'; self.i += 1; }
        while let Some(&c) = self.b.get(self.i) { match c { b'0'..=b'9' => if dot { k /= 10.; v += (c - b'0') as f64 * k; } else { v = v * 10. + (c - b'0') as f64; }, b'.' if !dot => dot = true, b'-' => {} _ => break } self.i += 1; } if neg { -v } else { v }
    }
    fn text(&mut self) -> Vec<u8> {
        self.i += 1; let (mut o, mut deep) = (vec![], 1);
        while let Some(&c) = self.b.get(self.i) {
            self.i += 1; match c {
                b'(' => { deep += 1; o.push(c); } b')' => { deep -= 1; if deep == 0 { break; } o.push(c); } 13 => { if self.at(self.i) == 10 { self.i += 1; } o.push(10); }
                b'\\' => { let e = self.at(self.i); self.i += 1; match e { b'n' => o.push(10), b'r' => o.push(13), b't' => o.push(9), b'b' => o.push(8), b'f' => o.push(12), 10 => {} 13 => if self.at(self.i) == 10 { self.i += 1; }, b'0'..=b'7' => { let mut v = (e - b'0') as u32; for _ in 0..2 { let d = self.at(self.i); if !(b'0'..=b'7').contains(&d) { break; } v = v * 8 + (d - b'0') as u32; self.i += 1; } o.push(v as u8); } _ => o.push(e) } }
                _ => o.push(c)
            }
        } o
    }
}
fn find(b: &[u8], w: &[u8], from: usize) -> Option<usize> { let mut i = from; while i + w.len() <= b.len() { match b[i..b.len() - w.len() + 1].iter().position(|&c| c == w[0]) { Some(k) if b[i + k..].starts_with(w) => return Some(i + k), Some(k) => i += k + 1, None => return None } } None }

// ---------- el documento ----------
#[derive(Clone, Copy, PartialEq, Debug)] enum Spot { At(usize, u16), /** dentro del paquete tal, el que hace tantos */ In(u32, u32) }
/// Una página: lo suyo y lo que hereda de la rama en la que está.
pub struct Leaf { pub d: Rc<Dict>, pub res: Ob, /** izquierda, abajo, derecha y arriba, en puntos */ pub view: [f32; 4], pub turn: i32, pub id: u32 }
type Pack = Rc<(Vec<u8>, Vec<(u32, usize)>)>;
pub struct Doc { b: Vec<u8>, spots: RefCell<Map<u32, Spot>>, pub top: Dict, memo: RefCell<Map<u32, Ob>>, packs: RefCell<Map<u32, Pack>>, busy: RefCell<Vec<u32>>, mended: Cell<bool>, lock: Option<lock::Lock>, pub pages: Vec<Leaf> }
/// Por qué no se abre.
#[derive(Debug, PartialEq)] pub enum Bad { Broken, /** pide una contraseña */ Locked, /** cifrado de una manera que no se conoce */ Strange }

impl Doc {
    pub fn open(b: Vec<u8>, pass: &[u8]) -> Result<Doc, (Bad, Vec<u8>)> {
        let mut b = b; if let Some(k) = find(&b[..b.len().min(4096)], b"%PDF-", 0) { if k > 0 { b.drain(..k); } }   // las posiciones cuentan desde ahí
        let mut d = Doc { b, spots: Default::default(), top: Dict::default(), memo: Default::default(), packs: Default::default(), busy: Default::default(), mended: Cell::new(false), lock: None, pages: vec![] };
        if !d.index() || d.val(d.top.get("Root")).dict().is_none() { d.mend(); }
        for again in [false, true] {
            if again { if d.mended.get() { break; } d.lock = None; d.mend(); }
            if !d.top.get("Encrypt").nil() { let e = d.val(d.top.get("Encrypt")); let id = d.val(d.val(d.top.get("ID")).list().first().unwrap_or(NONE)).str().to_vec(); d.lock = None; let skip = if let Ob::Ref(n, _) = d.top.get("Encrypt") { *n } else { u32::MAX }; match e.dict().map(|e| lock::Lock::new(&d, e, &id, pass, skip)) { Some(Ok(l)) => { d.lock = Some(l); d.memo.borrow_mut().clear(); d.packs.borrow_mut().clear(); } Some(Err(x)) => return Err((x, d.b)), None => {} } }
            d.pages = d.leaves(); if !d.pages.is_empty() { return Ok(d); }
        } Err((Bad::Broken, d.b))
    }
    /// Lee el índice, y los que haya antes que él.
    fn index(&mut self) -> bool {
        let tail = self.b.len().saturating_sub(2048); let Some(k) = self.b[tail..].windows(9).rposition(|w| w == b"startxref") else { return false }; let Some(mut at) = Lex::new(&self.b, tail + k + 9, false).uint() else { return false }; let (mut seen, mut next) = (vec![], vec![]);
        loop {
            if seen.contains(&at) || seen.len() > 2000 || at >= self.b.len() { if seen.is_empty() { return false; } } else {
                seen.push(at); let Some(t) = self.part(at) else { return false }; for k in ["Prev", "XRefStm"] { if let Some(p) = t.get(k).int() { next.push(p.max(0) as usize); } } if self.top.0.is_empty() { self.top = t; }
            } match next.pop() { Some(n) => at = n, None => break }
        } !self.top.get("Root").nil()
    }
    fn part(&mut self, at: usize) -> Option<Dict> {
        let mut l = Lex::new(&self.b, at, true); let mut new = vec![];
        let t = if l.says(b"xref") {
            loop {
                if l.says(b"trailer") { break; } let (Some(from), Some(n)) = (l.uint(), l.uint()) else { return None };
                for i in 0..n { let (Some(o), Some(g)) = (l.uint(), l.uint()) else { return None }; l.skip(); let k = l.at(l.i); if k == b'n' || k == b'f' { l.i += 1; } else { return None; } if k == b'n' && o > 0 && from + i < 1 << 24 { new.push(((from + i) as u32, Spot::At(o, g as u16))); } }
            } match l.next(0) { Tok::Ob(Ob::Dict(d)) => Rc::try_unwrap(d).ok()?, _ => return None }
        } else {
            let (_, _, o) = self.body(at)?; let Ob::Stream(s) = o else { return None }; if !s.d.get("Type").is("XRef") { return None; } let b = self.plain(&s); let w: Vec<usize> = s.d.get("W").list().iter().map(|n| n.int().unwrap_or(0).clamp(0, 8) as usize).collect(); if w.len() < 3 { return None; }
            let size = s.d.get("Size").int().unwrap_or(0); let ix: Vec<i64> = if s.d.get("Index").nil() { vec![0, size] } else { s.d.get("Index").list().iter().filter_map(|n| n.int()).collect() }; let step = w[0] + w[1] + w[2]; if step == 0 { return None; } let mut rows = b.chunks_exact(step);
            for p in ix.chunks_exact(2) { for i in 0..p[1] { let Some(r) = rows.next() else { break }; let f = |a: usize, n: usize| r[a..a + n].iter().fold(0usize, |v, &c| v << 8 | c as usize); let n = p[0] + i; if !(0..1 << 24).contains(&n) { continue; }
                match if w[0] == 0 { 1 } else { f(0, w[0]) } { 1 => new.push((n as u32, Spot::At(f(w[0], w[1]), f(w[0] + w[1], w[2]) as u16))), 2 => new.push((n as u32, Spot::In(f(w[0], w[1]) as u32, f(w[0] + w[1], w[2]) as u32))), _ => {} } } } Rc::try_unwrap(s).ok()?.d
        };
        let mut m = self.spots.borrow_mut(); for (n, s) in new { m.entry(n).or_insert(s); } drop(m); Some(t)
    }
    /// Un índice roto se rehace mirando el archivo entero: de cada objeto vale el último.
    fn mend(&mut self) { let t = self.sweep(); if !t.0.is_empty() { self.top = t; } }
    fn sweep(&self) -> Dict {
        self.mended.set(true); let b = &self.b; let (mut m, mut top, mut packs, mut root, mut i) = (Map::default(), Dict::default(), vec![], Ob::Nil, 0);
        while let Some(k) = find(b, b"obj", i) {
            i = k + 3; if k > 2 && &b[k - 3..k] == b"end" { continue; } let back = |mut z: usize| { while z > 0 && blank(b[z - 1]) { z -= 1; } let e = z; while z > 0 && b[z - 1].is_ascii_digit() && e - z < 10 { z -= 1; } (z < e).then(|| (z, std::str::from_utf8(&b[z..e]).unwrap().parse::<usize>().unwrap_or(0))) };
            let Some((z, g)) = back(k) else { continue }; let Some((s, n)) = back(z).filter(|x| x.0 < z && blank(b[z - 1])) else { continue }; if n >= 1 << 24 { continue; } m.insert(n as u32, Spot::At(s, g as u16));
            let mut l = Lex::new(b, i, true); if let Tok::Ob(Ob::Dict(d)) = l.next(0) { let t = d.get("Type"); if t.is("ObjStm") { packs.push(n as u32); } else if t.is("Catalog") { root = Ob::Ref(n as u32, g as u16); } else if t.is("XRef") { top = Rc::try_unwrap(d).unwrap_or_default(); } if l.says(b"stream") { i = find(b, b"endstream", l.i).unwrap_or(l.i); } else { i = i.max(l.i); } }
        }
        let mut at = 0; while let Some(k) = find(b, b"trailer", at) { at = k + 7; if let Tok::Ob(Ob::Dict(d)) = Lex::new(b, at, true).next(0) { if !d.get("Root").nil() { let was = std::mem::replace(&mut top, Rc::try_unwrap(d).unwrap_or_default()); for x in was.0 { if top.get(&String::from_utf8_lossy(&x.0)).nil() { top.0.push(x); } } } } }
        *self.spots.borrow_mut() = m; self.memo.borrow_mut().clear(); self.packs.borrow_mut().clear(); for p in packs { if let Some(l) = self.pack(p) { let mut m = self.spots.borrow_mut(); for (i, x) in l.1.iter().enumerate() { m.entry(x.0).or_insert(Spot::In(p, i as u32)); } } }
        if !root.nil() { if self.val(top.get("Root")).dict().is_none() { top.0.retain(|x| &*x.0 != b"Root"); top.0.push((b"Root"[..].into(), root)); } } else if top.get("Root").nil() { let l: Vec<u32> = self.spots.borrow().keys().copied().collect(); for n in l { if self.get(n).dict().is_some_and(|d| d.get("Type").is("Catalog")) { top.0.push((b"Root"[..].into(), Ob::Ref(n, 0))); break; } } } top
    }
    /// El objeto que hay en esa posición: su número y él.
    fn body(&self, at: usize) -> Option<(u32, u16, Ob)> {
        let mut l = Lex::new(&self.b, at, true); let (n, g) = (l.uint()?, l.uint()?); if !l.says(b"obj") { return None; } let Tok::Ob(o) = l.next(0) else { return Some((n as u32, g as u16, Ob::Nil)) }; let id = (n as u32, g as u16);
        let Ob::Dict(d) = o else { return Some((id.0, id.1, self.clear(o, id))) }; if !l.says(b"stream") { return Some((id.0, id.1, self.clear(Ob::Dict(d), id))); } let mut s = l.i; if l.at(s) == 13 { s += 1; } if l.at(s) == 10 { s += 1; }
        // el largo que dice, si detrás está el final; si no, hasta donde esté
        let len = self.val(d.get("Length")).int().and_then(|n| usize::try_from(n).ok()).filter(|&n| s.checked_add(n).is_some_and(|e| e <= self.b.len()) && Lex::new(&self.b, s + n, false).says(b"endstream")).unwrap_or_else(|| { let e = find(&self.b, b"endstream", s).or_else(|| find(&self.b, b"endobj", s)).unwrap_or(self.b.len()); let e = if e > s && self.b[e - 1] == 10 { e - 1 } else { e }; (if e > s && self.b[e - 1] == 13 { e - 1 } else { e }) - s });
        let Ob::Dict(d) = self.clear(Ob::Dict(d), id) else { return None }; Some((id.0, id.1, Ob::Stream(Rc::new(Stream { d: Rc::try_unwrap(d).unwrap_or_else(|d| Dict(d.0.clone())), at: s, len, own: None, id }))))
    }
    /// Descifra los textos de un objeto.
    fn clear(&self, o: Ob, id: (u32, u16)) -> Ob {
        let Some(k) = self.lock.as_ref().filter(|k| k.skip != id.0) else { return o };
        match o { Ob::Str(s) => Ob::Str(k.text(&s, id).into()), Ob::List(l) => Ob::List(Rc::new(l.iter().map(|x| self.clear(x.clone(), id)).collect())), Ob::Dict(d) => Ob::Dict(Rc::new(Dict(d.0.iter().map(|(k, v)| (k.clone(), self.clear(v.clone(), id))).collect()))), o => o }
    }
    fn pack(&self, n: u32) -> Option<Pack> {
        if let Some(p) = self.packs.borrow().get(&n) { return Some(p.clone()); } let Ob::Stream(s) = self.get(n) else { return None }; if !s.d.get("Type").is("ObjStm") { return None; } let b = self.plain(&s); let first = self.val(s.d.get("First")).int()?.max(0) as usize; let count = self.val(s.d.get("N")).int()?;
        let mut l = Lex::new(&b, 0, false); let mut v = vec![]; for _ in 0..count { let (Some(n), Some(o)) = (l.uint(), l.uint()) else { break }; v.push((n as u32, first.saturating_add(o))); } let mut m = self.packs.borrow_mut(); if m.len() > 40 { m.clear(); } let p = Rc::new((b, v)); m.insert(n, p.clone()); Some(p)
    }
    pub fn get(&self, n: u32) -> Ob {
        if let Some(o) = self.memo.borrow().get(&n) { return o.clone(); } if self.busy.borrow().contains(&n) || self.busy.borrow().len() > 50 { return Ob::Nil; } self.busy.borrow_mut().push(n);
        let spot = self.spots.borrow().get(&n).copied(); let mut o = match spot { None => Some(Ob::Nil), Some(Spot::At(at, _)) => self.body(at).filter(|x| x.0 == n).map(|x| x.2), Some(Spot::In(p, i)) => if p == n { None } else { self.pack(p).and_then(|p| { let x = p.1.get(i as usize).filter(|x| x.0 == n).or_else(|| p.1.iter().find(|x| x.0 == n))?; match Lex::new(&p.0, x.1, true).next(0) { Tok::Ob(o) => Some(o), _ => None } }) } };
        if o.is_none() && !self.mended.get() && !self.top.0.is_empty() { let was = std::mem::take(&mut *self.busy.borrow_mut()); let old = self.spots.borrow().clone(); self.sweep(); let mut m = self.spots.borrow_mut(); for (k, v) in old { m.entry(k).or_insert(v); } let spot = m.get(&n).copied(); drop(m); if let Some(Spot::At(at, _)) = spot { o = self.body(at).filter(|x| x.0 == n).map(|x| x.2); } *self.busy.borrow_mut() = was; }
        self.busy.borrow_mut().pop(); let o = o.unwrap_or_default(); let mut m = self.memo.borrow_mut(); if m.len() > 20_000 { m.clear(); } m.insert(n, o.clone()); o
    }
    /// Lo que hay de verdad detrás de una referencia.
    pub fn val(&self, o: &Ob) -> Ob { let mut o = o.clone(); for _ in 0..20 { let Ob::Ref(n, _) = o else { return o }; o = self.get(n); } Ob::Nil }
    pub fn at(&self, d: &Dict, k: &str) -> Ob { self.val(d.get(k)) }
    pub fn nums(&self, o: &Ob) -> Vec<f32> { self.val(o).list().iter().filter_map(|x| self.val(x).num()).collect() }

    // ---------- páginas ----------
    fn leaves(&self) -> Vec<Leaf> {
        let root = self.val(self.top.get("Root")); let mut out = vec![]; let mut seen = Map::default(); if let Some(r) = root.dict() { self.branch(r.get("Pages"), [&Ob::Nil; 4], 0, &mut seen, &mut out); }
        if out.is_empty() { let mut l: Vec<u32> = self.spots.borrow().keys().copied().collect(); l.sort_unstable(); for n in l { let o = self.get(n); if o.dict().is_some_and(|d| d.get("Type").is("Page")) { self.leaf(&o, n, [&Ob::Nil; 4], &mut out); } } } out
    }
    fn branch(&self, o: &Ob, up: [&Ob; 4], deep: u32, seen: &mut Map<u32, ()>, out: &mut Vec<Leaf>) {
        let id = if let Ob::Ref(n, _) = o { *n } else { 0 }; if deep > 50 || out.len() >= 20_000 || (id != 0 && seen.insert(id, ()).is_some()) { return; } let o = self.val(o); let Some(d) = o.dict() else { return };
        let kids = self.at(d, "Kids"); if kids.list().is_empty() || d.get("Type").is("Page") { if d.get("Kids").nil() || d.get("Type").is("Page") { self.leaf(&o, id, up, out); } return; }
        let own = ["Resources", "MediaBox", "CropBox", "Rotate"].map(|k| d.get(k)); let up: [&Ob; 4] = std::array::from_fn(|i| if own[i].nil() { up[i] } else { own[i] }); for k in kids.list() { self.branch(k, up, deep + 1, seen, out); }
    }
    fn leaf(&self, o: &Ob, id: u32, up: [&Ob; 4], out: &mut Vec<Leaf>) {
        let d = match o { Ob::Dict(d) => d.clone(), _ => return }; let g = |i: usize, k: &str| { let v = d.get(k); self.val(if v.nil() { up[i] } else { v }) }; let rect = |o: Ob| { let v = self.nums(&o); (v.len() == 4 && v.iter().all(|v| v.is_finite())).then(|| [v[0].min(v[2]), v[1].min(v[3]), v[0].max(v[2]), v[1].max(v[3])]).filter(|r| r[2] - r[0] > 1. && r[3] - r[1] > 1.) };
        let m = rect(g(1, "MediaBox")).unwrap_or([0., 0., 612., 792.]); let c = rect(g(2, "CropBox")).map(|c| [c[0].max(m[0]), c[1].max(m[1]), c[2].min(m[2]), c[3].min(m[3])]).filter(|r| r[2] - r[0] > 1. && r[3] - r[1] > 1.).unwrap_or(m); let u = self.at(&d, "UserUnit").num().filter(|u| *u > 0. && *u < 1000.).unwrap_or(1.); let _ = u;
        let turn = g(3, "Rotate").int().unwrap_or(0).div_euclid(90).rem_euclid(4) as i32; let res = g(0, "Resources"); out.push(Leaf { d, res, view: c, turn, id });
    }

    // ---------- flujos ----------
    /// Los bytes tal como están en el archivo, ya descifrados.
    fn raw(&self, s: &Stream) -> Vec<u8> { if let Some(o) = &s.own { return o.clone(); } let b = &self.b[s.at.min(self.b.len())..(s.at + s.len).min(self.b.len())]; match &self.lock { Some(k) if k.skip != s.id.0 && !s.d.get("Type").is("XRef") => k.data(b, s.id, &s.d), _ => b.to_vec() } }
    /// Descomprimido del todo.
    /// Los bytes del archivo, tal como llegaron.
    pub fn bytes(&self) -> &Vec<u8> { &self.b }
    /// Tras un fallo, para seguir con lo demás.
    pub fn calm(&self) { self.busy.borrow_mut().clear(); }
    pub fn plain(&self, s: &Stream) -> Vec<u8> { self.data(s).0 }
    /// Descomprimido hasta llegar a una foto: sus bytes, de qué clase es y sus ajustes.
    pub fn data(&self, s: &Stream) -> (Vec<u8>, Vec<u8>, Ob) {
        let d = &s.d; let pick = |a: &str, b: &str| { let v = self.at(d, a); if v.nil() { self.at(d, b) } else { v } }; let (f, p) = (pick("Filter", "F"), pick("DecodeParms", "DP")); let mut b = self.raw(s); let fs: Vec<Ob> = match &f { Ob::List(l) => l.iter().map(|x| self.val(x)).collect(), Ob::Name(_) => vec![f.clone()], _ => vec![] };
        for (i, f) in fs.iter().take(12).enumerate() {
            let p = match &p { Ob::List(l) => l.get(i).map_or(Ob::Nil, |x| self.val(x)), o => if i == 0 || fs.len() == 1 { o.clone() } else { Ob::Nil } };
            match f.name() {
                b"FlateDecode" | b"Fl" => b = self.predict(inflate(&b), &p), b"LZWDecode" | b"LZW" => { let early = p.dict().and_then(|d| self.at(d, "EarlyChange").int()).unwrap_or(1) != 0; b = self.predict(lzw(&b, early), &p); }
                b"ASCII85Decode" | b"A85" => b = a85(&b), b"ASCIIHexDecode" | b"AHx" => { let mut o = Vec::with_capacity(b.len() / 2); let mut h = None; for &c in &b { if c == b'>' { break; } if let Some(v) = (c as char).to_digit(16) { h = match h { None => Some(v), Some(a) => { o.push((a * 16 + v) as u8); None } }; } } if let Some(a) = h { o.push((a * 16) as u8); } b = o; }
                b"RunLengthDecode" | b"RL" => b = runs(&b), b"Crypt" => {} n => return (b, n.to_vec(), p)
            }
        } (b, vec![], Ob::Nil)
    }
    fn predict(&self, b: Vec<u8>, p: &Ob) -> Vec<u8> {
        let Some(d) = p.dict() else { return b }; let g = |k: &str, n: i64| self.at(d, k).int().unwrap_or(n); let kind = g("Predictor", 1); if kind < 2 { return b; } let (n, bits, cols) = (g("Colors", 1).clamp(1, 32) as usize, g("BitsPerComponent", 8).clamp(1, 16) as usize, g("Columns", 1).clamp(1, 1 << 24) as usize); let (step, w) = ((n * bits).div_ceil(8), (n * bits * cols).div_ceil(8));
        if kind == 2 {   // cada punto, lo que cambia respecto al de al lado
            let mut b = b; for r in b.chunks_mut(w) { match bits { 8 => for i in n..r.len() { r[i] = r[i].wrapping_add(r[i - n]); }, 16 => for i in (n * 2..r.len().saturating_sub(1)).step_by(2) { let v = u16::from_be_bytes([r[i], r[i + 1]]).wrapping_add(u16::from_be_bytes([r[i - n * 2], r[i - n * 2 + 1]])); r[i..i + 2].copy_from_slice(&v.to_be_bytes()); }, _ => { let mut last = vec![0u8; n]; let m = (1u16 << bits) as u8 - 1; for i in 0..cols * n { let (y, s) = (i * bits / 8, 8 - bits - i * bits % 8); if y >= r.len() { break; } let v = (r[y] >> s).wrapping_add(last[i % n]) & m; last[i % n] = v; r[y] = r[y] & !(m << s) | v << s; } } } } return b;
        }
        let mut o: Vec<u8> = Vec::with_capacity(b.len()); let mut up = vec![0u8; w];
        for r in b.chunks(w + 1) { let mut c = r[1..].to_vec(); c.resize(w, 0); match r[0] { 1 => for i in step..w { c[i] = c[i].wrapping_add(c[i - step]); }, 2 => for i in 0..w { c[i] = c[i].wrapping_add(up[i]); }, 3 => for i in 0..w { let a = if i < step { 0 } else { c[i - step] as u32 }; c[i] = c[i].wrapping_add(((a + up[i] as u32) / 2) as u8); }, 4 => for i in 0..w { let (a, q) = if i < step { (0, 0) } else { (c[i - step] as i32, up[i - step] as i32) }; let u = up[i] as i32; let e = a + u - q; let (pa, pb, pc) = ((e - a).abs(), (e - u).abs(), (e - q).abs()); c[i] = c[i].wrapping_add(if pa <= pb && pa <= pc { a } else if pb <= pc { u } else { q } as u8); }, _ => {} } if r.len() > 1 { o.extend_from_slice(&c); } up = c; } o
    }
    /// Un texto del documento (el título, por ejemplo): en UTF-16, en UTF-8 o en el alfabeto de los PDF.
    pub fn words(&self, o: &Ob) -> String { words(self.val(o).str()) }
}
pub fn words(s: &[u8]) -> String {
    let wide = |le: bool| String::from_utf16_lossy(&s[2..].chunks_exact(2).map(|c| if le { u16::from_le_bytes([c[0], c[1]]) } else { u16::from_be_bytes([c[0], c[1]]) }).collect::<Vec<_>>()); if s.starts_with(&[0xFE, 0xFF]) { return wide(false); } if s.starts_with(&[0xFF, 0xFE]) { return wide(true); } if let Some(u) = s.strip_prefix(b"\xEF\xBB\xBF") { return String::from_utf8_lossy(u).into(); }
    s.iter().map(|&c| match c { 0x80..=0x9F => ['•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚', '™', 'ﬁ', 'ﬂ', 'Ł', 'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž', ' '][c as usize - 0x80], 0xA0 => '€', c => c as char }).collect()
}

// ---------- compresiones ----------
/// Lo que se pueda sacar, aunque esté cortado o le falte la cabecera.
pub(crate) fn inflate(b: &[u8]) -> Vec<u8> {
    let run = |mut z: Inflate| { let mut o = vec![]; while o.len() < BIG && z.more(&mut o) {} o }; let b = &b[b.iter().take(4).take_while(|&&c| c == 10 || c == 13).count()..]; let o = Inflate::new(b).map_or(vec![], run); if o.is_empty() && b.len() > 2 { let o = run(Inflate::raw(b)); if !o.is_empty() { return o; } return run(Inflate::raw(&b[2..])); } o
}
fn lzw(b: &[u8], early: bool) -> Vec<u8> {
    let (mut t, mut o): (Vec<(usize, usize)>, Vec<u8>) = (vec![], vec![]); let (mut acc, mut n, mut w) = (0u32, 0, 9); let mut last: Option<(usize, usize)> = None;   // cada entrada, el trozo de lo que ya ha salido
    for &c in b {
        acc = acc << 8 | c as u32; n += 8; if n < w { continue; } n -= w; let k = (acc >> n) as usize & ((1 << w) - 1); if k == 257 || o.len() > BIG { break; } if k == 256 { t.clear(); w = 9; last = None; continue; }
        let s = o.len(); if k < 256 { o.push(k as u8); } else if let Some(&(a, l)) = t.get(k - 258) { for i in a..a + l { let v = o[i]; o.push(v); } } else if let (Some((a, l)), true) = (last, k - 258 == t.len()) { for i in a..a + l { let v = o[i]; o.push(v); } let v = o[a]; o.push(v); } else { break; }
        if let Some((a, l)) = last { if t.len() < 4096 - 258 { t.push((a, l + 1)); } } last = Some((s, o.len() - s)); let size = t.len() + 258 + early as usize; w = if size >= 2048 { 12 } else if size >= 1024 { 11 } else if size >= 512 { 10 } else { 9 };
    } o
}
fn a85(b: &[u8]) -> Vec<u8> {
    let (mut o, mut v, mut n) = (Vec::with_capacity(b.len()), 0u32, 0); let b = b.strip_prefix(b"<~").unwrap_or(b);
    for &c in b { match c { b'~' => break, b'z' if n == 0 => o.extend([0; 4]), b'!'..=b'u' => { v = v.wrapping_mul(85).wrapping_add((c - b'!') as u32); n += 1; if n == 5 { o.extend(v.to_be_bytes()); (v, n) = (0, 0); } } _ => {} } }
    if n > 1 { for _ in n..5 { v = v.wrapping_mul(85).wrapping_add(84); } o.extend(&v.to_be_bytes()[..n - 1]); } o
}
fn runs(b: &[u8]) -> Vec<u8> { let (mut o, mut i) = (vec![], 0); while let Some(&n) = b.get(i) { i += 1; match n { 128 => break, 0..=127 => { let e = (i + n as usize + 1).min(b.len()); o.extend_from_slice(&b[i..e]); i = e; } _ => { let Some(&c) = b.get(i) else { break }; i += 1; o.resize(o.len() + 257 - n as usize, c); } } if o.len() > BIG { break; } } o }
