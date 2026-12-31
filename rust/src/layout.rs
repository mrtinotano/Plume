//! Maquetación: construye las cajas y calcula su posición (bloques, líneas, floats, flex, grid, tablas, absolutos).
use crate::css::{self, AUTO, Al, Display, Env, Len, Pos, Style, Styles, Va, Wsp};
use crate::html::Dom;
use crate::moves::{FULL, Fx};
use crate::page::{Ctl, Images, Set, img_src};
use crate::paint::{Rect, font, inter};
use crate::shade;
use crate::svg;
use crate::util::*;
use crate::veil::Veil;
use crate::{a, each, is, sw};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ty { Block, Inline, Text, Img, Ctl, Br, Flex, Grid, Table, Rgroup, Row, Cell, Caption }
#[derive(Clone, Copy)]
pub struct Frag { pub x: f32, pub y: f32, pub w: f32, pub h: f32, pub b: Id, pub off: u32, pub len: u32, asc: f32, pub deco: bool }
pub struct Bx {
    pub node: Id, pub st: u32, pub parent: Id, pub first: Id, last: Id, pub next: Id,
    /// Caja de borde, relativa al padre.
    pub x: f32, pub y: f32, pub w: f32, pub h: f32,
    /// Márgenes, bordes y rellenos: arriba, derecha, abajo, izquierda.
    pub m: [f32; 4], pub bd: [f32; 4], pub p: [f32; 4],
    mb_out: f32, /** la altura de la caja madre con la que se midió, si se mide en % de ella */ cb: f32, def_h: f32, mn: f32, mx: f32, pub base: f32,
    /// Extensión visible, con los hijos que sobresalen.
    pub ov_t: f32, pub ov_b: f32,
    /// Caché: entradas de la última maquetación, y altura natural para el ancho `mw`.
    cw: f32, ch: f32, mw: f32, mh: f32,
    pub frags: Box<[Frag]>, /** el texto del documento del que sale, si es un trozo de texto */ pub src: Id, pub off: u32, pub len: u32, pub marker: i32, pub ty: Ty, pub inl: bool, pub anon: bool, pub blank: bool, oof: bool, flt: bool,
}
/// Resultado de maquetar una página.
#[derive(Default)]
pub struct Lay { pub b: Tree<Bx>, pub text: String, pub w: f32, pub h: f32, /** cómo se pintan las cajas transformadas o algo transparentes: sus medidas y su sitio son los de antes de transformarlas */ pub fx: Map<Id, Fx>, /** las que van por encima de todo, de abajo arriba */ pub tops: Vec<Id>, /** las que se recortan, se filtran o se mezclan */ pub veils: Map<Id, Veil>, /** deslizadores con el tirador más grande que ellos: hasta dónde llega */ wide: Map<Id, [f32; 4]>, /** cajas con más dentro de lo que cabe */ pub rolls: Map<Id, Roll>, /** lo que no se mueve con ellas aunque esté dentro: cuánto hay que devolverle */ loose: Map<Id, [f32; 2]>, /** trozos del texto que van resaltados, en orden: desde dónde, hasta dónde y de qué color; y el que ha seleccionado la persona */ pub marks: Vec<(u32, u32, u32)>, pub mark: Option<(u32, u32, u32)>, /** caja de cada nodo, cuando alguien pregunta */ ix: std::cell::OnceCell<Vec<Id>> }
impl Lay { /** Si otro trozo de ese párrafo empieza justo ahí. */ pub fn starts(&self, b: Id, off: u32) -> bool { let mut q = b; while q != NONE && self.b[q].frags.is_empty() { q = self.b[q].parent; } q != NONE && self.b[q].frags.iter().any(|f| f.off == off && !f.deco) }
    pub fn bytes(&self) -> usize { self.b.0.capacity() * size_of::<Bx>() + self.text.capacity() + self.b.0.iter().map(|k| k.frags.len() * size_of::<Frag>()).sum::<usize>() } }
/// Una caja con desplazamiento propio: cuánto lleva, cuánto mide lo de dentro, cuánto se ve, y si se mueve a mano a lo ancho y a lo alto.
#[derive(Clone, Copy)]
pub struct Roll { pub at: [f32; 2], pub full: [f32; 2], pub size: [f32; 2], pub can: [bool; 2] }
impl Roll {
    /// Lo que se ve de la barra de arriba abajo: dónde empieza y cuánto mide. Nada si no hay adónde ir.
    pub fn thumb(&self, s: f32) -> Option<(f32, f32)> { let (h, f) = (self.size[1], self.full[1]); if !self.can[1] || f <= h { return None; } let long = (h * h / f).max(24. * s).min(h); Some(((h - long) * (self.at[1] / (f - h)).clamp(0., 1.), long)) }
}
const ROOT: Id = 0;

#[derive(Clone, Copy)]
struct Fl { l: f32, r: f32, t: f32, b: f32, left: bool }
#[derive(Default)]
struct Floats(Vec<Fl>);
impl Floats {
    fn edges(&self, y: f32, h: f32, l: &mut f32, r: &mut f32) { for f in &self.0 { if f.b > y + 0.01 && f.t < y + h.max(1.) { if f.left { *l = l.max(f.r); } else { *r = r.min(f.l); } } } }
    fn next_bottom(&self, y: f32) -> Option<f32> { self.0.iter().filter(|f| f.b > y + 0.01).map(|f| f.b).reduce(f32::min) }
    fn clear(&self, which: u8, y: f32) -> f32 { self.0.iter().filter(|f| which & if f.left { 1 } else { 2 } != 0).fold(y, |y, f| y.max(f.b)) }
    fn bottom(&self) -> f32 { self.0.iter().fold(0., |b, f| b.max(f.b)) }
}
fn fx_of(c: &Env, strs: &Strs, s: &Style, k: &Bx) -> Option<Fx> { if s.op >= 1. && s.tr.is_empty() { return None; } let f = Fx::of(c, strs, s, (k.w, k.h))?; if k.ty == Ty::Inline { Some(f.flat()).filter(|f| f.op < 1.) } else { Some(f) } }
fn veil_of(c: &Env, strs: &Strs, s: &Style, k: &Bx) -> Option<Veil> { if k.anon || matches!(k.ty, Ty::Inline | Ty::Text) { None } else { crate::veil::of(c, strs, s, k.w, k.h) } }
/// Entre qué alturas queda, una vez transformado, lo que iba de `t` a `b` en una caja.
fn tall(f: Option<&Fx>, t: f32, b: f32) -> (f32, f32) { match f { None => (t, b), Some(f) => if let Some((_, y)) = f.slide() { (t + y, b + y) } else if f.m[1] == 0. { let (t, b) = (f.m[3] * t + f.m[5], f.m[3] * b + f.m[5]); (t.min(b), t.max(b)) } else { (-1e9, 1e9) } } }
fn collapse(x: f32, y: f32) -> f32 { if x >= 0. && y >= 0. { x.max(y) } else if x < 0. && y < 0. { x.min(y) } else { x + y } }

// ---------- árbol de cajas ----------
struct Builder<'a> { /** lo que se está poniendo por encima de todo */ on: Id, d: &'a Dom, gone: &'a Set, sty: &'a mut Styles, b: Tree<Bx>, text: String, anon: Map<u32, u32> }
impl Builder<'_> {
    fn st(&self, b: Id) -> &Style { &self.sty.v[self.b[b].st as usize] }
    fn mk(&mut self, node: Id, st: u32, ty: Ty, inl: bool) -> Id {
        let s = &self.sty.v[st as usize]; let oof = ty != Ty::Text && matches!(s.pos, Pos::Absolute | Pos::Fixed); let flt = ty != Ty::Text && !oof && s.flt != 0;
        self.b.add(Bx { node, st, parent: NONE, first: NONE, last: NONE, next: NONE, x: 0., y: 0., w: 0., h: 0., m: [0.; 4], bd: [0.; 4], p: [0.; 4], mb_out: 0., cb: -1., def_h: -1., mn: -1., mx: -1., base: -1., ov_t: 0., ov_b: 0., cw: -1., ch: -1., mw: -1., mh: 0., frags: Box::default(), src: NONE, off: 0, len: 0, marker: 0, ty, inl, anon: false, blank: false, oof, flt })
    }
    fn anon_style(&mut self, st: u32) -> u32 {
        if let Some(&s) = self.anon.get(&st) { return s; }
        let s = Style { display: Display::Block, ..Style::inherit(&self.sty.v[st as usize]) }; self.sty.v.push(s); let r = self.sty.v.len() as u32 - 1; self.anon.insert(st, r); r
    }
    fn anon(&mut self, p: Id, ty: Ty) -> Id { let st = self.anon_style(self.b[p].st); let b = self.mk(self.b[p].node, st, ty, false); let x = &mut self.b[b]; x.anon = true; x.oof = false; x.flt = false; b }
    fn add(&mut self, p: Id, c: Id) { self.b[c].parent = p; self.b[c].next = NONE; let l = self.b[p].last; if l != NONE { self.b[l].next = c; } else { self.b[p].first = c; } self.b[p].last = c; }
    fn add_text(&mut self, p: Id, t: &[u8], st: u32, n: Id) {
        let s = &self.sty.v[st as usize].i; if t.is_empty() { return; }
        let (off, pre) = (self.text.len(), s.wsp.keeps()); let o = &mut self.text; let (mut blank, mut col, mut prev) = (true, 0, '\0');
        for c in String::from_utf8_lossy(t).chars() {
            if !matches!(c, ' ' | '\n' | '\t' | '\r' | '\x0C') {
                if c < ' ' || matches!(c, '\u{AD}' | '\u{200B}' | '\u{FEFF}') { continue; }   // invisibles
                blank = false; col += 1;
                match s.transform { 1 => o.extend(c.to_uppercase()), 2 => o.extend(c.to_lowercase()), 3 if !prev.is_alphanumeric() && prev != '\'' && prev != '’' => o.extend(c.to_uppercase()), _ => o.push(c) }
                prev = c; continue;
            }
            prev = c;
            if pre { match c { '\n' => { o.push(c); col = 0; } '\t' => loop { o.push(' '); col += 1; if col % 8 == 0 { break; } }, '\r' => {} _ => { o.push(' '); col += 1; } } }
            else if s.wsp == Wsp::PreLine && c == '\n' { while o.len() > off && o.ends_with(' ') { o.pop(); } o.push(c); }
            else if o.len() == off || !o.ends_with([' ', '\n']) { o.push(' '); }
        }
        let len = self.text.len() - off; if len == 0 { return; }
        let b = self.mk(n, st, Ty::Text, true); let x = &mut self.b[b]; x.off = off as u32; x.len = len as u32; x.blank = blank && !pre; self.add(p, b);
    }
    fn list_index(&self, n: Id) -> i32 {
        let d = self.d; if d.has(n, a!("value")) { return numd(d.attr(n, a!("value")), 0.) as i32; }
        let (mut k, mut p) = (1, d.n[n].prev);
        while p != NONE { if d.n[p].tag == d.n[n].tag { if d.has(p, a!("value")) { k += numd(d.attr(p, a!("value")), 0.) as i32; break; } k += 1; } p = d.n[p].prev; }
        k + numd(d.attr(d.n[n].parent, a!("start")), 1.) as i32 - 1
    }
    fn pseudo(&mut self, p: Id, n: Id, st: u32) {
        if st == NONE { return; } let s = &self.sty.v[st as usize]; let (dsp, oof, content) = (s.display, matches!(s.pos, Pos::Absolute | Pos::Fixed) || s.flt != 0, self.sty.strs.get(s.content).to_vec());
        let content = if !content.contains(&1) { content } else { let mut o = vec![]; for (i, t) in content.split(|&c| c == 1 || c == 2).enumerate() { o.extend_from_slice(if i % 2 == 1 { self.d.attr(n, atom(t)) } else { t }); } o };   // `attr(…)` va entre un 1 y un 2
        let (mut ty, mut inl) = (match dsp { Display::Inline => Ty::Inline, Display::Flex | Display::InlineFlex => Ty::Flex, _ => Ty::Block }, matches!(dsp, Display::Inline | Display::InlineBlock | Display::InlineFlex)); if oof { inl = false; ty = Ty::Block; }
        let b = self.mk(n, st, ty, inl); self.add(p, b); self.add_text(b, &content, st, n);
    }
    /// Lo que va por encima de todo cuelga de la página entera, esté donde esté: nada de alrededor lo recorta ni lo mueve.
    fn over_all(&mut self, root: Id) -> Vec<Id> {
        let (d, mut o) = (self.d, vec![]); for &(n, _) in &d.tops { if self.on == n || !d.lifted(n) { continue; } let Some(&[.., back]) = self.sty.of.get(n as usize) else { continue }; self.on = n; let k = self.b.0.len(); self.build(n, root); if self.b.0.len() == k { continue; }
            if back != NONE && self.sty.v[back as usize].display != Display::None { let b = self.mk(n, back, Ty::Block, false); self.add(root, b); o.push(b); } o.push(k as Id); } self.on = NONE; o
    }
    fn build(&mut self, n: Id, p: Id) {
        let d = self.d; let [st, before, after, _] = self.sty.of[n as usize]; if st == NONE || (!d.tops.is_empty() && self.on != n && d.lifted(n)) { return; }
        if d.n[n].tag == 0 { let was = self.b.0.len(); self.add_text(p, d.text(n), st, d.n[n].parent); if self.b.0.len() > was { self.b.0[was].src = n; } return; }
        if self.gone.contains(&n) { return; }   // descarga bloqueada: sin hueco
        let s = &self.sty.v[st as usize]; let (dsp, out, list) = (s.display, s.flt != 0 || matches!(s.pos, Pos::Absolute | Pos::Fixed), s.i.list); use Display as D;
        let (mut ty, mut inl) = match dsp {
            D::None => return, D::Contents => { for c in d.flat(n) { self.build(c, p); } return; }
            D::Inline => (Ty::Inline, true), D::InlineBlock => (Ty::Block, true), D::Block | D::ListItem => (Ty::Block, false), D::Flex => (Ty::Flex, false), D::InlineFlex => (Ty::Flex, true), D::Grid => (Ty::Grid, false), D::InlineGrid => (Ty::Grid, true),
            D::Table => (Ty::Table, false), D::InlineTable => (Ty::Table, true), D::RowGroup => (Ty::Rgroup, false), D::Row => (Ty::Row, false), D::Cell => (Ty::Cell, false), D::Caption => (Ty::Caption, false),
        };
        let mut leaf = false; let guest = d.guest(n); if guest.is_some() { ty = Ty::Block; } else {
        sw!(d.n[n].tag; "br" => { ty = Ty::Br; inl = true; leaf = true; }, "wbr" => return, "img" | "svg" | "video" | "audio" | "canvas" | "iframe" | "embed" => { ty = Ty::Img; leaf = true; }, "input" | "select" | "textarea" => if d.listy(n) { if ty == Ty::Inline { ty = Ty::Block; } } else if s.plain && (before != NONE || after != NONE) && matches!(d.attr(n, a!("type")).to_ascii_lowercase().as_slice(), b"checkbox" | b"radio") { if ty == Ty::Inline { ty = Ty::Block; } } else { ty = Ty::Ctl; leaf = true; }, _ => {}); }   // la casilla que dibuja la propia página con `::before` es una caja como otra
        if out { inl = false; if ty == Ty::Inline { ty = Ty::Block; } }
        let b = self.mk(n, st, ty, inl); self.add(p, b);
        let fold = is!(d.n[n].tag, "summary"); if dsp == D::ListItem && list > 0 && !fold { self.b[b].marker = if list >= 4 { self.list_index(n) } else { 1 }; }
        if leaf { return; }
        if !(fold && before != NONE && (list == 0 || !matches!(dsp, D::Block | D::ListItem)) && matches!(self.sty.strs.get(self.sty.v[before as usize].content), [0xE2, 0x96, 0xB8 | 0xBE, 0xC2, 0xA0])) { self.pseudo(b, n, before); }   // la flecha de siempre de un desplegable solo sale si la página no la ha quitado ni lo coloca a su manera
        for c in d.flat(guest.unwrap_or(n)) { self.build(c, b); } self.pseudo(b, n, after); self.fixup(b);
    }
    fn wrap(&mut self, b: Id, ty: Ty, run: &mut Vec<Id>, out: &mut Vec<Id>) {
        let kids = std::mem::take(run); let mut away = vec![]; if kids.iter().all(|&k| { let x = &self.b[k]; if x.oof { away.push(k); } x.oof || (x.ty == Ty::Text && x.blank) }) { out.append(&mut away); return; }
        let x = self.anon(b, ty); let mut t = x; if ty == Ty::Row { t = self.anon(b, Ty::Cell); self.add(x, t); }
        for k in kids { self.add(t, k); } if ty == Ty::Table { self.fixup(x); } out.push(x);
    }
    fn rebuild(&mut self, b: Id, kids: Vec<Id>) { self.b[b].first = NONE; self.b[b].last = NONE; for k in kids { self.add(b, k); } }
    /// Deja cada contenedor con hijos homogéneos: todo bloques o todo línea.
    fn fixup(&mut self, b: Id) {
        let (mut kids, mut block, mut inl) = (vec![], false, false);
        each!(self.b, b, c, { kids.push(c); let x = &self.b[c]; if x.oof || x.flt { continue; } if x.inl { inl = true; } else { block = true; } });
        if self.b[b].ty == Ty::Inline { if !block { return; } self.b[b].ty = Ty::Block; self.b[b].inl = false; }   // límite: un bloque dentro de un inline convierte al inline en bloque
        let (mut out, mut run) = (vec![], vec![]);
        match self.b[b].ty {
            Ty::Flex | Ty::Grid => {
                for c in kids { if matches!(self.b[c].ty, Ty::Text | Ty::Br) { run.push(c); continue; } self.wrap(b, Ty::Block, &mut run, &mut out); let x = &mut self.b[c]; if x.ty == Ty::Inline { x.ty = Ty::Block; } x.inl = false; out.push(c); }
                self.wrap(b, Ty::Block, &mut run, &mut out); self.rebuild(b, out); return;
            }
            Ty::Table | Ty::Rgroup => {
                let mut cells: Vec<Id> = vec![]; fn close(z: &mut Builder, b: Id, cells: &mut Vec<Id>, out: &mut Vec<Id>) { if !cells.is_empty() { let r = z.anon(b, Ty::Row); for x in cells.drain(..) { z.add(r, x); } out.push(r); } }
                for c in kids { match self.b[c].ty { Ty::Rgroup | Ty::Row | Ty::Caption => { self.wrap(b, Ty::Row, &mut run, &mut out); close(self, b, &mut cells, &mut out); out.push(c); } Ty::Cell => { self.wrap(b, Ty::Row, &mut run, &mut out); cells.push(c); } _ => { close(self, b, &mut cells, &mut out); run.push(c); } } }
                self.wrap(b, Ty::Row, &mut run, &mut out); close(self, b, &mut cells, &mut out); self.rebuild(b, out); return;
            }
            Ty::Row => { for c in kids { if self.b[c].ty == Ty::Cell { self.wrap(b, Ty::Cell, &mut run, &mut out); out.push(c); } else { run.push(c); } } self.wrap(b, Ty::Cell, &mut run, &mut out); self.rebuild(b, out); return; }
            _ => {}
        }
        // Celdas o filas sueltas fuera de una tabla
        let loose = |t: Ty| matches!(t, Ty::Cell | Ty::Row | Ty::Rgroup);
        if kids.iter().any(|&c| loose(self.b[c].ty)) {
            for c in kids { let x = &self.b[c]; if loose(x.ty) || (!run.is_empty() && x.ty == Ty::Text && x.blank) { run.push(c); } else { self.wrap(b, Ty::Table, &mut run, &mut out); out.push(c); } }
            self.wrap(b, Ty::Table, &mut run, &mut out); kids = std::mem::take(&mut out); block = true;
        }
        if !block { return; } if !inl { self.rebuild(b, kids); return; }
        for c in kids { let x = &self.b[c]; if x.inl || (!run.is_empty() && (x.flt || x.oof)) { run.push(c); } else { self.wrap(b, Ty::Block, &mut run, &mut out); out.push(c); } }
        self.wrap(b, Ty::Block, &mut run, &mut out); self.rebuild(b, out);
    }
}

