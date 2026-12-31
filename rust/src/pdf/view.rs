//! Un PDF en una pestaña: la página del navegador que lo enseña y el hilo que lo lee y lo dibuja. El hilo es el dueño del archivo; se le pide solo lo que está a la vista,
//! de una en una, y lo que deja de verse se suelta. Encima de cada dibujo va lo que pone, en letras transparentes, para poder seleccionarlo.
use super::draw::{self, Go, Link, Mark, Shelf};
use super::{Bad, Doc};
use crate::board::{Board, Pic};
use crate::html::{self, DOC};
use crate::marks::hits;
use crate::page::Page;
use crate::paint::{Font, font_at, font_family};
use crate::svg::P;
use crate::util::*;
use crate::a;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, atomic::{AtomicBool, Ordering}};
use std::time::{Duration, Instant};

/// Una línea de lo escrito: dónde empieza, en la base de las letras, y hacia dónde va; cuánto miden, y sus palabras y huecos, con dónde empieza y acaba cada uno.
pub struct Line { at: P, dir: P, size: f32, bits: Vec<Bit> }
type Bit = (String, f32, f32);
type Size = (usize, usize);
/// Lo que pone una página: cada línea, con su altura de 0 a 1.
type Said = Vec<(f32, String)>;
enum Ask { Open(String), Page(usize, Size, Arc<AtomicBool>), Text(Vec<usize>), File }
enum News { Open(Vec<[f32; 2]>, String), Shut(Bad), Page(usize, Size, Option<Pic>, Vec<Line>, Vec<Link>), Text(Vec<(usize, Said)>), File(Vec<u8>) }
/// Lo más ancho que sale una página sin que nadie lo pida, en puntos de pantalla por punto del PDF, y los más puntos que tiene un dibujo.
// límite: a partir de ahí (un folio, al 430 %) se ve algo borroso; para que no, habría que dibujar solo el trozo que se ve
const WIDE: f32 = 1.25 * 96. / 72.; const MOST: f32 = 16e6;
/// Lo que mide la letra de la barra, y su alto con el hueco de debajo.
const BAR: f32 = 13.; const TOP: f32 = BAR * 3.6;

