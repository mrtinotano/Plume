//! Dibuja las páginas de un PDF en un lienzo, y de paso apunta qué pone y dónde, y a dónde llevan los enlaces.
use super::face::{Font, matrix};
use super::ink::{Func, Paint, Reader, Space};
use super::mesh::{Shade, fade};
use super::{Dict, Doc, Leaf, Lex, Ob, Stream, Tok, blank, fax, jbig, jpx};
use crate::board::{Board, Clip, Fill, Pic, Tile, View, hop, line, rect, road};
use crate::paint::Rect;
use crate::pics::{self, Scale};
use crate::svg::{M, P, Path, UNIT, det, mul, times, to, undo};
use crate::util::Map;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const TOL: f32 = 0.08;
/// Lo que se tarda como mucho con una página: de una hecha para no acabar nunca se enseña lo que dé tiempo.
const MOST: Duration = Duration::from_secs(20);
/// Unas letras: qué dicen, de dónde a dónde van por la línea en que se apoyan, y su tamaño.
#[derive(Clone, Debug, PartialEq)] pub struct Mark { pub text: String, pub a: P, pub z: P, pub size: f32 }
#[derive(Clone, Debug, PartialEq)] pub enum Go { Web(String), /** página, y a qué altura */ Page(usize, Option<f32>) }
#[derive(Clone, Debug)] pub struct Link { pub r: [f32; 4], pub to: Go }
pub struct Out { pub pic: Option<Pic>, pub marks: Vec<Mark>, pub links: Vec<Link> }
/// Las letras ya abiertas y las capas apagadas, que valen para todas las páginas.
#[derive(Default)] pub struct Shelf { fonts: RefCell<Map<u32, Rc<Font>>>, off: RefCell<Option<Vec<u32>>> }

#[derive(Clone)] struct Dye { sp: Space, c: Vec<f32>, pat: Option<Ob> }
#[derive(Clone)] struct Look { m: M, fill: Dye, line: Dye, font: Option<Rc<Font>>, size: f32, tc: f32, tw: f32, tz: f32, tl: f32, rise: f32, mode: i64, ca: [f32; 2], op: u8, /** lo que deja ver la máscara, y el recorte sin ella */ soft: Option<(Rc<Vec<u8>>, Clip)> }
struct Draw<'a> { doc: &'a Doc, shelf: &'a Shelf, b: Board, s: Look, stack: Vec<Look>, /** pinta, o solo lee */ ink: bool, marks: Vec<Mark>, tm: M, tl: M, /** a qué se refieren los dibujos que se repiten */ base: M, stop: &'a AtomicBool, end: Instant, ops: u32, /** dentro de cuántas capas apagadas */ dark: u32, /** la letra que se dibuja no elige el color */ mute: bool, deep: u32, photos: Vec<((u32, usize, usize, u32), Rc<Pic>)>, text: Path }

fn blend(o: &Ob) -> Option<u8> { Some(match o.name() { b"Normal" | b"Compatible" => 0, b"Multiply" => 11, b"Screen" => 12, b"Overlay" => 13, b"Darken" => 14, b"Lighten" => 15, b"ColorDodge" => 16, b"ColorBurn" => 17, b"HardLight" => 18, b"SoftLight" => 19, b"Difference" => 20, b"Exclusion" => 21, b"Hue" => 22, b"Saturation" => 23, b"Color" => 24, b"Luminosity" => 25, _ => return None }) }
fn meet(a: Rect, b: Rect) -> Rect { [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])] }
fn hull(b: [f32; 4], more: f32) -> Rect { let q = |v: f32| v.clamp(-1e6, 1e6); [q(b[0] - more).floor() as i32, q(b[1] - more).floor() as i32, q(b[0] + b[2] + more).ceil() as i32, q(b[1] + b[3] + more).ceil() as i32] }
/// El recuadro de otro, transformado.
fn swept(m: &M, r: &[f32]) -> [f32; 4] { let c = [(r[0], r[1]), (r[2], r[1]), (r[2], r[3]), (r[0], r[3])].map(|p| to(m, p)); let f = |g: fn(f32, f32) -> f32, k: usize| c.iter().map(|p| if k == 0 { p.0 } else { p.1 }).reduce(g).unwrap(); [f(f32::min, 0), f(f32::min, 1), f(f32::max, 0), f(f32::max, 1)] }
/// Las rayas finas y derechas caen en puntos enteros: nítidas, y todas igual de gruesas.
fn firm(p: &mut Path, wide: Option<f32>) {
    let flat = |a: P, b: P| (a.0 - b.0).abs() < 1e-2 || (a.1 - b.1).abs() < 1e-2; if p.n > 2000 { return; }
    if let Some(w) = wide { if w > 1.5 || p.v.iter().any(|(v, c)| v.len() < 2 || v.windows(2).any(|s| !flat(s[0], s[1])) || (*c && !flat(v[0], v[v.len() - 1]))) { return; } for q in p.v.iter_mut().flat_map(|v| &mut v.0) { *q = (q.0.floor() + 0.5, q.1.floor() + 0.5); } return; }
    for (v, _) in &mut p.v {
        if !(4..=5).contains(&v.len()) || v.windows(2).any(|s| !flat(s[0], s[1])) || (v.len() == 5 && v[0] != v[4]) { continue; } let f = |g: fn(f32, f32) -> f32, k: usize| v.iter().map(|p| if k == 0 { p.0 } else { p.1 }).reduce(g).unwrap(); let (x0, x1, y0, y1) = (f(f32::min, 0), f(f32::max, 0), f(f32::min, 1), f(f32::max, 1));
        let thin = |a: f32, b: f32| if b - a < 1. { let c = ((a + b) / 2.).floor(); (c, c + 1.) } else { (a, b) }; let ((l, r), (t, b)) = (thin(x0, x1), thin(y0, y1)); if (l, r, t, b) != (x0, x1, y0, y1) { *v = vec![(l, t), (r, t), (r, b), (l, b)]; }
    }
}

