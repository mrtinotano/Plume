//! Seleccionar texto en una página y buscar en ella. Un sitio del texto es su distancia al principio de `Lay::text`, donde va todo seguido y en el orden del documento.
use crate::css::Style;
use crate::html::Dom;
use crate::layout::{Bx, Eye, Frag, Go, Lay, Ty, Walk, under};
use crate::moves::Fx;
use crate::page::Page;
use crate::paint::{Font, Rect, font};
use crate::util::*;
use crate::html::DOC;
use crate::{a, is};

/// Un sitio del documento, como los cuentan las webs: en qué nodo, y a cuántas unidades de su texto o delante de cuál de sus hijos.
pub type At = (Id, u32);
/// Donde se puede poner el cursor: el sitio; x, y y alto en la página; y qué letra viene detrás (`\n`: ninguna, es otra línea u otra cosa).
pub type Stop = (At, [f32; 3], char);
/// Lo seleccionado: dónde empezó la persona, hasta dónde ha llegado, y los dos sitios en el texto de ahora.
pub struct Sel { from: At, to: At, on: (u32, u32) }
/// Lo que se busca, dónde sale, y cuál se está mirando.
#[derive(Default)] pub struct Seek { word: Vec<char>, pub l: Vec<(u32, u32)>, pub k: usize, /** a qué altura estaba la persona al empezar a buscar */ from: f32 }
/// Texto seguido, y qué lo separa de lo anterior: 0 nada, 1 es otra celda, 2 otra línea, 3 una línea en blanco.
struct Run { lo: u32, hi: u32, gap: u8 }
/// Lo más que se marca al buscar.
const HITS: usize = 5000;
const PICKED: u32 = 0x6633_90FF; const FOUND: u32 = 0x90FF_E600; const HERE: u32 = 0xD0FF_9632;

/// Los trozos de texto de la página. `all`: también lo que la web no deja seleccionar.
fn runs(l: &Lay, st: &[Style], d: &Dom, all: bool) -> Vec<Run> {
    let mut o: Vec<Run> = vec![]; if l.b.0.is_empty() { return o; } let (mut b, mut gap) = (0, 0u8);
    let edge = |k: &Bx| match k.ty { Ty::Text | Ty::Inline | Ty::Br => 0, _ if k.inl => 0, Ty::Cell => 1, _ if !k.anon && is!(d.n[k.node].tag, "p" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "pre" | "blockquote") => 3, _ => 2 };
    loop {
        let k = &l.b[b];
        if k.ty == Ty::Text {
            let i = &st[k.st as usize].i; if i.visible && (all || !i.nosel) { match o.last_mut() { Some(r) if gap == 0 && r.hi == k.off => r.hi += k.len, _ if k.blank => {} _ => { o.push(Run { lo: k.off, hi: k.off + k.len, gap }); gap = 0; } } }
        } else if k.ty == Ty::Br { gap = (gap.max(1) + 1).min(3); } else { gap = gap.max(edge(k)); }
        if k.first != NONE { b = k.first; continue; }
        loop { let k = &l.b[b]; gap = gap.max(edge(k)); if k.next != NONE { b = k.next; break; } b = k.parent; if b == NONE { return o; } }
    }
}
/// Cuánto ocupa el principio de un trozo.
pub fn wide(f: &Font, s: &str, letter: f32) -> f32 { f.width(s) + if letter != 0. { letter * s.chars().count() as f32 } else { 0. } }
/// Entre qué letras de un trozo cae esa distancia a su izquierda.
// límite: en árabe y hebreo se cuenta desde la izquierda; para acertar haría falta el orden en que se dibujan
fn split_at(f: &Font, s: &str, letter: f32, x: f32) -> usize { let mut w = 0.; for (i, c) in s.char_indices() { let n = i + c.len_utf8(); let c = f.width(&s[i..n]) + letter; if x < w + c / 2. { return i; } w += c; } s.len() }