/// Junta las letras de una página en líneas.
// límite: lo escrito de derecha a izquierda se queda en el orden en que está en el archivo
pub fn lines(l: Vec<Mark>) -> Vec<Line> {
    let mut o: Vec<Line> = vec![];
    for m in l {
        let d = (m.z.0 - m.a.0, m.z.1 - m.a.1); let w = d.0.hypot(d.1); let s: String = m.text.chars().map(|c| match c { '\u{FB00}' => "ff".into(), '\u{FB01}' => "fi".into(), '\u{FB02}' => "fl".into(), '\u{FB03}' => "ffi".into(), '\u{FB04}' => "ffl".into(), '\u{AD}' => "-".into(), c if c.is_whitespace() || c.is_control() => " ".into(), c => c.to_string() }).collect(); let blank = s.trim().is_empty();
        let on = o.last().and_then(|q| { let v = (m.a.0 - q.at.0, m.a.1 - q.at.1); let x = v.0 * q.dir.0 + v.1 * q.dir.1; let y = v.1 * q.dir.0 - v.0 * q.dir.1; let end = q.bits.last()?.2; ((w < 0.01 || d.0 * q.dir.0 + d.1 * q.dir.1 > 0.98 * w) && y.abs() < 0.4 * q.size && m.size > 0.4 * q.size && m.size < 2.5 * q.size && x > end - 0.6 * q.size).then_some((x, end)) });
        let Some((x, end)) = on else { if !blank { o.push(Line { at: m.a, dir: if w < 0.01 { (1., 0.) } else { (d.0 / w, d.1 / w) }, size: m.size, bits: vec![(s, 0., w)] }); } continue };
        let q = o.last_mut().unwrap(); let gap = |b: &Bit| b.0.starts_with(' '); if blank || x - end > 0.18 * q.size { let to = if blank { x + w } else { x }; match q.bits.last_mut() { Some(b) if gap(b) => b.2 = b.2.max(to), _ => q.bits.push((" ".into(), end, to)) } } if blank { continue; }
        match q.bits.last_mut() { Some(b) if !gap(b) => { b.0 += &s; b.2 = b.2.max(x + w); } _ => q.bits.push((s, x, x + w)) }
    }
    for q in &mut o { if q.bits.last().is_some_and(|b| b.0 == " ") { q.bits.pop(); } } o
}
/// Lo que pone una página, para las pruebas.
#[cfg(test)] pub fn texts(l: Vec<Mark>) -> String { lines(l).iter().map(Line::text).collect::<Vec<_>>().join("\n") }
impl Line {
    fn text(&self) -> String { self.bits.iter().map(|b| &b.0[..]).collect() }
    /// En HTML, para que cada palabra caiga encima de la suya. `u`: puntos de pantalla de cada punto del PDF.
    fn html(&self, o: &mut String, u: f32) {
        let s = self.size.clamp(1., 2000.); let f = font_at(font_family(b"sans-serif"), round(s), 400, false); let asc = f.asc as f32 / s; *o += &format!("<div style=\"left:{:.3}em;top:{:.3}em;font-size:{:.3}em", self.at.0 / s, self.at.1 / s - asc, s / u);
        if self.dir.0 < 0.9999 { *o += &format!(";transform-origin:0 {asc:.3}em;transform:rotate({:.2}deg)", self.dir.1.atan2(self.dir.0).to_degrees()); } *o += "\">"; self.fit(o, &f, s, &self.bits, self.bits.last().map_or(0., |b| b.2)); *o += "</div>";
    }
    /// Un trozo hasta `end`, con las letras lo juntas que haga falta. Si aun así alguna palabra se va de su sitio, en dos.
    fn fit(&self, o: &mut String, f: &Font, s: f32, l: &[Bit], end: f32) {
        let (mut w, mut n) = (0., 0); for b in l { w += f.width(&b.0); n += b.0.chars().count(); } if n == 0 { return; } let by = (end - l[0].1 - w) / n as f32;
        if l.len() > 1 { let mut x = l[0].1; if l.iter().any(|b| { let far = (x - b.1).abs() > 0.1 * s; x += f.width(&b.0) + by * b.0.chars().count() as f32; far }) { let k = l.len() / 2; self.fit(o, f, s, &l[..k], l[k].1); return self.fit(o, f, s, &l[k..], end); } }
        *o += &format!("<span style=\"letter-spacing:{:.3}em\">", by / s); for b in l { *o += &escape_html(&b.0); } *o += "</span>";
    }
}

