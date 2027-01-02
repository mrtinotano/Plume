//! Leer HTML como manda el estándar (§13.2): de los bytes salen piezas, y cada una se coloca según dónde se esté.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
enum M { Initial, Html, Head, InHead, NoScript, After, Body, Table, Caption, Cols, Rows, Row, Cell, Template, Done, Frames, FramesDone, AllDone, FramesAllDone }
use M::*;
type List = Vec<(Atom, Span)>;

/// `off`: dónde está `s` dentro de los textos del árbol. `root`: el documento, o el trozo. `ctx`: el elemento en el que se mete un trozo (`NONE`: es un documento entero). `open`: los elementos abiertos.
/// `fmt`: los de dar formato que hay que volver a abrir; un `NONE` corta. `tpl`: en qué punto está cada plantilla. `foster`: lo que se meta en una tabla va delante de ella.
struct Reader<'a> { s: &'a [u8], off: u32, d: &'a mut Dom, root: Id, ctx: Id, p: usize, mode: M, open: Vec<Id>, fmt: Vec<Id>, tpl: Vec<M>, head: Id, form: Id, foster: bool, frames_ok: bool, script: bool, calm: bool, skip_lf: bool, /** la etiqueta de cierre que viene ya está atendida */ drop: bool, odd: bool, /** los guiones que lleva no se ejecutan */ ran: bool, made: u32, url: &'a str, base: Option<String> }

fn special(t: Atom) -> bool { is!(t, "address" | "applet" | "area" | "article" | "aside" | "base" | "basefont" | "bgsound" | "blockquote" | "body" | "br" | "button" | "caption" | "center" | "col" | "colgroup" | "dd" | "details" | "dir" | "div" | "dl" | "dt" | "embed" | "fieldset" | "figcaption" | "figure" | "footer" | "form" | "frame" | "frameset" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "head" | "header" | "hgroup" | "hr" | "html" | "iframe" | "img" | "input" | "keygen" | "li" | "link" | "listing" | "main" | "marquee" | "menu" | "meta" | "nav" | "noembed" | "noframes" | "noscript" | "object" | "ol" | "p" | "param" | "plaintext" | "pre" | "script" | "search" | "section" | "select" | "source" | "style" | "summary" | "table" | "tbody" | "td" | "template" | "textarea" | "tfoot" | "th" | "thead" | "title" | "tr" | "track" | "ul" | "wbr" | "xmp") }
fn is_heading(t: Atom) -> bool { is!(t, "h1" | "h2" | "h3" | "h4" | "h5" | "h6") }
fn implied(t: Atom) -> bool { is!(t, "dd" | "dt" | "li" | "optgroup" | "option" | "p" | "rb" | "rp" | "rt" | "rtc") }
fn formats(t: Atom) -> bool { is!(t, "a" | "b" | "big" | "code" | "em" | "font" | "i" | "nobr" | "s" | "small" | "strike" | "strong" | "tt" | "u") }
fn in_table(t: Atom) -> bool { is!(t, "table" | "tbody" | "tfoot" | "thead" | "tr") }
/// Dentro de qué se dejan de mirar los elementos abiertos: lo normal, una lista, un botón o una tabla.
#[derive(Clone, Copy, PartialEq)] enum Scope { All, List, Button, Table }

// ---------- signos escritos con su nombre ----------
static SIGNS: &str = include_str!("../datos/entidades.txt");
/// Un signo por su nombre, y si también vale sin el punto y coma.
pub fn sign(name: &[u8]) -> Option<(&'static str, bool)> {
    static AT: OnceLock<Vec<u32>> = OnceLock::new(); let at = AT.get_or_init(|| std::iter::once(0).chain(SIGNS.bytes().enumerate().filter(|b| b.1 == b'\n').map(|b| b.0 as u32 + 1)).collect());
    let line = |i: usize| { let s = &SIGNS[at[i] as usize..]; let s = &s[..s.find('\n').unwrap_or(s.len())]; let old = s.starts_with('!'); let (k, v) = s[old as usize..].split_once(' ').unwrap(); (k, v, old) }; let i = at.binary_search_by(|&o| { let s = &SIGNS.as_bytes()[o as usize..]; let s = if s[0] == b'!' { &s[1..] } else { s }; let e = s.iter().position(|&c| c == b' ').unwrap(); s[..e].cmp(name) }).ok()?; let (_, v, old) = line(i); Some((v, old))
}
/// Pone los signos de un texto, y los saltos de línea como tocan. `attr`: es el valor de un atributo, donde un `&` seguido de letras puede ser de una dirección.
pub(super) fn decode(s: &[u8], o: &mut Vec<u8>, attr: bool) {
    let mut i = 0; while i < s.len() {
        let e = s[i..].iter().position(|&c| matches!(c, b'&' | b'\r')).map_or(s.len(), |e| i + e); o.extend_from_slice(&s[i..e]); i = e; if i >= s.len() { return; } if s[i] == b'\r' { o.push(b'\n'); i += 1 + (s.at(i + 1) == b'\n') as usize; continue; }
        let mut j = i + 1; if s.at(j) == b'#' {
            j += 1; let hex = s.at(j) | 32 == b'x'; if hex { j += 1; } let (st, mut cp) = (j, 0u32); while let Some(d) = s.get(j).and_then(|&c| (c as char).to_digit(if hex { 16 } else { 10 })) { if cp < 0x200000 { cp = cp * if hex { 16 } else { 10 } + d; } j += 1; } if j == st { o.extend_from_slice(&s[i..j]); i = j; continue; }
            if (0x80..0xA0).contains(&cp) { cp = W1252[cp as usize - 0x80] as u32; } if s.at(j) == b';' { j += 1; } if cp == 0 { cp = 0xFFFD; } put_utf8(o, cp); i = j; continue;
        }
        while s.at(j).is_ascii_alphanumeric() && j - i < 33 { j += 1; } let word = &s[i + 1..j]; let mut hit = if s.at(j) == b';' { sign(word).map(|h| (h.0, j + 1)) } else { None };
        if hit.is_none() { for k in (2..=word.len().min(6)).rev() { if let Some((v, true)) = sign(&word[..k]) { let z = i + 1 + k; if !(attr && (s.at(z) == b'=' || s.at(z).is_ascii_alphanumeric())) { hit = Some((v, z)); } break; } } }
        match hit { Some((v, z)) => { for c in v.split(' ') { put_utf8(o, u32::from_str_radix(c, 16).unwrap()); } i = z; } None => { o.extend_from_slice(&s[i..j]); i = j; } }
    }
}
/// Un carácter nulo no puede estar: se cambia por el de «no se sabe qué es».
fn no_nul(s: &[u8]) -> Vec<u8> { let mut o = Vec::with_capacity(s.len() + 8); for &c in s { if c == 0 { o.extend_from_slice("\u{FFFD}".as_bytes()); } else { o.push(c); } } o }

impl<'a> Reader<'a> {
    // ---------- textos ----------
    fn val(&self, x: Span) -> &[u8] { if x.o & EXTRA != 0 { self.d.s(x) } else { x.of(self.s) } }
    fn attr(&self, n: Id, name: Atom) -> &[u8] { self.d.find_attr(n, name).map_or(&[], |x| self.val(x.val)) }
        /// Un trozo del original: tal cual, si no hay nada que cambiarle.
    fn raw(&mut self, a: usize, b: usize) -> Span { if a >= b { return Span::default(); } let s = self.s; if !self.odd || !s[a..b].iter().any(|c| matches!(c, 0 | b'\r')) { return Span { o: a as u32 + self.off, l: (b - a) as u32 }; } let t = no_nul(&s[a..b].text().replace("\r\n", "\n").replace('\r', "\n").into_bytes()); self.d.store(&t) }
    /// `kind`: 0 un texto, 1 el valor de un atributo, 2 un texto sin etiquetas.
    fn span(&mut self, a: usize, b: usize, kind: u8) -> Span { let s = self.s; if s[a..b].findc(b'&', 0).is_none() { if !self.odd || (kind == 0 && !s[a..b].contains(&b'\r')) { return Span { o: a as u32 + self.off, l: (b - a) as u32 }; } if kind > 0 { return self.raw(a, b); } } let o = self.d.extra.len(); decode(&s[a..b], &mut self.d.extra, kind == 1); if kind > 0 && self.odd { let t = no_nul(&self.d.extra[o..]); self.d.extra.truncate(o); self.d.extra.extend(t); } Span { o: o as u32 | EXTRA, l: (self.d.extra.len() - o) as u32 } }