// ---------- medidas ----------
struct L<'a> { d: &'a Dom, st: &'a [Style], strs: &'a Strs, of: &'a [crate::css::Four], ctls: &'a Map<Id, Ctl>, im: &'a mut Images, b: Tree<Bx>, t: &'a str, env: Env, doc_w: f32, doc_h: f32, /** lo que lo mueven sus antepasados al pintarse */ off: (f32, f32), fx: Map<Id, Fx>, veils: Map<Id, Veil>, wide: Map<Id, [f32; 4]>, auto_fit: bool, /** nombres de las líneas de la rejilla que se está leyendo */ lines: Vec<(Atom, usize)>, /** lo que a cada rejilla «subgrid» le impone la de fuera, y lo que miden de suyo sus filas */ sub: Map<Id, Sub>, subrows: Map<Id, Vec<f32>> }
/// Acumulador de anchuras de una línea.
struct Im { cur: f32, word: f32, mn: f32, mx: f32, sp: bool }
impl Im { fn brk(&mut self) { self.mn = self.mn.max(self.word); self.word = 0.; } fn line(&mut self) { self.brk(); self.mx = self.mx.max(self.cur); self.cur = 0.; self.sp = true; } }
#[derive(Clone, Copy)]
struct Track { fixed: Option<f32>, fr: f32, mn: f32, mx: f32, size: f32, min_zero: bool, /** cómo se ciñe a lo de dentro: 0 `auto` (y se estira si sobra), 1 `min-content`, 2 `max-content`, 3 hasta su tope */ hug: u8, /** tope de `fit-content(…)` */ lim: f32 }
const TRACK: Track = Track { fixed: None, fr: 0., mn: 0., mx: 0., size: 0., min_zero: false, hug: 0, lim: f32::INFINITY };
#[derive(Clone, Copy)]
struct Pl { b: Id, c: usize, r: usize, cs: usize, rs: usize }
/// Lo que una rejilla recibe de la de fuera si es `subgrid`: cuántas columnas y filas (0: las suyas), cuánto miden (nada: aún no se sabe), con qué huecos y cómo se llaman las líneas.
#[derive(Default, Clone)] struct Sub { nc: usize, w: Vec<f32>, gc: f32, in_c: Vec<(Atom, usize)>, nr: usize, h: Vec<f32>, gr: f32, in_r: Vec<(Atom, usize)> }
/// Una rejilla con cada cosa ya en su sitio, sin medidas.
struct Plan { cols: Vec<Track>, rows: Vec<Track>, gi: Vec<Pl>, in_c: Vec<(Atom, usize)>, in_r: Vec<(Atom, usize)> }
#[derive(Clone, Copy)]
struct Gi { b: Id, c: Option<usize>, r: Option<usize>, cs: usize, rs: usize }
struct CellAt { b: Id, r: usize, c: usize, rs: usize, cs: usize }
#[derive(Default)]
struct Tab { rows: Vec<Id>, caps: Vec<Id>, cells: Vec<CellAt>, cmin: Vec<f32>, cmax: Vec<f32>, cpct: Vec<f32>, fix: Vec<bool>, sp: f32, osp: f32, sp_v: f32, osp_v: f32 }
struct Line<'f> { b: Id, fc: &'f mut Floats, ox: f32, oy: f32, cx: f32, cw: f32, y: f32, l: f32, r: f32, x: f32, end: f32, space: bool, brk: Option<usize>, brk_x: f32, brk_end: f32, fresh: bool, cur: Vec<Frag>, out: Vec<Frag>, /** inlines abiertos y su adorno en `cur` */ open: Vec<(Id, Option<usize>)>, floats: Vec<Id>, first_base: f32, /** líneas hechas */ n: u32, /** esta es la última */ last: bool, /** altura y trozos en los que se corta el texto */ stop: Option<(f32, usize)> }
struct Item { b: Id, base: f32, size: f32, mn: f32, mx: f32, mm: f32, frozen: bool, nh: f32 }

fn piece(b: Id, off: usize, len: usize) -> Frag { Frag { x: 0., y: 0., w: 0., h: 0., b, off: off as u32, len: len as u32, asc: 0., deco: false } }
fn deco_frag(b: Id, x: f32) -> Frag { Frag { x, w: -1., deco: true, ..piece(b, 0, 0) } }
pub fn line_height(s: &Style, f: &crate::paint::Font) -> f32 { match s.i.lh_kind { 1 => s.i.line_h * s.i.font_px, 2 => s.i.line_h, _ => (f.asc + f.desc + f.gap) as f32 } }
fn cjk(c: char) -> bool { matches!(c, '\u{2E80}'..='\u{9FFF}' | '\u{F900}'..='\u{FAFF}' | '\u{FF00}'..='\u{FF60}' | '\u{20000}'..='\u{3FFFF}') }
fn word_end(t: &str, i: usize) -> usize {
    let mut it = t[i..].char_indices().peekable();
    while let Some((o, c)) = it.next() {
        if c == ' ' || c == '\n' || (o > 0 && cjk(c)) { return i + o; }
        if cjk(c) || c == '–' || c == '—' || (c == '-' && o > 0 && it.peek().is_some_and(|n| n.1.is_alphabetic())) { return i + o + c.len_utf8(); }
    }
    t.len()
}
fn distribute(al: Al, free: f32, n: usize) -> (f32, f32) {
    let n = n as f32; if free <= 0. && matches!(al, Al::Between | Al::Around | Al::Evenly) { return (0., 0.); }
    match al { Al::End => (free, 0.), Al::Center => (free / 2., 0.), Al::Between if n > 1. => (0., free / (n - 1.)), Al::Around => (free / n / 2., free / n), Al::Evenly => (free / (n + 1.), free / (n + 1.)), _ => (0., 0.) }
}
fn autos(m: &[Len; 4], i: usize) -> bool { !m[i].set() }

impl<'a> L<'a> {
    fn s(&self, b: Id) -> &'a Style { &self.st[self.b[b].st as usize] }
    fn txt(&self, b: Id) -> &'a str { let x = &self.b[b]; &self.t[x.off as usize..(x.off + x.len) as usize] }
    fn inline_kids(&self, b: Id) -> bool { let mut c = self.b[b].first; while c != NONE { let x = &self.b[c]; if !x.oof && !x.flt { return x.inl; } c = x.next; } false }
    fn hpb(&self, b: Id) -> f32 { let x = &self.b[b]; x.bd[1] + x.bd[3] + x.p[1] + x.p[3] }
    fn vpb(&self, b: Id) -> f32 { let x = &self.b[b]; x.bd[0] + x.bd[2] + x.p[0] + x.p[2] }
    fn mh(&self, b: Id) -> f32 { let m = &self.b[b].m; m[1] + m[3] }
    fn mv(&self, b: Id) -> f32 { let m = &self.b[b].m; m[0] + m[2] }
    fn edges(&mut self, b: Id, cbw: f32) {
        let s = self.s(b); let x = &mut self.b[b]; let (row, cell) = (matches!(x.ty, Ty::Rgroup | Ty::Row), x.ty == Ty::Cell);
        for i in 0..4 { x.m[i] = if s.m[i].set() && !row && !cell { s.m[i].at(cbw) } else { 0. }; x.p[i] = if row { 0. } else { s.p[i].at(cbw).max(0.) }; x.bd[i] = if row { 0. } else { s.bw[i] }; }
    }
    fn cb_def_h(&self, b: Id) -> f32 { let mut p = self.b[b].parent; while p != NONE { let x = &self.b[p]; if x.ty != Ty::Inline && !x.anon { return x.def_h; } p = x.parent; } -1. }
    fn outer(&self, b: Id, v: f32, edge: f32) -> f32 { if self.s(b).border_box { v.max(edge) } else { v + edge }.max(0.) }
    fn outer_w(&self, b: Id, l: Len, cbw: f32) -> f32 { self.outer(b, l.at(cbw), self.hpb(b)) }
    fn outer_h(&self, b: Id, l: Len, cbh: f32) -> f32 { self.outer(b, l.at(cbh), self.vpb(b)) }
    fn clamp_w(&mut self, b: Id, mut w: f32, cbw: f32) -> f32 {
        let s = self.s(b); if s.max_w.k != 0 { w = w.min(self.kw(b, s.max_w, cbw)); } if s.min_w.k != 0 { w = w.max(self.kw(b, s.min_w, cbw)); } w
    }
    fn kw(&mut self, b: Id, l: Len, cbw: f32) -> f32 { if l.set() { return self.outer_w(b, l, cbw); } if matches!(self.b[b].ty, Ty::Img | Ty::Ctl) { return self.intrinsic(b).0 + self.hpb(b); } self.minmax(b); let x = &self.b[b]; match l.k { 2 => x.mn, 3 => x.mx, _ => x.mn.max(x.mx.min(cbw)) } }
    /// Altura indicada en el CSS, si se puede calcular ya.
    fn def(&self, b: Id, l: Len) -> Option<f32> { if !l.set() { return None; } let cb = self.cb_def_h(b); (l.pct == 0. || cb >= 0.).then(|| self.outer_h(b, l, cb)) }
    fn clamp_h(&self, b: Id, mut h: f32) -> f32 { let s = self.s(b); if let Some(v) = self.def(b, s.max_h) { h = h.min(v); } if let Some(v) = self.def(b, s.min_h) { h = h.max(v); } h }
    fn spec_h(&self, b: Id) -> f32 { self.def(b, self.s(b).h).unwrap_or(-1.) }