/// De los puntos del PDF a los de la pantalla.
pub fn place(l: &Leaf, w: usize, h: usize) -> M {
    let [x0, y0, x1, y1] = l.view; let (pw, ph) = (x1 - x0, y1 - y0); let (w, h) = (w as f32, h as f32);
    match l.turn { 0 => [w / pw, 0., 0., -h / ph, -x0 * w / pw, y1 * h / ph], 1 => [0., h / pw, w / ph, 0., -y0 * w / ph, -x0 * h / pw], 2 => [-w / pw, 0., 0., h / ph, x1 * w / pw, -y0 * h / ph], _ => [0., -h / pw, -w / ph, 0., y1 * w / ph, x1 * h / pw] }
}
/// Una página, a ese tamaño. Sin `ink`, solo lo que pone.
pub fn page(doc: &Doc, shelf: &Shelf, n: usize, w: usize, h: usize, ink: bool, stop: &AtomicBool) -> Out {
    let Some(l) = doc.pages.get(n) else { return Out { pic: None, marks: vec![], links: vec![] } }; let m = place(l, w, h); let mut b = Board::new(w, h); b.solid = true; b.s.fill = Fill::Flat(0xFFFF_FFFF); if ink { b.fill_rect([0., 0., w as f32, h as f32]); }
    let mut d = Draw { doc, shelf, b, s: Look::new(m), stack: vec![], ink, marks: vec![], tm: UNIT, tl: UNIT, base: m, stop, end: Instant::now() + MOST, ops: 0, dark: 0, mute: false, deep: 0, photos: vec![], text: road(TOL) };
    let c = doc.at(&l.d, "Contents"); let mut src = vec![]; for x in if let Ob::List(l) = &c { l.iter().map(|x| doc.val(x)).collect() } else { vec![c] } { if let Ob::Stream(s) = x { src.extend(doc.plain(&s)); src.push(b'\n'); } } d.run(&src, &l.res); drop(src);
    let mut links = vec![]; for a in doc.at(&l.d, "Annots").list().iter().take(5000) { let a = doc.val(a); let Some(a) = a.dict() else { continue }; d.note(a, m); if let Some(l) = link(doc, a, &m) { links.push(l); } } Out { pic: if ink { d.b.take() } else { None }, marks: d.marks, links }
}
fn link(doc: &Doc, a: &Dict, m: &M) -> Option<Link> {
    if !doc.at(a, "Subtype").is("Link") { return None; } let r = doc.nums(a.get("Rect")); if r.len() < 4 { return None; } let act = doc.at(a, "A"); let act = act.dict();
    let to = match act.map(|x| doc.at(x, "S")) { Some(k) if k.is("URI") => Go::Web(String::from_utf8_lossy(doc.at(act?, "URI").str()).trim().to_string()), Some(k) if !k.is("GoTo") => return None, _ => { let d = a.get("Dest"); doc.dest(if d.nil() { act?.get("D") } else { d }, 0)? } }; Some(Link { r: swept(m, &r), to })
}
impl Doc {
    /// Una altura de una página, contada desde arriba, de 0 a 1, tal como se ve.
    pub fn height(&self, n: usize, y: f32) -> f32 { self.pages.get(n).filter(|l| l.turn % 2 == 0).map_or(0., |l| to(&place(l, 1000, 1000), (l.view[0], y)).1 / 1000.) }
    /// A qué página lleva un destino, y a qué altura de ella.
    pub fn dest(&self, o: &Ob, deep: u32) -> Option<Go> {
        let o = self.val(o); if deep > 5 { return None; }
        match &o {
            Ob::List(l) => { let n = match l.first()? { Ob::Ref(n, _) => self.pages.iter().position(|p| p.id == *n)?, o => o.int().and_then(|n| usize::try_from(n).ok()).filter(|n| *n < self.pages.len())? }; let y = match l.get(1).map(|k| self.val(k)) { Some(k) if k.is("XYZ") => l.get(3), Some(k) if k.is("FitH") || k.is("FitBH") => l.get(2), Some(k) if k.is("FitR") => l.get(5), _ => None }.and_then(|y| self.val(y).num()); Some(Go::Page(n, y)) }
            Ob::Dict(d) => self.dest(d.get("D"), deep + 1),
            Ob::Name(k) | Ob::Str(k) => { let root = self.val(self.top.get("Root")); let root = root.dict()?; let old = self.at(root, "Dests"); if let Some(v) = old.dict().and_then(|d| d.0.iter().find(|x| x.0 == *k)) { return self.dest(&v.1, deep + 1); } let n = self.at(root, "Names"); let v = self.named(n.dict()?.get("Dests"), k, 0, &mut 0)?; self.dest(&v, deep + 1) } _ => None
        }
    }
    fn named(&self, o: &Ob, k: &[u8], deep: u32, n: &mut u32) -> Option<Ob> {
        *n += 1; if deep > 20 || *n > 5000 { return None; } let o = self.val(o); let d = o.dict()?; let lim = self.at(d, "Limits"); if let [a, z] = lim.list() { if k < self.val(a).str() || k > self.val(z).str() { return None; } }
        for p in self.at(d, "Names").list().chunks_exact(2) { if self.val(&p[0]).str() == k { return Some(p[1].clone()); } } self.at(d, "Kids").list().iter().find_map(|x| self.named(x, k, deep + 1, n))
    }
}
impl Look { fn new(m: M) -> Look { let black = Dye { sp: Space::Gray, c: vec![0.], pat: None }; Look { m, fill: black.clone(), line: black, font: None, size: 0., tc: 0., tw: 0., tz: 1., tl: 0., rise: 0., mode: 0, ca: [1.; 2], op: 0, soft: None } } }