/// El hilo. Si algo falla al dibujar una página, solo se pierde esa.
fn work(mut b: Vec<u8>, rx: Receiver<Ask>, tx: Sender<News>) {
    let (mut doc, mut shelf) = (None::<Doc>, Shelf::default()); let safe = |f: &mut dyn FnMut() -> draw::Out| catch_unwind(AssertUnwindSafe(f)).ok();
    while let Ok(a) = rx.recv() {
        let n = match a {
            Ask::Open(pass) => {
                let mut bad = Bad::Broken; let old: Vec<u8> = pass.chars().map(|c| u8::try_from(c as u32).unwrap_or(b'?')).collect();   // los cifrados viejos no saben de UTF-8
                for p in [pass.as_bytes(), &old[..]] { if doc.is_some() { break; } match catch_unwind(AssertUnwindSafe(|| Doc::open(std::mem::take(&mut b), p))) { Ok(Ok(d)) => doc = Some(d), Ok(Err((e, was))) => (bad, b) = (e, was), Err(_) => {} } }
                match &doc { Some(d) if !d.pages.is_empty() => News::Open(d.pages.iter().map(|l| { let v = l.view; let s = [v[2] - v[0], v[3] - v[1]].map(|v| v.clamp(3., 20_000.)); if l.turn % 2 == 0 { s } else { [s[1], s[0]] } }).collect(), d.val(d.top.get("Info")).dict().map_or(String::new(), |i| d.words(i.get("Title")).trim().to_string())), Some(_) => News::Shut(Bad::Broken), None => News::Shut(bad) }
            }
            Ask::Page(n, at, stop) => { let Some(d) = &doc else { continue }; let r = safe(&mut || draw::page(d, &shelf, n, at.0, at.1, true, &stop)); if r.is_none() { d.calm(); shelf = Shelf::default(); } let r = r.unwrap_or(draw::Out { pic: None, marks: vec![], links: vec![] }); let mut links = r.links; for l in &mut links { if let Go::Page(n, Some(y)) = &mut l.to { *y = d.height(*n, *y); } } News::Page(n, at, r.pic, lines(r.marks), links) }
            // Tantas como dé tiempo en un momento, por si mientras hay que dibujar otra.
            Ask::Text(l) => { let Some(d) = &doc else { continue }; let t = Instant::now(); let mut o = vec![]; for n in l { if t.elapsed() > Duration::from_millis(40) { break; } let v = d.pages[n].view; let (w, h) = ((v[2] - v[0]).clamp(3., 5000.) as usize * 2, (v[3] - v[1]).clamp(3., 5000.) as usize * 2); let (w, h) = if d.pages[n].turn % 2 == 0 { (w, h) } else { (h, w) }; let r = safe(&mut || draw::page(d, &shelf, n, w, h, false, &AtomicBool::new(false))); if r.is_none() { d.calm(); shelf = Shelf::default(); } o.push((n, r.map_or(vec![], |r| said(&lines(r.marks), h)))); } News::Text(o) }
            Ask::File => News::File(doc.as_ref().map_or(&b, |d| d.bytes()).clone()),
        };
        if tx.send(n).is_err() { return; }
    }
}
fn said(l: &[Line], h: usize) -> Said { l.iter().map(|l| (l.at.1 / h as f32, l.text())).collect() }

/// Una página: su sitio y lo que mide. Lo demás, si está puesta: su lienzo y a qué tamaño se dibujó. Y lo que pone, si se está buscando.
struct Leaf { n: Id, size: [f32; 2], art: Option<Id>, at: Size, text: Option<Said>, hits: u32 }
pub struct View { tx: Sender<Ask>, rx: Receiver<News>, late: VecDeque<News>, stop: Arc<AtomicBool>, /** lo que está haciendo el hilo: qué página y a qué tamaño (0: solo lo que pone) */ busy: Option<(usize, Size)>, l: Vec<Leaf>, body: Id, doc: Id, bar: Id, now: Id, all_: Id, per: Id, name: String, /** pide contraseña */ pub locked: bool, /** se ha pedido el archivo */ saving: bool,
    /** lo que la persona lo ha ampliado, y si quiere el ancho entero */ own: f32, wide: bool, look: (f32, f32), widest: f32, cur: usize, /** lo que se busca, desde qué página, y en qué página y cuál de las suyas se está */ word: Vec<char>, from: usize, hit: Option<(usize, u32)>, /** seleccionado entero */ pub all: bool }
/// Lo que sale de un rato: cuándo volver, si hay algo que pintar, a dónde ir, si se acaba de abrir, si ya se sabe dónde está lo que se busca, y el archivo, si se pidió.
#[derive(Default)] pub struct Tick { pub wake: Option<Duration>, pub paint: bool, pub to: Option<[f32; 2]>, pub open: bool, pub found: bool, pub file: Option<Vec<u8>> }