    /// Dónde se apoya un control en la línea: en su texto si lo tiene, o en su borde de abajo.
    fn ctl_base(&self, b: Id) -> f32 {
        let (k, d) = (&self.b[b], self.d); if k.ty != Ty::Ctl { return -1.; } let t = if is!(d.n[k.node].tag, "input") { atom(d.attr(k.node, a!("type"))) } else { d.n[k.node].tag }; if is!(t, "range") { return k.h; } if is!(t, "checkbox" | "radio" | "image" | "color" | "textarea") { return -1.; }
        let f = font(self.s(b)); let (t, o) = (k.bd[0] + k.p[0], k.bd[2] + k.p[2]); t + (k.h - t - o + (f.asc - f.desc) as f32) / 2.
    }
    /// Cómo quiere la página el carril y el tirador de un deslizador.
    fn pieces(&self, n: Id) -> [Option<&'a Style>; 2] { [1, 2].map(|k| self.st.get(self.of[n as usize][k] as usize)) }
    /// Hasta dónde llega un deslizador con el tirador más grande que su caja.
    fn over(&self, b: Id) -> Option<[f32; 4]> {
        let k = &self.b[b]; let s = self.s(b); if s.clip || !crate::dial::is(self.d, k.node) { return None; } let (l, t) = (k.bd[3] + k.p[3], k.bd[0] + k.p[0]); let size = [k.w - l - k.bd[1] - k.p[1], k.h - t - k.bd[2] - k.p[2]]; let mut q = [0., 0., k.w, k.h];
        for at in [0., 1.] { let [x, y, w, h] = crate::dial::parts(s, self.pieces(k.node), at, size, self.env.s).thumb; q = [q[0].min(x + l), q[1].min(y + t), q[2].max(x + l + w), q[3].max(y + t + h)]; } (q != [0., 0., k.w, k.h]).then(|| [q[0], q[1], q[2] - q[0], q[3] - q[1]])
    }
    /// Tamaño natural del contenido de imágenes y controles.
    fn intrinsic(&mut self, b: Id) -> (f32, f32) {
        let (d, n, st, s) = (self.d, self.b[b].node, self.s(b), self.env.s); let f = font(st); let (em, lh) = (st.i.font_px, line_height(st, &f)); let at = |k: Atom, def: f32| numd(d.attr(n, k), def);
        if self.b[b].ty == Ty::Img {
            return sw!(d.n[n].tag;
                "img" => {
                    let Some(im) = self.im.get(img_src(d, n)) else { return (0., 0.) }; if im.w > 0 { return (im.w as f32 * s, im.h as f32 * s); }
                    let alt = d.attr(n, a!("alt")); if !alt.is_empty() && im.failed() { (f.width(&alt.cut(0, 80).text()), lh) } else { (0., 0.) }
                },
                "svg" => {   // lo que digan sus atributos y, si falta alguno, las proporciones de su recuadro
                    let v = svg::view_box(d.attr(n, a!("viewbox"))).map(|v| (v[2] * s, v[3] * s)); let own = |k: Atom| { let t = d.attr(n, k); let t = t.strip_suffix(b"px").unwrap_or(t); t.last().filter(|c| c.is_ascii_digit()).and_then(|_| num(t)).filter(|v| *v > 0.).map(|v| v * s) };
                    match (own(a!("width")), own(a!("height")), v) { (Some(w), Some(h), _) => (w, h), (Some(w), _, Some(v)) if v.0 > 0. => (w, w * v.1 / v.0), (_, Some(h), Some(v)) if v.1 > 0. => (h * v.0 / v.1, h), (w, h, None) => (w.unwrap_or(300. * s), h.unwrap_or(150. * s)), (.., Some(v)) => v }
                },
                "video" => { if let Some(m) = self.im.av.get(&n).filter(|m| m.size.0 > 0) { return (m.size.0 as f32 * s, m.size.1 as f32 * s); } self.im.get(d.attr(n, a!("poster"))).filter(|i| i.w > 0).map_or((300. * s, 150. * s), |i| (i.w as f32 * s, i.h as f32 * s)) }, "audio" => (300. * s, crate::media::BAR * s),
                "canvas" => (at(a!("width"), 300.).trunc() * s, at(a!("height"), 150.).trunc() * s), _ => (300. * s, 150. * s));
        }
        let tag = d.n[n].tag; let wide = |t: &str| f.width(t);
        if is!(tag, "textarea") { return (at(a!("cols"), 20.) * em * 0.55, lh * at(a!("rows"), 2.)); }
        if is!(tag, "select") { let w = d.options(n).iter().map(|&o| wide(d.text_of(o).text().trim())).fold(0., f32::max); let r = at(a!("size"), 0.); return (w + 18. * s, if r > 1. { lh * r } else { lh }); }
        sw!(atom(d.attr(n, a!("type")));
            "file" => (wide(&crate::paint::pick()) + em * 1.6 + wide(&crate::paint::picked(self.ctls.get(&n))), lh + em * 0.4), "checkbox" | "radio" => (13. * s, 13. * s), "submit" | "button" | "reset" => (self.ctls.get(&n).map_or(0., |c| wide(&c.value)), lh), "image" => (40. * s, lh), "range" => crate::dial::natural(st, self.pieces(n), s), "color" => (44. * s, lh), "date" | "datetime-local" | "month" | "week" | "time" => (crate::dates::kind(atom(d.attr(n, a!("type")))).map_or(0., |k| wide(&crate::dates::model(k))) + 30. * s, lh),
            _ => (at(a!("size"), 20.).max(1.) * em * 0.55, lh))
    }
    /// Un dibujo SVG que solo dice sus proporciones ocupa todo el ancho que haya; en una fila flexible, el de su recuadro.
    fn fills(&self, b: Id) -> bool { let n = self.b[b].node; let p = self.b[b].parent; is!(self.d.n[n].tag, "svg") && self.d.has(n, a!("viewbox")) && !self.d.has(n, a!("width")) && !self.d.has(n, a!("height")) && !self.b[b].oof && self.s(b).flt == 0 && (p == NONE || !matches!(self.s(p).display, Display::Flex | Display::InlineFlex | Display::Grid | Display::InlineGrid)) }
    fn size_replaced(&mut self, b: Id, cbw: f32) {
        let s = self.s(b); let (iw, ih) = self.intrinsic(b); let (hx, vx, img, n, d) = (self.hpb(b), self.vpb(b), self.b[b].ty == Ty::Img, self.b[b].node, self.d);
        let mut ratio = if s.aspect > 0. { 1. / s.aspect } else if img && iw > 0. { ih / iw } else { 0. };
        if img && iw == 0. && is!(d.n[n].tag, "img") { let (aw, ah) = (numd(d.attr(n, a!("width")), 0.), numd(d.attr(n, a!("height")), 0.)); if aw > 0. && ah > 0. { ratio = ah / aw; } }
        let sh = self.spec_h(b); let mut w = if s.w.set() { self.outer_w(b, s.w, cbw) } else if sh >= 0. && ratio > 0. { (sh - vx) / ratio + hx } else if ratio > 0. && !s.h.set() && self.fills(b) { cbw - self.mh(b) } else { iw + hx };
        w = self.clamp_w(b, w, cbw).max(hx); let h = if sh >= 0. { sh } else if img && ratio > 0. { (w - hx) * ratio + vx } else { ih + vx };
        let h2 = self.clamp_h(b, h); if h2 != h && img && ratio > 0. && !s.w.set() { w = self.clamp_w(b, (h2 - vx) / ratio + hx, cbw); }
        self.b[b].w = w; self.b[b].h = h2;
    }

    // Anchuras mínima y máxima del contenido (caja de borde), en caché.
    fn inline_minmax(&mut self, b: Id, m: &mut Im) {
        each!(self.b, b, c, {
            if self.b[c].oof { continue; } let s = self.s(c);
            match self.b[c].ty {
                Ty::Br => { m.line(); continue; }
                Ty::Text => {
                    let (f, t, wrap) = (font(s), self.txt(c), s.i.wsp.wraps()); let mut i = 0;
                    while i < t.len() {
                        match t.as_bytes()[i] {
                            b'\n' => { m.line(); i += 1; }
                            b' ' => { if !m.sp || s.i.wsp.keeps() { let w = f.width(" ") + s.i.letter; m.cur += w; if !wrap { m.word += w; } } m.sp = true; if wrap { m.brk(); } i += 1; }
                            _ => { let e = word_end(t, i); let w = f.width(&t[i..e]) + s.i.letter * t[i..e].chars().count() as f32; m.cur += w; m.word += w; m.sp = false; i = e; if wrap && i < t.len() && t.as_bytes()[i] != b' ' { m.brk(); } }
                        }
                    }
                }
                Ty::Inline => { let ex = s.m[1].at(0.) + s.m[3].at(0.) + s.p[1].at(0.).max(0.) + s.p[3].at(0.).max(0.) + s.bw[1] + s.bw[3]; m.cur += ex; m.word += ex; self.inline_minmax(c, m); }
                _ => { let ex = s.m[1].at(0.) + s.m[3].at(0.); self.minmax(c); m.brk(); m.mn = m.mn.max(self.b[c].mn + ex); m.cur += self.b[c].mx + ex; m.sp = false; }
            }
        });
    }
    fn minmax(&mut self, b: Id) { if self.b[b].mx < 0. { let (mn, mx) = self.calc_minmax(b, self.s(b).w); self.b[b].mn = mn; self.b[b].mx = mx; } }
    fn calc_minmax(&mut self, b: Id, sw: Len) -> (f32, f32) {
        let s = self.s(b); let px = s.p[1].at(0.).max(0.) + s.p[3].at(0.).max(0.) + s.bw[1] + s.bw[3]; let spec = |l: Len| if s.border_box { l.px.max(px) } else { l.px + px }; let ty = self.b[b].ty; let pct = |l: Len| l.set() && l.pct != 0.;
        if matches!(ty, Ty::Img | Ty::Ctl) {
            let x = &self.b[b]; let save = (x.w, x.h, x.m, x.p, x.bd); self.edges(b, 0.); self.size_replaced(b, 0.); let mut w = self.b[b].w;
            if pct(s.w) { w = self.intrinsic(b).0 + px; } if pct(s.max_w) { w = if s.w.fixed() { spec(s.w) } else { self.intrinsic(b).0 + px }; }
            let x = &mut self.b[b]; (x.w, x.h, x.m, x.p, x.bd) = save; return (if pct(s.w) || pct(s.max_w) { 0. } else { w }, w);
        }
        let (mut mn, mut mx) = (0f32, 0f32); if s.tight && !s.w.set() { return (px, px); }
        if sw.fixed() && ty != Ty::Table { mn = spec(sw); mx = mn; }
        else {
            if ty == Ty::Table {
                let t = self.table_info(b); mn = t.cmin.iter().sum(); mx = t.cmax.iter().sum(); if s.tfixed && s.w.set() { mn = 0.; } let g = t.sp * t.cmin.len().saturating_sub(1) as f32 + 2. * t.osp; mn += g; mx += g;
                for c in t.caps { self.minmax(c); mn = mn.max(self.b[c].mn); } mx = mx.max(mn); if sw.fixed() { mn = mn.max(spec(sw) - px); mx = mn; }
            } else if !matches!(ty, Ty::Flex | Ty::Grid) && self.inline_kids(b) {
                let mut m = Im { cur: 0., word: 0., mn: 0., mx: 0., sp: true }; self.inline_minmax(b, &mut m); m.line(); mx = m.mx; mn = if s.i.wsp.wraps() { m.mn } else { mx };
            } else {
                let row = ty == Ty::Flex && !s.col; let (mut k, mut fl) = (0, 0f32);
                each!(self.b, b, c, {
                    if self.b[c].oof { continue; } self.minmax(c); let k2 = self.s(c); let ex = k2.m[1].at(0.) + k2.m[3].at(0.); let (cn, cx) = (self.b[c].mn + ex, self.b[c].mx + ex);
                    if row { mx += cx; if s.wrap { mn = mn.max(cn); } else { mn += cn; } k += 1; }
                    else { mn = mn.max(cn); if self.b[c].flt && !matches!(ty, Ty::Flex | Ty::Grid) { fl += cx; mx = mx.max(fl); } else { fl = 0.; mx = mx.max(cx); } }
                });
                if row && k > 1 { let g = s.gap_c.at(0.) * (k - 1) as f32; mx += g; if !s.wrap { mn += g; } }
                if ty == Ty::Grid {
                    let mut t = vec![]; self.tracks(self.strs.get(s.gcols), 1e6, s.gap_c.at(0.), s.i.font_px, &mut t, true, 0);
                    // cada columna, lo de sus casillas
                    let p = self.plan(b, 0., -1., &Sub::default()); t.extend(p.cols.iter().skip(t.len()).cloned()); let mut w = vec![]; self.wanted(&p, 0, 0., (0., 0.), 0, &mut w); let gap = s.gap_c.at(0.);
                    for (c, n, k, ex) in w { self.minmax(k); let k2 = self.s(k); let ex = ex + k2.m[1].at(0.) + k2.m[3].at(0.); let (cn, cx) = (self.b[k].mn + ex, self.b[k].mx + ex); let r = &mut t[c..c + n]; let au = r.iter().filter(|t| t.fixed.is_none()).count() as f32; if au == 0. { continue; }
                        let g = gap * (n - 1) as f32; let (hn, hx) = if n == 1 { (0., 0.) } else { r.iter().fold((g, g), |a, t| (a.0 + t.fixed.unwrap_or(t.mn), a.1 + t.fixed.unwrap_or(t.mx))) }; for t in r.iter_mut().filter(|t| t.fixed.is_none()) { if n == 1 { if !t.min_zero { t.mn = t.mn.max(cn); } t.mx = t.mx.max(cx); } else { if !t.min_zero { t.mn += (cn - hn).max(0.) / au; } t.mx += (cx - hx).max(0.) / au; } } }
                    let fr = t.iter().filter(|t| t.fr > 0.).map(|t| t.mx.max(t.mn) / t.fr.max(1.)).fold(0., f32::max); (mn, mx) = (0., 0.); for t in &t { let (a, z) = match (t.fixed, t.hug) { (Some(f), _) => (f, f), (_, 1) => (t.mn, t.mn), (_, 2) => (t.mx, t.mx), _ if t.fr > 0. => (t.mn, t.mn.max(fr * t.fr)), _ => (t.mn, t.mx.min(t.lim).max(t.mn)) }; mn += a; mx += z; } let g = gap * t.len().saturating_sub(1) as f32; mn += g; mx += g;
                }
            }
            mn += px; mx += px;
        }
        if s.max_w.fixed() { mx = mx.min(spec(s.max_w)); mn = mn.min(mx); } if s.min_w.fixed() { mn = mn.max(spec(s.min_w)); mx = mx.max(mn); }
        (mn, mx.max(mn))
    }
    /// Requiere `edges`.
    fn set_width(&mut self, b: Id, cbw: f32, shrink: bool) {
        let s = self.s(b); let ty = self.b[b].ty; if matches!(ty, Ty::Img | Ty::Ctl) { self.size_replaced(b, cbw); return; }
        let av = cbw - self.mh(b); let sh = if s.aspect > 0. && s.w.k == 0 && shrink { self.spec_h(b) } else { -1. };
        let w = if s.w.set() { let w = self.outer_w(b, s.w, cbw); if ty == Ty::Table { self.minmax(b); w.max(self.b[b].mn) } else { w } }
            else if sh >= 0. { sh * s.aspect }
            else if shrink || s.w.k >= 2 || ty == Ty::Table { self.minmax(b); let x = &self.b[b]; match s.w.k { 2 => x.mn, 3 => x.mx, _ => x.mn.max(av).min(x.mx) } }
            else { av };
        self.b[b].w = self.clamp_w(b, w, cbw).max(self.hpb(b));
    }

    // ---------- contenido ----------
    fn is_bfc(&self, b: Id) -> bool { let x = &self.b[b]; x.ty != Ty::Block || self.s(b).clip || x.flt || x.oof || x.inl || x.parent == NONE || matches!(self.b[x.parent].ty, Ty::Flex | Ty::Grid) || (!x.anon && is!(self.d.n[x.node].tag, "html")) }
    /// Contexto propio, con caché: flex y grid miden varias veces.
    /// Lo guardado no vale si se mide en % de una madre cuya altura ha cambiado (o que entonces aún no se sabía).
    fn fresh(&mut self, b: Id) { let s = self.s(b); let h = if s.h.pct != 0. || s.min_h.pct != 0. || s.max_h.pct != 0. { self.cb_def_h(b) } else { -1. }; let x = &mut self.b[b]; if x.cb != h { (x.cb, x.cw, x.mw) = (h, -1., -1.); } }
    fn indep(&mut self, b: Id, w: f32, fh: f32) {
        self.fresh(b);
        if self.b[b].cw == w && self.b[b].ch == fh { return; }
        self.b[b].w = w; self.inner(b, None, 0., 0., fh); let x = &mut self.b[b]; x.cw = w; x.ch = fh; if fh < 0. { x.mw = w; x.mh = x.h; }
    }
    /// Altura sin forzar; sin esta caché el flex anidado costaría 2^niveles.
    fn natural(&mut self, b: Id, w: f32) -> f32 { self.fresh(b); if self.b[b].mw != w { self.indep(b, w, -1.); } self.b[b].w = w; self.b[b].mh }
    fn inner(&mut self, b: Id, fc: Option<&mut Floats>, ox: f32, oy: f32, fh: f32) {
        let ty = self.b[b].ty;
        if matches!(ty, Ty::Img | Ty::Ctl) {
            if fh >= 0. { self.b[b].h = fh; } else {
                let w = self.b[b].w; self.size_replaced(b, w + self.mh(b)); let (bw, hx, vx) = (self.b[b].w, self.hpb(b), self.vpb(b));
                if w != bw { let r = if bw > hx && ty == Ty::Img && self.spec_h(b) < 0. { (self.b[b].h - vx) / (bw - hx) } else { 0. }; self.b[b].w = w; if r > 0. { self.b[b].h = (w - hx) * r + vx; } }
            }
            let y = self.ctl_base(b); let k = &mut self.b[b]; k.base = y; k.mb_out = k.m[2]; return;
        }
        let mut own = Floats::default(); let bfc = fc.is_none() || self.is_bfc(b); let (fc, ox, oy) = match fc { Some(f) if !bfc => (f, ox, oy), _ => (&mut own, 0., 0.) };
        let s = self.s(b); let vx = self.vpb(b); let mut sh = if fh >= 0. { fh } else { self.spec_h(b) };
        if sh < 0. && s.aspect > 0. { sh = self.b[b].w / s.aspect; } if sh >= 0. && fh < 0. { sh = self.clamp_h(b, sh); }
        let x = &mut self.b[b]; x.def_h = if sh >= 0. { (sh - vx).max(0.) } else { -1. }; x.base = -1.; x.mb_out = x.m[2]; x.frags = Box::default();
        let mut h = match ty { Ty::Flex => self.flex(b), Ty::Grid => self.grid(b), Ty::Table => self.table(b), _ if self.inline_kids(b) => self.lines(b, fc, ox, oy), _ => self.blocks(b, fc, ox, oy, bfc) };
        if bfc && ty != Ty::Table { h = h.max(own.bottom() - self.b[b].bd[0] - self.b[b].p[0]); }
        self.b[b].h = if fh >= 0. { fh } else if sh >= 0. { sh } else { self.clamp_h(b, h + vx) };
        // lo de dentro de un botón va centrado a lo alto
        let k = &self.b[b]; let dy = ((k.h - vx - h) / 2.).floor(); if dy > 0. && ty == Ty::Block && !k.anon && is!(self.d.n[k.node].tag, "button") { self.lower(b, dy); let k = &mut self.b[b]; if k.base >= 0. { k.base += dy; } }
    }
    fn lower(&mut self, b: Id, dy: f32) { for f in &mut self.b[b].frags { f.y += dy; } each!(self.b, b, q, { if self.b[q].ty != Ty::Text { self.b[q].y += dy; } }); }
    fn through(&self, b: Id) -> bool { let x = &self.b[b]; x.ty == Ty::Block && !self.is_bfc(b) && x.bd[0] == 0. && x.p[0] == 0. }
    /// Margen superior ya fundido con el del primer hijo.
    fn top_margin(&mut self, b: Id, cbw: f32, dep: u32) -> f32 {
        let mut m = self.b[b].m[0]; if dep > 20 || !self.through(b) || self.inline_kids(b) { return m; }
        each!(self.b, b, c, { if self.b[c].oof || self.b[c].flt { continue; } self.edges(c, cbw); if self.s(c).clear != 0 { return m; } m = collapse(m, self.top_margin(c, cbw, dep + 1)); if !self.hollow(c, dep + 1) { return m; } m = collapse(m, self.b[c].m[2]); });
        m
    }
    /// Bloque sin nada dentro: el margen del siguiente lo atraviesa.
    fn hollow(&mut self, b: Id, dep: u32) -> bool {
        if dep > 20 || !self.through(b) || self.b[b].bd[2] + self.b[b].p[2] > 0. || self.inline_kids(b) || { let s = self.s(b); s.h.set() || s.min_h.set() } { return false; }
        each!(self.b, b, c, { if self.b[c].oof || self.b[c].flt { continue; } self.edges(c, 0.); if !self.hollow(c, dep + 1) { return false; } });
        true
    }
    /// x0, x1, y en coordenadas del contexto.
    fn place_float(&mut self, c: Id, fc: &mut Floats, x0: f32, x1: f32, mut y: f32, ox: f32, oy: f32) {
        self.edges(c, x1 - x0); self.set_width(c, x1 - x0, true); self.indep(c, self.b[c].w, -1.); let (w, h, s) = (self.b[c].w + self.mh(c), self.b[c].h + self.mv(c), self.s(c));
        for f in &fc.0 { y = y.max(f.t); } y = fc.clear(s.clear, y);
        loop {
            let (mut l, mut r) = (x0, x1); fc.edges(y, h, &mut l, &mut r);
            if w <= r - l + 0.5 || (l <= x0 && r >= x1) { let left = s.flt == 1; let x = if left { l } else { r - w }; fc.0.push(Fl { l: x, r: x + w, t: y, b: y + h, left }); let k = &mut self.b[c]; k.x = x + k.m[3] - ox; k.y = y + k.m[0] - oy; return; }
            y = fc.next_bottom(y).unwrap_or(y + 1.);
        }
    }
    fn blocks(&mut self, b: Id, fc: &mut Floats, ox: f32, oy: f32, bfc: bool) -> f32 {
        let (cx, cy, cw) = self.content(b); let (mut y, mut pend, top, mut first) = (cy, 0f32, self.through(b), true); let bs = self.s(b); let center = is!(self.d.n[self.b[b].node].tag, "center") && bs.i.align == Al::Center;
        each!(self.b, b, c, {
            if self.b[c].oof { self.b[c].x = cx; self.b[c].y = y + pend; continue; }
            if self.b[c].flt { self.place_float(c, fc, ox + cx, ox + cx + cw, oy + y + pend.max(0.), ox, oy); continue; }
            self.edges(c, cw); let s = self.s(c); let mt = self.top_margin(c, cw, 0); let gap = if first && top { 0. } else { collapse(pend, mt) }; let mut y0 = y + gap;
            if s.clear != 0 { y0 = y0.max(fc.clear(s.clear, oy + y0) - oy); }
            let (mut x0, mut x1, cb) = (0., cw, self.is_bfc(c));
            if cb && !fc.0.is_empty() {
                let (l0, r0) = (ox + cx, ox + cx + cw); let (mut l, mut r) = (l0, r0); fc.edges(oy + y0, 1., &mut l, &mut r);
                if l > l0 || r < r0 {
                    self.minmax(c); let need = if s.w.set() { self.outer_w(c, s.w, cw) } else { self.b[c].mn } + self.mh(c);
                    while need > r - l + 0.5 { let Some(n) = fc.next_bottom(oy + y0) else { break }; y0 = n - oy; l = l0; r = r0; fc.edges(oy + y0, 1., &mut l, &mut r); }
                    x0 = l - l0; x1 = r - l0;
                }
            }
            self.set_width(c, x1 - x0, false); let free = x1 - x0 - self.b[c].w - self.mh(c); let (al, ar) = (autos(&s.m, 3), autos(&s.m, 1));
            if free > 0. { if (al && ar) || (!al && center && self.b[c].ty == Ty::Table) { self.b[c].m[3] = free / 2.; } else if al { self.b[c].m[3] = free; } }
            let k = &mut self.b[c]; k.x = cx + x0 + k.m[3]; k.y = y0; let (kx, w) = (k.x, k.w);
            if cb { self.b[c].cw = -1.; self.indep(c, w, -1.); } else { self.inner(c, Some(fc), ox + kx, oy + y0, -1.); }
            let k = &self.b[c];
            if k.h <= 0. && !cb && k.frags.is_empty() && !s.h.set() && y0 <= y + gap { pend = if first && top { 0. } else { collapse(gap, k.mb_out) }; continue; }   // bloque vacío: sus márgenes se funden
            y = y0 + k.h; pend = k.mb_out; first = false; let base = k.base; if self.b[b].base < 0. && base >= 0. { self.b[b].base = y0 + base; }
        });
        let k = &mut self.b[b]; if !bfc && k.bd[2] == 0. && k.p[2] == 0. && k.def_h < 0. && !bs.min_h.set() { k.mb_out = collapse(k.m[2], pend); } else { y += pend; }
        (y - cy).max(0.)
    }
    /// Esquina y anchura del contenido.
    fn content(&self, b: Id) -> (f32, f32, f32) { let x = &self.b[b]; (x.bd[3] + x.p[3], x.bd[0] + x.p[0], x.w - self.hpb(b)) }

    // ---------- líneas ----------
    fn line_start(&self, k: &mut Line) {
        k.l = k.ox + k.cx; k.r = k.l + k.cw; k.fc.edges(k.oy + k.y, 1., &mut k.l, &mut k.r); k.x = if k.fresh { self.s(k.b).i.indent.at(k.cw) } else { 0. }; k.end = k.x; k.fresh = false; k.cur.clear(); k.brk = None; k.space = true;
        for o in &mut k.open { o.1 = None; if self.s(o.0).decorated() { o.1 = Some(k.cur.len()); k.cur.push(deco_frag(o.0, 0.)); } }
    }
    fn shift(&self, line: Id, mut c: Id) -> f32 {
        let mut r = 0.; while c != NONE && c != line { let s = self.s(c); if self.b[c].ty != Ty::Text { match s.valign { Va::Sub => r += s.i.font_px * 0.2, Va::Super => r -= s.i.font_px * 0.4, Va::Len => r -= s.valign_len.at(s.i.font_px), _ => {} } } c = self.b[c].parent; } r
    }
    fn line_end(&mut self, k: &mut Line, force: bool) {
        if !force && !k.cur.iter().any(|f| !f.deco || f.w > 0.) { self.flush_floats(k); return; }
        let bs = self.s(k.b); let bf = font(bs); k.n += 1; let cut = bs.clip && !k.last && k.n == bs.clamp as u32; if cut || (bs.clip && bs.ellip && k.end > k.r - k.l + 0.5) { self.dots(k); } let lh = line_height(bs, &bf); let mut asc = bf.asc as f32 + (lh - bf.asc as f32 - bf.desc as f32) / 2.; let mut desc = lh - asc;
        for o in &k.open { if let Some(i) = o.1 { k.cur[i].w = k.end - k.cur[i].x; } }
        const EDGE: f32 = 1e9; let mut base = vec![0f32; k.cur.len()];
        for (i, f) in k.cur.iter_mut().enumerate() {
            if f.deco { continue; } let (sh, s) = (self.shift(k.b, f.b), self.s(f.b)); let (al, de);
            if self.b[f.b].ty == Ty::Text { let ft = font(s); let h = line_height(s, &ft); let (fa, fd) = (ft.asc as f32, ft.desc as f32); al = fa + (h - fa - fd) / 2.; de = h - al; f.asc = fa; f.h = fa + fd; }
            else { let c = &self.b[f.b]; let full = c.h + c.m[0] + c.m[2]; match s.valign { Va::Top | Va::Bottom => { base[i] = EDGE; continue; } Va::Middle => al = full / 2. + bf.asc as f32 * 0.35, _ => al = if c.base >= 0. && !s.clip { c.m[0] + c.base } else { full } } de = full - al; f.asc = al; }
            base[i] = sh; asc = asc.max(al - sh); desc = desc.max(de + sh);
        }
        let mut height = asc + desc; for (i, f) in k.cur.iter().enumerate() { if base[i] == EDGE { height = height.max(self.b[f.b].h + self.mv(f.b)); } }
        let mut dx = k.l - k.ox; let free = k.r - k.l - k.end; if free > 0. { match bs.i.align { Al::Center => dx += free / 2., Al::End => dx += free, _ => {} } }
        asc = asc.round(); if k.first_base < 0. { k.first_base = k.y + asc; }
        for (i, f) in std::mem::take(&mut k.cur).into_iter().enumerate() {
            let mut f = f; f.x += dx;
            if f.deco { if f.w <= 0. { continue; } let s = self.s(f.b); let ft = font(s); let (pt, pb) = (s.p[0].at(k.cw), s.p[2].at(k.cw)); f.y = k.y + asc + self.shift(k.b, f.b) - ft.asc as f32 - pt - s.bw[0]; f.h = (ft.asc + ft.desc) as f32 + pt + pb + s.bw[0] + s.bw[2]; k.out.push(f); }
            else if self.b[f.b].ty == Ty::Text {
                if f.w < 0. { continue; } f.y = k.y + asc + base[i] - f.asc;
                if let Some(p) = k.out.last_mut() { if !p.deco && p.b == f.b && p.y == f.y && f.off.wrapping_sub(p.off + p.len) <= 1 { p.len = f.off + f.len - p.off; p.w = f.x + f.w - p.x; continue; } }
                k.out.push(f);
            } else { let va = self.s(f.b).valign; let mv = self.mv(f.b); let c = &mut self.b[f.b]; c.x = f.x + c.m[3]; c.y = c.m[0] + if base[i] == EDGE { k.y + if va == Va::Bottom { height - c.h - mv } else { 0. } } else { k.y + asc + base[i] - f.asc }; }
        }
        k.y += height; if cut { k.stop = Some((k.y, k.out.len())); } self.flush_floats(k);
    }
    /// Acorta la línea para que quepa, con «…» al final. Lo que sobra queda con ancho negativo.
    fn dots(&self, k: &mut Line) {
        let lim = (k.r - k.l - font(self.s(k.b)).width("…")).max(0.); let mut at = None;
        for f in k.cur.iter_mut().filter(|f| !f.deco) {
            if self.b[f.b].ty != Ty::Text { if f.x + f.w > lim { f.x = 1e5; } continue; } if at.is_some() && f.x >= lim { f.w = -1.; continue; }
            if f.x + f.w > lim { let (s, t) = (self.s(f.b), &self.t[f.off as usize..(f.off + f.len) as usize]); let ft = font(s); let ends: Vec<usize> = t.char_indices().map(|c| c.0).collect(); let end = |i: usize| ends.get(i).map_or(0, |&e| e); let wide = |i: usize| ft.width(&t[..end(i)]) + s.i.letter * i as f32;
                let (mut i, mut z) = (0, ends.len()); while i + 1 < z { let m = (i + z) / 2; if f.x + wide(m) <= lim { i = m; } else { z = m; } } f.w = wide(i); f.len = end(i) as u32; }
            at = Some((f.b, f.x + f.w));
        }
        let Some((b, x)) = at else { return }; let w = font(self.s(b)).width("…"); k.cur.push(Frag { x, y: 0., w, h: 0., b, off: self.t.len() as u32 - 3, len: 3, asc: 0., deco: false }); k.end = x + w;
    }
    fn flush_floats(&mut self, k: &mut Line) { for f in std::mem::take(&mut k.floats) { let x = k.ox + k.cx; self.place_float(f, k.fc, x, x + k.cw, k.oy + k.y, k.ox, k.oy); } }
    fn new_line(&mut self, k: &mut Line, force: bool) { self.line_end(k, force); self.line_start(k); }
    /// Añade una pieza indivisible; salta de línea si no cabe.
    fn put(&mut self, k: &mut Line, mut f: Frag, w: f32, wrap: bool) {
        if wrap && k.x + w > k.r - k.l + 0.5 {
            if let Some(bi) = k.brk {
                let mut tail = k.cur.split_off(bi); let (bx, x, cut) = (k.brk_x, k.x, k.brk_end); let mut reopen = vec![];
                for d in &mut k.cur { if d.deco && d.w >= 0. && d.x + d.w > bx + 0.01 { reopen.push(Frag { w: d.x + d.w - bx, x: 0., ..*d }); d.w = cut - d.x; } }
                k.end = cut; let before = |o: &(Id, Option<usize>)| o.1.is_none_or(|i| i < bi); let all = std::mem::take(&mut k.open);
                k.open = all.iter().copied().filter(before).collect(); self.line_end(k, false); self.line_start(k); let fresh = std::mem::take(&mut k.open);
                k.open = all.iter().map(|o| if before(o) { *fresh.iter().find(|q| q.0 == o.0).unwrap_or(o) } else { (o.0, o.1.map(|i| i - bi + k.cur.len() + reopen.len())) }).collect();
                k.cur.append(&mut reopen); for t in &mut tail { t.x -= bx; } k.cur.append(&mut tail); k.x = x - bx; k.end = k.x; k.space = false;
            }
            while k.cur.is_empty() && k.x + w > k.r - k.l + 0.5 && k.r - k.l < k.cw - 0.5 { let Some(n) = k.fc.next_bottom(k.oy + k.y) else { break }; k.y = n - k.oy; let (x, s) = (k.x, k.space); self.line_start(k); k.x = x; k.space = s; }
        }
        f.x = k.x; f.w = w; k.cur.push(f); k.x += w; k.end = k.x; k.space = false;
    }
    fn can_break(k: &mut Line) { k.brk = (!k.cur.is_empty()).then_some(k.cur.len()); k.brk_x = k.x; k.brk_end = k.end; }
    fn flow(&mut self, k: &mut Line, b: Id) {
        each!(self.b, b, c, {
            let s = self.s(c); if self.b[c].oof { self.b[c].x = k.l - k.ox + k.x; self.b[c].y = k.y; continue; }
            if self.b[c].flt {
                self.edges(c, k.cw); self.set_width(c, k.cw, true); if !k.cur.is_empty() && k.x + self.b[c].w + self.mh(c) > k.r - k.l { k.floats.push(c); continue; }
                let x = k.ox + k.cx; self.place_float(c, k.fc, x, x + k.cw, k.oy + k.y, k.ox, k.oy); k.l = x; k.r = x + k.cw; k.fc.edges(k.oy + k.y, 1., &mut k.l, &mut k.r); continue;
            }
            match self.b[c].ty {
                Ty::Br => { let (y, bare) = (k.y, !k.cur.iter().any(|f| !f.deco)); let x = k.l - k.ox + if bare { (k.r - k.l) * match self.s(k.b).i.align { Al::Center => 0.5, Al::End => 1., _ => 0. } } else { k.end }; self.line_end(k, true); let q = &mut self.b[c]; (q.x, q.y, q.w, q.h) = (x, y, 0., k.y - y); if s.clear != 0 { k.y = k.fc.clear(s.clear, k.oy + k.y) - k.oy; } self.line_start(k); }
                Ty::Text => self.flow_text(k, c, s),
                Ty::Inline => {
                    self.edges(c, k.cw); let x = &mut self.b[c]; x.x = 0.; x.y = 0.; let (m, before, after) = (x.m, x.bd[3] + x.p[3], x.bd[1] + x.p[1]); k.x += m[3];
                    let idx = s.decorated().then_some(k.cur.len()); if idx.is_some() { k.cur.push(deco_frag(c, k.x)); }
                    k.open.push((c, idx)); k.x += before; if before > 0. { k.end = k.x; }
                    self.flow(k, c);
                    if after > 0. { if k.space && !k.cur.is_empty() { k.x = k.x.max(k.end); } k.x += after; k.end = k.x; k.space = false; }
                    if let Some((_, Some(i))) = k.open.pop() { if let Some(f) = k.cur.get_mut(i) { f.w = k.end - f.x; } } k.x += m[1];
                }
                _ => { self.edges(c, k.cw); self.set_width(c, k.cw, true); self.indep(c, self.b[c].w, -1.); let wrap = self.s(b).i.wsp.wraps(); if wrap { Self::can_break(k); } let w = self.b[c].w + self.mh(c); self.put(k, piece(c, 0, 0), w, wrap); if wrap { Self::can_break(k); } }
            }
        });
    }
    fn flow_text(&mut self, k: &mut Line, c: Id, s: &Style) {
        let (f, t, off, wrap, pre, letter) = (font(s), self.txt(c), self.b[c].off as usize, s.i.wsp.wraps(), s.i.wsp.keeps(), s.i.letter); let spw = f.width(" ") + letter; let mut i = 0; let by = t.as_bytes();
        let wide = |a: usize, b: usize| f.width(&t[a..b]) + if letter != 0. { letter * t[a..b].chars().count() as f32 } else { 0. };
        while i < t.len() {
            if by[i] == b'\n' { self.new_line(k, true); i += 1; continue; }
            if by[i] == b' ' {
                if pre { let mut e = i; while by.at(e) == b' ' { e += 1; } self.put(k, piece(c, off + i, e - i), spw * (e - i) as f32, false); i = e; } else { if !k.space { k.x += spw; } k.space = true; i += 1; }
                if wrap { Self::can_break(k); } continue;
            }
            let e = word_end(t, i); let mut w = wide(i, e);
            if wrap && s.i.break_word && w > k.r - k.l {
                if k.x > 0. && k.brk.is_some() { self.new_line(k, false); }
                loop {
                    let mut it = t[i..e].char_indices(); let Some((_, c0)) = it.next() else { break }; let (mut n, mut kw) = (c0.len_utf8(), f.width(&t[i..i + c0.len_utf8()]));
                    for (o, ch) in it { let nw = kw + wide(i + o, i + o + ch.len_utf8()); if k.x + nw > k.r - k.l { break; } kw = nw; n = o + ch.len_utf8(); }
                    if i + n >= e { break; } self.put(k, piece(c, off + i, n), kw, false); self.new_line(k, false); i += n;
                }
                w = wide(i, e);
            }
            self.put(k, piece(c, off + i, e - i), w, wrap); i = e; if wrap && i < t.len() && by[i] != b' ' && by[i] != b'\n' { Self::can_break(k); }
        }
    }
    fn lines(&mut self, b: Id, fc: &mut Floats, ox: f32, oy: f32) -> f32 {
        let (cx, cy, cw) = self.content(b); let mut k = Line { b, fc, ox, oy, cx, cw, y: cy, l: 0., r: 0., x: 0., end: 0., space: true, brk: None, brk_x: 0., brk_end: 0., fresh: true, cur: vec![], out: vec![], open: vec![], floats: vec![], first_base: -1., n: 0, last: false, stop: None };
        self.line_start(&mut k); self.flow(&mut k, b); k.last = true; self.line_end(&mut k, false); if let Some((y, n)) = k.stop { k.y = y; k.out.truncate(n); } let (y, base, out) = (k.y, k.first_base, k.out); self.b[b].frags = out.into(); self.b[b].base = base; y - cy
    }

    // ---------- flex ----------
    fn items(&mut self, b: Id) -> Vec<Id> { let (cx, cy, _) = self.content(b); let mut v = vec![]; each!(self.b, b, c, { if self.b[c].oof { self.b[c].x = cx; self.b[c].y = cy; } else { v.push(c); } }); v.sort_by_key(|&c| self.s(c).order); v }
    /// Lo que hay por encima de donde se apoya una caja, con su margen.
    fn stand(&self, b: Id) -> f32 { let k = &self.b[b]; k.m[0] + if k.base >= 0. { k.base } else { k.h } }
    fn flex(&mut self, b: Id) -> f32 {
        let s = self.s(b); let (cx, cy, cw) = self.content(b); let col = s.col; let mut it = self.items(b); if it.is_empty() { return 0.; } if s.rev { it.reverse(); }
        let def_h = self.b[b].def_h; let min_h = self.def(b, s.min_h).map_or(0., |h| h - self.vpb(b)); let max_h = self.def(b, s.max_h).filter(|_| col && s.max_h.set()).map_or(f32::MAX, |h| h - self.vpb(b)); let main = if col { def_h } else { cw }; let (gm, gx) = if col { (s.gap_r.at(cw), s.gap_c.at(cw)) } else { (s.gap_c.at(cw), s.gap_r.at(cw)) };
        let align = |k: &Style| k.self_.or(s.items).or(Al::Stretch); let mut v: Vec<Item> = vec![];
        for c in it {
            self.edges(c, cw); let k = self.s(c); let ty = self.b[c].ty; let (base, mn, mx, mm, mut nh) = if !col {
                let base = if k.basis.set() { self.outer_w(c, k.basis, cw) } else if k.w.set() { self.outer_w(c, k.w, cw) } else if matches!(ty, Ty::Img | Ty::Ctl) { self.size_replaced(c, cw); self.b[c].w } else { self.minmax(c); self.b[c].mx };
                let mx = if k.max_w.set() { self.outer_w(c, k.max_w, cw) } else { 1e9 };
                let mn = if k.min_w.set() { self.outer_w(c, k.min_w, cw) } else if k.clip { self.hpb(c) } else { self.minmax(c); let m = self.b[c].mn.min(mx); if k.w.set() { m.min(self.outer_w(c, k.w, cw)) } else { m } };
                (base, mn, mx, self.mh(c), 0.)
            } else {
                let st = align(k) == Al::Stretch && k.w.k == 0 && !autos(&k.m, 1) && !autos(&k.m, 3) && ty != Ty::Img; self.set_width(c, cw, !st); let h = self.natural(c, self.b[c].w); self.b[c].h = h;
                let base = if k.basis.set() && (k.basis.pct == 0. || main >= 0.) { self.outer_h(c, k.basis, main) } else { h };
                let mx = if k.max_h.fixed() { self.outer_h(c, k.max_h, 0.) } else { 1e9 }; let mn = if k.min_h.fixed() { self.outer_h(c, k.min_h, 0.) } else if k.clip { self.vpb(c) } else if k.h.set() { h.min(base) } else { h };
                (base, mn, mx, self.mv(c), h)
            };
            if !nh.is_finite() { nh = 0.; } v.push(Item { b: c, base, size: base.min(mx).max(mn), mn, mx, mm, frozen: false, nh });
        }
        struct Ln { a: usize, e: usize, main: f32, cross: f32, /** a qué altura queda la línea en la que se apoyan todos */ asc: f32 } let mut ls: Vec<Ln> = vec![]; let mut i = 0;
        while i < v.len() { let (mut sum, mut e) = (0., i); while e < v.len() { let add = v[e].size + v[e].mm + if e > i { gm } else { 0. }; if s.wrap && main >= 0. && e > i && sum + add > main + 0.5 { break; } sum += add; e += 1; } ls.push(Ln { a: i, e, main: sum, cross: 0., asc: 0. }); i = e; }
        let mut main_out = 0f32;
        for l in &mut ls {
            let gaps = gm * (l.e - l.a - 1) as f32; let target = if main >= 0. { main } else { l.main.min(max_h).max(min_h) }; let growing = target > l.main; let it = &mut v[l.a..l.e]; let st = self.st; let boxes = &self.b;
            let fac = |k: &Item| { let s = &st[boxes[k.b].st as usize]; if growing { s.grow } else { s.shrink * k.base } };
            for k in it.iter_mut() { let s = &st[boxes[k.b].st as usize]; k.frozen = if growing { s.grow == 0. || k.base > k.size } else { s.shrink == 0. || k.base < k.size }; }
            for _ in 0..8 {
                let used: f32 = gaps + it.iter().map(|k| k.mm + if k.frozen { k.size } else { k.base }).sum::<f32>(); let f: f32 = it.iter().filter(|k| !k.frozen).map(fac).sum(); if f <= 0. { break; }
                let mut fr = target - used; if growing && f < 1. { fr *= f; } if if growing { fr <= 0. } else { fr >= 0. } { for k in it.iter_mut().filter(|k| !k.frozen) { k.size = k.base.max(k.mn); } break; }
                let mut clamped = false; for k in it.iter_mut().filter(|k| !k.frozen) { let want = k.base + fr * fac(k) / f; k.size = want.min(k.mx).max(k.mn); if (k.size - want).abs() > 0.01 { k.frozen = true; clamped = true; } } if !clamped { break; }
            }
            l.main = gaps; let mut low = 0f32; for k in it.iter_mut() {
                let c = k.b; l.main += k.size + k.mm;
                if col { self.indep(c, self.b[c].w, if (k.nh - k.size).abs() > 0.01 { k.size } else { -1. }); self.b[c].h = k.size; l.cross = l.cross.max(self.b[c].w + self.mh(c)); } else { k.nh = self.natural(c, k.size); self.b[c].h = k.nh; let all = k.nh + self.mv(c); l.cross = l.cross.max(all); if align(self.s(c)) == Al::Baseline { let a = self.stand(c); low = low.max(all - a); l.asc = l.asc.max(a); l.cross = l.cross.max(l.asc + low); } }
            }
            main_out = main_out.max(l.main);
        }
        let n = ls.len(); let mut cross_sz = if col { cw } else { def_h }; let mut total = gx * (n - 1) as f32 + ls.iter().map(|l| l.cross).sum::<f32>(); if !col && cross_sz < 0. && min_h > total { cross_sz = min_h; }
        if cross_sz >= 0. && n == 1 { ls[0].cross = cross_sz; total = cross_sz; } else if cross_sz > total && matches!(s.acontent, Al::Auto | Al::Stretch) { for l in &mut ls { l.cross += (cross_sz - total) / n as f32; } total = cross_sz; }
        let (cs, cg) = if cross_sz >= 0. { distribute(s.acontent, cross_sz - total, n) } else { (0., 0.) }; let mut cross = if col { cx } else { cy } + cs;
        let just = match s.justify { Al::End if s.rev => Al::Start, Al::Auto | Al::Start if s.rev => Al::End, j => j }; let main_total = if main >= 0. { main } else { main_out.max(min_h) }; let (m0, m1, x0, x1) = if col { (0, 2, 3, 1) } else { (3, 1, 0, 2) };
        for l in &ls {
            let free = main_total - l.main; let count: usize = v[l.a..l.e].iter().map(|k| { let m = &self.s(k.b).m; autos(m, m0) as usize + autos(m, m1) as usize }).sum(); let each = if count > 0 && free > 0. { free / count as f32 } else { 0. };
            let (st, gap) = if each > 0. { (0., 0.) } else { distribute(just, free, l.e - l.a) }; let mut pos = if col { cy } else { cx } + st;
            for k in &v[l.a..l.e] {
                let c = k.b; let ks = self.s(c); let m = &ks.m; let al = align(ks);
                if !col { let h = self.clamp_h(c, l.cross - self.mv(c)); let st = al == Al::Stretch && ks.h.k == 0 && !autos(m, 0) && !autos(m, 2) && self.b[c].ty != Ty::Img; self.indep(c, self.b[c].w, if st && (h - k.nh).abs() > 0.01 { h } else { -1. }); }
                let fr = l.cross - if col { self.b[c].w + self.mh(c) } else { self.b[c].h + self.mv(c) };
                let off = match (autos(m, x0), autos(m, x1), al) { (true, true, _) => (fr / 2.).max(0.), (true, false, _) => fr.max(0.), (_, _, Al::Center) => fr / 2., (_, _, Al::End) => fr, (_, _, Al::Baseline) if !col => l.asc - self.stand(c), _ => 0. };
                if autos(m, m0) { pos += each; } let x = &mut self.b[c]; if col { x.y = pos + x.m[0]; x.x = cross + off + x.m[3]; } else { x.x = pos + x.m[3]; x.y = cross + off + x.m[0]; }
                pos += k.size + k.mm + gm + gap; if autos(m, m1) { pos += each; } let (y, base) = (x.y, x.base); if self.b[b].base < 0. && base >= 0. { self.b[b].base = y + base; }
            }
            cross += l.cross + gx + cg;
        }
        if col { main_out } else { total }
    }

    // ---------- grid ----------
    #[allow(clippy::too_many_arguments)]
    fn tracks(&mut self, v: &[u8], avail: f32, gap: f32, em: f32, out: &mut Vec<Track>, intrinsic: bool, depth: u32) {
        if depth > 3 || v.is_empty() || v == b"none" || v.starts_with(b"subgrid") { return; } let mut p = 0; let env = self.env;
        let len = |t: &[u8]| { let t = t.trim_ascii(); let ok = !t.is_empty() && (t[0].is_ascii_digit() || t[0] == b'.' || [&b"calc("[..], b"min(", b"max(", b"clamp("].iter().any(|f| t.starts_with(f))) && !t.ends_with(b"fr"); if ok { match css::parse_len(&env, t, em) { Some(l) if intrinsic && l.pct != 0. => None, l => Some(l.map_or(0., |l| l.at(avail))) } } else { None } };
        while p < v.len() && out.len() < 500 {
            while ws(v.at(p)) { p += 1; } if p >= v.len() { break; }
            if v[p] == b'[' { let e = v.findc(b']', p).unwrap_or(v.len()); if self.lines.len() < 2000 { self.lines.extend(v[p + 1..e].split(|&c| ws(c)).filter(|t| !t.is_empty()).map(|t| (atom(t), out.len()))); } p = (e + 1).min(v.len()); continue; } if v[p] == b'"' || v[p] == b'\'' { p = v.findc(v[p], p + 1).map_or(v.len(), |e| e + 1); continue; }
            let (b, mut d) = (p, 0); while p < v.len() && (d > 0 || !ws(v[p])) { match v[p] { b'(' => d += 1, b')' => d -= 1, _ => {} } p += 1; } let t = &v[b..p]; let inside = |n: usize| t.cut(n, t.len() - 1);
            if t.starts_with(b"repeat(") {
                let x = inside(7); let Some(c) = x.findc(b',', 0) else { continue }; let mut sub = vec![]; let was = std::mem::take(&mut self.lines); self.tracks(x[c + 1..].trim_ascii(), avail, gap, em, &mut sub, intrinsic, depth + 1); let mine = std::mem::replace(&mut self.lines, was); if sub.is_empty() { continue; } let cnt = x[..c].trim_ascii();
                let n = if cnt.at(0).is_ascii_digit() { numd(cnt, 1.) as usize } else { self.auto_fit = cnt == b"auto-fit"; if intrinsic { 1 } else { let w: f32 = sub.iter().map(|t| t.fixed.unwrap_or(t.mn).max(1.) + gap).sum(); (((avail + gap) / w) as usize).max(1) } };
                for _ in 0..n { if out.len() >= 500 { break; } if self.lines.len() < 2000 { self.lines.extend(mine.iter().map(|l| (l.0, l.1 + out.len()))); } out.extend_from_slice(&sub); } continue;
            }
            let mut k = TRACK;
            if t.starts_with(b"minmax(") {
                let (x, mut q) = (inside(7), 0); let c = x.iter().position(|&c| { match c { b'(' => q += 1, b')' => q -= 1, _ => {} } c == b',' && q == 0 }); let (lo, hi) = c.map_or((x, x), |c| (&x[..c], x[c + 1..].trim_ascii()));
                if let Some(f) = len(lo) { k.mn = f; k.min_zero = true; } if hi.ends_with(b"fr") { k.fr = numd(hi, 0.).max(0.01); } else if let Some(f) = len(hi) { k.fixed = Some(f.max(k.mn)); } else if hi != b"auto" { k.hug = if hi == b"min-content" && lo == hi { 1 } else { 3 }; }
            } else if t.ends_with(b"fr") { k.fr = numd(t, 0.).max(0.01); } else if t == b"min-content" { k.hug = 1; } else if t == b"max-content" { k.hug = 2; } else if t.starts_with(b"fit-content(") { k.hug = 3; k.lim = len(inside(12)).unwrap_or(f32::INFINITY); } else { k.fixed = len(t); }
            out.push(k);
        }
    }
    /// Línea de inicio y nº de celdas de `grid-column` / `grid-row`.
    fn line_span(v: &[u8], n: usize, name: impl Fn(&[u8], bool) -> i32) -> (Option<usize>, usize) {
        let one = v.trim_ascii(); let twice; let v = if one.contains(&b'/') || !one.at(0).is_ascii_alphabetic() || one.starts_with(b"span") { v } else { twice = [one, b"/", one].concat(); &twice };   // un nombre solo vale para los dos lados
        let mut p = v.splitn(2, |&c| c == b'/'); let (mut lines, mut sp) = ([0i32; 2], 1);
        for (i, l) in lines.iter_mut().enumerate() { let t = p.next().unwrap_or(b"").trim_ascii(); if let Some(r) = t.strip_prefix(b"span") { sp = numd(r, 1.).clamp(1., 500.) as usize; } else if t.at(0).is_ascii_digit() || t.at(0) == b'-' { *l = numd(t, 0.) as i32; if *l < 0 { *l += n as i32 + 2; } } else if t.len() > 0 && t != b"auto" { *l = name(t, i == 1); } }
        let [s, e] = lines; let (st, sp) = if s > 0 && e > 0 { (Some(s.min(e) - 1), (e - s).unsigned_abs().max(1) as usize) } else if s > 0 { (Some(s - 1), sp) } else if e > 0 { (Some((e - 1 - sp as i32).max(0)), sp) } else { (None, sp) };
        (st.map(|x| x.min(499) as usize), sp.min(500))
    }
    /// Si toma las columnas (o las filas) de la rejilla que la contiene.
    fn is_sub(&self, b: Id, col: bool) -> bool { let s = self.s(b); let x = &self.b[b]; x.ty == Ty::Grid && !x.oof && self.strs.get(if col { s.gcols } else { s.grows }).starts_with(b"subgrid") && x.parent != NONE && self.b[x.parent].ty == Ty::Grid }
    /// Lo que una rejilla `subgrid` recibe por un lado: el tamaño de cada pista, descontados sus bordes (`e`) y la diferencia de huecos.
    fn handed(at: &[f32], gap: f32, mine: f32, e: (f32, f32)) -> Vec<f32> { let n = at.len() - 1; let d = (mine - gap) / 2.; (0..n).map(|i| (at[i + 1] - at[i] - gap - if i > 0 { d } else { e.0 } - if i + 1 < n { d } else { e.1 }).max(0.)).collect() }
    /// Los nombres de las líneas entre dos, contadas desde la primera.
    fn named(l: &[(Atom, usize)], from: usize, n: usize) -> Vec<(Atom, usize)> { l.iter().filter(|k| k.1 >= from && k.1 <= from + n).map(|k| (k.0, k.1 - from)).collect() }
    /// Quién ensancha las columnas de `b`: lo suyo, y lo de dentro de cada `subgrid`, que comparte sus columnas. Columna, cuántas, caja y lo que suman los bordes de por medio.
    fn wanted(&mut self, plan: &Plan, at: usize, cw: f32, e: (f32, f32), dep: u32, out: &mut Vec<(usize, usize, Id, f32)>) {
        let n = plan.cols.len(); for g in &plan.gi {
            let x = if g.c == 0 && at + g.c > 0 || dep > 0 && g.c == 0 { e.0 } else { 0. } + if dep > 0 && g.c + g.cs == n { e.1 } else { 0. };
            if dep < 8 && self.is_sub(g.b, true) { self.edges(g.b, cw); let k = &self.b[g.b]; let y = (k.m[3] + k.bd[3] + k.p[3], k.m[1] + k.bd[1] + k.p[1]); let sub = Sub { nc: g.cs, in_c: Self::named(&plan.in_c, g.c, g.cs), ..Default::default() }; let p = self.plan(g.b, 0., -1., &sub); self.wanted(&p, at + g.c, cw, (y.0 + x, y.1), dep + 1, out); }
            else { out.push((at + g.c, g.cs, g.b, x)); }
        }
    }
    /// Reparte lo de dentro de una rejilla por sus celdas.
    fn plan(&mut self, b: Id, cw: f32, def_h: f32, sub: &Sub) -> Plan {
        let s = self.s(b); let (gc, gr, em) = (s.gap_c.at(cw), s.gap_r.at(cw), s.i.font_px); let strs = self.strs; self.auto_fit = false; self.lines.clear();
        let (mut cols, mut rows) = (vec![], vec![]); self.tracks(strs.get(s.gcols), cw, gc, em, &mut cols, false, 0); let fit = self.auto_fit; let mut in_c = std::mem::take(&mut self.lines); self.tracks(strs.get(s.grows), def_h.max(0.), gr, em, &mut rows, false, 0); let mut in_r = std::mem::take(&mut self.lines);
        let own = |v: &[u8], l: &mut Vec<(Atom, usize)>| for (i, x) in v.split(|&c| c == b'[').skip(1).enumerate() { l.extend(x[..x.findc(b']', 0).unwrap_or(x.len())].split(|&c| ws(c)).filter(|t| !t.is_empty()).map(|t| (atom(t), i))); }; let set = |v: &[f32], n: usize| (0..n).map(|i| Track { fixed: v.get(i).copied(), ..TRACK }).collect::<Vec<_>>();
        if sub.nc > 0 { cols = set(&sub.w, sub.nc); in_c.extend_from_slice(&sub.in_c); own(strs.get(s.gcols), &mut in_c); } if sub.nr > 0 { rows = set(&sub.h, sub.nr); in_r.extend_from_slice(&sub.in_r); own(strs.get(s.grows), &mut in_r); }
        struct Area<'t> { n: Atom, w: &'t [u8], r: usize, c: usize, re: usize, ce: usize } let mut areas: Vec<Area> = vec![]; let (mut a_r, mut a_c, mut p, ga) = (0, 0, 0, strs.get(s.gareas));
        while p < ga.len() { let q = ga[p]; if q != b'"' && q != b'\'' { p += 1; continue; } let Some(e) = ga.findc(q, p + 1) else { break }; let mut c = 0; for t in ga[p + 1..e].split(|&c| ws(c)).filter(|t| !t.is_empty()) { let n = atom(t); if let Some(x) = areas.iter_mut().find(|x| x.n == n) { x.re = x.re.max(a_r + 1); x.ce = x.ce.max(c + 1); } else { areas.push(Area { n, w: t, r: a_r, c, re: a_r + 1, ce: c + 1 }); } c += 1; } a_c = a_c.max(c); a_r += 1; p = e + 1; }
        let it = self.items(b); while sub.nc == 0 && cols.len() < a_c.max(!s.gflow_col as usize) { cols.push(TRACK); } let mut nc = cols.len().max(1);
        let mut occ: Vec<Vec<bool>> = vec![]; fn free(occ: &[Vec<bool>], r: usize, c: usize, g: &Gi) -> bool { !occ.iter().skip(r).take(g.rs).any(|w| w.iter().skip(c).take(g.cs).any(|&x| x)) }
        let take = |occ: &mut Vec<Vec<bool>>, g: &Gi| { let (r, c) = (g.r.unwrap(), g.c.unwrap()); if occ.len() < r + g.rs { occ.resize(r + g.rs, vec![]); } for w in &mut occ[r..r + g.rs] { if w.len() < c + g.cs { w.resize(c + g.cs, false); } w[c..c + g.cs].fill(true); } };
        let mut gi: Vec<Gi> = vec![];
        for c in it {
            self.edges(c, cw); let k = self.s(c); let mut g = Gi { b: c, c: None, r: None, cs: 1, rs: 1 }; let (area, gcol, grow) = (strs.get(k.garea), strs.get(k.gcol), strs.get(k.grow_)); let named = |t: &[u8]| { let n = atom(t.trim_ascii()); areas.iter().find(|x| !t.is_empty() && x.n == n) };
            for (t, uc, ur) in [(area, true, true), (gcol, true, false), (grow, false, true)] { if let Some(x) = named(t) { if uc { g.c = Some(x.c); g.cs = x.ce - x.c; } if ur { g.r = Some(x.r); g.rs = x.re - x.r; } } }
            let (mut co, mut ro) = (gcol.to_vec(), grow.to_vec()); if area.contains(&b'/') { let mut q = area.split(|&c| c == b'/').map(|x| x.trim_ascii()).chain([&b""[..]; 4]); let mut z = || q.next().unwrap(); let (r0, c0, r1, c1) = (z(), z(), z(), z()); ro = [r0, b"/", r1].concat(); co = [c0, b"/", c1].concat(); }
            let name = |t: &[u8], end: bool, col: bool| -> i32 {   // la línea «x» es «x-start» o «x-end» si existen, o los bordes de la zona «x»
                let l = if col { &in_c } else { &in_r }; let side: &[u8] = if end { b"-end" } else { b"-start" }; let line = |n: Atom| l.iter().find(|k| k.0 == n).map(|k| k.1 as i32 + 1); let of = |t: &[u8], end: bool| named(t).map(|x| (match (col, end) { (true, false) => x.c, (true, true) => x.ce, (false, false) => x.r, _ => x.re }) as i32 + 1);
                line(atom(&[t, side].concat())).or_else(|| of(t, end)).or_else(|| line(atom(t))).or_else(|| t.strip_suffix(b"-start").and_then(|t| of(t, false))).or_else(|| t.strip_suffix(b"-end").and_then(|t| of(t, true))).unwrap_or(0)
            };
            if !co.is_empty() && g.c.is_none() { (g.c, g.cs) = Self::line_span(&co, nc, |t, e| name(t, e, true)); } if !ro.is_empty() && g.r.is_none() { (g.r, g.rs) = Self::line_span(&ro, rows.len(), |t, e| name(t, e, false)); }
            if g.c.is_none() { g.cs = g.cs.min(if s.gflow_col { 500 } else { nc }); } if sub.nc > 0 { g.cs = g.cs.min(nc); g.c = g.c.map(|c| c.min(nc - g.cs)); } if sub.nr > 0 { g.rs = g.rs.min(sub.nr); g.r = g.r.map(|r| r.min(sub.nr - g.rs)); } gi.push(g);
        }
        for g in &gi { if g.r.is_some() && g.c.is_some() { take(&mut occ, g); } }
        for g in &mut gi { if let (Some(r), None) = (g.r, g.c) { let mut c = 0; while !free(&occ, r, c, g) && c < 499 { c += 1; } g.c = Some(c); take(&mut occ, g); } }
        let (mut cr, mut cc) = (0, 0);
        for g in &mut gi {
            if g.r.is_some() { continue; }
            if let Some(c) = g.c { let mut r = 0; while !free(&occ, r, c, g) { r += 1; } g.r = Some(r); }
            else if s.gflow_col { let nr = rows.len().max(1); while !free(&occ, cr, cc, g) { cr += 1; if cr + g.rs > nr { cr = 0; cc += 1; if cc > 499 { break; } } } g.r = Some(cr); g.c = Some(cc); }
            else { while cc + g.cs > nc || !free(&occ, cr, cc, g) { cc += 1; if cc + g.cs > nc { cc = 0; cr += 1; } } g.r = Some(cr); g.c = Some(cc); }
            take(&mut occ, g);
        }
        drop(occ); let most = |v: usize, n: usize, s: usize| if n > 0 { v.min(n - s) } else { v }; let gi: Vec<Pl> = gi.into_iter().map(|g| Pl { b: g.b, c: most(g.c.unwrap_or(0), sub.nc, g.cs), r: most(g.r.unwrap_or(0), sub.nr, g.rs), cs: g.cs, rs: g.rs }).collect();
        let nr = gi.iter().map(|g| g.r + g.rs).max().unwrap_or(0); let used = gi.iter().map(|g| g.c + g.cs).max().unwrap_or(0); while cols.len() < used { cols.push(TRACK); } if fit && used > 0 && sub.nc == 0 { cols.truncate(used); }
        let mut auto_r = vec![]; self.tracks(strs.get(s.gauto_rows), 0., 0., em, &mut auto_r, false, 0); let defined = rows.len(); while sub.nr == 0 && rows.len() < nr.max(a_r) { rows.push(if auto_r.is_empty() { TRACK } else { auto_r[(rows.len() - defined) % auto_r.len()] }); }
        for x in areas.iter().take(200) { for (end, c, r) in [(&b"-start"[..], x.c, x.r), (b"-end", x.ce, x.re)] { let n = atom(&[x.w, end].concat()); in_c.push((n, c)); in_r.push((n, r)); } } Plan { cols, rows, gi, in_c, in_r }
    }
    fn grid(&mut self, b: Id) -> f32 {
        let s = self.s(b); let (cx, cy, cw) = self.content(b); let sub = self.sub.get(&b).cloned().unwrap_or_default(); let (gc, gr, def_h) = (if sub.nc > 0 { sub.gc } else { s.gap_c.at(cw) }, if sub.nr > 0 { sub.gr } else { s.gap_r.at(cw) }, self.b[b].def_h);
        let mut plan = self.plan(b, cw, def_h, &sub); let mut want = vec![]; if sub.w.is_empty() { self.wanted(&plan, 0, cw, (0., 0.), 0, &mut want); } let (mut cols, mut rows, gi) = (std::mem::take(&mut plan.cols), std::mem::take(&mut plan.rows), std::mem::take(&mut plan.gi)); let (nc, nr) = (cols.len(), rows.len());
        // Columnas: fijas, luego automáticas según contenido, luego fr con lo que sobra
        for &(c, n, k, ex) in &want { if n == 1 && cols[c].fixed.is_none() { self.minmax(k); let ex = self.mh(k) + ex; let x = &self.b[k]; let t = &mut cols[c]; if !t.min_zero { let y = &self.st[x.st as usize]; t.mn = t.mn.max(if y.clip && !y.w.fixed() { 0. } else { x.mn } + ex); } t.mx = t.mx.max(x.mx + ex); } }
        for &(c, n, k, ex) in &want { if n > 1 {
            let r = &mut cols[c..c + n]; let have = gc * (n - 1) as f32 + r.iter().map(|t| t.fixed.unwrap_or(t.mn)).sum::<f32>(); let au = r.iter().filter(|t| t.fixed.is_none()).count(); if au == 0 || r.iter().any(|t| t.fr > 0.) { continue; }
            self.minmax(k); let need = self.b[k].mn + ex - have; if need > 0. { for t in r.iter_mut().filter(|t| t.fixed.is_none()) { t.mn += need / au as f32; t.mx = t.mx.max(t.mn); } }
        } }
        for t in &mut cols { match t.hug { 1 => t.mx = t.mn, 2 => t.mn = t.mx, _ => t.mx = t.mx.min(t.lim.max(t.mn)) } }
        let (mut left, mut frs, mut sum_auto) = (cw - gc * nc.saturating_sub(1) as f32, 0., 0.); for t in &mut cols { if let Some(f) = t.fixed { t.size = f; left -= f; } else if t.fr > 0. { frs += t.fr; } else { t.size = t.mn; left -= t.mn; sum_auto += (t.mx - t.mn).max(0.); } }
        // `minmax(0, 768px)`: 768 si caben; si no, lo que quede hasta su mínimo. límite: encogen a la vez en proporción a su margen, no crecen a partes iguales
        let over = cols.iter().filter(|t| t.fr > 0.).map(|t| t.mn).sum::<f32>() - left; let soft = |t: &Track| if t.fixed.is_some() && t.min_zero { t.size - t.mn } else { 0. }; let give: f32 = cols.iter().map(soft).sum(); if over > 0. && give > 0. { for t in &mut cols { let x = soft(t) * (over / give).min(1.); t.size -= x; left += x; } }
        let room = (left - cols.iter().filter(|t| t.fr > 0.).map(|t| t.mn).sum::<f32>()).max(0.); if sum_auto > 0. { let k = (room / sum_auto).min(1.); for t in cols.iter_mut().filter(|t| t.fixed.is_none() && t.fr <= 0.) { let x = (t.mx - t.mn).max(0.) * k; t.size += x; left -= x; } }
        if frs > 0. {
            let mut act: Vec<&mut Track> = cols.iter_mut().filter(|t| t.fr > 0.).collect();
            loop { let f: f32 = act.iter().map(|t| t.fr).sum(); if let Some(i) = act.iter().position(|t| left * t.fr / f < t.mn - 0.01) { let t = act.remove(i); t.size = t.mn; left -= t.mn; if act.is_empty() { break; } } else { for t in act { t.size = (left * t.fr / f).max(0.); } break; } }
        } else if left > 0. && matches!(s.justify, Al::Auto | Al::Stretch) { let wide = |t: &Track| t.fixed.is_none() && t.hug == 0; let n = cols.iter().filter(|t| wide(t)).count(); if n > 0 { for t in cols.iter_mut().filter(|t| wide(t)) { t.size += left / n as f32; } left = 0.; } }
        let (jst, jg) = if frs <= 0. { distribute(s.justify, left, nc) } else { (0., 0.) }; let mut px = vec![cx + jst]; for t in &cols { px.push(px[px.len() - 1] + t.size + gc + jg); } let span = |g: &Pl| px[g.c + g.cs] - px[g.c] - gc - jg;
        for g in &gi {
            let (c, w) = (g.b, span(g)); let k = self.s(c); self.edges(c, w); let st = k.jself.or(s.jitems).or(Al::Stretch) == Al::Stretch && !autos(&k.m, 1) && !autos(&k.m, 3); self.set_width(c, w, !st);
            let (in_c, in_r) = (self.is_sub(c, true), self.is_sub(c, false)); if in_c || in_r {
                let k = self.s(c); let x = &mut self.b[c]; (x.cw, x.mw) = (-1., -1.); let e = (x.m[3] + x.bd[3] + x.p[3], x.m[1] + x.bd[1] + x.p[1]); let mut z = Sub::default(); if in_c { z.nc = g.cs; z.gc = if k.gap_c.set() { k.gap_c.at(w) } else { gc + jg }; z.w = Self::handed(&px[g.c..=g.c + g.cs], gc + jg, z.gc, e); z.in_c = Self::named(&plan.in_c, g.c, g.cs); }
                if in_r { z.nr = g.rs; z.gr = if k.gap_r.set() { k.gap_r.at(w) } else { gr }; z.in_r = Self::named(&plan.in_r, g.r, g.rs); } self.sub.insert(c, z);
            }
            let h = self.natural(c, self.b[c].w); self.b[c].h = h; if in_r && let Some(v) = self.subrows.remove(&c) { let x = &self.b[c]; let e = (x.m[0] + x.bd[0] + x.p[0], x.m[2] + x.bd[2] + x.p[2]); let d = (self.sub[&c].gr - gr) / 2.; for (i, v) in v.iter().enumerate() { let t = &mut rows[g.r + i]; if t.fixed.is_none() { t.size = t.size.max(v + if i > 0 { d } else { e.0 } + if i + 1 < g.rs { d } else { e.1 }); } } } else if g.rs == 1 && rows[g.r].fixed.is_none() { rows[g.r].size = rows[g.r].size.max(h + self.mv(c)); }
        }
        for r in &mut rows { r.size = r.fixed.unwrap_or(r.size.max(if r.min_zero { r.mn } else { 0. })); }
        for g in &gi { if g.rs > 1 && !self.is_sub(g.b, false) { let r = &rows[g.r..g.r + g.rs]; let have = gr * (g.rs - 1) as f32 + r.iter().map(|t| t.size).sum::<f32>(); let mut last: Option<usize> = None; for (i, t) in r.iter().enumerate() { if t.fixed.is_none() && last.is_none_or(|l| t.fr > 0. || r[l].fr <= 0.) { last = Some(i); } } let need = self.b[g.b].h + self.mv(g.b) - have; if let Some(l) = last.filter(|_| need > 0.) { rows[g.r + l].size += need; } } }
        if sub.nr > 0 && sub.h.is_empty() { self.subrows.insert(b, rows.iter().map(|r| r.size).collect()); }
        let mut hh = gr * nr.saturating_sub(1) as f32 + rows.iter().map(|r| r.size).sum::<f32>(); let rf: f32 = rows.iter().map(|r| r.fr).sum(); let dh = if def_h >= 0. { def_h } else { self.def(b, s.min_h).map_or(-1., |h| h - self.vpb(b)) }; let (mut yst, mut yg) = (0., 0.);
        if dh > hh { let ex = dh - hh; if rf > 0. { for r in rows.iter_mut().filter(|r| r.fr > 0.) { r.size += ex * r.fr / rf; } } else if matches!(s.acontent, Al::Auto | Al::Stretch) { let wide = |t: &Track| t.fixed.is_none() && t.hug == 0; let n = rows.iter().filter(|t| wide(t)).count(); for r in rows.iter_mut().filter(|t| wide(t)) { r.size += ex / n as f32; } } else { (yst, yg) = distribute(s.acontent, ex, nr); } hh = dh; }
        let mut py = vec![cy + yst]; for r in &rows { py.push(py[py.len() - 1] + r.size + gr + yg); }
        for g in &gi {
            let (c, w, h) = (g.b, span(g), py[g.r + g.rs] - py[g.r] - gr - yg); let k = self.s(c); let m = &k.m; let (ax, ay) = (k.jself.or(s.jitems).or(Al::Stretch), k.self_.or(s.items).or(Al::Stretch));
            if self.is_sub(c, false) { let x = &mut self.b[c]; (x.cw, x.mw) = (-1., -1.); let e = (x.m[0] + x.bd[0] + x.p[0], x.m[2] + x.bd[2] + x.p[2]); if let Some(z) = self.sub.get_mut(&c) { z.h = Self::handed(&py[g.r..=g.r + g.rs], gr + yg, z.gr, e); } }
            let st = ay == Al::Stretch && k.h.k == 0 && !autos(m, 0) && !autos(m, 2) && self.b[c].ty != Ty::Img && k.aspect <= 0.; let t = self.clamp_h(c, h - self.mv(c)); self.indep(c, self.b[c].w, if st && (t - self.b[c].mh).abs() > 0.01 { t } else { -1. });
            let (fx, fy) = (w - self.b[c].w - self.mh(c), h - self.b[c].h - self.mv(c)); let off = |f: f32, m0: bool, m1: bool, al: Al| if (m0 && m1) || al == Al::Center { f / 2. } else if m0 || al == Al::End { f } else { 0. };
            let x = &mut self.b[c]; x.x = px[g.c] + x.m[3] + off(fx, autos(m, 3), autos(m, 1), ax); x.y = py[g.r] + x.m[0] + off(fy, autos(m, 0), autos(m, 2), ay); let (y, base) = (x.y, x.base); if self.b[b].base < 0. && base >= 0. { self.b[b].base = y + base; }
        }
        hh
    }