/// Busca el texto más cercano a un punto. Primero, el de lo que hay debajo o lo que lo rodea más de cerca; después, el del bloque más cercano; dentro de él, la línea, y en ella, a los lados.
struct Near<'a> { l: &'a Lay, st: &'a [Style], x: f32, y: f32, up: Vec<Id>, last: (Id, usize), best: Option<((usize, f32, f32, f32), Frag, f32)> }
impl Eye for Near<'_> {
    fn own(&mut self, _: Id, _: f32, _: f32, _: Rect) {}
    fn frag(&mut self, f: &Frag, x: f32, y: f32, c: Rect) {
        let k = &self.l.b[f.b]; if k.ty != Ty::Text || f.off < k.off || f.off + f.len > k.off + k.len { return; } let i = &self.st[k.st as usize].i; let (fx, fy) = (x + f.x, y + f.y); if !i.visible || i.nosel || c[0] as f32 >= fx + f.w || c[2] as f32 <= fx || c[1] as f32 >= fy + f.h || c[3] as f32 <= fy { return; }
        if self.last.0 != f.b { let mut b = f.b; self.last = (f.b, loop { if let Some(n) = self.up.iter().position(|&u| u == b) { break n; } b = self.l.b[b].parent; if b == NONE { break self.up.len(); } }); }
        let mut p = k.parent; while self.l.b[p].ty == Ty::Inline && self.l.b[p].parent != NONE { p = self.l.b[p].parent; } let q = &self.l.b[p]; let off = |v: f32, a: f32, b: f32| (a - v).max(v - b).max(0.);
        let key = (self.last.1, off(self.x, x, x + q.w).hypot(off(self.y, y, y + q.h)), off(self.y, fy, fy + f.h), off(self.x, fx, fx + f.w)); if self.best.as_ref().is_none_or(|b| key < b.0) { self.best = Some((key, *f, self.x - fx)); }
    }
    fn group(&mut self, w: &Walk, _: Id, f: &Fx, at: (f32, f32), clip: Rect, go: Go<Self>) { if clip[2] <= clip[0] || clip[3] <= clip[1] { return; } let Some(p) = under(f, at, (self.x, self.y)) else { return }; let was = (self.x, self.y); (self.x, self.y) = p; let all = [-100_000_000, -100_000_000, 100_000_000, 100_000_000]; go(self, &w.within(all, w.at), (0., 0.), all); (self.x, self.y) = was; }
}

/// Para comparar sin mirar mayúsculas ni acentos.
pub fn plain(c: char) -> char {
    let c = c.to_lowercase().next().unwrap_or(c); match c { 'á' | 'à' | 'â' | 'ä' | 'ã' | 'å' | 'ā' => 'a', 'é' | 'è' | 'ê' | 'ë' | 'ē' | 'ę' => 'e', 'í' | 'ì' | 'î' | 'ï' | 'ī' => 'i', 'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'ō' => 'o', 'ú' | 'ù' | 'û' | 'ü' | 'ū' => 'u', 'ý' | 'ÿ' => 'y', 'ñ' => 'n', 'ç' => 'c', '\u{A0}' | '\n' | '\t' => ' ', '’' | '‘' => '\'', '“' | '”' => '"', c => c }
}
impl Seek {
    pub fn is(&self) -> bool { !self.word.is_empty() }
    /// Dónde sale en un texto que empieza en `lo`.
    fn scan(&mut self, s: &str, lo: u32) { self.l.extend(hits(s, &self.word).into_iter().map(|(a, b)| (lo + a, lo + b))); self.l.truncate(HITS); }
}
pub fn hits(s: &str, w: &[char]) -> Vec<(u32, u32)> {
        let (mut i, mut o) = (0, vec![]); if w.is_empty() { return o; } let l: Vec<(usize, char)> = s.char_indices().map(|(i, c)| (i, plain(c))).collect();
        while i + w.len() <= l.len() && o.len() < HITS { if l[i].1 == w[0] && l[i..i + w.len()].iter().zip(w).all(|(a, b)| a.1 == *b) { let to = l.get(i + w.len()).map_or(s.len(), |e| e.0); o.push((l[i].0 as u32, to as u32)); i += w.len(); } else { i += 1; } } o
}