    // ---------- lo que hay abierto ----------
    fn cur(&self) -> Id { self.open.last().copied().unwrap_or(NONE) }
    /// Qué elemento de HTML es; 0 si es de otro lenguaje.
    fn t(&self, n: Id) -> Atom { if n == NONE { return 0; } let x = &self.d.n[n]; if x.fl & SVG != 0 || x.kind != 0 { 0 } else { x.tag } }
    fn now(&self) -> Atom { self.t(self.cur()) }
    fn special(&self, n: Id) -> bool { let x = &self.d.n[n]; if x.fl & SVG != 0 { is!(x.tag, "foreignobject" | "desc" | "title") } else if x.kind == MATH { is!(x.tag, "mi" | "mo" | "mn" | "ms" | "mtext" | "annotation-xml") } else { special(x.tag) } }
    fn walls(&self, n: Id, k: Scope) -> bool { let x = &self.d.n[n]; if k == Scope::Table { return is!(self.t(n), "html" | "table" | "template"); } if x.fl & SVG != 0 || x.kind != 0 { return self.special(n); } is!(x.tag, "applet" | "caption" | "html" | "table" | "td" | "th" | "marquee" | "object" | "select" | "template") || (k == Scope::List && is!(x.tag, "ol" | "ul")) || (k == Scope::Button && is!(x.tag, "button")) }
    fn sees(&self, k: Scope, f: impl Fn(Atom) -> bool) -> bool { for &n in self.open.iter().rev() { if f(self.t(n)) { return true; } if self.walls(n, k) { return false; } } false }
    fn has(&self, t: Atom) -> bool { self.sees(Scope::All, |x| x == t) }
    fn tabled(&self, t: Atom) -> bool { self.sees(Scope::Table, |x| x == t) }
    fn templated(&self) -> bool { !self.tpl.is_empty() && self.open.iter().any(|&n| is!(self.t(n), "template")) }
    /// ¿Se está leyendo lo de una plantilla?
    fn sealed(&self) -> bool { is!(self.t(self.ctx), "template") || self.templated() }
    fn pop_to(&mut self, f: impl Fn(Atom) -> bool) { while let Some(n) = self.open.pop() { if f(self.t(n)) { return; } } }
    /// Cierra lo que se puede cerrar sin decirlo, menos eso.
    fn imply(&mut self, but: Atom) { while implied(self.now()) && self.now() != but { self.open.pop(); } }
    fn close_p(&mut self) { if self.sees(Scope::Button, |x| is!(x, "p")) { self.imply(a!("p")); self.pop_to(|x| is!(x, "p")); } }
    fn back_to(&mut self, f: impl Fn(Atom) -> bool) { while !f(self.now()) && !is!(self.now(), "html" | "template") && self.open.len() > 1 { self.open.pop(); } }
    fn unmark(&mut self) { while let Some(n) = self.fmt.pop() { if n == NONE { return; } } }

    // ---------- meter cosas en el árbol ----------
    /// Dónde va lo siguiente, si tocaba en `at`: el padre y el que queda detrás.
    fn place(&mut self, at: Id) -> (Id, Id) {
        let (mut par, mut next) = (at, NONE); if self.foster && in_table(self.t(at)) {
            let find = |t: Atom| self.open.iter().rposition(|&n| self.t(n) == t); let (tp, tb) = (find(a!("template")), find(a!("table")));
            if let Some(i) = tp && tb.is_none_or(|j| i > j) { par = self.open[i]; } else if let Some(j) = tb { let n = self.open[j]; let p = self.d.n[n].parent; if p != NONE { (par, next) = (p, n); } else { par = self.open[j - 1]; } } else { par = self.open[0]; }
        } if is!(self.t(par), "template") && next == NONE { par = self.d.content(par); } (par, next)
    }
    fn link(&mut self, par: Id, n: Id, next: Id) { if next != NONE || self.d.n[n].parent != NONE { self.d.insert(par, n, next); return; } let prev = self.d.n[par].last; let idx = if self.d.n[n].tag != 0 { self.d.n[par].nelem += 1; self.d.n[par].nelem } else { 0 }; let x = &mut self.d.n[n]; (x.parent, x.prev, x.idx) = (par, prev, idx); if prev != NONE { self.d.n[prev].next = n; } else { self.d.n[par].first = n; } self.d.n[par].last = n; }
    fn dress(&mut self, n: Id, list: List) {
        for (name, val) in list { if !self.d.has(n, name) { let next = self.d.n[n].attrs; self.d.attrs.push(Attr { name, val, next, odd: 0 }); self.d.n[n].attrs = self.d.attrs.len() as u32 - 1; } }
        let id = self.attr(n, a!("id")); if !id.is_empty() { let h = exact(id); self.d.n[n].id = h; } let l: Vec<Atom> = self.attr(n, a!("class")).split(|&c| ws(c)).filter(|c| !c.is_empty()).map(exact).collect(); self.d.n[n].cls = Span { o: self.d.cls.len() as u32, l: l.len() as u32 }; self.d.cls.extend(l);
    }
    /// Un elemento nuevo, metido donde toca y abierto.
    fn put(&mut self, t: Atom, list: List) -> Id { self.put_as(t, list, 0, 0) }
    fn put_as(&mut self, t: Atom, list: List, fl: u8, kind: u8) -> Id {
        if self.open.len() > 511 { self.open.pop(); } let at = self.cur(); let (par, next) = self.place(at); let fl = if self.ran && is!(t, "script") { fl | RAN } else { fl }; let form = if kind == 0 && fl & SVG == 0 && !self.sealed() { self.form } else { NONE }; let n = self.d.new_node(Node { tag: t, fl, kind, form, ..BLANK }); self.link(par, n, next); self.dress(n, list); if kind == 0 && is!(t, "template") { self.d.content(n); } self.open.push(n); n   // tope de anidamiento, como los demás: con páginas hostiles se desbordaría la pila
    }
    fn void(&mut self, t: Atom, list: List) -> Id { let n = self.put(t, list); self.open.pop(); n }
    fn text(&mut self, x: Span) {
        if x.l == 0 { return; } let at = self.cur(); let (par, next) = self.place(at); if is!(self.d.n[par].tag, "#document") { return; } let prev = if next == NONE { self.d.n[par].last } else { self.d.n[next].prev };
        if prev != NONE && self.d.n[prev].tag == 0 && self.d.n[prev].kind == 0 && self.d.n[prev].fl & COMMENT == 0 { let y = self.d.n[prev].text; if y.o + y.l == x.o && (y.o ^ x.o) & EXTRA == 0 { self.d.n[prev].text.l += x.l; return; } let b = self.val(x).to_vec(); let end = y.o & EXTRA != 0 && (y.o & !EXTRA) as usize + y.l as usize == self.d.extra.len(); if end || y.o & EXTRA == 0 || y.l < 1024 { if !end { let a = self.val(y).to_vec(); self.d.n[prev].text = self.d.store(&a); } self.d.extra.extend(b); self.d.n[prev].text.l += x.l; return; } }
        let n = self.d.new_node(Node { text: x, ..BLANK }); self.link(par, n, next);
    }
    /// Un comentario o una instrucción.
    fn note(&mut self, text: Span, target: Option<&[u8]>) {
        let n = self.d.new_node(Node { text, fl: COMMENT, ..BLANK }); if let Some(t) = target { self.d.n[n].kind = PI; let k = Name::new(None, None, &t.text()); self.d.call(n, k); }
        let (par, next) = match self.mode { Initial | Html | AllDone | FramesAllDone => (self.root, NONE), Done => (self.open[0], NONE), _ => { let at = self.cur(); self.place(at) } }; self.link(par, n, next);
    }
    /// Vuelve a abrir los elementos de formato que se cerraron antes de tiempo. Con las páginas hechas para hacer daño, hasta cansarse.
    fn reopen(&mut self) {
        if self.made > 1 << 18 { self.fmt.clear(); } let Some(&z) = self.fmt.last() else { return }; if z == NONE || self.open.contains(&z) { return; } let mut i = self.fmt.len() - 1; while i > 0 && self.fmt[i - 1] != NONE && !self.open.contains(&self.fmt[i - 1]) { i -= 1; }
        for j in i..self.fmt.len() { if self.open.len() > 511 { self.open.pop(); } let n = self.twin(self.fmt[j]); let at = self.cur(); let (par, next) = self.place(at); self.link(par, n, next); self.open.push(n); self.fmt[j] = n; }
    }
    /// Otro elemento igual, sin nada dentro.
    fn twin(&mut self, n: Id) -> Id { self.made += 1; let x = &self.d.n[n]; let (t, fl, kind, id, cls) = (x.tag, x.fl, x.kind, x.id, x.cls); let mut l = vec![]; let mut i = x.attrs; while i != NONE { let a = &self.d.attrs[i as usize]; l.push((a.name, a.val, a.odd)); i = a.next; } let m = self.d.new_node(Node { tag: t, fl, kind, id, cls, ..BLANK }); for (name, val, odd) in l.into_iter().rev() { let next = self.d.n[m].attrs; self.d.attrs.push(Attr { name, val, next, odd }); self.d.n[m].attrs = self.d.attrs.len() as u32 - 1; } m }
    /// Apunta un elemento de formato; iguales, tres como mucho.
    fn remember(&mut self, n: Id) {
        let list = |r: &Self, n: Id| { let mut l: Vec<(Atom, Vec<u8>)> = r.d.attrs_of(n).map(|a| (a.name, r.val(a.val).to_vec())).collect(); l.sort(); l }; let t = self.d.n[n].tag; let same: Vec<usize> = (0..self.fmt.len()).rev().take_while(|&i| self.fmt[i] != NONE).filter(|&i| self.d.n[self.fmt[i]].tag == t).collect();
        if same.len() > 2 { let mine = list(self, n); let same: Vec<usize> = same.into_iter().filter(|&i| list(self, self.fmt[i]) == mine).collect(); if same.len() > 2 { self.fmt.remove(same[same.len() - 1]); } } if self.fmt.len() > 511 { self.fmt.remove(0); } self.fmt.push(n);
    }
    /// Cierra un elemento de formato mal anidado: lo de dentro cambia de padre (el «adoption agency» del estándar).
    fn adopt(&mut self, t: Atom) {
        if self.now() == t && !self.fmt.contains(&self.cur()) { self.open.pop(); return; }
        for _ in 0..8 {
            let Some(fi) = (0..self.fmt.len()).rev().take_while(|&i| self.fmt[i] != NONE).find(|&i| self.d.n[self.fmt[i]].tag == t) else { return self.end_any(t) }; let f = self.fmt[fi]; let Some(at) = self.open.iter().position(|&n| n == f) else { self.fmt.remove(fi); return };
            for &n in self.open.iter().rev() { if n == f { break; } if self.walls(n, Scope::All) { return; } } let Some(k) = (at + 1..self.open.len()).find(|&i| self.special(self.open[i])) else { self.open.truncate(at); self.fmt.remove(fi); return };
            let (far, up) = (self.open[k], self.open[at - 1]); let (mut mark, mut last, mut i, mut c) = (fi, far, k, 0);
            loop {
                c += 1; i -= 1; let n = self.open[i]; if n == f { break; } let Some(mut j) = self.fmt.iter().position(|&x| x == n) else { self.open.remove(i); continue }; if c > 3 { self.fmt.remove(j); if j < mark { mark -= 1; } self.open.remove(i); continue; }
                let m = self.twin(n); self.fmt[j] = m; self.open[i] = m; if last == far { j += 1; mark = j; } self.d.insert(m, last, NONE); last = m;
            }
            let (par, next) = self.place(up); if !self.d.up(par).any(|p| p == last) { self.d.insert(par, last, next); } let m = self.twin(f); self.d.move_kids(far, m, NONE); self.link(far, m, NONE);
            let fi = self.fmt.iter().position(|&x| x == f).unwrap(); self.fmt.remove(fi); if fi < mark { mark -= 1; } self.fmt.insert(mark.min(self.fmt.len()), m); self.open.retain(|&x| x != f); let k = self.open.iter().position(|&x| x == far).unwrap(); self.open.insert(k + 1, m);
        }
    }
    /// En qué punto se está, mirando lo que hay abierto.
    fn reset(&mut self) {
        for (i, &n) in self.open.iter().enumerate().rev() {
            let last = i == 0; let n = if last && self.ctx != NONE { self.ctx } else { n }; let m = sw!(self.t(n); "td" | "th" => if last { continue } else { Cell }, "tr" => Row, "tbody" | "thead" | "tfoot" => Rows, "caption" => Caption, "colgroup" => Cols, "table" => Table, "template" => self.tpl.last().copied().unwrap_or(Body), "head" => if last { continue } else { InHead }, "body" => Body, "frameset" => Frames, "html" => if self.head == NONE { Head } else { After }, _ => continue); self.mode = m; return;
        } self.mode = Body;
    }