    // ---------- tablas ----------
    fn table_info(&mut self, t: Id) -> Tab {
        let mut o = Tab::default();
        each!(self.b, t, c, { match self.b[c].ty { Ty::Caption => o.caps.push(c), Ty::Row => o.rows.push(c), Ty::Rgroup => each!(self.b, c, r, { if self.b[r].ty == Ty::Row { o.rows.push(r); } }), _ => {} } });
        let (mut busy, mut bmax, nr): (Vec<usize>, f32, usize) = (vec![], 0., o.rows.len());
        for (r, &row) in o.rows.iter().enumerate() {
            let mut c = 0;
            each!(self.b, row, k, {
                if self.b[k].ty != Ty::Cell { continue; } while busy.get(c).is_some_and(|&x| x > r) { c += 1; } if c >= 1000 { break; }
                let (mut cs, mut rs) = (1, 1); if !self.b[k].anon { let n = self.b[k].node; cs = numd(self.d.attr(n, a!("colspan")), 1.).clamp(1., 1000.) as usize; rs = numd(self.d.attr(n, a!("rowspan")), 1.) as usize; if rs == 0 { rs = nr; } } rs = rs.min(nr - r);
                if busy.len() < c + cs { busy.resize(c + cs, 0); } busy[c..c + cs].fill(r + rs); o.cells.push(CellAt { b: k, r, c, rs, cs }); let bw = &self.s(k).bw; bmax = bmax.max(bw[3]).max(bw[0]); c += cs;
            });
        }
        let n = busy.len(); o.cmin = vec![0.; n]; o.cmax = vec![0.; n]; o.cpct = vec![0.; n]; o.fix = vec![false; n]; let ts = self.s(t); if ts.i.collapse { o.sp = -bmax; o.sp_v = -bmax; } else { o.sp = ts.i.sp_h; o.osp = o.sp; o.sp_v = ts.i.sp_v; o.osp_v = o.sp_v; }
        for multi in [false, true] { for k in &o.cells {
            if (k.cs > 1) != multi { continue; } self.minmax(k.b); let w = self.s(k.b).w; let (mut mn, mut mx) = (self.b[k.b].mn, self.b[k.b].mx);
            if w.fixed() { mn = self.calc_minmax(k.b, AUTO).0; mx = mx.max(mn); self.b[k.b].mn = mn; self.b[k.b].mx = mx; }   // el ancho pedido no puede recortar el contenido
            if !multi { let c = k.c; o.cmin[c] = o.cmin[c].max(mn); o.cmax[c] = o.cmax[c].max(mx); if w.set() { if w.pct != 0. { o.cpct[c] = o.cpct[c].max(w.pct); } else { o.fix[c] = true; } } continue; }
            let (r, sp) = (k.c..k.c + k.cs, o.sp * (k.cs - 1) as f32); let hn = sp + o.cmin[r.clone()].iter().sum::<f32>(); let hx = sp + o.cmax[r.clone()].iter().sum::<f32>();
            for i in r { if mn > hn { o.cmin[i] += (mn - hn) * if hx > 0. { o.cmax[i] / hx } else { 1. / k.cs as f32 }; } if mx > hx { o.cmax[i] += (mx - hx) / k.cs as f32; } o.cmax[i] = o.cmax[i].max(o.cmin[i]); }
        } }
        o
    }
    fn table(&mut self, b: Id) -> f32 {
        let t = self.table_info(b); let (cx, cy, cw) = self.content(b); let mut y = cy; let n = t.cmin.len();
        for &c in &t.caps { self.edges(c, cw); self.b[c].cw = -1.; self.indep(c, cw - self.mh(c), -1.); let mv = self.mv(c); let x = &mut self.b[c]; x.x = cx + x.m[3]; x.y = y + x.m[0]; if !self.s(c).i.below { y += self.b[c].h + mv; } }
        if n == 0 { return self.feet(&t, y) - cy; }
        let av = cw - t.sp * (n - 1) as f32 - 2. * t.osp; let mut w = vec![0f32; n]; let (mut rest, mut mn, mut mx, mut au, mut fixed, mut auto_mx) = (av, 0., 0., 0., 0., 0.);
        for i in 0..n { if t.cpct[i] > 0. { w[i] = t.cmin[i].max(t.cpct[i] * av); rest -= w[i]; } else { mn += t.cmin[i]; mx += t.cmax[i]; if t.fix[i] { fixed += 1.; } else { au += 1.; auto_mx += t.cmax[i]; } } }
        for i in 0..n { if t.cpct[i] <= 0. { w[i] = if rest >= mx { t.cmax[i] + if au == 0. { (rest - mx) / fixed } else if t.fix[i] { 0. } else { (rest - mx) * if auto_mx > 0. { t.cmax[i] / auto_mx } else { 1. / au } } } else { t.cmin[i] + if mx > mn { (rest - mn).max(0.) * (t.cmax[i] - t.cmin[i]) / (mx - mn) } else { 0. } }; } }
        if t.cpct.iter().all(|p| *p > 0.) { let s: f32 = w.iter().sum(); if s < av { for q in &mut w { *q *= av / s; } } }   // todas en % y no llegan a 100: se reparten lo que sobra
        if self.s(b).tfixed && self.s(b).w.set() {   // manda la primera fila; lo que no dice nada se reparte a partes iguales
            let mut set = vec![-1f32; n]; for c in t.cells.iter().filter(|c| c.r == 0) { let sw = self.s(c.b).w; if sw.set() { self.edges(c.b, cw); let v = (self.outer_w(c.b, sw, av) - t.sp * (c.cs - 1) as f32) / c.cs as f32; set[c.c..c.c + c.cs].fill(v.max(0.)); } }
            let sum: f32 = set.iter().map(|v| v.max(0.)).sum(); let free = set.iter().filter(|v| **v < 0.).count(); for (w, v) in w.iter_mut().zip(set) { *w = if v < 0. { (av - sum).max(0.) / free as f32 } else if free == 0 && sum > 0. { v * (av / sum).max(1.) } else { v }; }
        }
        let mut x = vec![t.osp]; for v in &w { x.push(x[x.len() - 1] + v + t.sp); } let nr = t.rows.len(); let mut h: Vec<f32> = t.rows.iter().map(|&r| { let l = self.s(r).h; if l.set() { l.px } else { 0. } }).collect(); let mut nat = vec![];
        for c in &t.cells { self.edges(c.b, cw); self.b[c.b].cw = -1.; self.indep(c.b, x[c.c + c.cs] - x[c.c] - t.sp, -1.); let ch = self.b[c.b].h; nat.push(ch); if c.rs == 1 { h[c.r] = h[c.r].max(ch); } }
        for (c, &ch) in t.cells.iter().zip(&nat) { if c.rs > 1 { let have = t.sp_v * (c.rs - 1) as f32 + h[c.r..c.r + c.rs].iter().sum::<f32>(); if ch > have { h[c.r + c.rs - 1] += ch - have; } } }
        let total = 2. * t.osp_v + t.sp_v * nr.saturating_sub(1) as f32 + h.iter().sum::<f32>(); let dh = self.b[b].def_h; if dh > total && nr > 0 { for q in &mut h { *q += (dh - total) / nr as f32; } }
        y += t.osp_v; let mut ry = vec![y]; for v in &h { ry.push(ry[ry.len() - 1] + v + t.sp_v); }
        for (i, &r) in t.rows.iter().enumerate() { let k = &mut self.b[r]; k.x = cx; k.y = ry[i]; k.w = cw; k.h = h[i]; }
        each!(self.b, b, g, { if self.b[g].ty != Ty::Rgroup { continue; } let (mut lo, mut hi) = (f32::MAX, 0f32); each!(self.b, g, r, { let k = &self.b[r]; if k.ty == Ty::Row { lo = lo.min(k.y); hi = hi.max(k.y + k.h); } }); if lo == f32::MAX { lo = y; hi = y; } each!(self.b, g, r, { let k = &mut self.b[r]; k.x = 0.; k.y -= lo; }); let k = &mut self.b[g]; k.x = cx; k.y = lo; k.w = cw; k.h = hi - lo; });
        for (c, &ch) in t.cells.iter().zip(&nat) {
            let hh = ry[c.r + c.rs] - ry[c.r] - t.sp_v; let dy = match self.s(c.b).valign { Va::Middle => (hh - ch) / 2., Va::Bottom => hh - ch, _ => 0. }; let k = &mut self.b[c.b]; k.x = x[c.c]; k.y = 0.; k.h = hh; let base = k.base;
            if dy > 0.5 { k.cw = -1.; k.mw = -1.; self.lower(c.b, dy.floor()); }
            if self.b[b].base < 0. && c.r == 0 && base >= 0. { self.b[b].base = ry[0] + base + dy.max(0.); }
        }
        self.feet(&t, if nr > 0 { ry[nr] - t.sp_v + t.osp_v } else { y }) - cy
    }
    /// Los títulos que van debajo de la tabla, que acaba ahí. Dice dónde acaban ellos.
    fn feet(&mut self, t: &Tab, mut y: f32) -> f32 { for &c in &t.caps { if self.s(c).i.below { let mv = self.mv(c); let x = &mut self.b[c]; x.y = y + x.m[0]; y += x.h + mv; } } y }