/// La página que lo enseña, todavía sin nada.
pub fn shell(name: &str) -> Vec<u8> {
    let name = escape_html(name); crate::say::page(format!("<!doctype html><title>{name}</title><style>html,body{{margin:0;background:#3a3c40}}body{{font:{BAR}px system-ui;color:#e6e6e6}}#b{{position:fixed;left:0;right:0;top:0;height:3em;box-sizing:border-box;display:flex;align-items:center;padding:0 .8em;background:#2c2e33;user-select:none;z-index:2;white-space:nowrap}}#b b{{flex:1;min-width:0;overflow:hidden;text-overflow:ellipsis;font-weight:600;padding-right:1em}}\
button{{background:#2c2e33;border:0;color:#e6e6e6;font:inherit;padding:.45em .7em;border-radius:.4em;cursor:pointer}}button:hover{{background:#4a4d55}}input{{background:#1b1c1f;color:#e6e6e6;border:1px solid #5a5d63;border-radius:.3em;font:inherit;padding:.25em .4em}}#n{{width:3em;text-align:right}}#c{{padding:0 1em 0 .4em}}#p{{min-width:3.4em;text-align:center}}#s{{height:{:.1}em}}\
.h{{position:relative;margin:0 auto 9em;background:#fff}}canvas{{position:absolute;left:0;top:0;width:100%;height:100%}}.t{{position:absolute;left:0;top:0;width:100%;height:100%;overflow:hidden;color:transparent;white-space:pre;font-family:sans-serif}}.t div,.h a{{position:absolute}}.m{{max-width:30em;margin:6em auto;text-align:center;line-height:1.6;font-size:1.15em}}</style>\
<form id=b autocomplete=off><b>{name}</b><span id=g style=display:none><input id=n value=1 title=\"Página\"><span id=c></span><button name=menos title=\"Alejar\">−</button><button name=justo id=p title=\"Tamaño normal\"></button><button name=mas title=\"Acercar\">+</button><button name=ancho>Todo el ancho</button></span><button name=imprimir>Imprimir</button><button name=guardar>Guardar</button></form><div id=s></div><div id=d></div>", TOP / BAR)).into_bytes()
}
impl Drop for View { fn drop(&mut self) { self.stop.store(true, Ordering::Relaxed); } }
impl View {
    /// `p` es la página hecha con `shell`.
    pub fn new(p: &Page, b: Vec<u8>, name: String) -> Option<View> {
        let (tx, jobs) = channel(); let (say, rx) = channel(); std::thread::Builder::new().stack_size(16 << 20).spawn(move || work(b, jobs, say)).ok()?; let _ = tx.send(Ask::Open(String::new())); let id = |s: &str| { let k = exact(s.as_bytes()); p.dom.all(DOC).find(|&n| p.dom.n[n].id == k) };
        Some(View { tx, rx, late: VecDeque::new(), stop: Default::default(), busy: Some((usize::MAX, (0, 0))), l: vec![], body: p.dom.body, doc: id("d")?, bar: id("g")?, now: id("n")?, all_: id("c")?, per: id("p")?, name, locked: false, saving: false, own: 1., wide: false, look: (0., 0.), widest: 1., cur: usize::MAX, word: vec![], from: 0, hit: None, all: false })
    }
    fn ask(&mut self, a: Ask, what: (usize, Size)) { self.busy = Some(what); let _ = self.tx.send(a); }
    pub fn unlock(&mut self, pass: String) { self.locked = false; self.ask(Ask::Open(pass), (usize::MAX, (0, 0))); }
    pub fn file(&mut self) { self.saving = true; let _ = self.tx.send(Ask::File); }
    pub fn name(&self) -> &str { &self.name }
    /// Más grande o más pequeño; con 1, como al abrirlo.
    pub fn scale(&mut self, by: f32) { if by == 1. { (self.own, self.wide) = (1., false); } else { self.own = (self.own * by).clamp(0.05, 20.); } }
    pub fn stretch(&mut self) { (self.own, self.wide) = (1., true); }
    pub fn pages(&self) -> usize { self.l.len() }
    /// Lo que mide esa página, en puntos de los de imprenta.
    pub fn measure(&self, i: usize) -> [f32; 2] { self.l[i].size }
    /// Esa página, dibujada ahora mismo a ese tamaño: se espera a que esté.
    pub fn plate(&mut self, i: usize, at: Size) -> Option<Pic> {
        self.stop.store(true, Ordering::Relaxed); let _ = self.tx.send(Ask::Page(i, at, Arc::default()));
        loop { match self.rx.recv().ok()? { News::Page(n, z, pic, ..) if self.busy.is_none_or(|b| b != (n, z)) => return pic.filter(|_| (n, z) == (i, at)), n => { self.busy = None; self.late.push_back(n); } } }
    }