impl Page {
    fn runs(&self, all: bool) -> Vec<Run> { runs(&self.lay, &self.sty.v, &self.dom, all) }
    /// Lo mismo, juntando lo que va en la misma línea.
    fn lines(&self, all: bool) -> Vec<(u32, u32)> { let mut o: Vec<(u32, u32)> = vec![]; for r in self.runs(all) { match o.last_mut() { Some(l) if r.gap == 0 && l.1 == r.lo => l.1 = r.hi, _ => o.push((r.lo, r.hi)) } } o }
    /// `end`: donde acaba un texto y empieza otro, el primero de los dos.
    fn at(&self, off: u32, end: bool) -> Option<At> {
        let l = &self.lay.b.0; let text = |k: &Bx, a: u32, b: u32| k.ty == Ty::Text && k.src != NONE && k.off <= a && b <= k.off + k.len; let n = l.iter().find(|k| if end { off > k.off && text(k, off, off) } else { text(k, off, off + 1) }).or_else(|| l.iter().find(|k| text(k, off, off)))?.src;
        let l = self.pairs(n); let mut q = l.iter().filter(|p| p.1 == off); Some((n, if end { q.next() } else { q.next_back() }.map_or(0, |p| p.0)))
    }
    /// Cada sitio de un texto del documento que se ve, y dónde ha quedado en `Lay::text`, donde faltan los espacios de más y las letras pueden ser mayúsculas.
    fn pairs(&self, n: Id) -> Vec<(u32, u32)> {
        let gap = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}'); let (mut o, mut at) = (vec![], 0u32); let Some(k) = self.lay.b.0.iter().find(|b| b.src == n) else { return o }; let mut d = self.lay.txt(k.off, k.len).chars().peekable(); let mut j = k.off; let mut end = (0, j);
        for a in self.dom.data(n).text().chars() {
            let was = at; at += a.len_utf16() as u32; if !gap(a) && (a < ' ' || matches!(a, '\u{AD}' | '\u{200B}' | '\u{FEFF}')) { continue; } let Some(&c) = d.peek() else { break }; if gap(a) != gap(c) { continue; } o.push((was, j));
            let many = if c == a { 1 } else if a == '\t' { 8 } else if a.to_uppercase().next() == Some(c) { a.to_uppercase().count() } else { a.to_lowercase().count() }; for _ in 0..many { if a == '\t' && d.peek() != Some(&' ') { break; } j += d.next().map_or(0, |c| c.len_utf8() as u32); } end = (at, j);
        } if !o.is_empty() || j > k.off { o.push(end); } o
    }
    /// Dónde cae en `Lay::text` un sitio del documento. `end`: si ahí no hay texto, el de antes en vez del de después.
    pub fn find_at(&self, (n, by): At, end: bool) -> Option<u32> {
        let d = &self.dom; if n as usize >= d.n.0.len() || !d.attached(n) { return None; } if d.n[n].tag == 0 { let l = self.pairs(n); if let Some(p) = l.iter().find(|p| p.0 >= by).or(l.last()) { return Some(p.1); } }
        let mut has: Map<Id, (u32, u32)> = Map::default(); for k in self.lay.b.0.iter().filter(|b| b.src != NONE && !b.blank) { let e = has.entry(k.src).or_insert((k.off, k.off)); e.1 = k.off + k.len; }
        let kid = if d.n[n].tag == 0 { n } else { d.kids(n).nth(by as usize).unwrap_or(NONE) }; let (mut seen, mut last) = (false, None); let past = if kid == NONE { d.every(n).last().unwrap_or(n) } else { NONE };
        for k in d.every(DOC) { seen |= k == kid; if let Some(h) = has.get(&k) { if seen { return Some(if end { last.unwrap_or(h.0) } else { h.0 }); } last = Some(h.1); } if k == past { return last; } } last
    }
    /// El sitio del texto más cercano a un punto de lo que se ve, y en qué caja: donde acaba un párrafo empieza el siguiente.
    pub fn near(&self, x: f32, y: f32, (sx, sy): (f32, f32), vw: f32) -> Option<(u32, Id)> {
        let (st, vh) = (&self.sty.v[..], self.env.vh); if self.lay.b.0.is_empty() { return None; } let (x, y) = (x.clamp(sx, sx + vw - 1.), y.clamp(sy, sy + vh - 1.));
        let n = self.lay.hit(st, x, y, [sx, sy], vh); let mut up = vec![]; let mut b = (n != NONE).then(|| self.lay.box_of(n)).flatten().unwrap_or(0); while b != NONE { up.push(b); b = self.lay.b[b].parent; }
        let mut e = Near { l: &self.lay, st, x, y, up, last: (NONE, 0), best: None }; Walk::new(&self.lay, st, [sx as i32, sy as i32, (sx + vw) as i32, (sy + vh) as i32], [sx, sy], vh).go(&mut e, 0., 0.); let (_, f, x) = e.best?;
        let s = &st[self.lay.b[f.b].st as usize]; Some((f.off + split_at(&font(s), self.lay.txt(f.off, f.len), s.i.letter, x) as u32, f.b))
    }
    /// Marca de un sitio a otro. Dice si se ve algo distinto.
    pub fn select(&mut self, a: u32, b: u32) -> bool { if let Some(v) = &mut self.pdf { v.all = false; } let was = self.picked(); if was == Some((a, b)) { return false; } self.sel = self.at(a, a > b).zip(self.at(b, b > a)).map(|(from, to)| Sel { from, to, on: (a, b) }); self.pin(); self.stir += 1; if a == b && was.is_none_or(|s| s.0 == s.1) { self.caret = self.where_caret(); return false; } self.remark(); true }
    /// Lo mismo, con sitios del documento.
    pub fn select_at(&mut self, from: At, to: At) { self.show(from, to); self.pin(); }
    fn show(&mut self, from: At, to: At) { if let Some(v) = &mut self.pdf { v.all = false; } let (a, b) = (self.find_at(from, false), self.find_at(to, false)); let new = self.spots() != Some((from, to)); let on = match (a, b) { (Some(a), Some(b)) if a < b => (a, self.find_at(to, true).unwrap_or(b).max(a)), (Some(a), Some(b)) if a > b => (self.find_at(from, true).unwrap_or(a).max(b), b), (Some(a), Some(_)) => (a, a), _ => (0, 0) }; self.sel = Some(Sel { from, to, on }); if new { self.stir += 1; } self.remark(); }
    /// Lo que se acaba de seleccionar, para los guiones.
    fn pin(&mut self) { if self.pdf.is_none() && let Some(s) = &self.sel { self.dom.pick_at(s.from, s.to); self.pick_seen = self.dom.pick_ver; } }
    /// Enseña lo que han seleccionado los guiones, si ha cambiado.
    pub(crate) fn follow(&mut self) { if self.pick_seen == self.dom.pick_ver { return; } self.pick_seen = self.dom.pick_ver; let was = self.stir; match self.dom.picked() { Some((a, b)) => { self.sel = None; self.show(a, b); } None => { self.sel = None; self.caret = None; self.remark(); } } self.stir = was; }
    /// Lo seleccionado, en sitios del documento: dónde empezó y hasta dónde llega.
    pub fn spots(&self) -> Option<(At, At)> { self.sel.as_ref().map(|s| (s.from, s.to)) }
    /// Todos los sitios de un elemento en los que se puede poner el cursor, en orden.
    // límite: se vuelven a sacar todos a cada tecla; con textos de cientos de páginas habría que guardarlos por párrafos
    pub fn stops(&self, host: Id) -> Vec<Stop> {
        let (d, l) = (&self.dom, &self.lay); let inside: std::collections::HashSet<Id> = d.every(host).collect(); let mut fr: Map<Id, Vec<(Id, Frag)>> = Map::default(); let mut br: Map<Id, Id> = Map::default();
        for (i, k) in l.b.0.iter().enumerate() { if k.ty == Ty::Br && !k.anon { br.insert(k.node, i as Id); } for f in k.frags.iter().filter(|f| !f.deco && l.b[f.b].ty == Ty::Text) { let n = l.b[f.b].src; if inside.contains(&n) { fr.entry(n).or_default().push((i as Id, *f)); } } }
        let mut o: Vec<Stop> = vec![]; self.stops_in(host, &fr, &br, &mut o);
        if o.is_empty() { if let Some(q) = self.blank_at(host) { o.push(((host, 0), q, '\n')); } } o
    }
    /// Dónde iría la primera letra de un elemento sin texto.
    fn blank_at(&self, n: Id) -> Option<[f32; 3]> { let [x, y, w, _] = self.lay.pos(n)?; let s = &self.sty.v[self.lay.b[self.lay.box_of(n)?].st as usize]; let f = font(s); let by = |i: usize| s.bw[i] + s.p[i].at(w).max(0.); Some([x + by(3) + if s.i.align == crate::css::Al::Center { (w - by(3) - by(1)) / 2. } else { 0. }, y + by(0) + ((crate::layout::line_height(s, &f) - (f.asc + f.desc) as f32) / 2.).max(0.), (f.asc + f.desc) as f32]) }
    fn stops_in(&self, n: Id, fr: &Map<Id, Vec<(Id, Frag)>>, br: &Map<Id, Id>, o: &mut Vec<Stop>) {
        let (d, l) = (&self.dom, &self.lay);
        for (i, c) in d.kids(n).enumerate() {
            let i = i as u32; let t = d.n[c].tag; let same = |o: &[Stop], y: f32, h: f32| o.last().is_some_and(|s| s.1[1] < y + h && s.1[1] + s.1[2] > y);
            if t == 0 {
                let Some(fs) = fr.get(&c) else { continue }; let ps = self.pairs(c); let s = &self.sty.v[l.b[fs[0].1.b].st as usize]; let (f, lh) = (font(s), crate::layout::line_height(s, &font(s))); let more = |mut b: Id| { while b != NONE && l.b[b].next == NONE && l.b[l.b[b].parent].ty == Ty::Inline { b = l.b[b].parent; } let n = l.b[b].next; n != NONE && l.b[n].ty != Ty::Br }; let mut line = o.last().map_or([0.; 3], |s| s.1); let mut far = (u32::MAX, 0., 0., 0.); let mut k = 0;
                for (j, &(at, off)) in ps.iter().enumerate() {
                    let c2 = l.text[off as usize..].chars().next().filter(|_| j + 1 < ps.len()).unwrap_or('\n');
                    while k + 1 < fs.len() && fs[k + 1].1.off <= off { k += 1; } let (p, g) = fs[k]; let end = g.off + g.len;
                    let fresh = l.text[..off as usize].ends_with('\n') && j > 0; let q = if off >= g.off && (off <= end || (off == end + 1 && k + 1 == fs.len() && more(g.b))) && !(off == end && fresh) { if far.0 != g.off { let q = self.lift(p, (g.x, g.y)); far = (g.off, q.0, q.1, q.0); } let mut w = 0.; if off > g.off { w = wide(&f, l.txt(g.off, off - g.off), s.i.letter); } [far.1 + w, far.2, g.h] }
                        else if fresh { [self.lift(p, (0., 0.)).0 + l.b[p].bd[3] + l.b[p].p[3], line[1] + lh, line[2].max((f.asc + f.desc) as f32)] } else { continue };
                    line = q; if matches!(c2, '\u{300}'..='\u{36F}' | '\u{200D}' | '\u{FE0E}' | '\u{FE0F}' | '\u{1F3FB}'..='\u{1F3FF}' | '\u{E0020}'..='\u{E007F}') || (off > 0 && l.text[..off as usize].ends_with('\u{200D}') && at > 0) { continue; } if let Some(s) = o.last_mut().filter(|s| s.0.0 != c && s.2 == '\n' && (s.1[0] - q[0]).abs() < 1. && s.1[1] < q[1] + q[2] && s.1[1] + s.1[2] > q[1]) { s.2 = c2; if d.n[s.0.0].tag != 0 { *s = ((c, at), q, c2); } continue; } o.push(((c, at), q, c2));
                }
            } else if is!(t, "br") {
                let Some(&b) = br.get(&c) else { continue }; let k = &l.b[b]; let mut p = k.parent; while p != NONE && l.b[p].ty == Ty::Inline { p = l.b[p].parent; } if p == NONE { continue; } let q = self.lift(p, (k.x, k.y)); let f = font(&self.sty.v[l.b[k.parent].st as usize]); let h = (f.asc + f.desc) as f32; let y = q.1 + ((k.h - h) / 2.).max(0.);
                if same(o, q.1, k.h) { if let Some(s) = o.last_mut() { s.2 = '\n'; } } else { o.push(((n, i), [q.0, y, h], '\n')); }
            } else if is!(t, "img" | "svg" | "canvas" | "video" | "input" | "button" | "select" | "textarea" | "iframe") || d.attr_opt(c, a!("contenteditable")).is_some_and(|v| ieq(v, b"false")) {
                let Some([x, y, w, h]) = l.pos(c) else { continue }; if !same(o, y, h) || o.last().is_some_and(|s| s.0.0 != d.n[c].prev && s.0 != (n, i)) { o.push(((n, i), [x, y, h], '\u{FFFC}')); } else if let Some(s) = o.last_mut() { s.2 = '\u{FFFC}'; } o.push(((n, i + 1), [x + w, y, h], '\n'));
            } else { let was = o.len(); self.stops_in(c, fr, br, o); if o.len() == was && l.box_of(c).is_some_and(|b| matches!(l.b[b].ty, Ty::Block | Ty::Cell) && !l.b[b].inl) { if let Some(q) = self.blank_at(c) { o.push(((c, 0), q, '\n')); } } }
        }
    }
    /// A cuál de esos sitios corresponde uno cualquiera del documento.
    pub fn berth(&self, l: &[Stop], (n, by): At) -> usize {
        if let Some(i) = l.iter().position(|s| s.0 == (n, by)) { return i; } let d = &self.dom; if d.n[n].tag == 0 { if let Some(i) = l.iter().rposition(|s| s.0.0 == n && s.0.1 <= by) { return i; } if let Some(i) = l.iter().position(|s| s.0.0 == n) { return i.saturating_sub(1); } }
        let within = |s: &Stop, k: Id| d.up(s.0.0).any(|p| p == k); let kid = if d.n[n].tag == 0 { NONE } else { d.kids(n).nth(by as usize).unwrap_or(NONE) }; if kid != NONE { if let Some(i) = l.iter().position(|s| within(s, kid)) { return i; } }
        if let Some(p) = d.kids(n).take(by as usize).last() { if let Some(i) = l.iter().rposition(|s| within(s, p)) { return i; } } l.iter().position(|s| within(s, n)).unwrap_or(l.len().saturating_sub(1))
    }
    /// El sitio más cercano a un punto de la página.
    pub fn stop_near(&self, host: Id, x: f32, y: f32) -> Option<At> { let l = self.stops(host); let far = |s: &Stop| ((s.1[1] - y).max(y - s.1[1] - s.1[2]).max(0.), (s.1[0] - x).abs()); l.iter().min_by(|a, b| { let (a, b) = (far(a), far(b)); a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)) }).map(|s| s.0) }
    /// Mueve el cursor. `how`: 0 y 1, una letra; 2 y 3, una línea arriba o abajo; 4 y 5, a los extremos de la línea; 6 y 7, una palabra; 8 y 9, a los extremos del texto. `goal`: la x a la que se quiere ir al cambiar de línea.
    pub fn step(&self, host: Id, how: u8, at: At, goal: f32) -> Option<(At, f32)> {
        let l = self.stops(host); if l.is_empty() { return None; } let i = self.berth(&l, at); let last = l.len() - 1; let [x, y, h] = l[i].1; let goal = if goal.is_nan() { x } else { goal }; let mid = |s: &Stop| s.1[1] + s.1[2] / 2.; let same = |s: &Stop| mid(s) > y && mid(s) < y + h || (mid(&l[i]) > s.1[1] && mid(&l[i]) < s.1[1] + s.1[2]); let word = |c: char| c.is_alphanumeric() || c == '_';
        let to = match how {
            0 => i.saturating_sub(1), 1 => (i + 1).min(last), 8 => 0, 9 => last,
            2 | 3 => { let up = how == 2; let edge = l.iter().filter(|s| !same(s) && if up { mid(s) < y } else { mid(s) > y + h }).map(mid).fold(None, |a: Option<f32>, m| Some(a.map_or(m, |a| if up { a.max(m) } else { a.min(m) }))); let Some(m) = edge else { return Some((l[if up { 0 } else { last }].0, goal)); }; l.iter().enumerate().filter(|(_, s)| (mid(s) - m).abs() < h / 2.).min_by(|a, b| (a.1.1[0] - goal).abs().total_cmp(&(b.1.1[0] - goal).abs())).map_or(i, |s| s.0) }
            4 => { let mut j = i; while j > 0 && same(&l[j - 1]) { j -= 1; } j } 5 => { let mut j = i; while j < last && same(&l[j + 1]) { j += 1; } j }
            6 => { let mut j = i; while j > 0 && !word(l[j - 1].2) { j -= 1; } while j > 0 && word(l[j - 1].2) { j -= 1; } if j == i { i.saturating_sub(1) } else { j } } _ => { let mut j = i; while j < last && word(l[j].2) { j += 1; } while j < last && !word(l[j].2) { j += 1; } j }
        }; Some((l[to].0, if how == 2 || how == 3 { goal } else { l[to].1[0] }))
    }
    /// Dónde va el cursor, si se está escribiendo en la propia página y no hay nada marcado.
    fn where_caret(&self) -> Option<[f32; 3]> { let h = if self.active == NONE { NONE } else { self.dom.writing(self.active) }; if h == NONE { return None; } let s = self.sel.as_ref().filter(|s| s.from == s.to && self.dom.up(s.from.0).any(|p| p == h))?; let l = self.stops(h); l.get(self.berth(&l, s.from)).map(|s| s.1) }
    pub fn recaret(&mut self) { self.caret = self.where_caret(); }
    /// Los recuadros del texto que hay entre dos sitios, y de lo demás que quede dentro.
    pub fn rects(&self, a: At, b: At) -> Vec<[f32; 4]> {
        let l = &self.lay; let Some((lo, hi)) = self.find_at(a, false).zip(self.find_at(b, true)) else { return vec![] }; let mut o = vec![];
        if a == b { return self.spot(lo).map(|r| [r[0], r[1], 0., r[2]]).into_iter().collect(); }
        for (p, k) in l.b.0.iter().enumerate() { for f in k.frags.iter().filter(|f| !f.deco && l.b[f.b].ty == Ty::Text && f.off < hi && f.off + f.len > lo) { let s = &self.sty.v[l.b[f.b].st as usize]; let g = font(s); let (x, z) = (lo.max(f.off), hi.min(f.off + f.len)); let w = |o: u32| wide(&g, l.txt(f.off, o - f.off), s.i.letter); let q = self.lift(p as Id, (f.x + w(x), f.y)); o.push([q.0, q.1, if z == f.off + f.len { f.w } else { w(z) } - w(x), f.h]); } } o
    }
    pub fn unselect(&mut self) -> bool { if self.sel.is_some() { self.dom.unpick(); self.pick_seen = self.dom.pick_ver; } if let Some(v) = &mut self.pdf { v.all = false; } if self.sel.take().is_none_or(|s| s.on.0 == s.on.1) { return false; } self.remark(); true }
    /// Dónde empezó la selección y hasta dónde llega.
    pub fn picked(&self) -> Option<(u32, u32)> { self.sel.as_ref().map(|s| s.on) }
    /// La palabra (o, si no hay ninguna, el signo) que hay en un sitio, y la línea entera.
    pub fn word(&self, (o, b): (u32, Id)) -> (u32, u32) {
        let (lo, hi) = self.line((o, b)); let s = &self.lay.text; let is = |c: char| c.is_alphanumeric() || c == '_'; let (a, b) = (&s[lo as usize..o as usize], &s[o as usize..hi as usize]); let (l, r) = (a.len() - a.trim_end_matches(is).len(), b.len() - b.trim_start_matches(is).len());
        if l + r > 0 { (o - l as u32, o + r as u32) } else { (o, o + b.chars().next().map_or(0, |c| c.len_utf8() as u32)) }
    }
    pub fn line(&self, (o, b): (u32, Id)) -> (u32, u32) { let k = self.lay.b[b].off; self.lines(false).into_iter().find(|l| l.0 <= k && k < l.1).unwrap_or((o, o)) }
    pub fn select_all(&mut self) -> bool { let l = self.runs(false); match (l.first(), l.last()) { (Some(a), Some(b)) => { let (a, b) = (a.lo, b.hi); let did = self.select(a, b); if let Some(v) = &mut self.pdf { v.all = true; } did } _ => false } }
    /// En qué elementos empieza y acaba.
    pub fn sides(&self) -> Option<(Id, Id)> { self.sel.as_ref().filter(|s| s.on.0 != s.on.1).map(|s| if s.on.0 < s.on.1 { (s.from.0, s.to.0) } else { (s.to.0, s.from.0) }) }
    /// El texto seleccionado, con sus líneas.
    pub fn chosen(&self) -> String {
        let Some((a, b)) = self.picked().map(|(a, b)| (a.min(b), a.max(b))).filter(|s| s.0 < s.1) else { return String::new() }; let mut o = String::new();
        for r in self.runs(false) { let (lo, hi) = (r.lo.max(a), r.hi.min(b)); if lo >= hi { continue; } if !o.is_empty() && r.lo >= a && r.gap > 0 { while o.ends_with(' ') { o.pop(); } o += ["", "\t", "\n", "\n\n"][r.gap as usize]; } let s = self.lay.txt(lo, hi - lo); o += if o.ends_with('\n') { s.trim_start_matches(' ') } else { s }; } o.replace('\u{A0}', " ")
    }
    /// Busca en toda la página, y se queda con lo primero que haya desde lo que se está viendo.
    pub fn seek(&mut self, s: &str) { let sy = if self.seek.is() { self.seek.from } else { self.scroll.1 }; self.seek = Seek { word: s.chars().map(plain).collect(), from: sy, ..Default::default() }; if let Some(v) = &mut self.pdf { v.seek(&self.seek.word); return self.rescan(); } self.scan(); self.seek.k = self.seek.l.iter().position(|h| self.spot(h.0).is_some_and(|r| r[1] >= sy)).unwrap_or(0); self.remark(); }
    /// Lo de un PDF se busca en todas sus páginas, y aquí solo se marca lo de las que están puestas.
    pub fn rescan(&mut self) { self.scan(); self.remark(); }
    /// Cuántas hay, y cuál se está mirando.
    pub fn found(&self) -> (u32, u32) { let n = self.seek.l.len() as u32; match &self.pdf { Some(v) => v.count(), None => (n, if n > 0 { self.seek.k as u32 + 1 } else { 0 }) } }
    fn scan(&mut self) { self.seek.l.clear(); if !self.seek.is() { return; } for (lo, hi) in self.lines(true) { let s = &self.lay.text[lo as usize..hi as usize]; self.seek.scan(s, lo); } self.seek.k = match &self.pdf { Some(v) => v.here(), None => self.seek.k.min(self.seek.l.len().saturating_sub(1)) }; }
    /// Se acabó de buscar: donde se estaba queda seleccionado.
    pub fn seek_end(&mut self) { let s = std::mem::take(&mut self.seek); if let Some(v) = &mut self.pdf { v.seek(&[]); } if let Some(&(a, b)) = s.l.get(s.k) { self.select(a, b); } self.remark(); }
    pub fn seek_next(&mut self, back: bool) { if let Some(v) = &mut self.pdf { v.next(back); return self.rescan(); } let n = self.seek.l.len(); if n > 0 { self.seek.k = (self.seek.k + if back { n - 1 } else { 1 }) % n; self.remark(); } }
    /// Dónde está un sitio del texto en la página: x, y, y alto de su línea.
    pub fn spot(&self, o: u32) -> Option<[f32; 3]> {
        let l = &self.lay; let (p, f) = l.b.0.iter().enumerate().find_map(|(i, k)| k.frags.iter().find(|f| !f.deco && f.off <= o && o < f.off + f.len && l.b[f.b].ty == Ty::Text).map(|f| (i as Id, *f)))?; let s = &self.sty.v[l.b[f.b].st as usize]; let mut q = (f.x + wide(&font(s), l.txt(f.off, o - f.off), s.i.letter), f.y); q = self.lift(p, q); Some([q.0, q.1, f.h])
    }
    /// De dentro de una caja a la página.
    fn lift(&self, p: Id, mut q: (f32, f32)) -> (f32, f32) {
        let l = &self.lay; let roll = |b: Id| l.rolls.get(&b).map_or([0.; 2], |r| r.at);
        let fixed = |b: Id| !l.b[b].anon && self.sty.v[l.b[b].st as usize].pos == crate::css::Pos::Fixed; let mut b = p; let at = roll(p); q = (q.0 - at[0], q.1 - at[1]); while b != NONE { let k = &l.b[b]; if let Some(f) = l.fx.get(&b) { q = crate::svg::to(&f.m, q); } let by = l.shift(b); q = (q.0 + k.x + by[0], q.1 + k.y + by[1] + if fixed(b) { self.scroll.1 } else { 0. }); b = k.parent; } q
    }
    /// Las cajas con barra propia que rodean a un sitio del texto, de dentro afuera.
    pub fn around(&self, o: u32) -> Vec<Id> { let l = &self.lay; let Some(mut b) = l.b.0.iter().position(|k| k.ty == Ty::Text && k.off <= o && o < k.off + k.len).map(|i| i as Id) else { return vec![] }; let mut r = vec![]; while b != NONE { if l.rolls.contains_key(&b) { r.push(l.b[b].node); } b = l.b[b].parent; } r }
    /// La página se ha vuelto a colocar: lo seleccionado y lo encontrado pueden estar en otro sitio, o ya no estar.
    pub(crate) fn replaced(&mut self) { self.follow(); if self.sel.is_none() && !self.seek.is() { self.caret = None; return; } if let Some(s) = self.sel.take() { let was = self.stir; if self.dom.attached(s.from.0) && self.dom.attached(s.to.0) { self.select_at(s.from, s.to); } self.stir = was; } self.scan(); self.remark(); }
    /// Lo que el pintor tiene que marcar.
    fn remark(&mut self) {
        let thin = if self.pdf.is_some() { 0x8FFF_FFFF } else { u32::MAX }; /* en un PDF las letras están debajo de la marca */ let k = self.seek.k; self.lay.marks = self.seek.l.iter().enumerate().map(|(i, h)| (h.0, h.1, if i == k { HERE & thin } else { FOUND & thin })).collect(); self.lay.mark = self.picked().filter(|s| s.0 != s.1).map(|(a, b)| (a.min(b), a.max(b), PICKED)); self.fresh = true; self.caret = self.where_caret();
    }
}