    // ---------- pasada final: absolutos, desplazamientos y extensión visible ----------
    /// ax, ay: posición absoluta del padre.
    fn place_abs(&mut self, c: Id, ax: f32, ay: f32) {
        let s = self.s(c); let (mut x, mut y, mut w, mut h) = (0., 0., self.env.vw, self.env.vh); let ty = self.b[c].ty;
        if s.pos == Pos::Absolute {
            let mut p = self.b[c].parent; while p != NONE { let k = self.s(p); if !self.b[p].anon && (k.pos != Pos::Static || !k.tr.is_empty()) { break; } p = self.b[p].parent; }
            if p != NONE { let cb = &self.b[p]; w = cb.w - cb.bd[1] - cb.bd[3]; h = cb.h - cb.bd[0] - cb.bd[2]; x = cb.bd[3]; y = cb.bd[0]; if cb.ty == Ty::Inline { w = self.env.vw; h = 0.; } while p != NONE { x += self.b[p].x; y += self.b[p].y; p = self.b[p].parent; } }
        }
        self.edges(c, w); let i = &s.inset; let [t, r, bo, l] = [i[0].at(h), i[1].at(w), i[2].at(h), i[3].at(w)]; let [st, sr, sb, sl] = [i[0].set(), i[1].set(), i[2].set(), i[3].set()];
        if sl && sr && s.w.k == 0 && !matches!(ty, Ty::Img | Ty::Ctl) { let v = w - l - r - self.mh(c); self.b[c].w = self.clamp_w(c, v, w).max(self.hpb(c)); } else { self.set_width(c, if sl { w - l } else if sr { w - r } else { w }, true); if s.w.set() && s.w.pct != 0. { let v = self.outer_w(c, s.w, w); self.b[c].w = self.clamp_w(c, v, w); } }
        let fh = if s.h.set() { self.clamp_h(c, self.outer_h(c, s.h, h)) } else if st && sb && ty != Ty::Img && s.h.k == 0 { self.clamp_h(c, h - t - bo - self.mv(c)).max(self.vpb(c)) } else { -1. };
        self.b[c].cw = -1.; let (mut sx, mut sy) = (self.b[c].x, self.b[c].y); self.indep(c, self.b[c].w, fh);
        let p = self.b[c].parent; let ps = self.s(p); let grid = self.b[p].ty == Ty::Grid; if grid || self.b[p].ty == Ty::Flex {   // sin coordenadas, se alinea como si estuviera solo dentro
            let (cx, cy, cw) = self.content(p); let (fx, fy) = (cw - self.b[c].w - self.mh(c), self.b[p].h - self.vpb(p) - self.b[c].h - self.mv(c)); let main = if !ps.rev { ps.justify } else { match ps.justify { Al::End => Al::Start, Al::Auto | Al::Start => Al::End, j => j } }; let cross = s.self_.or(ps.items);
            let (ax, ay) = if grid { (s.jself.or(ps.jitems), cross) } else if ps.col { (cross, main) } else { (main, cross) }; let off = |f: f32, a: Al| match a { Al::Center | Al::Around | Al::Evenly => f / 2., Al::End => f, _ => 0. }; sx = cx + off(fx, ax); sy = cy + off(fy, ay);
        } let k = &mut self.b[c];
        if sl && sr && autos(&s.m, 1) && autos(&s.m, 3) { k.m[3] = ((w - l - r - k.w) / 2.).max(0.); } if st && sb && autos(&s.m, 0) && autos(&s.m, 2) { k.m[0] = ((h - t - bo - k.h) / 2.).max(0.); }
        k.x = if sl { x + l + k.m[3] - ax } else if sr { x + w - r - k.w - k.m[1] - ax } else { sx + k.m[3] }; k.y = if st { y + t + k.m[0] - ay } else if sb { y + h - bo - k.h - k.m[2] - ay } else { sy + k.m[0] };
    }
    fn finish(&mut self, b: Id, ax: f32, ay: f32, clipped: bool, fixed: bool) {
        let over = if self.b[b].ty == Ty::Ctl { self.over(b) } else { None }; let (ox, oy) = (ax + self.off.0, ay + self.off.1); let k = &mut self.b[b]; k.ov_t = 0.; k.ov_b = k.h; if let Some(q) = over { k.ov_t = q[1]; k.ov_b = q[1] + q[3]; self.wide.insert(b, q); } let free = !clipped && !fixed; if free { self.doc_h = self.doc_h.max(oy + k.h); if ox + k.w < self.env.vw * 4. { self.doc_w = self.doc_w.max(ox + k.w); } }
        for f in &k.frags { k.ov_b = k.ov_b.max(f.y + f.h); k.ov_t = k.ov_t.min(f.y); if free { self.doc_h = self.doc_h.max(oy + f.y + f.h); } }
        let clip = self.s(b).clip && !self.b[b].anon;
        each!(self.b, b, c, {
            if self.b[c].ty == Ty::Text { continue; } let s = self.s(c); let anon = self.b[c].anon; let fx = fixed || (!anon && s.pos == Pos::Fixed);
            if self.b[c].oof { self.place_abs(c, ax, ay); }
            else if !anon && s.pos == Pos::Relative { let (cw, ch) = (self.b[b].w, self.b[b].def_h); let i = &s.inset; let v = |l: Len| l.set() && (l.pct == 0. || ch >= 0.); let k = &mut self.b[c]; if i[3].set() { k.x += i[3].at(cw); } else if i[1].set() { k.x -= i[1].at(cw); } if v(i[0]) { k.y += i[0].at(ch); } else if v(i[2]) { k.y -= i[2].at(ch); } }
            let k = &self.b[c]; let (x, y) = (k.x, k.y); let f = if anon { None } else { fx_of(&self.env, self.strs, s, k) }; let was = self.off; if let Some((x, y)) = f.and_then(|f| f.slide()) { self.off = (was.0 + x, was.1 + y); } self.finish(c, ax + x, ay + y, clipped || (s.clip && !anon), fx); self.off = was; if let Some(f) = f { self.fx.insert(c, f); } if let Some(v) = veil_of(&self.env, self.strs, s, &self.b[c]) { self.veils.insert(c, v); }
            let free_abs = s.pos == Pos::Absolute && !anon && self.s(b).pos == Pos::Static; let (t, o) = tall(f.as_ref(), self.b[c].ov_t, self.b[c].ov_b); let k = &mut self.b[b]; if fx { k.ov_t = -1e9; k.ov_b = 1e9; } else if !clip || free_abs { k.ov_t = k.ov_t.min(y + t); k.ov_b = k.ov_b.max(y + o); }
        });
    }
}