    /// Cambia lo que hay dentro de un elemento de la página.
    fn fill(&self, p: &mut Page, n: Id, s: &str) -> Vec<Id> {
        let old: Vec<Id> = p.dom.kids(n).collect(); if !old.is_empty() { p.moved(n, &old, NONE, NONE, true); for c in old { p.dom.remove(c); let l: Vec<Id> = std::iter::once(c).chain(p.dom.every(c)).collect(); for x in l { p.dom.release(x); p.ctls.remove(&x); p.im.boards.remove(&x); } } p.dom.tidy(); }
        let f = html::fragment(&mut p.dom, a!("div"), s.as_bytes()); let l: Vec<Id> = p.dom.kids(f).collect(); p.dom.move_kids(f, n, NONE); p.dom.release(f); if !l.is_empty() { p.moved(n, &l, NONE, NONE, false); } l
    }
    fn style(&self, p: &mut Page, n: Id, s: &str) { p.dom.set_attr(n, a!("style"), s.as_bytes()); p.style_dirty = true; }
    /// Quita lo que lleva una página: vuelve a ser un hueco en blanco.
    fn clear(&mut self, p: &mut Page, i: usize) { let n = self.l[i].n; self.fill(p, n, ""); (self.l[i].art, self.l[i].at) = (None, (0, 0)); }
    /// Suelta las páginas que no sean esas. Si hay algo seleccionado, solo sus dibujos, que son lo que pesa. Dice si ha cambiado algo.
    pub fn shed(&mut self, p: &mut Page, but: std::ops::RangeInclusive<usize>) -> bool {
        let mut did = false; for i in 0..self.l.len() { if but.contains(&i) || self.l[i].art.is_none() { continue; } if p.sel.is_some() { if self.l[i].at.0 > 0 && let Some(b) = self.l[i].art.and_then(|n| p.im.boards.get_mut(&n)) { b.take(); self.l[i].at = (0, 0); } } else { self.clear(p, i); did = true; } } did
    }
    /// Pone una página recién dibujada.
    fn show(&mut self, p: &mut Page, i: usize, at: Size, pic: Option<Pic>, l: &[Line], links: &[Link]) {
        let k = &mut self.l[i]; k.at = at; if k.text.is_none() && !self.word.is_empty() { k.text = Some(said(l, at.1)); k.hits = tally(&k.text, &self.word); }
        // Si solo ha cambiado de tamaño y hay algo seleccionado, se quedan las letras de antes, que es donde está apuntado.
        let old = k.art.filter(|_| p.sel.is_some()); let mut o = format!("<canvas width={} height={}></canvas>", at.0, at.1); if old.is_none() { let u = at.0 as f32 / k.size[0]; o += "<div class=t>"; for l in l { l.html(&mut o, u); } o += "</div>"; for l in links { let r = [l.r[0] / at.0 as f32, l.r[1] / at.1 as f32, l.r[2] / at.0 as f32, l.r[3] / at.1 as f32].map(|v| v.clamp(0., 1.) * 100.);
            let to = match &l.to { Go::Page(n, y) => format!("#page={}{}", n + 1, y.map_or(String::new(), |y| format!("&top={y:.4}"))), Go::Web(u) if u.starts_with("www.") => format!("https://{u}"), Go::Web(u) => u.clone() }; if to.starts_with('#') || crate::app::web(&to) { o += &format!("<a href=\"{}\" style=\"left:{:.2}%;top:{:.2}%;width:{:.2}%;height:{:.2}%\"></a>", escape_html(&to), r[0], r[1], r[2] - r[0], r[3] - r[1]); } } }
        let Some(pic) = pic else { let n = self.l[i].n; self.fill(p, n, &crate::say::page("<div class=m style=color:#777>No se ha podido dibujar esta página.</div>".into())); self.l[i].art = Some(NONE); return };
        let art = match old { Some(n) => n, None => { let n = self.l[i].n; self.fill(p, n, &o)[0] } }; self.l[i].art = Some(art); let b = p.im.boards.entry(art).or_insert_with(|| Board::new(at.0, at.1)); b.solid = true; b.give(pic);
    }
    /// Un rato: recoge lo que ha acabado el hilo y le pide lo que falta de lo que se ve. La página tiene que estar colocada. `typing`: se está escribiendo el número de página.
    pub fn tick(&mut self, p: &mut Page, sy: f32, dpi: f32, zoom: f32, typing: bool) -> Tick {
        let mut o = Tick::default(); let mut sy = sy;
        while let Some(n) = self.late.pop_front().or_else(|| self.rx.try_recv().ok()) { match n {
            News::Open(l, title) => {
                self.busy = None; if !title.is_empty() { p.title = title; } self.widest = l.iter().fold(1., |a, s| s[0].max(a)); let s: String = l.iter().map(|s| format!("<div class=h style=\"width:{:.2}em;height:{:.2}em\"></div>", s[0], s[1])).collect(); let ids = self.fill(p, self.doc, &s);
                self.fill(p, self.all_, &format!("de {}", l.len())); self.style(p, self.bar, ""); self.l = ids.into_iter().zip(l).map(|(n, size)| Leaf { n, size, art: None, at: (0, 0), text: None, hits: 0 }).collect(); o.open = true;
            }
            News::Shut(b) => {
                self.busy = None; self.locked = b == Bad::Locked; let again = p.dom.text_of(self.doc).len() > 1; self.fill(p, self.doc, &crate::say::page(match b { Bad::Locked if again => "<form class=m>Esa contraseña no es. Prueba otra vez.<br><br><input id=k type=password> <button name=abrir>Abrir</button></form>", Bad::Locked => "<form class=m>Este PDF está protegido con una contraseña.<br><br><input id=k type=password> <button name=abrir>Abrir</button></form>", Bad::Strange => "<div class=m>Este PDF está cifrado de una forma que el navegador no conoce. Puedes guardarlo y abrirlo con otro programa.</div>", Bad::Broken => "<div class=m>Este archivo está dañado, o no es un PDF, y no se puede leer.</div>" }.into())); o.paint = true;
            }
            News::Page(i, at, pic, l, links) => { self.busy = None; if !self.stop.load(Ordering::Relaxed) { self.show(p, i, at, pic, &l, &links); o.paint = true; } }
            News::Text(l) => { let on = l.iter().any(|x| self.l[x.0].art.is_some()); self.told(l); if self.settle() { o.found = true; } else if self.hit.is_some() && on { p.rescan(); } }
            News::File(b) => { self.saving = false; o.file = Some(b); }
        } }
        let wait = |v: &View| (v.busy.is_some() || v.saving).then_some(Duration::from_millis(8)); if self.l.is_empty() { o.wake = wait(self); return o; }
        // El tamaño: el que cabe, por lo que haya pedido la persona. La barra no crece con el zoom del navegador.
        let full = (p.env.vw / dpi - 32.).max(60.) / self.widest; let k = (if self.wide { full } else { full.min(WIDE) }) * self.own; let bar = TOP * dpi;
        if self.look != (k, zoom) {
            let at = (self.look.0 > 0. && !p.style_dirty).then(|| self.spot(p, sy + bar)).flatten(); self.look = (k, zoom); self.style(p, self.doc, &format!("font-size:{k}px")); self.style(p, self.body, &format!("font-size:{}px", BAR / zoom)); self.fill(p, self.per, &format!("{:.0} %", k * zoom * 75.)); p.update(); o.paint = true;
            if let Some((i, f)) = at { if let Some(r) = p.lay.pos(self.l[i].n) { sy = (r[1] + f * r[3] - bar).round().max(0.); o.to = Some([((p.lay.w - p.env.vw) / 2.).max(0.).round(), sy]); } }
        } else if p.style_dirty || p.layout_dirty { p.update(); }
        let (vh, n) = (p.env.vh, self.l.len()); let pos = |p: &Page, l: &Leaf| p.lay.pos(l.n).unwrap_or_default(); let a = self.l.partition_point(|l| { let r = pos(p, l); r[1] + r[3] <= sy + bar }).min(n - 1); let z = self.l.partition_point(|l| pos(p, l)[1] < sy + vh).saturating_sub(1).max(a);
        let cur = self.l.partition_point(|l| pos(p, l)[1] < sy + bar + (vh - bar) * 0.4).saturating_sub(1); if cur != self.cur && !typing { self.cur = cur; p.ctl(self.now).value = (cur + 1).to_string(); p.layout_dirty = true; o.paint = true; }
        // Lo que se ve y, si no son muy grandes, la de después y la de antes.
        let size = |p: &Page, i: usize| { let r = pos(p, &self.l[i]); let (w, h) = (round(r[0] + r[2]) - round(r[0]), round(r[1] + r[3]) - round(r[1])); let k = (MOST / (w as f32 * h as f32)).min(1.).sqrt(); (((w as f32 * k) as usize).max(1), ((h as f32 * k) as usize).max(1)) };
        let much = { let s = size(p, a); s.0 * s.1 > 5_000_000 }; let (lo, hi) = if much { (a, z) } else { (a.saturating_sub(1), (z + 1).min(n - 1)) }; let want: Vec<(usize, Size)> = (a..=z).chain([hi, lo]).map(|i| (i, size(p, i))).collect();
        o.paint |= self.shed(p, lo..=hi);
        match self.busy { None => if let Some(&(i, at)) = want.iter().find(|w| self.l[w.0].at != w.1) { self.stop = Arc::default(); self.ask(Ask::Page(i, at, self.stop.clone()), (i, at)); } else { let l = self.unread(); if !l.is_empty() { self.ask(Ask::Text(l), (0, (0, 0))); } }, Some(b) if b.1.0 > 0 && !want.contains(&b) => self.stop.store(true, Ordering::Relaxed), _ => {} }
        o.wake = wait(self); o
    }
    /// En qué página cae una altura, y en qué parte de ella.
    fn spot(&self, p: &Page, y: f32) -> Option<(usize, f32)> { let i = self.l.partition_point(|l| p.lay.pos(l.n).is_some_and(|r| r[1] + r[3] <= y)).min(self.l.len().checked_sub(1)?); let r = p.lay.pos(self.l[i].n)?; Some((i, (y - r[1]) / r[3])) }
    /// La altura a la que está lo que dice una dirección detrás de la almohadilla: `page=3`, y puede que `top=0.25`.
    pub fn frag(&self, p: &Page, s: &str, dpi: f32) -> Option<f32> { let get = |k: &str| s.split('&').find_map(|x| x.strip_prefix(k)?.strip_prefix('=')); let n: usize = get("page")?.parse().ok()?; let r = p.lay.pos(self.l.get(n.clamp(1, self.l.len().max(1)) - 1)?.n)?; let y: f32 = get("top").and_then(|t| t.parse().ok()).unwrap_or(0.); Some((r[1] + y.clamp(0., 1.) * r[3] - TOP * dpi).max(0.)) }