impl Draw<'_> {
    fn dead(&self) -> bool { self.stop.load(Ordering::Relaxed) || Instant::now() > self.end }
    fn push(&mut self) { if self.stack.len() < 1000 { self.stack.push(self.s.clone()); self.b.save(); } }
    fn pop(&mut self) { if let Some(s) = self.stack.pop() { self.s = s; self.b.restore(); } }
    /// Ejecuta las órdenes de una página o de un dibujo suelto.
    fn run(&mut self, b: &[u8], res: &Ob) {
        if self.deep > 24 { return; } self.deep += 1; let bottom = self.stack.len(); let mut l = Lex::new(b, 0, false); let mut a: Vec<Ob> = vec![]; let mut p = road(TOL); let mut at = (0f32, 0f32); let mut start = at; let mut cut: Option<bool> = None; let mut layers: Vec<bool> = vec![]; let dark = self.dark;
        loop {
            let (x, z) = match l.next(0) { Tok::Ob(o) => { if a.len() < 600 { a.push(o); } continue; } Tok::End => break, Tok::Shut(_) => continue, Tok::Word(x, z) => (x, z) }; self.ops += 1; if self.ops & 63 == 0 && self.dead() { break; }
            let n = |i: usize| a.get(i).and_then(|o| o.num()).unwrap_or(0.); let q = |i: usize| (n(i), n(i + 1)); let six = || [n(0), n(1), n(2), n(3), n(4), n(5)]; let m = self.s.m;
            match &b[x..z] {
                b"q" => self.push(), b"Q" => if self.stack.len() > bottom { self.pop(); }, b"cm" => self.s.m = mul(&m, &six()),
                b"w" => self.b.s.wide = n(0).abs(), b"J" => self.b.s.cap = [0, 1, 2][(n(0) as usize).min(2)], b"j" => self.b.s.join = (n(0) as u8).min(2), b"M" => self.b.s.limit = n(0).max(1.), b"d" => { let v: Vec<f32> = a.first().map_or(vec![], |o| o.list().iter().filter_map(|x| x.num()).collect()); self.dash(&v, n(1)); }
                b"gs" => if let Some(d) = self.find(res, "ExtGState", a.first()) { self.state(&d); }, b"ri" | b"i" | b"BX" | b"EX" | b"MP" | b"DP" => {}
                b"m" => { at = q(0); start = at; hop(&mut p, &m, at); } b"l" => { at = q(0); line(&mut p, &m, at); } b"h" => { p.close(); at = start; } b"re" => { rect(&mut p, &m, n(0), n(1), n(2), n(3)); at = q(0); start = at; }
                b"c" | b"v" | b"y" => { let (u, v, z) = match b[x] { b'c' => (q(0), q(2), q(4)), b'v' => (at, q(0), q(2)), _ => (q(0), q(2), q(2)) }; if p.v.is_empty() { p.start(to(&m, u)); } p.curve(to(&m, u), to(&m, v), to(&m, z)); at = z; }
                b"n" | b"S" | b"s" | b"f" | b"F" | b"f*" | b"B" | b"B*" | b"b" | b"b*" => {
                    let w = &b[x..z]; if matches!(w[0], b's' | b'b') { p.close(); } if matches!(w[0], b'f' | b'F' | b'B' | b'b') { self.fill(&mut p, w.ends_with(b"*")); } if matches!(w[0], b'S' | b's' | b'B' | b'b') { self.stroke(&mut p); } if let Some(e) = cut.take() { self.clip(&p, e); } p = road(TOL);
                }
                b"W" => cut = Some(false), b"W*" => cut = Some(true),
                b"g" | b"G" | b"rg" | b"RG" | b"k" | b"K" => { let sp = match b[x] | 32 { b'g' => Space::Gray, b'r' => Space::Rgb, _ => Space::Cmyk }; let c = (0..sp.n()).map(n).collect(); self.color(b[x].is_ascii_uppercase(), Dye { sp, c, pat: None }); }
                b"cs" | b"CS" => if let Some(sp) = a.first().and_then(|o| Space::read(self.doc, o, res.dict(), 0)) { let c = sp.first(); self.color(b[x] == b'C', Dye { sp, c, pat: None }); },
                b"sc" | b"scn" | b"SC" | b"SCN" => { let up = b[x] == b'S'; let sp = if up { &self.s.line } else { &self.s.fill }.sp.clone(); let pat = match a.last() { Some(o @ Ob::Name(_)) => self.find(res, "Pattern", Some(o)), _ => None }; let c = a.iter().filter_map(|o| o.num()).collect(); self.color(up, Dye { sp, c, pat }); }
                b"sh" => if let (true, 0, Some(s)) = (self.ink, self.dark, self.find(res, "Shading", a.first()).and_then(|o| Shade::read(self.doc, &o, res.dict()))) { let r = self.b.frame(); if let Some(p) = s.pic(&m, r, false) { self.lay(&p, r, self.s.ca[0]); } },
                b"Do" => if let Some(Ob::Stream(s)) = self.find(res, "XObject", a.first()) { self.object(&s, res); },
                b"BI" => { let s = inline(self.doc, &mut l, res); if let Some(s) = s { self.photo(&s, res); } }
                b"BT" => { self.tm = UNIT; self.tl = UNIT; } b"ET" => { let t = std::mem::replace(&mut self.text, road(TOL)); if !t.v.is_empty() { self.clip(&t, false); } }
                b"Tc" => self.s.tc = n(0), b"Tw" => self.s.tw = n(0), b"Tz" => self.s.tz = n(0) / 100., b"TL" => self.s.tl = n(0), b"Ts" => self.s.rise = n(0), b"Tr" => self.s.mode = n(0) as i64,
                b"Tf" => { self.s.size = n(1); self.s.font = self.font(res, a.first()); } b"Td" => self.next(n(0), n(1)), b"TD" => { self.s.tl = -n(1); self.next(n(0), n(1)); } b"T*" => self.next(0., -self.s.tl), b"Tm" => { self.tm = six(); self.tl = self.tm; }
                b"Tj" => if let Some(o) = a.first() { self.show(std::slice::from_ref(o), res); }, b"TJ" => if let Some(o) = a.first() { self.show(o.list(), res); }, b"'" => { self.next(0., -self.s.tl); if let Some(o) = a.first() { self.show(std::slice::from_ref(o), res); } }
                b"\"" => { self.s.tw = n(0); self.s.tc = n(1); self.next(0., -self.s.tl); if let Some(o) = a.get(2) { self.show(std::slice::from_ref(o), res); } }
                b"BMC" | b"BDC" => { let off = a.first().is_some_and(|o| o.is("OC")) && !match a.get(1) { Some(k @ Ob::Name(_)) => { let l = res.dict().map_or(Ob::Nil, |r| self.doc.at(r, "Properties")); self.shown(l.dict().map_or(&Ob::Nil, |d| d.get(std::str::from_utf8(k.name()).unwrap_or("")))) } _ => true }; layers.push(off); self.dark += off as u32; }
                b"EMC" => if let Some(o) = layers.pop() { self.dark -= o as u32; }, b"d1" => self.mute = true, _ => {}
            } a.clear();
        }
        while self.stack.len() > bottom { self.pop(); } self.dark = dark; self.deep -= 1;
    }
    /// Algo con nombre de los recursos.
    fn find(&self, res: &Ob, kind: &str, name: Option<&Ob>) -> Option<Ob> { let l = self.doc.at(res.dict()?, kind); let o = self.doc.at(l.dict()?, std::str::from_utf8(name?.name()).ok()?); (!o.nil()).then_some(o) }
    fn color(&mut self, line: bool, d: Dye) { if !self.mute { if line { self.s.line = d } else { self.s.fill = d } } }
    fn dash(&mut self, v: &[f32], off: f32) { let ok = v.iter().all(|v| *v >= 0.) && v.iter().sum::<f32>() > 0.; self.b.s.dash = if ok { v.into() } else { [].into() }; self.b.s.off = off; }
    /// Se ve, salvo que sea de una capa apagada.
    fn shown(&self, oc: &Ob) -> bool {
        let doc = self.doc; let off = self.shelf.off.borrow_mut().get_or_insert_with(|| { let root = doc.val(doc.top.get("Root")); let p = root.dict().map_or(Ob::Nil, |r| doc.at(r, "OCProperties")); let Some(p) = p.dict() else { return vec![] }; let d = doc.at(p, "D"); let Some(d) = d.dict() else { return vec![] }; let nums = |o: Ob| -> Vec<u32> { o.list().iter().filter_map(|x| if let Ob::Ref(n, _) = x { Some(*n) } else { None }).collect() }; let mut l = nums(doc.at(d, "OFF")); if doc.at(d, "BaseState").is("OFF") { let on = nums(doc.at(d, "ON")); l.extend(nums(doc.at(p, "OCGs")).into_iter().filter(|n| !on.contains(n))); } l }).clone();
        if off.is_empty() || oc.nil() { return true; } if let Ob::Ref(n, _) = oc { if off.contains(n) { return false; } } let o = doc.val(oc); let Some(d) = o.dict().filter(|d| d.get("Type").is("OCMD")) else { return true }; let g = d.get("OCGs"); let l = match doc.val(g) { Ob::List(l) => l.to_vec(), _ => vec![g.clone()] }; let on: Vec<bool> = l.iter().filter_map(|x| if let Ob::Ref(n, _) = x { Some(!off.contains(n)) } else { None }).collect(); if on.is_empty() { return true; }
        match doc.at(d, "P").name() { b"AllOn" => on.iter().all(|v| *v), b"AnyOff" => on.iter().any(|v| !v), b"AllOff" => on.iter().all(|v| !v), _ => on.iter().any(|v| *v) }
    }
    fn state(&mut self, o: &Ob) {
        let Some(d) = o.dict() else { return }; let doc = self.doc;
        for (k, v) in &d.0 {
            let v = doc.val(v); let n = v.num(); match (&k[..], n) {
                (b"LW", Some(n)) => self.b.s.wide = n.abs(), (b"LC", Some(n)) => self.b.s.cap = (n as u8).min(2), (b"LJ", Some(n)) => self.b.s.join = (n as u8).min(2), (b"ML", Some(n)) => self.b.s.limit = n.max(1.), (b"ca", Some(n)) => self.s.ca[0] = n.clamp(0., 1.), (b"CA", Some(n)) => self.s.ca[1] = n.clamp(0., 1.),
                (b"D", _) => if let [p, o] = v.list() { let l = doc.nums(p); let o = doc.val(o).num().unwrap_or(0.); self.dash(&l, o); }, (b"Font", _) => if let [f, s] = v.list() { self.s.font = self.face(f); self.s.size = doc.val(s).num().unwrap_or(0.); },
                (b"BM", _) => self.s.op = blend(&v).or_else(|| v.list().iter().find_map(|x| blend(&doc.val(x)))).unwrap_or(0), (b"SMask", _) => self.soft(&v), _ => {}
            }
        }
    }
    /// Una máscara: un dibujo aparte cuya luz, o cuya forma, dice cuánto se ve de lo que se pinte después.
    fn soft(&mut self, o: &Ob) {
        if let Some((_, c)) = self.s.soft.take() { self.b.trim(c); } if !self.ink { return; } let Some(d) = o.dict() else { return }; let doc = self.doc; let Ob::Stream(g) = doc.at(d, "G") else { return }; let light = doc.at(d, "S").is("Luminosity"); let (w, h) = (self.b.w, self.b.h);
        let back = if light { let sp = doc.at(&g.d, "Group").dict().and_then(|x| Space::read(doc, x.get("CS"), None, 0)).unwrap_or(Space::Gray); let c = doc.nums(d.get("BC")); Some(if c.is_empty() { sp.rgb(&sp.first()) } else { sp.rgb(&c) }) } else { None };
        let m = self.s.m; let Some(p) = self.aside(w, h, back, |d| { d.s = Look::new(m); d.form(&g, &Ob::Nil); }) else { return }; let tr = Func::read(doc, d.get("TR"), 0).map(|f| -> Vec<u8> { (0..256).map(|i| (f.run(&[i as f32 / 255.]).first().copied().unwrap_or(0.).clamp(0., 1.) * 255. + 0.5) as u8).collect() });
        let a: Vec<u8> = p.px.iter().map(|&c| { let v = if light { ((c >> 16 & 255) * 77 + (c >> 8 & 255) * 151 + (c & 255) * 28 + 128 >> 8) as u8 } else { (c >> 24) as u8 }; tr.as_ref().map_or(v, |t| t[v as usize]) }).collect(); let hard = self.b.hold(); let a = Rc::new(a); self.b.soften(&a); self.s.soft = Some((a, hard));
    }
    fn clip(&mut self, p: &Path, even: bool) { if !self.ink { return; } if let Some((a, c)) = &self.s.soft { let a = a.clone(); self.b.trim(c.clone()); self.b.clip(p, even); let c = self.b.hold(); self.b.soften(&a); self.s.soft = Some((a, c)); } else { self.b.clip(p, even); } }
    /// Dibuja en un lienzo aparte, en blanco o con un fondo, y se lo lleva.
    fn aside(&mut self, w: usize, h: usize, back: Option<u32>, f: impl FnOnce(&mut Self)) -> Option<Pic> {
        if self.deep > 20 { return None; } let mut b = Board::new(w, h); if let Some(c) = back { b.solid = true; b.s.fill = Fill::Flat(c); b.fill_rect([0., 0., w as f32, h as f32]); } let was = (std::mem::replace(&mut self.b, b), self.s.clone(), std::mem::take(&mut self.stack), self.base, self.tm, self.tl, std::mem::replace(&mut self.text, road(TOL)), self.marks.len()); self.deep += 1; f(self); self.deep -= 1;
        let p = self.b.take(); (self.b, self.s, self.stack, self.base, self.tm, self.tl, self.text) = (was.0, was.1, was.2, was.3, was.4, was.5, was.6); self.marks.truncate(was.7); p
    }
    /// Pone una imagen ya hecha en su sitio de la pantalla.
    fn lay(&mut self, p: &Pic, r: Rect, alpha: f32) { let m = self.b.s.m; self.b.s.m = UNIT; self.b.s.alpha = alpha; self.b.s.op = self.s.op; let (w, h) = (p.w as f32, p.h as f32); self.b.picture(p.view(), [0., 0., w, h], [r[0] as f32, r[1] as f32, w, h]); self.b.s.m = m; }

    // ---------- pintar ----------
    /// Prepara el color, el degradado o el dibujo con el que se pinta. `area`: hasta dónde hará falta.
    fn dye(&mut self, line: bool, area: Rect) -> bool {
        let d = if line { self.s.line.clone() } else { self.s.fill.clone() }; let r = meet(area, self.b.frame()); if r[2] <= r[0] || r[3] <= r[1] { return false; } self.b.s.m = self.s.m; self.b.s.alpha = self.s.ca[line as usize]; self.b.s.op = self.s.op;
        let f = match &d.pat { None => { let c = d.sp.rgb(&d.c); if c >> 24 == 0 { return false; } Fill::Flat(c) } Some(p) => { let Some((pic, rep, m)) = self.pattern(p, &d, r) else { return false }; let Some(u) = undo(&self.s.m) else { return false }; Fill::Tile(Rc::new(Tile { pic, rep, m: Cell::new(mul(&u, &m)), dirty: false })) } }; if line { self.b.s.line = f } else { self.b.s.fill = f } true
    }
    /// Un dibujo que se repite o un degradado, ya en puntos: si se repite, y dónde va.
    fn pattern(&mut self, o: &Ob, dye: &Dye, r: Rect) -> Option<(Pic, u8, M)> {
        let doc = self.doc; let d = o.dict()?; let m = mul(&self.base, &matrix(&doc.nums(d.get("Matrix"))).unwrap_or(UNIT)); let here = [1., 0., 0., 1., r[0] as f32, r[1] as f32]; if doc.at(d, "PatternType").int() == Some(2) { return Some((Shade::read(doc, d.get("Shading"), None)?.pic(&m, r, true)?, 0, here)); }
        let Ob::Stream(s) = o else { return None }; let b = doc.nums(d.get("BBox")); if b.len() < 4 { return None; } let b = [b[0].min(b[2]), b[1].min(b[3]), b[0].max(b[2]), b[1].max(b[3])]; let step = |k: &str, w: f32| doc.at(d, k).num().map(|v| v.abs()).filter(|v| *v > 1e-3).unwrap_or(w.max(1e-3)); let (sx, sy) = (step("XStep", b[2] - b[0]), step("YStep", b[3] - b[1]));
        let v = swept(&undo(&m)?, &[r[0] as f32, r[1] as f32, r[2] as f32, r[3] as f32]); let span = |a: f32, z: f32, lo: f32, hi: f32, s: f32| (((a - hi) / s).ceil().clamp(-1e6, 1e6) as i32, ((z - lo) / s).floor().clamp(-1e6, 1e6) as i32); let ((i0, i1), (j0, j1)) = (span(v[0], v[2], b[0], b[2], sx), span(v[1], v[3], b[1], b[3], sy)); if i1 < i0 || j1 < j0 { return None; }
        let src = doc.plain(s); let res = doc.at(d, "Resources"); let plain = doc.at(d, "PaintType").int() == Some(2); let mut ink = Look::new(UNIT); if plain { if let Space::Pattern(Some(sp)) = &dye.sp { let k = Dye { sp: (**sp).clone(), c: dye.c.clone(), pat: None }; ink.fill = k.clone(); ink.line = k; } }
        let one = |d: &mut Self, m: M| { if d.dead() { return; } let (was, base) = (d.mute, d.base); d.s = ink.clone(); d.s.m = m; d.base = m; d.push(); let mut p = road(TOL); rect(&mut p, &m, b[0], b[1], b[2] - b[0], b[3] - b[1]); d.b.clip(&p, false); d.mute |= plain; d.run(&src, &res); d.pop(); d.mute = was; d.base = base; };
        if (i1 - i0 + 1) as i64 * (j1 - j0 + 1) as i64 <= 16 { let at = mul(&[1., 0., 0., 1., -r[0] as f32, -r[1] as f32], &m); let p = self.aside((r[2] - r[0]) as usize, (r[3] - r[1]) as usize, None, |d| for j in j0..=j1 { for i in i0..=i1 { one(d, mul(&at, &[1., 0., 0., 1., i as f32 * sx, j as f32 * sy])); } })?; return Some((p, 0, here)); }
        // muchos: se dibuja uno y se repite
        let (tw, th) = ((sx * m[0].hypot(m[1])).round().clamp(1., 2000.), (sy * m[2].hypot(m[3])).round().clamp(1., 2000.)); let k = [tw / sx, 0., 0., th / sy, -b[0] * tw / sx, -b[1] * th / sy]; let (ox, oy) = (((b[2] - b[0]) / sx - 0.01).floor().clamp(0., 3.) as i32, ((b[3] - b[1]) / sy - 0.01).floor().clamp(0., 3.) as i32);
        let p = self.aside(tw as usize, th as usize, None, |d| for j in -oy..=0 { for i in -ox..=0 { one(d, mul(&k, &[1., 0., 0., 1., i as f32 * sx, j as f32 * sy])); } })?; Some((p, 3, mul(&m, &undo(&k)?)))
    }
    fn fill(&mut self, p: &mut Path, even: bool) { if !self.ink || self.dark > 0 || p.v.is_empty() { return; } firm(p, None); if self.dye(false, hull(p.bounds(), 1.)) { self.b.fill(p, even); } }
    fn stroke(&mut self, p: &mut Path) {
        if !self.ink || self.dark > 0 || p.v.is_empty() { return; } let k = det(&self.s.m).abs().sqrt(); if !(k > 1e-9) { return; } let was = self.b.s.wide; let w = (was * k).max(1.); firm(p, Some(w));
        self.b.s.wide = w / k; if self.dye(true, hull(p.bounds(), w * self.b.s.limit.min(12.) + 2.)) { self.b.stroke(p); } self.b.s.wide = was;
    }

    // ---------- letras ----------
    fn next(&mut self, x: f32, y: f32) { self.tl = mul(&self.tl, &[1., 0., 0., 1., x, y]); self.tm = self.tl; }
    fn font(&self, res: &Ob, name: Option<&Ob>) -> Option<Rc<Font>> { let l = self.doc.at(res.dict()?, "Font"); self.face(l.dict()?.get(std::str::from_utf8(name?.name()).ok()?)) }
    fn face(&self, o: &Ob) -> Option<Rc<Font>> {
        let id = if let Ob::Ref(n, _) = o { *n } else { 0 }; if let Some(f) = self.shelf.fonts.borrow().get(&id).filter(|_| id != 0) { return Some(f.clone()); } let v = self.doc.val(o); let f = Rc::new(Font::read(self.doc, v.dict()?)); if id != 0 { let mut m = self.shelf.fonts.borrow_mut(); if m.len() > 60 { m.clear(); } m.insert(id, f.clone()); } Some(f)
    }
    fn show(&mut self, l: &[Ob], res: &Ob) {
        let Some(f) = self.s.font.clone() else { return }; let s = &self.s; let (size, tz, tc, tw, mode, rise) = (s.size, s.tz, s.tc, s.tw, s.mode, s.rise); let tall = f.tall(); let mut p = road(TOL); let see = self.ink && self.dark == 0;
        for o in l {
            if let Some(n) = o.num() { let d = -n / 1000. * size; self.tm = mul(&self.tm, &if tall { [1., 0., 0., 1., 0., d] } else { [1., 0., 0., 1., d * tz, 0.] }); continue; }
            for g in f.split(o.str()) {
                let m = mul(&self.s.m, &mul(&self.tm, &[size * tz, 0., 0., size, 0., rise])); let extra = tc + if g.gap { tw } else { 0. }; let (dx, dy) = if let Some(v) = g.v { (0., v[2] * size + extra) } else { ((g.w * size + extra) * tz, 0.) };
                if let Some(h) = &f.hand { if let (true, Some(Some(s))) = (see && mode != 3 && self.deep < 12, h.procs.get(g.code as usize)) { let (s, m) = (s.clone(), mul(&m, &h.m)); let (was, tm, tl) = (self.mute, self.tm, self.tl); self.push(); self.s.m = m; let src = self.doc.plain(&s); self.run(&src, if h.res.nil() { res } else { &h.res }); self.pop(); (self.mute, self.tm, self.tl) = (was, tm, tl); } }
                else if see && mode != 3 { let big = size.abs() * det(&mul(&self.s.m, &self.tm)).abs().sqrt() > 120.; let m = if let Some(v) = g.v { mul(&m, &[1., 0., 0., 1., -v[0], -v[1]]) } else { m }; for q in f.shape(&g, big).iter() { p.n += q.len(); p.v.push((q.iter().map(|&q| to(&m, q)).collect(), true)); } }
                if self.dark == 0 && self.marks.len() < 200_000 { let t = f.text(g.code); let (a, z) = (to(&m, (0., 0.)), to(&mul(&self.s.m, &self.tm), (dx, dy + rise))); let k = m[2].hypot(m[3]); if !t.is_empty() && k > 0.5 && a.0 > -k && a.1 > -k && a.0 < self.b.w as f32 + k && a.1 < self.b.h as f32 + k { self.marks.push(Mark { text: t, a, z, size: k }); } }
                self.tm = mul(&self.tm, &[1., 0., 0., 1., dx, dy]);
            } if self.dead() { return; }
        }
        if p.v.is_empty() { return; } if matches!(mode, 0 | 2 | 4 | 6) && self.dye(false, hull(p.bounds(), 1.)) { self.b.fill(&p, false); } if mode >= 4 { self.text.n += p.n; self.text.v.extend(p.v.iter().cloned()); } if matches!(mode, 1 | 2 | 5 | 6) { self.stroke(&mut p); }
    }

    // ---------- dibujos sueltos ----------
    fn object(&mut self, s: &Rc<Stream>, res: &Ob) {
        let d = &s.d; if self.dark > 0 || !self.shown(d.get("OC")) { return; } match self.doc.at(d, "Subtype").name() { b"Image" => self.photo(s, res), b"Form" => {
            // un grupo se dibuja aparte solo si luego hay que aclararlo o mezclarlo entero
            let whole = self.ink && !self.doc.at(d, "Group").nil() && (self.s.ca[0] < 1. || self.s.op != 0 || self.s.soft.is_some()); if !whole { self.form(s, res); return; } let marks = self.marks.len(); let r = self.b.frame(); if r[2] <= r[0] || r[3] <= r[1] { return; } let mut kept = vec![];
            let p = self.aside((r[2] - r[0]) as usize, (r[3] - r[1]) as usize, None, |d| { let k = [1., 0., 0., 1., -r[0] as f32, -r[1] as f32]; d.s.m = mul(&k, &d.s.m); d.base = mul(&k, &d.base); d.s.ca = [1.; 2]; d.s.op = 0; d.s.soft = None; d.form(s, res); kept = d.marks.split_off(marks); });
            let (x, y) = (r[0] as f32, r[1] as f32); self.marks.extend(kept.into_iter().map(|t| Mark { a: (t.a.0 + x, t.a.1 + y), z: (t.z.0 + x, t.z.1 + y), ..t })); if let Some(p) = p { self.lay(&p, r, self.s.ca[0]); }
        } _ => {} }
    }
    fn form(&mut self, s: &Rc<Stream>, res: &Ob) {
        let doc = self.doc; if self.deep > 20 { return; } self.push(); if let Some(m) = matrix(&doc.nums(s.d.get("Matrix"))) { self.s.m = mul(&self.s.m, &m); } let b = doc.nums(s.d.get("BBox")); if b.len() >= 4 { let mut p = road(TOL); rect(&mut p, &self.s.m, b[0], b[1], b[2] - b[0], b[3] - b[1]); self.clip(&p, false); }
        let own = doc.at(&s.d, "Resources"); let base = self.base; self.base = self.s.m; let (tm, tl) = (self.tm, self.tl); if self.dead() { self.pop(); return; } self.run(&doc.plain(s), if own.nil() { res } else { &own }); (self.base, self.tm, self.tl) = (base, tm, tl); self.pop();
    }
    /// Lo que se ha añadido encima de la página: sellos, firmas, subrayados y casillas de formularios.
    fn note(&mut self, a: &Dict, m: M) {
        let doc = self.doc; let fl = doc.at(a, "F").int().unwrap_or(0); if fl & 0x22 != 0 || doc.at(a, "Subtype").is("Popup") || !self.shown(a.get("OC")) { return; } let ap = doc.at(a, "AP"); let n = ap.dict().map_or(Ob::Nil, |d| doc.at(d, "N")); let s = match n { Ob::Stream(s) => s, Ob::Dict(d) => { let k = doc.at(a, "AS"); match std::str::from_utf8(k.name()).map(|k| doc.at(&d, k)) { Ok(Ob::Stream(s)) => s, _ => return } } _ => return };
        let r = doc.nums(a.get("Rect")); let b = doc.nums(s.d.get("BBox")); if r.len() < 4 || b.len() < 4 { return; } let k = swept(&matrix(&doc.nums(s.d.get("Matrix"))).unwrap_or(UNIT), &b); let r = [r[0].min(r[2]), r[1].min(r[3]), r[0].max(r[2]), r[1].max(r[3])]; let f = |a: f32, b: f32| if b.abs() < 1e-6 { 1. } else { a / b }; let (x, y) = (f(r[2] - r[0], k[2] - k[0]), f(r[3] - r[1], k[3] - k[1]));
        self.s = Look::new(mul(&m, &[x, 0., 0., y, r[0] - k[0] * x, r[1] - k[1] * y])); self.mute = false; self.dark = 0; if doc.at(a, "Subtype").is("Highlight") { self.s.op = 11; } self.object(&Rc::new(Stream { d: Dict(s.d.0.iter().filter(|x| &*x.0 != b"Subtype").cloned().chain([(b"Subtype"[..].into(), Ob::Name(b"Form"[..].into()))]).collect()), at: s.at, len: s.len, own: s.own.clone(), id: s.id }), &Ob::Nil);
    }

    // ---------- fotos ----------
    fn photo(&mut self, s: &Rc<Stream>, res: &Ob) {
        if !self.ink || self.dark > 0 { return; } let doc = self.doc; let d = &s.d; let get = |a: &str, b: &str| { let v = doc.at(d, a); if v.nil() { doc.at(d, b) } else { v } }; let (Some(w), Some(h)) = (get("Width", "W").int(), get("Height", "H").int()) else { return }; if !(1..=65535).contains(&w) || !(1..=65535).contains(&h) { return; } let (w, h) = (w as usize, h as usize);
        // no hace falta más detalle del que se va a ver; las derechas caen en puntos enteros, para que no se vean juntas entre las que vienen a tiras
        let m = self.s.m; let straight = (m[1].abs() < 1e-3 && m[2].abs() < 1e-3) || (m[0].abs() < 1e-3 && m[3].abs() < 1e-3); let r = swept(&m, &[0., 0., 1., 1.]); let fr = self.b.frame(); if r[2] < fr[0] as f32 || r[3] < fr[1] as f32 || r[0] > fr[2] as f32 || r[1] > fr[3] as f32 { return; }
        let m = if straight { let near = |a: f32, z: f32| { let (a, z) = ((a + 0.01).floor().clamp(-1e6, 1e6), (z - 0.01).ceil().clamp(-1e6, 1e6)); (a, z.max(a + 1.)) }; let ((x0, x1), (y0, y1)) = (near(r[0], r[2]), near(r[1], r[3])); let (kx, ky) = ((x1 - x0) / (r[2] - r[0]).max(1e-6), (y1 - y0) / (r[3] - r[1]).max(1e-6)); mul(&[kx, 0., 0., ky, x0 - r[0] * kx, y0 - r[1] * ky], &m) } else { m };
        let more = ["SMask", "Mask"].iter().find_map(|k| match doc.at(d, k) { Ob::Stream(s) => Some(s), _ => None }); let real = more.as_ref().map_or((w, h), |s| (w.max(doc.at(&s.d, "Width").int().unwrap_or(1).clamp(1, 65535) as usize), h.max(doc.at(&s.d, "Height").int().unwrap_or(1).clamp(1, 65535) as usize))); let fit = |n: usize, v: f32| n.min((v.round() as usize).clamp(1, 16384)); let (tw, th) = (fit(real.0, m[0].hypot(m[1])), fit(real.1, m[2].hypot(m[3])));
        let stencil = matches!(get("ImageMask", "IM"), Ob::Bool(true)); let area = hull([r[0], r[1], r[2] - r[0], r[3] - r[1]], 1.); if stencil && self.s.fill.pat.is_some() { self.stamp(s, res, &m, tw, th, area); return; }
        let flat = if stencil { let c = self.s.fill.sp.rgb(&self.s.fill.c); if c >> 24 == 0 { return; } Some(c) } else { None }; let key = (s.id.0, tw, th, flat.unwrap_or(0));
        let p = match self.photos.iter().find(|p| p.0 == key && key.0 != 0) { Some(p) => p.1.clone(), None => { let Some(px) = self.pixels(s, res, (w, h), (tw, th), flat, more.as_deref()) else { return }; let Some(p) = Pic::new(tw, th, || px) else { return }; let p = Rc::new(p); if self.photos.len() > 7 { self.photos.remove(0); } self.photos.push((key, p.clone())); p } };
        // muy ampliada y sin pedir que se suavice, se ven los cuadros: suele ser un código de los que se leen con el móvil
        self.b.s.smooth = tw < real.0 || m[0].hypot(m[1]) < 4. * tw as f32 || matches!(get("Interpolate", "I"), Ob::Bool(true)); self.stick(&p, &m, self.s.ca[0], self.s.op); self.b.s.smooth = true;
    }
    fn stick(&mut self, p: &Pic, m: &M, alpha: f32, op: u8) { let was = self.b.s.m; let (w, h) = (p.w as f32, p.h as f32); self.b.s.m = mul(m, &[1. / w, 0., 0., -1. / h, 0., 1.]); self.b.s.alpha = alpha; self.b.s.op = op; self.b.picture(View { w: p.w, h: p.h, px: &p.px }, [0., 0., w, h], [0., 0., w, h]); self.b.s.m = was; }
    /// Una silueta rellena con un dibujo o un degradado.
    fn stamp(&mut self, s: &Stream, res: &Ob, m: &M, tw: usize, th: usize, area: Rect) {
        let r = meet(area, self.b.frame()); if r[2] <= r[0] || r[3] <= r[1] { return; } let size = |a: &str, b: &str| { let v = self.doc.at(&s.d, a); if v.nil() { self.doc.at(&s.d, b) } else { v }.int().unwrap_or(1) as usize }; let Some(px) = self.pixels(s, res, (size("Width", "W"), size("Height", "H")), (tw, th), Some(0xFF00_0000), None) else { return }; let Some(p) = Pic::new(tw, th, || px) else { return };
        let (w, h) = (self.b.w, self.b.h); let Some(a) = self.aside(w, h, None, |d| d.stick(&p, m, 1., 0)) else { return }; let a: Vec<u8> = a.px.iter().map(|c| (c >> 24) as u8).collect(); let c = self.b.hold(); if self.dye(false, r) { self.b.soften(&a); let k = self.b.s.m; let mut p = road(TOL); rect(&mut p, &UNIT, r[0] as f32, r[1] as f32, (r[2] - r[0]) as f32, (r[3] - r[1]) as f32); self.b.fill(&p, false); self.b.s.m = k; } self.b.trim(c);
    }
    /// Los puntos de una foto, ya en colores de pantalla y al tamaño al que se va a ver. `flat`: es una silueta de ese color.
    fn pixels(&self, s: &Stream, res: &Ob, (w, h): (usize, usize), (tw, th): (usize, usize), flat: Option<u32>, more: Option<&Stream>) -> Option<Vec<u32>> {
        let doc = self.doc; let d = &s.d; let get = |a: &str, b: &str| { let v = doc.at(d, a); if v.nil() { doc.at(d, b) } else { v } }; let mut bits = if flat.is_some() { 1 } else { get("BitsPerComponent", "BPC").int().unwrap_or(8).clamp(1, 16) as u32 }; let mut dec = doc.nums(&get("Decode", "D")); let cs = get("ColorSpace", "CS"); let mut sp = if flat.is_some() { Some(Space::Gray) } else { Space::read(doc, &cs, res.dict(), 0) };
        let (b, kind, p) = doc.data(s); let (mut iw, mut ih) = (w, h); let by = |n: usize| match n { 1 | 2 => Space::Gray, 4 => Space::Cmyk, _ => Space::Rgb }; let mut skip = 0;
        let b = match &kind[..] {
            b"" => b, b"DCTDecode" | b"DCT" => { let (a, c, n, v) = pics::grains(&b, tw, th)?; (iw, ih, bits) = (a, c, 8); if sp.as_ref().is_none_or(|s| s.n() != n) { sp = Some(by(n)); dec.clear(); } v }
            b"CCITTFaxDecode" | b"CCF" => { let g = |k: &str| p.dict().map_or(Ob::Nil, |d| doc.at(d, k)); let yes = |k: &str| matches!(g(k), Ob::Bool(true)); let cols = g("Columns").int().unwrap_or(1728).clamp(1, 65535) as usize; let v = fax::decode(&b, &fax::Set { k: g("K").int().unwrap_or(0), w: cols, h: g("Rows").int().filter(|r| *r > 0).map_or(h, |r| r.min(65535) as usize), align: yes("EncodedByteAlign"), black: yes("BlackIs1") }); bits = 1; if cols != w { iw = cols; } v }
            b"JBIG2Decode" => { let g = match p.dict().map(|d| doc.at(d, "JBIG2Globals")) { Some(Ob::Stream(g)) => doc.plain(&g), _ => vec![] }; bits = 1; let mut v = jbig::decode(&b, &g, w, h)?; for v in &mut v { *v = !*v; } v }
            b"JPXDecode" => { let j = jpx::decode(&b, tw, th)?; (iw, ih, bits) = (j.w, j.h, 8); let n = sp.as_ref().map_or(0, |s| s.n()); if n != j.n { if n == 0 || n > j.n { sp = Some(by(j.n)); dec.clear(); } skip = j.n - sp.as_ref()?.n(); } j.b } _ => return None
        };
        let sp = sp?; let n = sp.n(); if n == 0 { return None; } let row = (iw * (n + skip) * bits as usize).div_ceil(8); let key: Vec<u32> = if more.is_none() && flat.is_none() { doc.nums(d.get("Mask")).iter().map(|v| *v as u32).collect() } else { vec![] };
        let mut paint = Paint::new(&sp, bits, &dec); let mut out = Scale::new(iw, ih, tw, th); let mut l = vec![0u32; iw]; let ink = dec.first().is_some_and(|v| *v >= 0.5); let mut last = vec![0u8; row]; let mut slim = vec![];
        for y in 0..ih {
            let r = match b.get(y * row..(y + 1) * row) { Some(r) => r, None => { let r = b.get(y * row..).unwrap_or(&[]); if r.is_empty() && y > 0 { l.fill(0); out.push(&l); continue; } last.fill(0); last[..r.len()].copy_from_slice(r); &last } }; let r = if skip > 0 { slim.clear(); slim.extend(r.chunks_exact(n + skip).flat_map(|c| &c[..n])); &slim[..] } else { r };
            if flat.is_some() { for (x, o) in l.iter_mut().enumerate() { *o = if (r[x / 8] >> (7 - x % 8) & 1 == 1) == ink { 0xFF00_0000 } else { 0 }; } } else { paint.row(r, &mut l); }
            if key.len() >= n * 2 { let mut c = Reader::new(r); for o in &mut l { let mut all = true; for k in key.chunks_exact(2).take(n) { let v = c.get(bits); all &= v >= k[0] && v <= k[1]; } if all { *o = 0; } } } out.push(&l); if y & 255 == 0 && self.dead() { return None; }
        }
        let mut px = out.done()?; if let Some(c) = flat { for p in &mut px { *p = times(c, *p >> 24); } }
        if let Some(s) = more { let size = |k: &str| doc.at(&s.d, k).int().unwrap_or(0) as usize; let cut = matches!(doc.at(&s.d, "ImageMask"), Ob::Bool(true)); let a = self.pixels(s, res, (size("Width"), size("Height")), (tw, th), cut.then_some(0xFF00_0000), None); if let Some(a) = a { fade(&mut px, a.iter().map(|c| if cut { (c >> 24) as u8 } else { *c as u8 })); } } Some(px)
    }
}
/// Una foto escrita en medio de las órdenes.
fn inline(doc: &Doc, l: &mut Lex, res: &Ob) -> Option<Rc<Stream>> {
    let mut d = Dict::default(); loop { match l.next(0) { Tok::Ob(Ob::Name(k)) => if let Tok::Ob(v) = l.next(0) { d.0.push((k, v)); }, Tok::Word(a, z) if &l.b[a..z] == b"ID" => break, Tok::End => return None, _ => {} } } if l.b.get(l.i).is_some_and(|&c| blank(c)) { l.i += 1; }
    let get = |a: &str, b: &str| { let v = d.get(a); if v.nil() { d.get(b).clone() } else { v.clone() } }; let s = l.i; let (w, h) = (get("Width", "W").int()?.clamp(0, 65535) as usize, get("Height", "H").int()?.clamp(0, 65535) as usize);
    // sin comprimir se sabe lo que ocupa; si no, hasta un EI con algo detrás que se entienda
    let size = if get("Filter", "F").nil() { let n = if matches!(get("ImageMask", "IM"), Ob::Bool(true)) { 1 } else { Space::read(doc, &get("ColorSpace", "CS"), res.dict(), 0).map_or(1, |s| s.n()) * get("BitsPerComponent", "BPC").int().unwrap_or(8).clamp(1, 16) as usize }; Some((w * n).div_ceil(8) * h) } else { None };
    let mut at = s + size.unwrap_or(0).min(l.b.len() - s); loop { let k = super::find(l.b, b"EI", at)?; let end = |i: usize| l.b.get(i).is_none_or(|&c| blank(c)); if (k == s || blank(l.b[k - 1])) && end(k + 2) && l.b[k + 2..].iter().take(12).all(|&c| (32..127).contains(&c) || blank(c) && c != 0) { l.i = k + 2; let e = if size.is_some() { k } else { k.saturating_sub(1).max(s) }; return Some(Rc::new(Stream { own: Some(l.b[s..e].to_vec()), d, at: 0, len: 0, id: (0, 0) })); } at = k + 2; }
}