/// `sty` recibe además los estilos de las cajas anónimas; `base` es cuántos había antes.
pub fn layout(d: &Dom, sty: &mut Styles, base: usize, im: &mut Images, ctls: &Map<Id, Ctl>, gone: &Set, env: Env) -> Lay { lay(d, sty, base, im, ctls, gone, env, None) }
/// Ancho que ocuparía la página si nada la limitara.
pub fn natural(d: &Dom, sty: &mut Styles, base: usize, im: &mut Images, ctls: &Map<Id, Ctl>, gone: &Set, env: Env) -> f32 { let mut w = 0.; lay(d, sty, base, im, ctls, gone, env, Some(&mut w)); w }
#[allow(clippy::too_many_arguments)]
fn lay(d: &Dom, sty: &mut Styles, base: usize, im: &mut Images, ctls: &Map<Id, Ctl>, gone: &Set, env: Env, wide: Option<&mut f32>) -> Lay {
    sty.v.truncate(base); if sty.of.is_empty() { return Lay::default(); } let hs = sty.of[d.html as usize][0]; if hs == NONE || sty.v[hs as usize].display == Display::None { return Lay::default(); }
    let mut z = Builder { d, gone, sty, b: Tree::default(), text: String::new(), anon: Map::default(), on: NONE }; let st = z.anon_style(hs); let root = z.mk(d.html, st, Ty::Block, false); z.b[root].oof = false; z.build(d.html, root); let tops = z.over_all(root); z.fixup(root); debug_assert_eq!(z.st(root).display, Display::Block);
    let (mut b, mut text) = (z.b, z.text); text.push('…'); let r = &mut b[root]; r.w = env.vw; r.def_h = env.vh; let sty = &*sty;
    let mut k = L { d, st: &sty.v, strs: &sty.strs, of: &sty.of, ctls, im, b, t: &text, env, doc_w: 0., doc_h: 0., off: (0., 0.), fx: Map::default(), veils: Map::default(), wide: Map::default(), auto_fit: false, lines: vec![], sub: Map::default(), subrows: Map::default() };
    if let Some(w) = wide { k.minmax(root); *w = k.b[root].mx; return Lay::default(); }
    let h = k.blocks(root, &mut Floats::default(), 0., 0., true); k.b[root].h = h.max(env.vh); k.b[root].def_h = env.vh; k.finish(root, 0., 0., false, false);
    let (mut b, w, h, fx, wide, veils) = (k.b, k.doc_w, k.doc_h.max(env.vh), k.fx, k.wide, k.veils); b.0.shrink_to_fit(); text.shrink_to_fit(); let w = if [d.html, d.body].iter().any(|&n| n != NONE && sty.of[n as usize][0] != NONE && matches!(sty.v[sty.of[n as usize][0] as usize].roll & 7, 1 | 2)) { env.vw } else { w }; Lay { b, text, w, h, fx, wide, veils, tops, ..Default::default() }
}