    // ---------- buscar y copiar ----------
    /// Páginas de las que haga falta lo que ponen y aún no se sepa: desde donde se empezó a buscar, pero antes las que están puestas.
    fn unread(&self) -> Vec<usize> { let n = self.l.len(); if self.word.is_empty() && !self.all { return vec![]; } let l = |on: bool| (0..n).map(move |i| (self.from + i) % n).filter(move |&i| self.l[i].text.is_none() && self.l[i].art.is_some() == on); l(true).chain(l(false)).take(200).collect() }
    fn told(&mut self, l: Vec<(usize, Said)>) { self.busy = None; for (i, l) in l { let k = &mut self.l[i]; k.text = Some(l); k.hits = tally(&k.text, &self.word); } }
    /// Busca eso desde lo que se está viendo. Sin nada, se acabó.
    pub fn seek(&mut self, w: &[char]) { if self.word.is_empty() { self.from = self.cur.min(self.l.len().saturating_sub(1)); } self.word = w.to_vec(); self.hit = None; for k in &mut self.l { if w.is_empty() && !self.all { k.text = None; } k.hits = tally(&k.text, w); } self.settle(); }
    /// Se queda con lo primero que haya, en cuanto se sabe. Dice si acaba de ser.
    fn settle(&mut self) -> bool { if self.hit.is_some() || self.word.is_empty() { return false; } let n = self.l.len(); for i in (0..n).map(|i| (self.from + i) % n) { if self.l[i].text.is_none() { return false; } if self.l[i].hits > 0 { self.hit = Some((i, 0)); return true; } } false }
    pub fn next(&mut self, back: bool) {
        let Some((i, k)) = self.hit else { return }; let n = self.l.len(); if if back { k > 0 } else { k + 1 < self.l[i].hits } { self.hit = Some((i, if back { k - 1 } else { k + 1 })); return; }
        if let Some(j) = (1..=n).map(|d| if back { (i + n - d % n) % n } else { (i + d) % n }).find(|&j| self.l[j].hits > 0) { self.hit = Some((j, if back { self.l[j].hits - 1 } else { 0 })); }
    }
    /// Cuántas hay, y cuál se está mirando.
    pub fn count(&self) -> (u32, u32) { (self.l.iter().map(|k| k.hits).sum(), self.hit.map_or(0, |(i, k)| self.l[..i].iter().map(|k| k.hits).sum::<u32>() + k + 1)) }
    /// Cuál de las que están puestas en la página es la que se está mirando.
    pub fn here(&self) -> usize { let Some((i, k)) = self.hit else { return usize::MAX }; if self.l[i].art.is_none() || self.l[..i].iter().any(|k| k.art.is_some() && k.text.is_none()) { return usize::MAX; } self.l[..i].iter().filter(|k| k.art.is_some()).map(|k| k.hits as usize).sum::<usize>() + k as usize }
    /// A qué altura está, más o menos: la de su línea.
    pub fn whereabouts(&self, p: &Page) -> Option<f32> { let (i, mut k) = self.hit?; let r = p.lay.pos(self.l[i].n)?; let l = self.l[i].text.as_ref()?.iter().find(|l| { let n = hits(&l.1, &self.word).len() as u32; if k < n { true } else { k -= n; false } })?; Some(r[1] + l.0 * r[3]) }
    /// Todo lo que pone. Si aún no se ha leído entero, se espera un poco.
    pub fn whole(&mut self) -> String {
        let end = Instant::now() + Duration::from_secs(5); loop {
            let l = self.unread(); if l.is_empty() { break; } if self.busy.is_none() { self.ask(Ask::Text(l), (0, (0, 0))); } let Ok(n) = self.rx.recv_timeout(end.saturating_duration_since(Instant::now())) else { break }; match n { News::Text(l) => self.told(l), n => { if matches!(n, News::Page(..)) { self.busy = None; } self.late.push_back(n); } }
        }
        self.l.iter().filter_map(|k| k.text.as_ref()).map(|t| t.iter().map(|l| l.1.trim_end()).collect::<Vec<_>>().join("\n")).collect::<Vec<_>>().join("\n\n")
    }
}
fn tally(l: &Option<Said>, w: &[char]) -> u32 { if w.is_empty() { 0 } else { l.iter().flatten().map(|l| hits(&l.1, w).len() as u32).sum() } }