    // ---------- otros lenguajes ----------
    /// ¿Va con las reglas de los dibujos y las fórmulas lo siguiente? `t`: la etiqueta que se abre, 0 para un texto, 1 para lo demás.
    fn alien(&self, t: Atom) -> bool {
        let n = if self.open.len() == 1 && self.ctx != NONE { self.ctx } else { self.cur() }; if n == NONE { return false; } let x = &self.d.n[n]; if x.fl & SVG == 0 && x.kind != MATH { return false; } if t == 1 { return true; }
        if x.kind == MATH { if is!(x.tag, "mi" | "mo" | "mn" | "ms" | "mtext") && !is!(t, "mglyph" | "malignmark") { return false; } if is!(x.tag, "annotation-xml") { if is!(t, "svg") { return false; } return !self.leaves(n); } return true; } !is!(x.tag, "foreignobject" | "desc" | "title")
    }
    /// ¿Es de los que llevan HTML dentro?
    fn leaves(&self, n: Id) -> bool { let x = &self.d.n[n]; if x.fl & SVG != 0 { is!(x.tag, "foreignobject" | "desc" | "title") } else { x.kind == MATH && is!(x.tag, "annotation-xml") && { let e = self.attr(n, a!("encoding")); e.eq_ignore_ascii_case(b"text/html") || e.eq_ignore_ascii_case(b"application/xhtml+xml") } } }
    fn put_far(&mut self, t: Atom, list: List, svg: bool) -> Id {
        let n = self.put_as(t, list, if svg { SVG } else { 0 }, if svg { 0 } else { MATH }); let mut i = self.d.n[n].attrs; while i != NONE {
            let name = self.d.attrs[i as usize].name; if !svg && is!(name, "definitionurl") { let (k, odd) = self.d.attr_key(n, &Name::new(None, None, "definitionURL")); let a = &mut self.d.attrs[i as usize]; (a.name, a.odd) = (k, odd); i = a.next; continue; } let (ns, pre, local) = sw!(name; "xlink:actuate" => (XLINK_NS, Some("xlink"), "actuate"), "xlink:arcrole" => (XLINK_NS, Some("xlink"), "arcrole"), "xlink:href" => (XLINK_NS, Some("xlink"), "href"), "xlink:role" => (XLINK_NS, Some("xlink"), "role"), "xlink:show" => (XLINK_NS, Some("xlink"), "show"), "xlink:title" => (XLINK_NS, Some("xlink"), "title"), "xlink:type" => (XLINK_NS, Some("xlink"), "type"), "xml:lang" => (XML_NS, Some("xml"), "lang"), "xml:space" => (XML_NS, Some("xml"), "space"), "xmlns" => (XMLNS_NS, None, "xmlns"), "xmlns:xlink" => (XMLNS_NS, Some("xmlns"), "xlink"), _ => { i = self.d.attrs[i as usize].next; continue });
            let (k, odd) = self.d.attr_key(n, &Name::new(Some(ns), pre, local)); let a = &mut self.d.attrs[i as usize]; (a.name, a.odd) = (k, odd); i = a.next;
        } n
    }
    fn start_far(&mut self, t: Atom, list: List, shut: bool) {
        let out = is!(t, "b" | "big" | "blockquote" | "body" | "br" | "center" | "code" | "dd" | "div" | "dl" | "dt" | "em" | "embed" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "head" | "hr" | "i" | "img" | "li" | "listing" | "menu" | "meta" | "nobr" | "ol" | "p" | "pre" | "ruby" | "s" | "small" | "span" | "strong" | "strike" | "sub" | "sup" | "table" | "tt" | "u" | "ul" | "var") || (is!(t, "font") && list.iter().any(|a| is!(a.0, "color" | "face" | "size")));
        if out { self.leave(); return self.home(t, list); } let n = if self.open.len() == 1 && self.ctx != NONE { self.ctx } else { self.cur() }; let svg = self.d.n[n].fl & SVG != 0; self.put_far(t, list, svg); if shut { self.open.pop(); }
    }
    /// Sale de los dibujos hasta donde vuelva a haber HTML.
    fn leave(&mut self) { while let Some(&n) = self.open.last() && self.open.len() > 1 { let x = &self.d.n[n]; if (x.kind == MATH && is!(x.tag, "mi" | "mo" | "mn" | "ms" | "mtext")) || self.leaves(n) || self.t(n) != 0 { break; } self.open.pop(); } }
    fn end_far(&mut self, t: Atom) {
        if is!(t, "br" | "p") { self.leave(); return self.end_home(t); } let mut i = self.open.len() - 1; loop { let n = self.open[i]; if self.d.n[n].tag == t && self.t(n) == 0 { self.open.truncate(i); return; } if i == 0 { return; } i -= 1; if self.t(self.open[i]) != 0 { return self.end_home(t); } }
    }