// ---------- consultas ----------
impl Lay {
    pub fn txt(&self, off: u32, len: u32) -> &str { &self.text[off as usize..(off + len) as usize] }
    /// Primera caja de un nodo.
    pub fn box_of(&self, n: Id) -> Option<Id> {
        let ix = self.ix.get_or_init(|| { let mut v = vec![]; for (i, k) in self.b.0.iter().enumerate().skip(1) { if k.anon || k.ty == Ty::Text { continue; } let n = k.node as usize; if v.len() <= n { v.resize(n + 1, NONE); } if v[n] == NONE { v[n] = i as Id; } } v });
        ix.get(n as usize).copied().filter(|&i| i != NONE)
    }
    /// Cuánto mide lo de dentro de una caja, contando lo que no cabe.
    pub fn full(&self, st: &[Style], b: Id) -> [f32; 2] {
        fn far(l: &Lay, st: &[Style], b: Id) -> [f32; 2] { let k = &l.b[b]; let mut r = [k.w, k.h]; let s = &st[k.st as usize]; if !(s.clip && !k.anon) { for f in &k.frags { r = [r[0].max(f.x + f.w), r[1].max(f.y + f.h)]; } each!(l.b, b, c, { if let Some(q) = one(l, st, s, c) { r = [r[0].max(q[0]), r[1].max(q[1])]; } }); } r }
        fn one(l: &Lay, st: &[Style], up: &Style, c: Id) -> Option<[f32; 2]> { let k = &l.b[c]; if k.ty == Ty::Text { return None; } if k.oof && !k.anon && (st[k.st as usize].pos == Pos::Fixed || up.pos == Pos::Static) { return None; } let q = far(l, st, c); let q = l.fx.get(&c).map_or(q, |f| { let q = f.bounds([0., 0., q[0], q[1]]); [q[2], q[3]] }); Some([k.x + q[0], k.y + q[1]]) }
        let k = &self.b[b]; let s = &st[k.st as usize]; let (l, t) = (k.bd[3], k.bd[0]); let mut r = [k.w - l - k.bd[1], k.h - t - k.bd[2]]; let own = r; let mut add = |q: [f32; 2], p: [f32; 2]| for i in 0..2 { r[i] = r[i].max(q[i] - [l, t][i] + p[i]); };
        for f in &k.frags { add([f.x + f.w, f.y + f.h], [0., k.p[2]]); } each!(self.b, b, c, { if let Some(q) = one(self, st, s, c) { let x = &self.b[c]; add(q, if x.oof { [0.; 2] } else { [0., k.p[2] + x.m[2].max(0.)] }); } }); [0, 1].map(|i| if r[i] < own[i] + 1. { own[i] } else { r[i] })
    }
    /// Pone a cada caja lo que se ha desplazado lo de dentro, sin pasarse. `at`: lo que lleva cada nodo.
    pub fn roll(&mut self, st: &[Style], at: &mut Map<Id, [f32; 2]>) {
        (self.rolls, self.loose) = Default::default(); let mut was = std::mem::take(at); let mut moved = false;
        for b in 1..self.b.0.len() as Id {
            let k = &self.b[b]; let s = &st[k.st as usize]; if !s.clip || k.anon || matches!(k.ty, Ty::Text | Ty::Inline | Ty::Img) { continue; } let can = s.rolls(); let old = if was.contains_key(&k.node) && self.box_of(k.node) == Some(b) { was.remove(&k.node) } else { None }; if can == [false; 2] && old.is_none() { continue; }
            let (n, size, full) = (k.node, [k.w - k.bd[1] - k.bd[3], k.h - k.bd[0] - k.bd[2]], self.full(st, b)); if full == size { continue; } let v = old.map_or([0.; 2], |o| [0, 1].map(|i| o[i].clamp(0., (full[i] - size[i]).max(0.)).round())); if v != [0.; 2] { at.insert(n, v); moved = true; } self.rolls.insert(b, Roll { at: v, full, size, can });
        }
        if !moved { return; } for b in 1..self.b.0.len() as Id {
            let k = &self.b[b]; if !k.oof || k.anon { continue; } let fixed = st[k.st as usize].pos == Pos::Fixed; let mut v = [0.; 2]; let mut p = k.parent; while p != NONE { let q = &self.b[p]; let s = &st[q.st as usize]; if !fixed && !q.anon && (s.pos != Pos::Static || !s.tr.is_empty()) { break; } if let Some(r) = self.rolls.get(&p) { v = [v[0] + r.at[0], v[1] + r.at[1]]; } p = q.parent; } if v != [0.; 2] { self.loose.insert(b, v); }
        }
    }
    /// Lo que hay que sumar a la posición de una caja en su padre: lo que se ha desplazado él, si va con él.
    pub fn shift(&self, b: Id) -> [f32; 2] { if self.rolls.is_empty() { return [0.; 2]; } let r = self.rolls.get(&self.b[b].parent).map_or([0.; 2], |r| r.at); let l = self.loose.get(&b).copied().unwrap_or_default(); [l[0] - r[0], l[1] - r[1]] }
    /// Cambia cómo se pinta una caja. Dice si es distinto de lo que había.
    pub fn set(&mut self, b: Id, f: Option<Fx>) -> bool {
        let was = self.fx.get(&b).copied(); if was == f { return false; } match f { Some(f) => { self.fx.insert(b, f); } None => { self.fx.remove(&b); } }
        if was.map(|f| f.m) != f.map(|f| f.m) { let mut p = self.b[b].parent; while p != NONE { let k = &mut self.b[p]; (k.ov_t, k.ov_b) = (-1e9, 1e9); p = k.parent; } } true   // ya no se sabe hasta dónde llega lo de dentro
    }
    /// Pone a una caja lo que diga su estilo, si no está en marcha.
    pub fn still(&mut self, c: &Env, sty: &Styles, b: Id) { let f = fx_of(c, &sty.strs, &sty.v[self.b[b].st as usize], &self.b[b]); self.set(b, f); match veil_of(c, &sty.strs, &sty.v[self.b[b].st as usize], &self.b[b]) { Some(v) => { self.veils.insert(b, v); } None => { self.veils.remove(&b); } } }
    /// Entre qué alturas de la página se pinta una caja con lo que lleva dentro. `own`: contando con su propia transformación.
    /// `halo`: cuánto pueden sobresalir las sombras, que aquí no están contadas.
    pub fn rows(&self, st: &[Style], b: Id, own: bool, halo: f32) -> [f32; 2] {
        let (mut t, mut o, mut p) = (self.b[b].ov_t - halo, self.b[b].ov_b + halo, b); while p != NONE { let k = &self.b[p]; if own || p != b { (t, o) = tall(self.fx.get(&p), t, o); } if !k.anon && matches!(st[k.st as usize].pos, Pos::Fixed | Pos::Sticky) { return FULL; } let y = k.y + self.shift(p)[1]; t += y; o += y; p = k.parent; } if t < -1e8 || o > 1e8 { FULL } else { [t, o] }
    }
    /// Hasta dónde llega lo que se pinta de una caja, desde su esquina: izquierda, arriba, derecha y abajo.
    pub fn reach(&self, st: &[Style], b: Id) -> [f32; 4] {
        let k = &self.b[b]; let s = &st[k.st as usize]; let e = s.i.font_px * 0.3 + shade::far(&s.i.shade); let mut r = [if k.marker != 0 { -9. * e } else { 0. }, 0., k.w, k.h]; let mut add = |x0: f32, y0: f32, x1: f32, y1: f32| r = [r[0].min(x0), r[1].min(y0), r[2].max(x1), r[3].max(y1)]; for f in &k.frags { add(f.x - e, f.y - e, f.x + f.w + e, f.y + f.h + e); } if let Some(q) = self.wide.get(&b) { add(q[0], q[1], q[0] + q[2], q[1] + q[3]); } let q = if k.anon { 0. } else { shade::far(&s.shade) }; if q > 0. { add(-q, -q, k.w + q, k.h + q); }
        if !(s.clip && !k.anon && s.pos != Pos::Static) { each!(self.b, b, c, { let k = &self.b[c]; if k.ty == Ty::Text { continue; } if !k.anon && st[k.st as usize].pos == Pos::Fixed { return [-1e9, -1e9, 1e9, 1e9]; } let q = self.reach(st, c); let q = self.fx.get(&c).map_or(q, |f| f.bounds(q)); add(k.x + q[0], k.y + q[1], k.x + q[2], k.y + q[3]); }); } r
    }
    /// Lo opacos que son los elementos que rodean a un trozo de línea, que no tienen caja.
    pub fn faint(&self, mut b: Id) -> f32 { let mut o = 1.; if self.fx.is_empty() { return o; } while matches!(self.b[b].ty, Ty::Text | Ty::Inline) && self.b[b].parent != NONE { if let Some(f) = self.fx.get(&b) { o *= f.op; } b = self.b[b].parent; } o }
    /// Posición de un nodo en la página tal como se ve, ya transformado: x, y, ancho, alto.
    pub fn pos(&self, n: Id) -> Option<[f32; 4]> {
        let r = self.flat(n)?; if self.fx.is_empty() && self.rolls.is_empty() { return Some(r); } let mut b = self.box_of(n)?; let line = self.b[b].ty == Ty::Inline; if line { b = self.b[b].parent; } let mut up = vec![]; let mut p = b; while p != NONE { up.push(p); p = self.b[p].parent; } if !up.iter().any(|p| self.fx.contains_key(p) || self.rolls.contains_key(p)) { return Some(r); }
        let (x, y) = up.iter().fold((0., 0.), |(x, y), &p| (x + self.b[p].x, y + self.b[p].y)); let mut q = [r[0] - x, r[1] - y, r[0] - x + r[2], r[1] - y + r[3]]; if let Some(r) = self.rolls.get(&b).filter(|_| line) { let [x, y] = r.at; q = [q[0] - x, q[1] - y, q[2] - x, q[3] - y]; } for p in up { if let Some(f) = self.fx.get(&p) { q = f.bounds(q); } let k = &self.b[p]; let s = self.shift(p); let (x, y) = (k.x + s[0], k.y + s[1]); q = [q[0] + x, q[1] + y, q[2] + x, q[3] + y]; } Some([q[0], q[1], q[2] - q[0], q[3] - q[1]])   // límite: con varios giros uno dentro de otro, un poco de más
    }
    /// Lo mismo, contando que lo fijo y lo pegajoso acompañan a la ventana: `scroll`, lo que se ha desplazado la página.
    // límite: algo fijo y además girado o agrandado sale como si no lo estuviera
    pub fn shown(&self, st: &[Style], n: Id, scroll: [f32; 2], vh: f32) -> Option<[f32; 4]> {
        let r = self.pos(n)?; let c = self.box_of(n)?; let (mut b, mut with) = (c, false); while b != NONE { let k = &self.b[b]; with |= !k.anon && matches!(st[k.st as usize].pos, Pos::Fixed | Pos::Sticky); b = k.parent; } if !with { return Some(r); }
        let k = &self.b[c]; Some(self.local(st, n, 0., 0., scroll, vh).map_or(r, |(at, _)| [-at[0] - k.bd[3] - k.p[3], -at[1] - k.bd[0] - k.p[0], r[2], r[3]]))
    }
    /// Dónde está colocado, sin contar las transformaciones ni lo que se haya desplazado.
    pub fn flat(&self, n: Id) -> Option<[f32; 4]> {
        let c = self.box_of(n)?; let abs = |mut p: Id| { let (mut x, mut y) = (0., 0.); while p != NONE { x += self.b[p].x; y += self.b[p].y; p = self.b[p].parent; } (x, y) };
        if self.b[c].ty == Ty::Inline {
            let mut p = c; while self.b[p].ty == Ty::Inline && self.b[p].parent != NONE { p = self.b[p].parent; } let (x, y) = abs(p);
            let inside = |mut q: Id| { while q != NONE { if q == c { return true; } q = self.b[q].parent; } false }; if let Some(f) = self.b[p].frags.iter().find(|f| inside(f.b)) { return Some([x + f.x, y + f.y, f.w, f.h]); }
        }
        let (x, y) = abs(c); Some([x, y, self.b[c].w, self.b[c].h])
    }
    /// Nodo más alto en ese punto de la página, o NONE. `scroll` y `vh`: dónde empieza lo que se ve, y cuánto.
    pub fn hit(&self, st: &[Style], x: f32, y: f32, scroll: [f32; 2], vh: f32) -> Id { self.over(st, x, y, scroll, vh).0 }
    /// Y si es texto.
    pub fn over(&self, st: &[Style], x: f32, y: f32, scroll: [f32; 2], vh: f32) -> (Id, bool) {
        if self.b.0.is_empty() { return (NONE, false); } let (l, t) = (x.floor() as i32, y.floor() as i32); let mut p = Probe { l: self, st, x, y, best: NONE, text: false, want: NONE, at: None }; Walk::new(self, st, [l, t, l + 1, t + 1], scroll, vh).go(&mut p, 0., 0.); (p.best, p.text)
    }
    /// Dónde cae un punto de la página en un nodo, contado desde lo de dentro de su caja como si nada la girase ni la moviera, y cuánto mide eso.
    pub fn local(&self, st: &[Style], n: Id, x: f32, y: f32, scroll: [f32; 2], vh: f32) -> Option<([f32; 2], [f32; 2])> { if self.b.0.is_empty() || n == NONE { return None; } let mut p = Probe { l: self, st, x, y, best: NONE, text: false, want: n, at: None }; Walk::new(self, st, FAR, scroll, vh).go(&mut p, 0., 0.); p.at }
}
/// A dónde va un punto en una caja transformada que está en `at`, como si no lo estuviera.
pub fn under(f: &Fx, (x, y): (f32, f32), p: (f32, f32)) -> Option<(f32, f32)> { let q = svg::to(&svg::undo(&f.m)?, (p.0 - x, p.1 - y)); Some(((q.0 + x).clamp(-1e8, 1e8), (q.1 + y).clamp(-1e8, 1e8))) }
const FAR: Rect = [-100_000_000, -100_000_000, 100_000_000, 100_000_000];
        /// Busca lo que hay en un punto o, si ya se sabe quién (`want`), dónde le cae a él (`at`).
        struct Probe<'a> { l: &'a Lay, st: &'a [Style], x: f32, y: f32, best: Id, /** y es texto que se puede seleccionar */ text: bool, want: Id, at: Option<([f32; 2], [f32; 2])> }
        impl Probe<'_> { fn see(&mut self, b: Id, [x, y, w, h]: [f32; 4], c: Rect) { let k = &self.l.b[b]; let i = &self.st[k.st as usize].i; if i.visible && !i.ghost && c[2] > c[0] && c[3] > c[1] && self.x >= x && self.x < x + w && self.y >= y && self.y < y + h { self.best = k.node; self.text = k.ty == Ty::Text && !i.nosel && matches!(i.cursor, 0 | 2 | 3); } } }
        impl Eye for Probe<'_> {
            fn own(&mut self, b: Id, x: f32, y: f32, c: Rect) { let k = &self.l.b[b]; if self.want != NONE { if self.want == k.node && self.at.is_none() && !k.anon { let (l, t) = (k.bd[3] + k.p[3], k.bd[0] + k.p[0]); self.at = Some(([self.x - x - l, self.y - y - t], [k.w - l - k.bd[1] - k.p[1], k.h - t - k.bd[2] - k.p[2]])); } return; } if k.ty != Ty::Inline { let q = self.l.wide.get(&b).copied().unwrap_or([0., 0., k.w, k.h]); self.see(b, [x + q[0], y + q[1], q[2], q[3]], c); } }
            fn frag(&mut self, f: &Frag, x: f32, y: f32, c: Rect) { self.see(f.b, [x + f.x, y + f.y, f.w, f.h], c); }
            fn veil(&mut self, w: &Walk, _: Id, v: &Veil, (x, y): (f32, f32), clip: Rect, go: Go<Self>) { if self.want != NONE || v.holds((self.x - x, self.y - y)) { go(self, w, (0., 0.), clip); } }
            // el punto se lleva a donde estaría sin transformar
            fn group(&mut self, w: &Walk, _: Id, f: &Fx, at: (f32, f32), clip: Rect, go: Go<Self>) { if clip[2] <= clip[0] || clip[3] <= clip[1] { return; } let Some(p) = under(f, at, (self.x, self.y)) else { return }; let was = (self.x, self.y); (self.x, self.y) = p; let (l, t) = (self.x.floor() as i32, self.y.floor() as i32); let all = if self.want != NONE { FAR } else { [l, t, l + 1, t + 1] }; go(self, &w.within(all, w.at), (0., 0.), all); (self.x, self.y) = was; }
        }

// ---------- orden de las capas ----------
/// Quien mira la página en el orden en que se pinta: el pintor, y quien busca lo que hay bajo el ratón. Así lo que se ve es lo que se pulsa.
pub trait Eye {
    fn own(&mut self, b: Id, x: f32, y: f32, clip: Rect); fn frag(&mut self, f: &Frag, x: f32, y: f32, clip: Rect);
    /// Una caja redondeada que recorta lo que lleva dentro: `f` lo recorre.
    fn round(&mut self, _b: Id, _at: (f32, f32), _clip: Rect, f: &mut dyn FnMut(&mut Self)) where Self: Sized { f(self); }
    /// La marca de por dónde va una caja con desplazamiento propio.
    fn bar(&mut self, _b: Id, _r: &Roll, _at: (f32, f32), _clip: Rect) {}
    /// Una caja transformada o algo transparente, con todo lo que lleva dentro. `go` la recorre: con qué, cuánto se mueve de sitio y hasta dónde se ve.
    fn group(&mut self, w: &Walk, b: Id, f: &Fx, at: (f32, f32), clip: Rect, go: Go<Self>) where Self: Sized;
    /// Una caja con todo lo que lleva dentro que se recorta con una forma, se filtra o se mezcla.
    fn veil(&mut self, w: &Walk, _b: Id, _v: &Veil, _at: (f32, f32), clip: Rect, go: Go<Self>) where Self: Sized { go(self, w, (0., 0.), clip); }
}
pub type Go<'a, E> = &'a mut dyn FnMut(&mut E, &Walk, (f32, f32), Rect);
/// Algo posicionado que espera su turno.
#[derive(Clone, Copy)]
struct Def { b: Id, x: f32, y: f32, clip: Rect, ab: Rect, z: i32, port: (f32, f32, Rect) }
/// `all`: lo que se mira. `at` y `vh`: dónde empieza la ventana, en las mismas medidas, y cuánto tiene de alto. `port`: su altura, y hasta dónde se ve, de lo que se desplaza más de cerca.
#[derive(Clone, Copy)]
pub struct Walk<'a> { pub l: &'a Lay, pub st: &'a [Style], pub all: Rect, pub at: [f32; 2], pub vh: f32, /** cuánto pueden sobresalir las sombras: lo que está fuera por menos, también se mira */ pub halo: f32, pub port: (f32, f32, Rect) }
impl<'a> Walk<'a> {
    pub fn new(l: &'a Lay, st: &'a [Style], all: Rect, at: [f32; 2], vh: f32) -> Self { Walk { l, st, all, at, vh, halo: 0., port: (at[1], vh, all) } }
    /// Lo mismo, mirando solo hasta ahí.
    pub fn within(&self, all: Rect, at: [f32; 2]) -> Self { Walk { halo: self.halo, ..Walk::new(self.l, self.st, all, at, self.vh) } }
    /// `x`, `y`: dónde cae el principio de la página.
    pub fn go<E: Eye>(&self, e: &mut E, x: f32, y: f32) { let mut d = vec![]; let o = [x, y]; self.bx(e, ROOT, x, y, self.all, self.all, o, &mut d); self.flush(e, d, o); }
    fn s(&self, b: Id) -> &Style { &self.st[self.l.b[b].st as usize] }
    /// ¿Es una capa por estar transformada o ser algo transparente?
    fn moved(&self, b: Id) -> bool { let s = self.s(b); s.op < 1. || !s.tr.is_empty() || (!self.l.fx.is_empty() && self.l.fx.contains_key(&b)) || (!self.l.veils.is_empty() && self.l.veils.contains_key(&b)) }
    fn positioned(&self, b: Id) -> bool { let k = &self.l.b[b]; if k.ty == Ty::Text || k.anon { return false; } let s = self.s(b); s.pos != Pos::Static || self.moved(b) || (s.z.is_some() && matches!(self.l.b[k.parent].ty, Ty::Flex | Ty::Grid)) }
    /// Una caja con capa propia, puesta donde y como toque.
    #[allow(clippy::too_many_arguments)]
    fn layer<E: Eye>(&self, e: &mut E, b: Id, x: f32, y: f32, clip: Rect, ab: Rect, o: [f32; 2], defs: &mut Vec<Def>) {
        let Some(f) = self.l.fx.get(&b) else { return self.bx(e, b, x, y, clip, ab, o, defs) }; if let Some((dx, dy)) = f.slide().filter(|_| f.op >= 1.) { return self.bx(e, b, x + dx, y + dy, clip, ab, o, defs); }
        let k = &self.l.b[b]; let (t, z) = tall(Some(f), k.ov_t - self.halo, k.ov_b + self.halo); if y + t > clip[3] as f32 || y + z < clip[1] as f32 { return; }
        e.group(self, b, f, (x, y), clip, &mut |e, w, (ox, oy), clip| { let mut sub = vec![]; let o = [o[0] + ox, o[1] + oy]; w.bx(e, b, x + ox, y + oy, clip, clip, o, &mut sub); w.flush(e, sub, o); });
    }
    /// `ab`: hasta dónde se ve lo de posición absoluta, que no lo recorta una caja intermedia sin posición. `o`: el principio de la página.
    #[allow(clippy::too_many_arguments)]
    fn bx<E: Eye>(&self, e: &mut E, b: Id, x: f32, y: f32, clip: Rect, ab: Rect, o: [f32; 2], defs: &mut Vec<Def>) {
        if self.l.veils.is_empty() { return self.bare(e, b, x, y, clip, ab, o, defs); } let Some(v) = self.l.veils.get(&b) else { return self.bare(e, b, x, y, clip, ab, o, defs) };
        let clip = v.clip(clip, x, y); if clip[2] <= clip[0] || clip[3] <= clip[1] { return; } let k = &self.l.b[b]; if y + k.ov_t - self.halo > clip[3] as f32 || y + k.ov_b + self.halo < clip[1] as f32 { return; }
        let mut go = |e: &mut E, w: &Walk, (ox, oy): (f32, f32), clip: Rect| { let mut sub = vec![]; let o = [o[0] + ox, o[1] + oy]; w.bare(e, b, x + ox, y + oy, clip, clip, o, &mut sub); w.flush(e, sub, o); }; if v.plain() && v.form.is_empty() { go(e, self, (0., 0.), clip) } else { e.veil(self, b, v, (x, y), clip, &mut go) }
    }
    #[allow(clippy::too_many_arguments)]
    fn bare<E: Eye>(&self, e: &mut E, b: Id, x: f32, y: f32, clip: Rect, ab: Rect, o: [f32; 2], defs: &mut Vec<Def>) {
        let k = &self.l.b[b]; if y + k.ov_t - self.halo > clip[3].max(ab[3]) as f32 || y + k.ov_b + self.halo < clip[1].min(ab[1]) as f32 { return; } let s = self.s(b);
        e.own(b, x, y, clip);
        let clip = if s.clip && !k.anon && k.ty != Ty::Inline { inter(clip, x + k.bd[3], y + k.bd[0], k.w - k.bd[1] - k.bd[3], k.h - k.bd[0] - k.bd[2]) } else if s.crop && !k.anon && k.ty != Ty::Inline { inter(clip, x, y, k.w, k.h) } else { clip }; let ab = if !k.anon && (s.pos != Pos::Static || s.crop || !s.tr.is_empty()) { clip } else { ab };
        let (mut w, was, roll) = (*self, (x, y), self.l.rolls.get(&b)); let (x, y) = roll.map_or((x, y), |r| { w.port = (y + k.bd[0], r.size[1], clip); (x - r.at[0], y - r.at[1]) });
        // límite: lo de z negativa se pinta sobre el fondo de su padre, no sobre el de la capa entera
        let body = |e: &mut E, defs: &mut Vec<Def>| { each!(self.l.b, b, c, { if self.positioned(c) && self.s(c).z.is_some_and(|z| z < 0) { let mut d = vec![]; let l = self.l.loose.get(&c).copied().unwrap_or_default(); w.layer(e, c, x + self.l.b[c].x + l[0], y + self.l.b[c].y + l[1], clip, ab, o, &mut d); w.flush(e, d, o); } });
        for f in &k.frags { e.frag(f, x, y, clip); } w.kids(e, b, x, y, clip, ab, o, defs); if let Some(r) = roll { e.bar(b, r, was, clip); } };
        // límite: si recorta en redondo, lo posicionado de dentro no compite con lo de fuera aunque no sea una capa
        if k.first != NONE && s.clip && !k.anon && k.ty != Ty::Inline && s.radius.iter().any(|l| l.px + l.pct > 0.) { e.round(b, was, clip, &mut |e| { let mut sub = vec![]; body(e, &mut sub); w.flush(e, sub, o); }); } else { body(e, defs); }
    }
    #[allow(clippy::too_many_arguments)]
    fn kids<E: Eye>(&self, e: &mut E, p: Id, x: f32, y: f32, clip: Rect, ab: Rect, o: [f32; 2], defs: &mut Vec<Def>) {
        each!(self.l.b, p, c, {
            let k = &self.l.b[c]; if k.ty == Ty::Text { continue; } let (mut cx, mut cy) = (x + k.x, y + k.y);
            if self.positioned(c) {
                let s = self.s(c); if s.z.is_some_and(|z| z < 0) { continue; } if let Some(l) = self.l.loose.get(&c) { cx += l[0]; cy += l[1]; }
                let clip = match s.pos { Pos::Fixed => { (cx, cy) = (cx + self.at[0] - o[0], cy + self.at[1] - o[1]); self.all } Pos::Absolute => ab, Pos::Sticky if clip == self.port.2 => { cy = self.stick(s, k, cy, &self.l.b[p], y); clip } _ => clip }; defs.push(Def { b: c, x: cx, y: cy, clip, ab: clip, z: if self.l.tops.is_empty() { s.z.unwrap_or(0) } else { self.l.tops.iter().position(|&t| t == c).map_or(s.z.unwrap_or(0).min(i32::MAX - 100), |i| i32::MAX - 99 + i.min(99) as i32) }, port: self.port });
            } else if !k.anon && self.s(c).flt != 0 && !matches!(self.l.b[p].ty, Ty::Flex | Ty::Grid) {
                defs.push(Def { b: c, x: cx, y: cy, clip, ab, z: -1, port: self.port });   // lo que flota va encima de los párrafos que lo rodean, que siguen por debajo de él, y debajo de lo que tiene posición
                // límite: y encima de sus letras, que solo se cruzan con él si hay márgenes negativos
            } else if k.ty == Ty::Inline { self.kids(e, c, cx, cy, clip, ab, o, defs); } else { self.bx(e, c, cx, cy, clip, ab, o, defs); }
        });
    }
    /// Una cabecera pegajosa acompaña a la ventana, o a la caja que se desplaza, mientras se vea la que la contiene.
    fn stick(&self, s: &Style, k: &Bx, y: f32, p: &Bx, py: f32) -> f32 {
        let (t, b) = (s.inset[0], s.inset[2]); let (top, vh, _) = self.port; if t.set() { y.max((top + t.at(vh)).min(py + p.h - p.bd[2] - p.p[2] - k.h - k.m[2])) } else if b.set() { y.min((top + vh - b.at(vh) - k.h).max(py + p.bd[0] + p.p[0] + k.m[0])) } else { y }
    }
    /// Pinta lo posicionado de una capa, de menor a mayor z y, a igual z, en el orden de la página (el de sus números).
    fn flush<E: Eye>(&self, e: &mut E, mut d: Vec<Def>, o: [f32; 2]) {
        let key = |t: &Def| (t.z, t.b); d.sort_by_key(key); let mut i = 0;
        while let Some(&t) = d.get(i) {
            i += 1; let w = Walk { port: t.port, ..*self }; let mut sub = vec![]; let s = self.s(t.b); let o = if s.pos == Pos::Fixed { self.at } else { o };   // lo fijo de dentro de algo fijo ya está en su sitio
            w.layer(e, t.b, t.x, t.y, t.clip, t.ab, o, &mut sub);
            // sin z propia no es una capa: lo de dentro compite con lo de fuera
            if s.z.is_some() || matches!(s.pos, Pos::Fixed | Pos::Sticky) || self.moved(t.b) { w.flush(e, sub, o); } else if !sub.is_empty() { d.append(&mut sub); d[i..].sort_by_key(key); }
        }
    }
}