    // ---------- etiquetas que se abren ----------
    fn head_start(&mut self, t: Atom, list: List) {
        sw!(t;
            "base" | "basefont" | "bgsound" | "link" | "meta" => { let n = self.void(t, list); if is!(t, "base") && self.base.is_none() && !self.templated() && self.d.has(n, a!("href")) { self.base = Some(net::resolve(self.url, self.attr(n, a!("href")))); } },
            "title" => self.pour(t, list, true), "noframes" | "style" => self.pour(t, list, false), "noscript" => if self.script { self.pour(t, list, false); } else { self.put(t, list); self.mode = NoScript; },
            "script" => { self.put(t, list); let e = self.script_end(); let x = self.raw(self.p, e); self.text(x); self.p = e; self.drop = true; self.open.pop(); },
            "template" => { self.put(t, list); self.fmt.push(NONE); self.frames_ok = false; self.mode = Template; self.tpl.push(Template); },
            _ => {});
    }
    /// Un elemento que solo lleva texto. `signs`: con los signos puestos por su nombre.
    fn pour(&mut self, t: Atom, list: List, signs: bool) {
        self.put(t, list); let close = [b"</", self.d.low(t).as_bytes()].concat(); let mut e = self.p; loop { match self.s.ifind(&close, e) { Some(i) => { e = i; if self.tag_ends(i + close.len()) { break; } e += 1; } None => { e = self.s.len(); break; } } }
        let mut b = self.p; if is!(t, "textarea") { if self.s.at(b) == b'\r' { b += 1; } if self.s.at(b) == b'\n' { b += 1; } } b = b.min(e); let mut x = if signs { self.span(b, e, 2) } else { self.raw(b, e) }; if is!(t, "textarea") && b == self.p && self.val(x).first() == Some(&b'\n') { x = Span { o: x.o + 1, l: x.l - 1 }; } self.text(x); self.open.pop(); self.p = e; self.drop = true;
    }
    /// ¿Se acaba ahí el nombre de una etiqueta?
    fn tag_ends(&self, i: usize) -> bool { i < self.s.len() && (ws(self.s[i]) || matches!(self.s[i], b'/' | b'>')) }
    /// Dónde acaba un guion. Lo de dentro de `<!--` puede llevar otro entero.
    fn script_end(&self) -> usize {
        let (s, mut i, mut k) = (self.s, self.p, 0); let word = |i: usize, w: &[u8]| s.len() >= i + w.len() && s[i..i + w.len()].eq_ignore_ascii_case(w) && self.tag_ends(i + w.len()); while i < s.len() { match s[i] {
            b'<' if k == 0 && s[i..].starts_with(b"<!--") => { k = 1; i += 2; }   // `<!-->` ya lo cierra
            b'<' if word(i, b"</script") => { if k < 2 { return i; } k = 1; i += 8; } b'<' if k == 1 && word(i, b"<script") => { k = 2; i += 7; } b'-' if k > 0 && s[i..].starts_with(b"-->") => { k = 0; i += 3; } _ => i += 1 } } s.len()
    }
    /// Un PDF puesto con `<embed>` u `<object>` es un marco como otro cualquiera. Lo que llevara dentro, por si no se podía enseñar, sobra.
    fn paper(&mut self, t: Atom, list: &mut List) -> bool {
        let src = if is!(t, "embed") { a!("src") } else { a!("data") }; let is = |k: Atom, f: fn(&[u8]) -> bool| list.iter().any(|x| x.0 == k && f(self.val(x.1))); let page = |u: &[u8]| u.split(|c| matches!(c, b'?' | b'#')).next().is_some_and(|u| u.to_ascii_lowercase().ends_with(b".pdf"));
        if !is(src, |u| !u.is_empty()) || !(is(a!("type"), |v| crate::save::pdf(&v.to_ascii_lowercase().text())) || is(src, page)) { return false; } for x in list.iter_mut() { if x.0 == src { x.0 = a!("src"); } } if is!(t, "object") { let e = self.s.ifind(b"</object", self.p).unwrap_or(self.s.len()); self.p = self.s.findc(b'>', e).map_or(self.s.len(), |e| e + 1); } true
    }
    fn body_start(&mut self, mut t: Atom, mut list: List) {
        if is!(t, "image") { t = a!("img"); } if is!(t, "embed" | "object") && self.paper(t, &mut list) { self.reopen(); self.void(a!("iframe"), list); self.frames_ok = false; return; }
        sw!(t;
            "html" => if !self.templated() { self.dress(self.open[0], list); },
            "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title" => self.head_start(t, list),
            "body" => if self.open.len() > 1 && is!(self.t(self.open[1]), "body") && !self.templated() { self.frames_ok = false; self.dress(self.open[1], list); },
            "frameset" => if self.open.len() > 1 && is!(self.t(self.open[1]), "body") && self.frames_ok { self.d.remove(self.open[1]); self.open.truncate(1); self.put(t, list); self.mode = Frames; },
            "address" | "article" | "aside" | "blockquote" | "center" | "details" | "dialog" | "dir" | "div" | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "header" | "hgroup" | "main" | "menu" | "nav" | "ol" | "p" | "search" | "section" | "summary" | "ul" => { self.close_p(); self.put(t, list); },
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => { self.close_p(); if is_heading(self.now()) { self.open.pop(); } self.put(t, list); },
            "pre" | "listing" => { self.close_p(); self.put(t, list); self.skip_lf = true; self.frames_ok = false; },
            "form" => { let tp = self.sealed(); if self.form != NONE && !tp { return; } self.close_p(); let n = self.put(t, list); if !tp { self.form = n; } },
            "li" => { self.frames_ok = false; for i in (0..self.open.len()).rev() { let n = self.open[i]; if is!(self.t(n), "li") { self.imply(t); self.pop_to(|x| is!(x, "li")); break; } if self.special(n) && !is!(self.t(n), "address" | "div" | "p") { break; } } self.close_p(); self.put(t, list); },
            "dd" | "dt" => { self.frames_ok = false; for i in (0..self.open.len()).rev() { let n = self.open[i]; let k = self.t(n); if is!(k, "dd" | "dt") { self.imply(k); self.pop_to(|x| x == k); break; } if self.special(n) && !is!(k, "address" | "div" | "p") { break; } } self.close_p(); self.put(t, list); },
            "plaintext" => { self.close_p(); self.put(t, list); let x = self.raw(self.p, self.s.len()); self.p = self.s.len(); self.chars(x); },
            "button" => { if self.has(t) { self.imply(0); self.pop_to(|x| x == t); } self.reopen(); self.put(t, list); self.frames_ok = false; },
            "a" => { if let Some(&n) = self.fmt.iter().rev().take_while(|&&n| n != NONE).find(|&&n| is!(self.d.n[n].tag, "a")) { self.adopt(t); self.fmt.retain(|&x| x != n); self.open.retain(|&x| x != n); } self.reopen(); let n = self.put(t, list); self.remember(n); },
            "b" | "big" | "code" | "em" | "font" | "i" | "s" | "small" | "strike" | "strong" | "tt" | "u" => { self.reopen(); let n = self.put(t, list); self.remember(n); },
            "nobr" => { self.reopen(); if self.has(t) { self.adopt(t); self.reopen(); } let n = self.put(t, list); self.remember(n); },
            "applet" | "marquee" | "object" => { self.reopen(); self.put(t, list); self.fmt.push(NONE); self.frames_ok = false; },
            "table" => { let doc = self.root; if self.d.n[doc].kind & QUIRKS == 0 { self.close_p(); } self.put(t, list); self.frames_ok = false; self.mode = Table; },
            "area" | "br" | "embed" | "img" | "keygen" | "wbr" => { self.reopen(); self.void(t, list); self.frames_ok = false; },
            "input" => { if is!(self.t(self.ctx), "select") { return; } if self.has(a!("select")) { self.pop_to(|x| is!(x, "select")); } self.reopen(); let n = self.void(t, list); if !self.attr(n, a!("type")).eq_ignore_ascii_case(b"hidden") { self.frames_ok = false; } },
            "param" | "source" | "track" => { self.void(t, list); },
            "hr" => { self.close_p(); if self.has(a!("select")) { self.imply(0); } self.void(t, list); self.frames_ok = false; },
            "textarea" => { self.pour(t, list, true); self.frames_ok = false; },
            "xmp" => { self.close_p(); self.reopen(); self.frames_ok = false; self.pour(t, list, false); },
            "iframe" => { self.frames_ok = false; self.pour(t, list, false); },
            "noembed" => self.pour(t, list, false),
            "noscript" => if self.script { self.pour(t, list, false); } else { self.reopen(); self.put(t, list); },
            "select" => { if is!(self.t(self.ctx), "select") { return; } if self.has(t) { self.pop_to(|x| x == t); return; } self.reopen(); self.put(t, list); self.frames_ok = false; },
            "option" => { if self.has(a!("select")) { self.imply(a!("optgroup")); } else if self.now() == t { self.open.pop(); } self.reopen(); self.put(t, list); },
            "optgroup" => { if self.has(a!("select")) { self.imply(0); } else if is!(self.now(), "option") { self.open.pop(); } self.reopen(); self.put(t, list); },
            "rb" | "rtc" => { if self.has(a!("ruby")) { self.imply(0); } self.put(t, list); }, "rp" | "rt" => { if self.has(a!("ruby")) { self.imply(a!("rtc")); } self.put(t, list); },
            "math" | "svg" => { self.reopen(); self.put_far(t, list, is!(t, "svg")); },
            "caption" | "col" | "colgroup" | "frame" | "head" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr" => {},
            _ => { self.reopen(); self.put(t, list); });
    }
    fn fostered(&mut self, f: impl FnOnce(&mut Self)) { let was = std::mem::replace(&mut self.foster, true); f(self); self.foster = was; }
    fn start(&mut self, t: Atom, list: List, shut: bool) { if self.alien(t) { return self.start_far(t, list, shut); } self.home(t, list); if shut && is!(t, "svg" | "math") && self.d.n[self.cur()].tag == t && self.t(self.cur()) == 0 { self.open.pop(); } }
    fn home(&mut self, t: Atom, mut list: List) {
        let html = is!(t, "html"); let mut m = self.mode; let list = &mut list; macro_rules! l { () => { std::mem::take(list) } } loop { match m {
            Initial => { self.odd_doc(); self.mode = Html; } Html => { if html { return self.root_el(l!()); } self.root_el(vec![]); }
            _ if html => return self.body_start(t, l!()),
            Head => { if is!(t, "head") { self.head = self.put(t, l!()); self.mode = InHead; return; } self.head = self.put(a!("head"), vec![]); self.mode = InHead; }
            InHead => { if is!(t, "base" | "basefont" | "bgsound" | "link" | "meta" | "title" | "noscript" | "noframes" | "style" | "script" | "template") { return self.head_start(t, l!()); } if is!(t, "head") { return; } self.open.pop(); self.mode = After; }
            NoScript => { if is!(t, "basefont" | "bgsound" | "link" | "meta" | "noframes" | "style") { return self.head_start(t, l!()); } if is!(t, "head" | "noscript") { return; } self.open.pop(); self.mode = InHead; }
            After => {
                if is!(t, "body") { self.put(t, l!()); self.frames_ok = false; self.mode = Body; return; } if is!(t, "frameset") { self.put(t, l!()); self.mode = Frames; return; } if is!(t, "head") { return; }
                if is!(t, "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title") { let h = self.head; self.open.push(h); self.head_start(t, l!()); self.open.retain(|&x| x != h); return; } self.body_el();
            }
            Body => return self.body_start(t, l!()),
            Table => {
                let go = |r: &mut Self| r.back_to(|x| is!(x, "table")); sw!(t;
                "caption" => { go(self); self.fmt.push(NONE); self.put(t, l!()); self.mode = Caption; return; }, "colgroup" => { go(self); self.put(t, l!()); self.mode = Cols; return; }, "col" => { go(self); self.put(a!("colgroup"), vec![]); self.mode = Cols; }, "tbody" | "tfoot" | "thead" => { go(self); self.put(t, l!()); self.mode = Rows; return; }, "td" | "th" | "tr" => { go(self); self.put(a!("tbody"), vec![]); self.mode = Rows; },
                "table" => { if !self.tabled(t) { return; } self.pop_to(|x| x == t); self.reset(); }, "style" | "script" | "template" => return self.head_start(t, l!()),
                "input" => { let hidden = list.iter().any(|a| is!(a.0, "type") && self.val(a.1).eq_ignore_ascii_case(b"hidden")); if hidden { self.void(t, l!()); return; } let l = l!(); return self.fostered(|r| r.body_start(t, l)); },
                "form" => { let tp = self.sealed(); if self.form == NONE || tp { let n = self.void(t, l!()); if !tp { self.form = n; } } return; }, _ => { let l = l!(); return self.fostered(|r| r.body_start(t, l)); });
            }
            Caption => { if !is!(t, "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") { return self.body_start(t, l!()); } if !self.end_caption() { return; } }
            Cols => { if is!(t, "col") { self.void(t, l!()); return; } if is!(t, "template") { return self.head_start(t, l!()); } if !is!(self.now(), "colgroup") { return; } self.open.pop(); self.mode = Table; }
            Rows => { let go = |r: &mut Self| r.back_to(|x| is!(x, "tbody" | "tfoot" | "thead")); if is!(t, "tr") { go(self); self.put(t, l!()); self.mode = Row; return; } if is!(t, "th" | "td") { go(self); self.put(a!("tr"), vec![]); self.mode = Row; } else if is!(t, "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead") { if !self.end_rows() { return; } } else { m = Table; continue; } }
            Row => { if is!(t, "th" | "td") { self.back_to(|x| is!(x, "tr")); self.put(t, l!()); self.mode = Cell; self.fmt.push(NONE); return; } if is!(t, "caption" | "col" | "colgroup" | "tbody" | "tfoot" | "thead" | "tr") { if !self.end_row() { return; } } else { m = Table; continue; } }
            Cell => { if !is!(t, "caption" | "col" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") { return self.body_start(t, l!()); } if !self.sees(Scope::Table, |x| is!(x, "td" | "th")) { return; } self.end_cell(); }
            Template => { if is!(t, "base" | "basefont" | "bgsound" | "link" | "meta" | "noframes" | "script" | "style" | "template" | "title") { return self.head_start(t, l!()); } let m = sw!(t; "caption" | "colgroup" | "tbody" | "tfoot" | "thead" => Table, "col" => Cols, "tr" => Rows, "td" | "th" => Row, _ => Body); self.tpl.pop(); self.tpl.push(m); self.mode = m; }
            Done | AllDone => self.mode = Body,
            Frames => { sw!(t; "frameset" => { self.put(t, l!()); }, "frame" => { self.void(t, l!()); }, "noframes" => self.head_start(t, l!()), _ => {}); return; }
            FramesDone | FramesAllDone => { if is!(t, "noframes") { self.head_start(t, l!()); } return; }
        } m = self.mode; }
    }
    fn end_caption(&mut self) -> bool { if !self.tabled(a!("caption")) { return false; } self.imply(0); self.pop_to(|x| is!(x, "caption")); self.unmark(); self.mode = Table; true }
    fn end_rows(&mut self) -> bool { if !self.sees(Scope::Table, |x| is!(x, "tbody" | "thead" | "tfoot")) { return false; } self.back_to(|x| is!(x, "tbody" | "tfoot" | "thead")); self.open.pop(); self.mode = Table; true }
    fn end_row(&mut self) -> bool { if !self.tabled(a!("tr")) { return false; } self.back_to(|x| is!(x, "tr")); self.open.pop(); self.mode = Rows; true }
    fn end_cell(&mut self) { self.imply(0); self.pop_to(|x| is!(x, "td" | "th")); self.unmark(); self.mode = Row; }
    fn root_el(&mut self, list: List) { let n = self.d.new_node(Node { tag: a!("html"), ..BLANK }); let r = self.root; self.link(r, n, NONE); self.dress(n, list); self.open.push(n); self.mode = Head; }
    fn body_el(&mut self) { self.put(a!("body"), vec![]); self.frames_ok = true; self.mode = Body; }
    /// Sin doctype, la página es de las de antes.
    fn odd_doc(&mut self) { if !self.calm { self.d.n[self.root].kind |= QUIRKS; } }

    // ---------- etiquetas que se cierran ----------
    fn end_any(&mut self, t: Atom) { for i in (0..self.open.len()).rev() { let n = self.open[i]; if self.t(n) == t { self.imply(t); if i < self.open.len() { self.open.truncate(i.max((i == 0 && self.ctx != NONE) as usize)); } return; } if self.special(n) { return; } } }
    fn end_template(&mut self) { if !self.templated() { return; } while implied(self.now()) || is!(self.now(), "caption" | "colgroup" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") { self.open.pop(); } self.pop_to(|x| is!(x, "template")); self.unmark(); self.tpl.pop(); self.reset(); }
    fn body_end(&mut self, t: Atom) {
        sw!(t;
            "template" => self.end_template(), "body" | "html" => if self.has(a!("body")) { self.mode = Done; if is!(t, "html") { self.end_home(t); } },
            "address" | "article" | "aside" | "blockquote" | "button" | "center" | "details" | "dialog" | "dir" | "div" | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "header" | "hgroup" | "listing" | "main" | "menu" | "nav" | "ol" | "pre" | "search" | "section" | "select" | "summary" | "ul" => if self.has(t) { self.imply(0); self.pop_to(|x| x == t); },
            "form" => if self.sealed() { if self.has(t) { self.imply(0); self.pop_to(|x| x == t); } } else { let n = std::mem::replace(&mut self.form, NONE); if n == NONE { return; } for &x in self.open.iter().rev() { if x == n { self.imply(0); self.open.retain(|&x| x != n); return; } if self.walls(x, Scope::All) { return; } } },
            "p" => { if !self.sees(Scope::Button, |x| x == t) { self.put(t, vec![]); } self.close_p(); },
            "li" => if self.sees(Scope::List, |x| x == t) { self.imply(t); self.pop_to(|x| x == t); }, "dd" | "dt" => if self.has(t) { self.imply(t); self.pop_to(|x| x == t); },
            "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => if self.sees(Scope::All, is_heading) { self.imply(0); self.pop_to(is_heading); },
            "applet" | "marquee" | "object" => if self.has(t) { self.imply(0); self.pop_to(|x| x == t); self.unmark(); },
            "br" => self.body_start(t, vec![]), _ => if formats(t) { self.adopt(t); } else { self.end_any(t); });
    }
    fn end(&mut self, t: Atom) { if self.alien(1) { self.end_far(t); } else { self.end_home(t); } }
    fn end_home(&mut self, t: Atom) {
        let tail = is!(t, "body" | "html" | "br"); let mut m = self.mode; loop { match m {
            Initial => { self.odd_doc(); self.mode = Html; } Html => { if !tail && !is!(t, "head") { return; } self.root_el(vec![]); } Head => { if is!(t, "template") { return self.end_template(); } if !tail && !is!(t, "head") { return; } self.head = self.put(a!("head"), vec![]); self.mode = InHead; }
            InHead => { if is!(t, "template") { return self.end_template(); } if !tail && !is!(t, "head") { return; } self.open.pop(); self.mode = After; if !tail { return; } } NoScript => { if !is!(t, "noscript" | "br") { return; } self.open.pop(); self.mode = InHead; if is!(t, "noscript") { return; } }
            After => { if is!(t, "template") { return self.end_template(); } if !tail { return; } self.body_el(); } Body => return self.body_end(t),
            Table => { if is!(t, "table") { if self.tabled(t) { self.pop_to(|x| x == t); self.reset(); } return; } if is!(t, "body" | "caption" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") { return; } if is!(t, "template") { return self.end_template(); } return self.fostered(|r| r.body_end(t)); }
            Caption => { if is!(t, "caption") { self.end_caption(); return; } if is!(t, "table") { if !self.end_caption() { return; } } else if is!(t, "body" | "col" | "colgroup" | "html" | "tbody" | "td" | "tfoot" | "th" | "thead" | "tr") { return; } else { return self.body_end(t); } }
            Cols => { if is!(t, "template") { return self.end_template(); } if is!(t, "col") || !is!(self.now(), "colgroup") { return; } self.open.pop(); self.mode = Table; if is!(t, "colgroup") { return; } }
            Rows => { if is!(t, "tbody" | "tfoot" | "thead") { if self.tabled(t) { self.end_rows(); } return; } if is!(t, "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th" | "tr") { return; } if !is!(t, "table") { m = Table; continue; } if !self.end_rows() { return; } }
            Row => { if is!(t, "tr") { self.end_row(); return; } if is!(t, "body" | "caption" | "col" | "colgroup" | "html" | "td" | "th") { return; } if is!(t, "tbody" | "tfoot" | "thead") && !self.tabled(t) { return; } if !is!(t, "table" | "tbody" | "tfoot" | "thead") { m = Table; continue; } if !self.end_row() { return; } }
            Cell => { if is!(t, "td" | "th") { if self.tabled(t) { self.imply(0); self.pop_to(|x| x == t); self.unmark(); self.mode = Row; } return; } if is!(t, "body" | "caption" | "col" | "colgroup" | "html") { return; } if !is!(t, "table" | "tbody" | "tfoot" | "thead" | "tr") { return self.body_end(t); } if !self.tabled(t) { return; } self.end_cell(); }
            Template => { if is!(t, "template") { self.end_template(); } return; } Done => { if is!(t, "html") { if self.ctx == NONE { self.mode = AllDone; } return; } self.mode = Body; } AllDone => self.mode = Body,
            Frames => { if is!(t, "frameset") && self.open.len() > 1 { self.open.pop(); if self.ctx == NONE && !is!(self.now(), "frameset") { self.mode = FramesDone; } } return; } FramesDone => { if is!(t, "html") { self.mode = FramesAllDone; } return; } FramesAllDone => return,
        } m = self.mode; }
    }

    // ---------- texto ----------
    fn chars(&mut self, mut x: Span) {
        let far = self.alien(0); let solid = far && !self.val(x).iter().all(|&c| ws(c) || c == 0); if self.odd && self.val(x).contains(&0) { let b = self.val(x); let b = if far { no_nul(b) } else { b.iter().copied().filter(|&c| c != 0).collect() }; x = self.d.store(&b); } if x.l == 0 { return; } if std::mem::take(&mut self.skip_lf) && self.val(x)[0] == b'\n' { x = Span { o: x.o + 1, l: x.l - 1 }; if x.l == 0 { return; } }
        if far { self.frames_ok &= !solid; return self.text(x); }
        loop {
            let b = self.val(x); let n = b.iter().position(|&c| !ws(c)).unwrap_or(b.len()) as u32; let (blank, rest) = (Span { o: x.o, l: n }, Span { o: x.o + n, l: x.l - n }); match self.mode {
                Initial | Html | Head => { if rest.l == 0 { return; } x = rest; match self.mode { Initial => { self.odd_doc(); self.mode = Html; } Html => self.root_el(vec![]), _ => { self.head = self.put(a!("head"), vec![]); self.mode = InHead; } } }
                InHead | NoScript | After | Cols => { self.text(blank); if rest.l == 0 { return; } x = rest; match self.mode { InHead => { self.open.pop(); self.mode = After; } NoScript => { self.open.pop(); self.mode = InHead; } After => { self.body_el(); } _ => { if !is!(self.now(), "colgroup") { return; } self.open.pop(); self.mode = Table; } } }
                Table | Rows | Row if in_table(self.now()) || is!(self.now(), "template") => { if rest.l == 0 { self.text(x); } else { self.fostered(|r| r.body_text(x, false)); } return; }
                Table | Rows | Row => { self.fostered(|r| r.body_text(x, rest.l == 0)); return; }
                Body | Caption | Cell | Template => return self.body_text(x, rest.l == 0), Done | AllDone => { self.body_text(blank, true); if rest.l == 0 { return; } x = rest; self.mode = Body; }
                Frames | FramesDone | FramesAllDone => { let b: Vec<u8> = b.iter().copied().filter(|&c| ws(c)).collect(); if !b.is_empty() { let y = self.d.store(&b); self.text(y); } return; }
            }
        }
    }
    fn body_text(&mut self, x: Span, blank: bool) { if x.l == 0 { return; } self.reopen(); self.text(x); if !blank { self.frames_ok = false; } }

    // ---------- de bytes a piezas ----------
    /// Un comentario mal escrito: hasta el primer `>`.
    fn bogus(&mut self, from: usize) { let e = self.s.findc(b'>', from).unwrap_or(self.s.len()); let x = self.raw(from, e); self.p = (e + 1).min(self.s.len()); self.note(x, None); }
    fn comment(&mut self, a: usize) {
        let (s, n) = (self.s, self.s.len()); let e; let mut end = n; if s.at(a) == b'>' { (e, end) = (a, a + 1); } else if s[a..].starts_with(b"->") { (e, end) = (a, a + 2); } else {
            let mut i = a; loop { let Some(k) = s.find(b"--", i) else { let t = &s[a..]; e = n - if t.ends_with(b"-") { 1 } else { 0 }; break }; let mut j = k + 2; while s.at(j) == b'-' { j += 1; } if s.at(j) == b'>' { (e, end) = (j - 2, j + 1); break; } if j >= n { e = j - 2; break; } if s[j] == b'!' { if s.at(j + 1) == b'>' { (e, end) = (j - 2, j + 2); break; } if j + 1 >= n { e = j - 2; break; } } i = j; }
        } let x = self.raw(a, e.max(a)); self.p = end; self.note(x, None);
    }
    fn instruction(&mut self, p: usize) {
        let s = self.s; let a = p + 2; let e = (a..s.len()).find(|&i| !(s[i].is_ascii_alphanumeric() || matches!(s[i], b'-' | b'_'))).unwrap_or(s.len()); let ok = s.at(a).is_ascii_alphabetic() || s.at(a) == b'_'; if ok && e >= s.len() || a >= s.len() { self.p = s.len(); return; } let t = &s[a..e]; if !ok || !(ws(s[e]) || matches!(s[e], b'?' | b'>')) || t.eq_ignore_ascii_case(b"xml") || t.eq_ignore_ascii_case(b"xml-stylesheet") { return self.bogus(p + 1); }
        let b = (e..s.len()).find(|&i| !ws(s[i])).unwrap_or(s.len()); let Some(z) = s.findc(b'>', b) else { self.p = s.len(); return }; let x = self.raw(b, if z > b && s[z - 1] == b'?' { z - 1 } else { z }); self.p = z + 1; self.note(x, Some(t));
    }
    fn run(&mut self) {
        let (s, n) = (self.s, self.s.len()); while self.p < n {
            let p = self.p; let mut e = p; loop { e = s.findc(b'<', e).unwrap_or(n); if e >= n || s.at(e + 1).is_ascii_alphabetic() || matches!(s.at(e + 1), b'!' | b'?') || (s.at(e + 1) == b'/' && e + 2 < n) { break; } e += 1; } if e > p { let x = self.span(p, e, 0); self.p = e; self.chars(x); continue; } if s[p + 1] != b'/' { self.skip_lf = false; }
            match s[p + 1] {
                b'!' if s[p..].starts_with(b"<!--") => { self.comment(p + 4); continue; }
                b'!' if s[p + 2..].get(..7).is_some_and(|t| t.eq_ignore_ascii_case(b"doctype")) => {
                    let e = s.findc(b'>', p + 9); self.p = e.map_or(n, |e| e + 1); if self.mode == Initial { let t = self.raw(p + 9, e.unwrap_or(n)); let t = self.val(t).to_vec(); let (name, a, b, bad) = doctype(&t); if !self.calm { self.d.n[self.root].kind |= quirks(&name, a.as_deref(), b.as_deref(), bad || e.is_none()); } let k = self.d.doctype(&name, &a.unwrap_or_default(), &b.unwrap_or_default()); let r = self.root; self.link(r, k, NONE); self.mode = Html; } continue;
                }
                b'!' if s[p..].starts_with(b"<![CDATA[") && self.alien(1) => { let e = s.find(b"]]>", p + 9); let x = self.text_of(p + 9, e.unwrap_or(n)); self.p = e.map_or(n, |e| e + 3); self.chars(x); continue; }
                b'!' => { self.bogus(p + 2); continue; } b'?' => { self.instruction(p); continue; } _ => {}
            }
            let close = s[p + 1] == b'/'; let q = p + 1 + close as usize; if !s[q].is_ascii_alphabetic() { if s[q] == b'>' { self.p = q + 1; } else { self.bogus(q); } continue; } self.skip_lf = false;
            let ne = (q..n).find(|&i| ws(s[i]) || matches!(s[i], b'>' | b'/')).unwrap_or(n); let (mut list, mut shut, mut i): (List, bool, usize) = (vec![], false, ne);
            loop {
                while i < n && (ws(s[i]) || s[i] == b'/') { shut = s[i] == b'/'; i += 1; } if i >= n { self.p = n; return self.finish(); } if s[i] == b'>' { i += 1; break; } shut = false; let b = i; i += 1; while i < n && !ws(s[i]) && !matches!(s[i], b'=' | b'>' | b'/') { i += 1; } let be = i;
                let (mut v0, mut v1) = (0, 0); let mut k = i; while k < n && ws(s[k]) { k += 1; } if s.at(k) == b'=' { i = k + 1; while i < n && ws(s[i]) { i += 1; } if matches!(s.at(i), b'"' | b'\'') { v0 = i + 1; let Some(e) = s.findc(s[i], v0) else { self.p = n; return self.finish() }; v1 = e; i = e + 1; } else { v0 = i; while i < n && !ws(s[i]) && s[i] != b'>' { i += 1; } v1 = i; } }
                if !close { let name = if self.odd && s[b..be].contains(&0) { let t = no_nul(&s[b..be]); self.d.name(&t) } else { self.d.name(&s[b..be]) }; if !list.iter().any(|a| a.0 == name) { let v = if v0 == v1 { Span::default() } else { self.span(v0, v1, 1) }; list.push((name, v)); } }
            }
            self.p = i; let t = if self.odd && s[q..ne].contains(&0) { let t = no_nul(&s[q..ne]); self.d.name(&t) } else if close { atom(&s[q..ne]) } else { self.d.name(&s[q..ne]) }; if close { if !std::mem::take(&mut self.drop) { self.end(t); } } else { self.start(t, list, shut); }
        } self.finish();
    }
    /// Texto sin signos que poner.
    fn text_of(&mut self, a: usize, b: usize) -> Span { if !self.s[a..b].contains(&b'\r') { return Span { o: a as u32 + self.off, l: (b - a) as u32 }; } let t = self.s[a..b].text().replace("\r\n", "\n").replace('\r', "\n"); self.d.store(t.as_bytes()) }
    /// Se ha acabado: un documento tiene siempre cabeza y cuerpo.
    fn finish(&mut self) {
        loop { match self.mode { Initial => { self.odd_doc(); self.mode = Html; } Html => self.root_el(vec![]), Head => { self.head = self.put(a!("head"), vec![]); self.mode = InHead; } InHead => { self.open.pop(); self.mode = After; } NoScript => { self.open.pop(); self.mode = InHead; } After => { self.body_el(); } _ if self.templated() => { self.pop_to(|x| is!(x, "template")); self.unmark(); self.tpl.pop(); self.reset(); } _ => return } }
    }
}
fn reader<'a>(d: &'a mut Dom, s: &'a [u8], off: u32, root: Id) -> Reader<'a> { Reader { s, off, d, root, ctx: NONE, p: 0, mode: Initial, open: vec![], fmt: vec![], tpl: vec![], head: NONE, form: NONE, foster: false, frames_ok: true, script: true, calm: false, skip_lf: false, drop: false, odd: s.iter().any(|c| matches!(c, 0 | b'\r')), ran: true, made: 0, url: "", base: None } }
/// Lee la página de un árbol vacío; da su dirección de referencia, si la cambia.
pub(super) fn page(d: &mut Dom, src: &[u8], url: &str) -> Option<String> { let mut r = reader(d, src, 0, DOC); (r.url, r.ran) = (url, false); r.p = if src.starts_with(b"\xEF\xBB\xBF") { 3 } else { 0 }; r.run(); r.base }
/// Documento suelto, como los de `DOMParser` y los marcos: vive en el mismo árbol, sin estar unido a nada. `script`: puede ejecutar guiones. `calm`: no lleva doctype porque no le hace falta (`srcdoc`).
pub fn document(d: &mut Dom, html: &[u8], script: bool, calm: bool) -> Id { let root = d.create(a!("#document"), 0); let off = d.store(html).o; let mut r = reader(d, html, off, root); (r.script, r.calm) = (script, calm); r.run(); d.ver += 1; root }
/// Lee un trozo para `doc` como si estuviera dentro de `ctx`, o de un `<body>`; da un nodo suelto que lo contiene.
pub fn fragment(d: &mut Dom, ctx: Id, doc: Id, html: &[u8]) -> Id {
    let (root, body) = (d.create(a!("html"), 0), d.create(a!("body"), 0)); let ctx = if ctx == NONE { body } else { ctx }; let off = d.store(html).o; let script = doc == DOC || d.guests.values().any(|&g| g == doc); let quirks = d.n[doc].kind & (QUIRKS | HALF); let form = d.up(ctx).find(|&n| is!(d.n[n].tag, "form") && !d.foreign(n)).unwrap_or(NONE); let t = if d.foreign(ctx) { 0 } else { d.n[ctx].tag }; let hold = d.create(a!("#document"), 0); d.n[hold].kind = quirks;
    let mut r = reader(d, html, off, hold); (r.ctx, r.form, r.calm, r.script) = (ctx, form, true, script); r.open.push(root); if is!(t, "template") { r.tpl.push(Template); } r.reset();
    let n = html.len(); let x = if is!(t, "title" | "textarea") { r.span(0, n, 2) } else if is!(t, "style" | "xmp" | "iframe" | "noembed" | "noframes" | "script" | "plaintext") || (script && is!(t, "noscript")) { r.raw(0, n) } else { r.run(); Span::default() }; r.text(x); d.release(hold); d.release(body); d.ver += 1; root
}

#[cfg(test)]
mod tests {
    use super::*;
    /// El árbol, escrito una línea por nodo, como en los ejemplos del estándar.
    fn draw(d: &mut Dom, n: Id, by: usize, o: &mut String) {
        let pad = "  ".repeat(by); let x = d.n[n].clone(); let data = d.data(n).text(); let line = if x.tag == 0 { match x.kind { DOCTYPE => { let k = d.odd_of(n).unwrap(); let (p, s) = (k.prefix.clone().unwrap(), k.ns.clone().unwrap()); if p.is_empty() && s.is_empty() { format!("<!DOCTYPE {}>", k.local) } else { format!("<!DOCTYPE {} \"{p}\" \"{s}\">", k.local) } } PI => format!("<?{} {data}?>", d.odd_of(n).unwrap().local), _ if x.fl & COMMENT != 0 => format!("<!-- {data} -->"), _ => format!("\"{data}\"") } } else { format!("<{}{}>", if x.fl & SVG != 0 { "svg " } else if x.kind == MATH { "math " } else { "" }, d.local_of(n)) };
        *o += &format!("| {pad}{line}\n"); let mut l: Vec<(String, String)> = d.attr_names(n).into_iter().map(|(k, a)| (match &a.ns { Some(_) => a.full().replace(':', " "), None => a.local.to_string() }, d.attr(n, k).text())).collect(); l.sort(); for (k, v) in l { *o += &format!("| {pad}  {k}=\"{v}\"\n"); }
        if x.tag != 0 && !d.foreign(n) && is!(x.tag, "template") { *o += &format!("| {pad}  content\n"); let c = d.content(n); for k in d.kids(c).collect::<Vec<_>>() { draw(d, k, by + 2, o); } } for k in d.kids(n).collect::<Vec<_>>() { draw(d, k, by + 1, o); }
    }
    fn tree(html: &str, ctx: Option<&str>, script: bool) -> String {
        let mut o = String::new(); let Some(c) = ctx else { if script { let mut d = parse(html.into(), "").dom; for k in d.kids(DOC).collect::<Vec<_>>() { draw(&mut d, k, 0, &mut o); } } else { let mut d = parse(vec![], "").dom; let r = document(&mut d, html.as_bytes(), false, false); for k in d.kids(r).collect::<Vec<_>>() { draw(&mut d, k, 0, &mut o); } } return o };
        let mut d = parse(b"<!DOCTYPE html>".to_vec(), "").dom; let (lang, t) = c.split_once(' ').unwrap_or(("", c)); let t = d.name(t.as_bytes()); let n = d.create(t, if lang == "svg" { SVG } else { 0 }); if lang == "math" { d.n[n].kind = MATH; } let doc = if script { DOC } else { let r = document(&mut d, b"<!DOCTYPE html>", false, false); r }; let r = fragment(&mut d, n, doc, html.as_bytes()); for k in d.kids(r).collect::<Vec<_>>() { draw(&mut d, k, 0, &mut o); } o
    }
    /// Pasa unos ejemplos; da cuántos hay y los que salen mal.
    fn check(s: &str) -> (usize, Vec<String>) {
        let (mut n, mut bad) = (0, vec![]); for t in format!("\n{s}").split("\n#data\n").skip(1) {
            let (data, rest) = t.split_once("\n#errors\n").or_else(|| t.strip_prefix("#errors\n").map(|r| ("", r))).unwrap(); let (head, tree_s) = rest.split_once("#document\n").unwrap(); let ctx = head.split_once("#document-fragment\n").map(|x| x.1.lines().next().unwrap()); let want = tree_s.split("\n#description").next().unwrap().trim_end_matches('\n'); let both = !head.contains("#script-off") && !head.contains("#script-on");
            for script in [true, false] { if !both && script == head.contains("#script-off") { continue; } n += 1; let data = data.to_string(); let (c, d2) = (ctx.map(str::to_string), data.clone()); let got = std::thread::Builder::new().stack_size(8 << 20).spawn(move || tree(&d2, c.as_deref(), script)).unwrap().join().unwrap_or("se rompe".into()); if got.trim_end_matches('\n') != want { bad.push(format!("--- {data:?} {ctx:?} guiones={script}\nsale:\n{got}debía:\n{want}\n")); } }
        } (n, bad)
    }
    /// Ejemplos propios, cada uno en una línea: lo escrito, y cómo queda al volver a escribirlo.
    #[test] fn lector_de_html() {
        let one = |s: &str, ctx: &str| { let mut d = parse(if ctx.is_empty() { s.into() } else { b"<!DOCTYPE html>".to_vec() }, "").dom; if ctx.is_empty() { return d.html_of(d.body, false).text(); } let t = d.name(ctx.as_bytes()); let n = d.create(t, 0); let f = fragment(&mut d, n, DOC, s.as_bytes()); d.html_of(f, false).text() };
        for (ctx, s, want) in [
            ("", "<b>uno<i>dos</b>tres</i>", "<b>uno<i>dos</i></b><i>tres</i>"), ("", "<a href=1>a<p>b<a href=2>c", "<a href=\"1\">a</a><p><a href=\"1\">b</a><a href=\"2\">c</a></p>"), ("", "<table>x<tr><td>1<td>2</table>y", "x<table><tbody><tr><td>1</td><td>2</td></tr></tbody></table>y"), ("", "<p>a<table><b>c</table>", "<p>a<b>c</b><table></table></p>"),
            ("", "<!doctype html><p>a<table><b>c</table>", "<p>a</p><b>c</b><table></table>"), ("", "<ul><li>a<li>b</ul><dl><dt>c<dd>d</dl>", "<ul><li>a</li><li>b</li></ul><dl><dt>c</dt><dd>d</dd></dl>"), ("", "<select><option>1<option>2<p>3</select>4", "<select><option>1</option><option>2<p>3</p></option></select>4"), ("", "a</p>b<br></br>c", "a<p></p>b<br><br>c"),
            ("", "<svg viewbox='0 0 1 1'><lineargradient/><foreignobject><p>x</p></svg>y", "<svg viewBox=\"0 0 1 1\"><linearGradient></linearGradient><foreignObject><p>x</p></foreignObject></svg>y"), ("", "<svg><g><p>x", "<svg><g></g></svg><p>x</p>"), ("", "<math><mi>a<b>c</b></mi></math>", "<math><mi>a<b>c</b></mi></math>"), ("", "<svg><![CDATA[a<b]]></svg><![CDATA[c]]>", "<svg>a&lt;b</svg><!--[CDATA[c]]-->"),
            ("", "&copy;&copy &notit;&notin;&#x80;&#0;&nada;<i title='a&copy=1&copy;2&amp'>", "©© ¬it;∉€\u{FFFD}&amp;nada;<i title=\"a&amp;copy=1©2&amp;\"></i>"), ("", "<p><!--a--!>b<!-->c<!--d", "<p><!--a-->b<!---->c<!--d--></p>"), ("", "x<?uno dos?>y<!z>", "x<?uno dos>y<!--z-->"), ("", "<pre>\n\na</pre><textarea>\nb&lt;</textarea>", "<pre>\na</pre><textarea>b&lt;</textarea>"),
            ("", "<body><script><!--<script></script>--></script>x<title>&amp;<b></title>", "<script><!--<script></script>--></script>x<title>&amp;&lt;b&gt;</title>"), ("", "<body><template><td>1</td></template><table><template>2</template></table>", "<template><td>1</td></template><table><template>2</template></table>"), ("", "<form><form><div></form>x</div>y", "<form><div>x</div></form>y"), ("", "<h1>a<h2>b</h3>c", "<h1>a</h1><h2>b</h2>c"),
            ("tr", "<td>1<td>2</tr>x", "<td>1</td><td>2x</td>"), ("table", "<td>1", "<tbody><tr><td>1</td></tr></tbody>"), ("select", "<input><option>1", "<option>1</option>"), ("textarea", "<b>&lt;", "&lt;b&gt;&lt;"), ("template", "<tr><td>1", "<tr><td>1</td></tr>"), ("html", "x", "<head></head><body>x</body>"), ("div", "</div><body>x</body>y", "xy"),
        ] { assert_eq!(one(s, ctx), want, "{s}"); }
        let d = parse(b"<frameset><frame src=a><noframes><p></noframes></frameset>".to_vec(), "").dom; assert_eq!(d.html_of(d.html, true).text(), "<html><head></head><frameset><frame src=\"a\"><noframes><p></noframes></frameset></html>"); assert_eq!(d.n[DOC].kind & QUIRKS, QUIRKS); assert_eq!(parse(b"<!DOCTYPE html>".to_vec(), "").dom.n[DOC].kind, 0);
        // hechos para hacer daño: se leen, y pronto
        let t = std::time::Instant::now(); for s in ["<div>".repeat(200_000), (0..3000).map(|i| format!("<b a={i}>")).collect::<String>() + &"<p>x".repeat(20_000), "<table>a<tr title='&amp;'>".repeat(20_000), "<a><p>".repeat(20_000), "<svg><desc>".repeat(50_000), "</p>".repeat(50_000), "<template>".repeat(50_000), "<!--".repeat(50_000), "&".repeat(200_000), "<select><option>".repeat(20_000)] { let d = parse(s.into_bytes(), "").dom; assert!(d.n.0.len() > 3); } assert!(t.elapsed().as_secs() < 60, "{:?}", t.elapsed());
    }
    /// Los que lleguen por la entrada, para comprobar los oficiales sin tenerlos aquí.
    #[test] #[ignore] fn ejemplos() { let mut b = vec![]; std::io::Read::read_to_end(&mut std::io::stdin(), &mut b).unwrap(); let (n, bad) = check(&b.text()); println!("{} de {n}", n - bad.len()); for x in bad.iter().take(std::env::var("K").ok().and_then(|k| k.parse().ok()).unwrap_or(4)) { println!("{x}"); } }
}
