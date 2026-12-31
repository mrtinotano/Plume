//! El `<canvas>` visto desde los guiones: `getContext('2d')`, `Path2D`, degradados y motivos. Lo que de verdad dibuja está en `board.rs`.
use super::dom::{dex, id, node, pg, text};
use super::heap::*;
use super::{A, Vm};
use crate::board::{self, Board, Fill, Grad, OPS, Pic, Tile, View, Way};
use crate::css::{CUR, Style, parse_color};
use crate::page::{Load, Page};
use crate::svg::{M, P, Path, UNIT, mul};
use crate::util::*;
use crate::{a, is, media, sw};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

pub enum Draw { /** el contexto de ese `<canvas>` */ Board(V), Road(Path), Dye(Fill), /** el contexto 3D, y sus objetos */ Gl(Box<super::webgl::Ctx>), Thing(super::webgl::Thing) }
impl Draw { pub fn each(&self, f: &mut dyn FnMut(V)) { match self { Draw::Board(v) => f(*v), Draw::Gl(c) => c.each(f), Draw::Thing(t) => t.each(f), _ => {} } } }
/// Prototipos: contexto, trayecto, degradado, motivo y medidas de un texto.
pub type Protos = [O; 5];

// ---------- ayudas ----------
fn num(vm: &mut Vm, a: A, i: usize) -> R<f32> { match vm.a(a, i) { V::Num(n) => Ok(n as f32), v => vm.to_num(v).map(|n| n as f32) } }
/// Los primeros argumentos, si todos son números de verdad: si no, la orden no hace nada.
fn nums<const N: usize>(vm: &mut Vm, a: A) -> R<Option<[f32; N]>> { let mut o = [0.; N]; for (i, o) in o.iter_mut().enumerate() { *o = num(vm, a, i)?; } Ok(o.iter().all(|v| v.is_finite()).then_some(o)) }
/// Sin los decimales que añade guardarlo en poco sitio: 0,1 vuelve a ser 0,1.
fn real(v: f32) -> V { V::Num(if v.fract() == 0. { v as f64 } else { v.to_string().parse().unwrap_or(v as f64) }) }
fn draw(vm: &Vm, v: V) -> Option<&Draw> { if let V::Obj(o) = v { if let Kind::Draw(d) = vm.h.k(o) { return Some(d); } } None }
fn whose(vm: &mut Vm, this: V) -> R<Id> { if let Some(Draw::Board(V::Obj(c))) = draw(vm, this) { if let Kind::Node(n) = *vm.h.k(*c) { return Ok(n); } } vm.te("Illegal invocation") }
fn board(vm: &mut Vm, this: V) -> R<&mut Board> { let n = whose(vm, this)?; Ok(make(pg!(vm), n)) }
/// Lo que mide un `<canvas>` según sus atributos.
fn size(p: &Page, n: Id) -> (usize, usize) { let g = |k: Atom, or: usize| { let s = p.dom.attr(n, k).trim_ascii(); let e = s.iter().position(|c| !c.is_ascii_digit()).unwrap_or(s.len()); std::str::from_utf8(&s[..e]).ok().and_then(|s| s.parse::<usize>().ok()).filter(|&v| v <= i32::MAX as usize).unwrap_or(or) }; (g(a!("width"), 300), g(a!("height"), 150)) }
pub fn make(p: &mut Page, n: Id) -> &mut Board { if !p.im.boards.contains_key(&n) { let (w, h) = size(p, n); p.im.boards.insert(n, Board::new(w, h)); } let b = p.im.boards.get_mut(&n).unwrap(); b.sync(); b }
/// Le han puesto medidas, aunque sean las mismas: se queda en blanco.
pub fn resized(vm: &mut Vm, n: Id) { let p = pg!(vm); let (w, h) = size(p, n); if let Some(b) = p.im.boards.get_mut(&n) { b.reset(w, h); vm.h.bytes += w.saturating_mul(h * 4).min(8 << 20); } }
/// Las fotos escondidas no se piden, para ahorrar; salvo que un guion vaya a usarlas.
pub fn need(vm: &mut Vm, n: Id) { let p = pg!(vm); if !is!(p.dom.n[n].tag, "img") || p.lay.box_of(n).is_some() || ieq(p.dom.attr(n, a!("loading")), b"lazy") { return; } want(vm, n); }
fn want(vm: &mut Vm, n: Id) { let p = pg!(vm); if let Some(i) = p.im.id(crate::page::img_src(&p.dom, n)) { let im = &mut p.im.v[i]; if im.state == Load::Idle && !im.now { im.now = true; vm.d.fresh.push(n); } } }
/// En una página con un lienzo se usan casi siempre: se piden todas, y no está cargada hasta que lleguen, como en los demás navegadores.
pub fn needs(vm: &mut Vm) { let d = &pg!(vm).dom; if !d.all(crate::html::DOC).any(|n| is!(d.n[n].tag, "canvas")) { return; } let l: Vec<Id> = d.all(crate::html::DOC).filter(|&n| is!(d.n[n].tag, "img")).collect(); if !l.is_empty() { super::dom::laid(vm); } for n in l { need(vm, n); } }
/// Una foto cuya dirección es `blob:`: sus datos los trae la parte en JavaScript.
pub fn blobbed(vm: &mut Vm, u: &str) -> R<()> { let p = pg!(vm); let Some(i) = p.im.id(u.as_bytes()) else { return Ok(()) }; if p.im.v[i].state != Load::Idle { return Ok(()); } p.im.v[i].state = Load::Asked; let (h, s) = (vm.d.hooks, vm.new_str(u)); vm.method(h, "blob", &[s])?; Ok(()) }
/// Dibuja y descuenta lo que ha tardado: el reloj que para a los guiones que no acaban también cuenta esto.
pub fn work<T>(vm: &mut Vm, f: impl FnOnce(&mut Vm) -> R<T>) -> R<T> { let t = Instant::now(); vm.d.drew = true; let r = f(vm); vm.ticks = vm.ticks.saturating_sub((t.elapsed().as_micros() / 4).min(3000) as u32).max(1); r }
/// Añade algo al trayecto del contexto o al de un `Path2D`.
fn pen(vm: &mut Vm, this: V, f: impl FnOnce(&mut Path, &M)) -> R {
    if let V::Obj(o) = this { if let Kind::Draw(d) = &mut vm.h.m(o).k { if let Draw::Road(p) = &mut **d { let n = p.n; f(p, &UNIT); let n = p.n.saturating_sub(n); vm.h.bytes += n * 16; return Ok(V::Undef); } } }
    let b = board(vm, this)?; let m = b.s.m; f(&mut b.path, &m); Ok(V::Undef)
}
/// El trayecto que piden (el que pasen o el del contexto), en puntos del lienzo, y si se rellena por pares e impares.
fn shape<T>(vm: &mut Vm, this: V, a: A, skip: usize, f: impl FnOnce(&mut Board, &Path, bool) -> T) -> R<T> {
    let m = board(vm, this)?.s.m; let given = if let Some(Draw::Road(p)) = draw(vm, vm.a(a, 0)) { Some(board::moved(p, &m)) } else { None }; let even = matches!(vm.a(a, given.is_some() as usize + skip), V::Str(s) if vm.h.text(s) == "evenodd");
    work(vm, |vm| { let b = board(vm, this)?; let own = given.is_none(); let p = given.unwrap_or_else(|| std::mem::replace(&mut b.path, board::road(1.))); let r = f(b, &p, even); if own { b.path = p; } Ok(r) })
}
fn pick(vm: &mut Vm, a: A, l: &[&str]) -> R<Option<u8>> { let s = text(vm, a, 0)?; Ok(l.iter().position(|x| *x == s).map(|i| i as u8)) }
fn word(vm: &mut Vm, s: &str) -> R { Ok(vm.new_str(s)) }
fn hex(c: u32) -> String { let (a, r, g, b) = (c >> 24, c >> 16 & 255, c >> 8 & 255, c & 255); if a == 255 { return format!("#{r:02x}{g:02x}{b:02x}"); } let v = a as f64 / 255.; let two = (v * 100.).round() / 100.; format!("rgba({r}, {g}, {b}, {})", if (two * 255.).round() as u32 == a { two } else { (v * 1000.).round() / 1000. }) }
/// Un color escrito como en CSS; `currentcolor` es el del propio lienzo.
fn color(vm: &mut Vm, n: Id, s: &str) -> Option<u32> { let p = pg!(vm); let c = parse_color(&p.env, s.trim().as_bytes(), 0)?; Some(if c == CUR { p.sty.of.get(n as usize).and_then(|x| p.sty.v.get(x[0] as usize)).map_or(0xFF00_0000, |s| s.i.color) } else { c }) }
fn get_fill(vm: &mut Vm, f: Fill) -> R { Ok(match f { Fill::Flat(c) => vm.new_str(&hex(c)), f => dye(vm, f)? }) }
fn dye(vm: &mut Vm, f: Fill) -> R { let i = matches!(f, Fill::Tile(_)) as usize + 2; let p = protos(vm)[i]; Ok(V::Obj(vm.h.alloc(Kind::Draw(Box::new(Draw::Dye(f))), Some(p)))) }
fn put_fill(vm: &mut Vm, this: V, a: A, line: bool) -> R {
    let v = vm.a(a, 0); let f = if let Some(Draw::Dye(f)) = draw(vm, v) { f.clone() } else { let n = whose(vm, this)?; let s = vm.text(v)?; match color(vm, n, &s) { Some(c) => Fill::Flat(c), None => return Ok(V::Undef) } }; let b = board(vm, this)?; if line { b.s.line = f; } else { b.s.fill = f; } Ok(V::Undef)
}
/// Una transformación: seis números o un objeto como `DOMMatrix`.
fn matrix(vm: &mut Vm, a: A) -> R<Option<M>> {
    let V::Obj(o) = vm.a(a, 0) else { return if a.n == 0 { Ok(Some(UNIT)) } else { nums::<6>(vm, a) } }; let mut m = UNIT; for (i, (k, old)) in [("a", "m11"), ("b", "m12"), ("c", "m21"), ("d", "m22"), ("e", "m41"), ("f", "m42")].iter().enumerate() { let (k, old) = (vm.h.atom(k), vm.h.atom(old)); let v = match vm.get(V::Obj(o), k)? { V::Undef => vm.get(V::Obj(o), old)?, v => v }; if v != V::Undef { m[i] = vm.to_num(v)? as f32; } } Ok(m.iter().all(|v| v.is_finite()).then_some(m))
}
fn turn(vm: &mut Vm, this: V, t: M) -> R { let b = board(vm, this)?; let m = mul(&b.s.m, &t); if m.iter().all(|v| v.is_finite()) { b.s.m = m; } Ok(V::Undef) }
fn radius(vm: &mut Vm, f: &str, r: f32) -> R<()> { if r < 0. { dex(vm, "IndexSizeError", &format!("Failed to execute '{f}' on 'CanvasRenderingContext2D': The radius provided ({r}) is negative.")) } else { Ok(()) } }
/// Lee una letra escrita como en CSS (`bold 12px Arial`).
fn letter(vm: &mut Vm, n: Id, s: &str) -> Option<board::Letter> {
    let p = pg!(vm); let mut par = p.sty.of.get(n as usize).and_then(|x| p.sty.v.get(x[0] as usize)).copied().unwrap_or(Style::INITIAL); let k = p.env.s; par.i.font_px /= k; let env = crate::css::Env { s: 1., vw: p.env.vw / k, vh: p.env.vh / k, rem: p.env.rem / k, paper: false, cq: [0.; 2] }; p.webs.enter(true); let r = crate::css::font_of(&env, s.as_bytes(), &par); p.webs.enter(false); let (s, name) = r?; Some(board::Letter { fam: s.family, px: s.font_px, weight: s.weight, italic: s.italic, name: name.into() })
}

// ---------- de dónde se copia ----------
/// Los puntos de una foto, un vídeo u otro lienzo: medidas, puntos y si es de otro sitio. Nada: aún no hay qué copiar.
pub fn source<T>(p: &mut Page, n: Id, f: impl FnOnce(View, bool) -> T) -> Result<Option<T>, &'static str> {
    sw!(p.dom.n[n].tag;
        "canvas" => { let b = make(p, n); if b.w == 0 || b.h == 0 { return Err("The image argument is a canvas element with a width or height of 0."); } let (w, h, dirty) = (b.w, b.h, b.tainted); let none = if b.solid { 0xFF00_0000 } else { 0 }; let seen = b.gl.as_ref().is_some_and(|g| { let g = g.borrow(); !g.fresh && !g.opts.keep }); Ok(Some(match b.pic().filter(|_| !seen) { Some(q) if b.flat == 2 => { let px: Vec<u32> = q.px.iter().map(|&c| { let a = c >> 24; let f = |s: u32| ((c >> s & 255) * a + 127) / 255 << s; a << 24 | f(16) | f(8) | f(0) }).collect(); f(View { w, h, px: &px }, dirty) } Some(q) => f(q.view(), dirty), None => f(View { w, h, px: &vec![none; w.saturating_mul(h).min(1 << 28)] }, dirty) })) },
        "img" => { let Some(im) = p.im.get(crate::page::img_src(&p.dom, n)) else { return Ok(None) }; match im.state { Load::Ready => { let (w, h, dirty) = (im.w, im.h, !im.clean); Ok(im.at(w, h).map(|b| f(View { w: b.w as usize, h: b.h as usize, px: &b.px }, dirty))) } Load::Failed => Err("The HTMLImageElement provided is in the 'broken' state."), _ => Ok(None) } },
        "video" => { let mine = |u: &str| u.starts_with("blob:") || u.starts_with("data:") || crate::net::origin(u) == crate::net::origin(&p.url); let Some(m) = p.im.av.get_mut(&n) else { return Ok(None) }; m.used = Some(Instant::now()); let (w, h) = m.size; let Some(pic) = m.frame().filter(|_| w > 0 && h > 0) else { return Ok(None) }; let mut o = vec![]; media::paint(&pic, w as i32, h as i32, &mut o); Ok((!o.is_empty()).then(|| f(View { w: w as usize, h: h as usize, px: &o }, !mine(&m.src)))) },
        _ => Err("?"))
}
/// Los puntos de una foto con transparencias, sin multiplicar. Nada: no hace falta, o no se puede.
pub fn bare(p: &mut Page, n: Id) -> Option<(Vec<u32>, usize, usize)> { if !is!(p.dom.n[n].tag, "img") { return None; } let im = p.im.get(crate::page::img_src(&p.dom, n))?; let px = im.bare()?; Some((px, im.w as usize, im.h as usize)) }
fn image(vm: &mut Vm, v: V, what: &str) -> R<Id> { if let V::Obj(o) = v { if let Kind::Node(n) = *vm.h.k(o) { if is!(pg!(vm).dom.n[n].tag, "canvas" | "img" | "video") { return Ok(n); } } } vm.te(format!("Failed to execute '{what}' on 'CanvasRenderingContext2D': The provided value is not of type '(CSSImageValue or HTMLCanvasElement or HTMLImageElement or HTMLVideoElement or ImageBitmap or OffscreenCanvas or SVGImageElement or VideoFrame)'.")) }
fn draw_image(vm: &mut Vm, this: V, a: A) -> R {
    let to = whose(vm, this)?; let v = vm.a(a, 0); let n = image(vm, v, "drawImage")?; need(vm, n); let mut l = [0f32; 8]; let k = match a.n { 0..=2 => return vm.te("Failed to execute 'drawImage' on 'CanvasRenderingContext2D': Valid arities are: [3, 5, 9]."), 3 | 4 => 2, 5..=8 => 4, _ => 8 }; for (i, l) in l[..k].iter_mut().enumerate() { *l = num(vm, a, i + 1)?; } if l.iter().any(|v| !v.is_finite()) { return Ok(V::Undef); }
    work(vm, |vm| {
        let p = pg!(vm); let mut b = match p.im.boards.remove(&to) { Some(b) => b, None => return Ok(V::Undef) }; let put = |b: &mut Board, v: View, dirty: bool| { b.tainted |= dirty; let (w, h) = (v.w as f32, v.h as f32); let (s, d) = match k { 2 => ([0., 0., w, h], [l[0], l[1], w, h]), 4 => ([0., 0., w, h], [l[0], l[1], l[2], l[3]]), _ => ([l[0], l[1], l[2], l[3]], [l[4], l[5], l[6], l[7]]) }; b.picture(v, s, d); };
        let r = if n == to { let px = b.pic().map(|q| q.px.clone()); if let Some(px) = px { let (w, h) = (b.w, b.h); put(&mut b, View { w, h, px: &px }, false); } Ok(None) } else { source(p, n, |v, dirty| put(&mut b, v, dirty)) }; p.im.boards.insert(to, b); if let Err(m) = r { return dex(vm, "InvalidStateError", &format!("Failed to execute 'drawImage' on 'CanvasRenderingContext2D': {m}")); } Ok(V::Undef)
    })
}
fn pattern(vm: &mut Vm, this: V, a: A) -> R {
    whose(vm, this)?; let v = vm.a(a, 0); let n = image(vm, v, "createPattern")?; let r = if vm.a(a, 1) == V::Null { String::new() } else { text(vm, a, 1)? }; let rep = match &r[..] { "" | "repeat" => 3, "repeat-x" => 1, "repeat-y" => 2, "no-repeat" => 0, _ => return dex(vm, "SyntaxError", &format!("Failed to execute 'createPattern' on 'CanvasRenderingContext2D': The provided type ('{r}') is not one of 'repeat', 'no-repeat', 'repeat-x', or 'repeat-y'.")) };
    let r = source(pg!(vm), n, |v, dirty| Pic::new(v.w, v.h, || v.px.to_vec()).map(|pic| (Tile { pic, rep, m: Cell::new(UNIT), dirty }, v.px.len() * 4))); match r { Ok(Some(Some((t, b)))) => { vm.h.bytes += b; dye(vm, Fill::Tile(Rc::new(t))) } Err(m) => dex(vm, "InvalidStateError", &format!("Failed to execute 'createPattern' on 'CanvasRenderingContext2D': {m}")), _ => Ok(V::Null) }
}
fn grad(vm: &mut Vm, this: V, way: Way) -> R { whose(vm, this)?; dye(vm, Fill::Grad(Rc::new(RefCell::new(Grad::new(way))))) }
fn bad(vm: &mut Vm, f: &str) -> R { vm.te(format!("Failed to execute '{f}' on 'CanvasRenderingContext2D': The provided double value is non-finite.")) }
fn write(vm: &mut Vm, this: V, a: A, stroke: bool) -> R { let s = text(vm, a, 0)?; let (x, y) = (num(vm, a, 1)?, num(vm, a, 2)?); let max = if vm.a(a, 3) == V::Undef { None } else { Some(num(vm, a, 3)?) }; if !(x.is_finite() && y.is_finite()) || max.is_some_and(f32::is_nan) { return Ok(V::Undef); } work(vm, |vm| { let n = whose(vm, this)?; let p = pg!(vm); p.webs.enter(true); make(p, n).text(&s, x, y, max.map(|m| m.min(1e9)), stroke); p.webs.enter(false); Ok(V::Undef) }) }

const CAPS: [&str; 3] = ["butt", "round", "square"]; const JOINS: [&str; 3] = ["miter", "round", "bevel"]; const ALIGNS: [&str; 5] = ["start", "end", "left", "right", "center"]; const BASES: [&str; 6] = ["alphabetic", "top", "hanging", "middle", "ideographic", "bottom"]; const WAYS: [&str; 3] = ["inherit", "ltr", "rtl"]; const FINE: [&str; 3] = ["low", "medium", "high"];
type Defs = [(&'static str, u8, Nf)];
/// Lo que comparten el contexto y `Path2D`.
const ROADS: &Defs = &[
    ("moveTo", 2, |vm, this, a| match nums::<2>(vm, a)? { Some([x, y]) => pen(vm, this, |p, m| board::hop(p, m, (x, y))), None => Ok(V::Undef) }), ("lineTo", 2, |vm, this, a| match nums::<2>(vm, a)? { Some([x, y]) => pen(vm, this, |p, m| board::line(p, m, (x, y))), None => Ok(V::Undef) }), ("closePath", 0, |vm, this, _| pen(vm, this, |p, _| p.close())),
    ("bezierCurveTo", 6, |vm, this, a| match nums::<6>(vm, a)? { Some([a, b, c, d, x, y]) => pen(vm, this, |p, m| { let t = |p: P| crate::svg::to(m, p); if p.v.is_empty() { board::hop(p, m, (a, b)); } p.curve(t((a, b)), t((c, d)), t((x, y))); }), None => Ok(V::Undef) }), ("quadraticCurveTo", 4, |vm, this, a| match nums::<4>(vm, a)? { Some([a, b, x, y]) => pen(vm, this, |p, m| { let t = |p: P| crate::svg::to(m, p); if p.v.is_empty() { board::hop(p, m, (a, b)); } p.quad(t((a, b)), t((x, y))); }), None => Ok(V::Undef) }),
    ("rect", 4, |vm, this, a| match nums::<4>(vm, a)? { Some([x, y, w, h]) => pen(vm, this, |p, m| board::rect(p, m, x, y, w, h)), None => Ok(V::Undef) }),
    ("roundRect", 4, |vm, this, a| { let Some(b) = nums::<4>(vm, a)? else { return Ok(V::Undef) }; let v = vm.a(a, 4); let l = if v == V::Undef { vec![V::Num(0.)] } else if let V::Obj(o) = v { if matches!(vm.h.k(o), Kind::Array(_)) { vm.list(v)? } else { vec![v] } } else { vec![v] }; if l.is_empty() || l.len() > 4 { return vm.rg(format!("Failed to execute 'roundRect': {} radii provided. Between one and four radii are necessary.", l.len())); }
        let mut r = vec![]; for v in l { let v = if let V::Obj(_) = v { let k = vm.h.atom("x"); vm.get(v, k)? } else { v }; let v = vm.to_num(v)? as f32; if !v.is_finite() { return Ok(V::Undef); } if v < 0. { return vm.rg(format!("Failed to execute 'roundRect': Radius value {v} is negative.")); } r.push(v); } let r = match r[..] { [a] => [a; 4], [a, b] => [a, b, a, b], [a, b, c] => [a, b, c, b], _ => [r[0], r[1], r[2], r[3]] }; pen(vm, this, |p, m| board::round_rect(p, m, b, r)) }),   // límite: esquinas siempre redondas, no ovaladas
    ("arc", 5, |vm, this, a| { let Some([x, y, r]) = nums::<3>(vm, a)? else { return Ok(V::Undef) }; let (v, w) = (vm.a(a, 3), vm.a(a, 4)); let (s, e) = (vm.to_num(v)?, vm.to_num(w)?); if !(s.is_finite() && e.is_finite()) { return Ok(V::Undef); } let back = vm.truthy(vm.a(a, 5)); radius(vm, "arc", r)?; pen(vm, this, |p, m| board::arc(p, m, (x, y), r, r, 0., s, e, back)) }),
    ("ellipse", 7, |vm, this, a| { let Some([x, y, rx, ry, t]) = nums::<5>(vm, a)? else { return Ok(V::Undef) }; let (v, w) = (vm.a(a, 5), vm.a(a, 6)); let (s, e) = (vm.to_num(v)?, vm.to_num(w)?); if !(s.is_finite() && e.is_finite()) { return Ok(V::Undef); } let back = vm.truthy(vm.a(a, 7)); radius(vm, "ellipse", rx.min(ry))?; pen(vm, this, |p, m| board::arc(p, m, (x, y), rx, ry, t, s, e, back)) }),
    ("arcTo", 5, |vm, this, a| { let Some([a, b, c, d, r]) = nums::<5>(vm, a)? else { return Ok(V::Undef) }; radius(vm, "arcTo", r)?; pen(vm, this, |p, m| board::arc_to(p, m, (a, b), (c, d), r)) }),
];
const CONTEXT: &Defs = &[
    ("get canvas", 0, |vm, this, _| { let n = whose(vm, this)?; Ok(node(vm, n)) }), ("save", 0, |vm, this, _| { board(vm, this)?.save(); vm.h.bytes += 200; Ok(V::Undef) }), ("restore", 0, |vm, this, _| { board(vm, this)?.restore(); Ok(V::Undef) }), ("reset", 0, |vm, this, _| { let b = board(vm, this)?; let (w, h) = (b.w, b.h); b.reset(w, h); Ok(V::Undef) }), ("beginPath", 0, |vm, this, _| { let b = board(vm, this)?; b.path.v.clear(); b.path.n = 0; Ok(V::Undef) }), ("isContextLost", 0, |_, _, _| Ok(V::Bool(false))), ("drawFocusIfNeeded", 1, |_, _, _| Ok(V::Undef)),
    ("getContextAttributes", 0, |vm, this, _| { let solid = board(vm, this)?.solid; let o = vm.obj(); vm.root(V::Obj(o)); for (k, v) in [("alpha", !solid), ("desynchronized", false), ("willReadFrequently", false)] { let k = vm.h.atom(k); vm.h.put(o, k, V::Bool(v), WEC); } let (k, v) = (vm.h.atom("colorSpace"), vm.new_str("srgb")); vm.h.put(o, k, v, WEC); Ok(V::Obj(o)) }),
    // medidas y giros
    ("translate", 2, |vm, this, a| match nums::<2>(vm, a)? { Some([x, y]) => turn(vm, this, [1., 0., 0., 1., x, y]), None => Ok(V::Undef) }), ("scale", 2, |vm, this, a| match nums::<2>(vm, a)? { Some([x, y]) => turn(vm, this, [x, 0., 0., y, 0., 0.]), None => Ok(V::Undef) }), ("rotate", 1, |vm, this, a| { let v = vm.a(a, 0); let v = vm.to_num(v)?; if !v.is_finite() { return Ok(V::Undef); } let (s, c) = v.sin_cos(); let (s, c) = (s as f32, c as f32); let (s, c) = if c.abs() < 1e-7 { (s.signum(), 0.) } else if s.abs() < 1e-7 { (0., c.signum()) } else { (s, c) }; turn(vm, this, [c, s, -s, c, 0., 0.]) }),
    ("transform", 6, |vm, this, a| match nums::<6>(vm, a)? { Some(m) => turn(vm, this, m), None => Ok(V::Undef) }), ("setTransform", 0, |vm, this, a| { if let Some(m) = matrix(vm, a)? { board(vm, this)?.s.m = m; } Ok(V::Undef) }), ("resetTransform", 0, |vm, this, _| { board(vm, this)?.s.m = UNIT; Ok(V::Undef) }), ("getTransform", 0, |vm, this, _| { let m = board(vm, this)?.s.m; let l: Vec<V> = m.iter().map(|&v| real(v)).collect(); let l = vm.array(l); let h = vm.d.hooks; vm.method(h, "matrix", &[l]) }),
    // colores, trazos y letras
    ("get fillStyle", 0, |vm, this, _| { let f = board(vm, this)?.s.fill.clone(); get_fill(vm, f) }), ("set fillStyle", 1, |vm, this, a| put_fill(vm, this, a, false)), ("get strokeStyle", 0, |vm, this, _| { let f = board(vm, this)?.s.line.clone(); get_fill(vm, f) }), ("set strokeStyle", 1, |vm, this, a| put_fill(vm, this, a, true)),
    ("get globalAlpha", 0, |vm, this, _| Ok(real(board(vm, this)?.s.alpha))), ("set globalAlpha", 1, |vm, this, a| { let v = num(vm, a, 0)?; if (0. ..=1.).contains(&v) { board(vm, this)?.s.alpha = v; } Ok(V::Undef) }), ("get globalCompositeOperation", 0, |vm, this, _| { let i = board(vm, this)?.s.op; word(vm, OPS[i as usize]) }), ("set globalCompositeOperation", 1, |vm, this, a| { if let Some(i) = pick(vm, a, &OPS)? { board(vm, this)?.s.op = i; } Ok(V::Undef) }),
    ("get lineWidth", 0, |vm, this, _| Ok(real(board(vm, this)?.s.wide))), ("set lineWidth", 1, |vm, this, a| { let v = num(vm, a, 0)?; if v > 0. && v.is_finite() { board(vm, this)?.s.wide = v; } Ok(V::Undef) }), ("get miterLimit", 0, |vm, this, _| Ok(real(board(vm, this)?.s.limit))), ("set miterLimit", 1, |vm, this, a| { let v = num(vm, a, 0)?; if v > 0. && v.is_finite() { board(vm, this)?.s.limit = v; } Ok(V::Undef) }),
    ("get lineCap", 0, |vm, this, _| { let i = board(vm, this)?.s.cap; word(vm, CAPS[i as usize]) }), ("set lineCap", 1, |vm, this, a| { if let Some(i) = pick(vm, a, &CAPS)? { board(vm, this)?.s.cap = i; } Ok(V::Undef) }), ("get lineJoin", 0, |vm, this, _| { let i = board(vm, this)?.s.join; word(vm, JOINS[i as usize]) }), ("set lineJoin", 1, |vm, this, a| { if let Some(i) = pick(vm, a, &JOINS)? { board(vm, this)?.s.join = i; } Ok(V::Undef) }),
    ("get lineDashOffset", 0, |vm, this, _| Ok(real(board(vm, this)?.s.off))), ("set lineDashOffset", 1, |vm, this, a| { let v = num(vm, a, 0)?; if v.is_finite() { board(vm, this)?.s.off = v; } Ok(V::Undef) }), ("getLineDash", 0, |vm, this, _| { let l: Vec<V> = board(vm, this)?.s.dash.iter().map(|&v| real(v)).collect(); Ok(vm.array(l)) }),
    ("setLineDash", 1, |vm, this, a| { let v = vm.a(a, 0); let l = vm.collect(v)?; let mut o = vec![]; for v in l.into_iter().take(1000) { let v = vm.to_num(v)? as f32; if !v.is_finite() || v < 0. { return Ok(V::Undef); } o.push(v); } if o.len() % 2 == 1 { o.extend_from_within(..); } board(vm, this)?.s.dash = o.into(); Ok(V::Undef) }),
    ("get shadowColor", 0, |vm, this, _| { let c = board(vm, this)?.s.shade; word(vm, &hex(c)) }), ("set shadowColor", 1, |vm, this, a| { let n = whose(vm, this)?; let s = text(vm, a, 0)?; if let Some(c) = color(vm, n, &s) { board(vm, this)?.s.shade = c; } Ok(V::Undef) }), ("get shadowBlur", 0, |vm, this, _| Ok(real(board(vm, this)?.s.blur))), ("set shadowBlur", 1, |vm, this, a| { let v = num(vm, a, 0)?; if v >= 0. && v.is_finite() { board(vm, this)?.s.blur = v; } Ok(V::Undef) }),
    ("get shadowOffsetX", 0, |vm, this, _| Ok(real(board(vm, this)?.s.sx))), ("set shadowOffsetX", 1, |vm, this, a| { let v = num(vm, a, 0)?; if v.is_finite() { board(vm, this)?.s.sx = v; } Ok(V::Undef) }), ("get shadowOffsetY", 0, |vm, this, _| Ok(real(board(vm, this)?.s.sy))), ("set shadowOffsetY", 1, |vm, this, a| { let v = num(vm, a, 0)?; if v.is_finite() { board(vm, this)?.s.sy = v; } Ok(V::Undef) }),
    ("get imageSmoothingEnabled", 0, |vm, this, _| Ok(V::Bool(board(vm, this)?.s.smooth))), ("set imageSmoothingEnabled", 1, |vm, this, a| { let v = vm.truthy(vm.a(a, 0)); board(vm, this)?.s.smooth = v; Ok(V::Undef) }), ("get imageSmoothingQuality", 0, |vm, this, _| { let i = board(vm, this)?.s.fine; word(vm, FINE[i as usize]) }), ("set imageSmoothingQuality", 1, |vm, this, a| { if let Some(i) = pick(vm, a, &FINE)? { board(vm, this)?.s.fine = i; } Ok(V::Undef) }),
    ("get textAlign", 0, |vm, this, _| { let i = board(vm, this)?.s.align; word(vm, ALIGNS[i as usize]) }), ("set textAlign", 1, |vm, this, a| { if let Some(i) = pick(vm, a, &ALIGNS)? { board(vm, this)?.s.align = i; } Ok(V::Undef) }), ("get textBaseline", 0, |vm, this, _| { let i = board(vm, this)?.s.base; word(vm, BASES[i as usize]) }), ("set textBaseline", 1, |vm, this, a| { if let Some(i) = pick(vm, a, &BASES)? { board(vm, this)?.s.base = i; } Ok(V::Undef) }),
    ("get direction", 0, |vm, this, _| { let i = board(vm, this)?.s.rtl; word(vm, WAYS[i.max(1) as usize]) }), ("set direction", 1, |vm, this, a| { if let Some(i) = pick(vm, a, &WAYS)? { board(vm, this)?.s.rtl = i; } Ok(V::Undef) }), ("get letterSpacing", 0, |vm, this, _| { let v = board(vm, this)?.s.space; word(vm, &format!("{v}px")) }), ("set letterSpacing", 1, |vm, this, a| { let s = text(vm, a, 0)?; if let Some(v) = s.trim().strip_suffix("px").unwrap_or("x").parse::<f32>().ok().filter(|v| v.is_finite()) { board(vm, this)?.s.space = v; } Ok(V::Undef) }),
    ("get font", 0, |vm, this, _| { let l = board(vm, this)?.s.font.clone(); let w = match l.weight { 400 => String::new(), 700 => "bold ".into(), w => format!("{w} ") }; word(vm, &format!("{}{w}{}px {}", if l.italic { "italic " } else { "" }, l.px, l.name)) }), ("set font", 1, |vm, this, a| { let n = whose(vm, this)?; let s = text(vm, a, 0)?; if let Some(l) = letter(vm, n, &s) { board(vm, this)?.s.font = l; } Ok(V::Undef) }),
    ("measureText", 1, |vm, this, a| { let s = text(vm, a, 0)?; let n = whose(vm, this)?; let p = pg!(vm); p.webs.enter(true); let m = make(p, n).metrics(&s); p.webs.enter(false); let pr = protos(vm)[4]; let o = vm.h.alloc(Kind::Plain, Some(pr)); vm.root(V::Obj(o)); for (k, v) in ["width", "actualBoundingBoxLeft", "actualBoundingBoxRight", "actualBoundingBoxAscent", "actualBoundingBoxDescent", "fontBoundingBoxAscent", "fontBoundingBoxDescent", "emHeightAscent", "emHeightDescent"].iter().zip(m) { let k = vm.h.atom(k); vm.h.put(o, k, V::Num(v as f64), WEC); } Ok(V::Obj(o)) }),
    // dibujar
    ("fillRect", 4, |vm, this, a| match nums::<4>(vm, a)? { Some(r) => work(vm, |vm| { board(vm, this)?.fill_rect(r); Ok(V::Undef) }), None => Ok(V::Undef) }), ("strokeRect", 4, |vm, this, a| match nums::<4>(vm, a)? { Some(r) => work(vm, |vm| { board(vm, this)?.stroke_rect(r); Ok(V::Undef) }), None => Ok(V::Undef) }), ("clearRect", 4, |vm, this, a| match nums::<4>(vm, a)? { Some(r) => work(vm, |vm| { board(vm, this)?.clear_rect(r); Ok(V::Undef) }), None => Ok(V::Undef) }),
    ("fill", 0, |vm, this, a| shape(vm, this, a, 0, |b, p, e| b.fill(p, e)).map(|_| V::Undef)), ("stroke", 0, |vm, this, a| shape(vm, this, a, 0, |b, p, _| b.stroke(p)).map(|_| V::Undef)), ("clip", 0, |vm, this, a| shape(vm, this, a, 0, |b, p, e| b.clip(p, e)).map(|_| V::Undef)), ("fillText", 3, |vm, this, a| write(vm, this, a, false)), ("strokeText", 3, |vm, this, a| write(vm, this, a, true)), ("drawImage", 3, draw_image),
    ("isPointInPath", 2, |vm, this, a| hit(vm, this, a, |_, p, q, e| board::inside(p.v.iter().map(|v| &v.0[..]), q, e))), ("isPointInStroke", 2, |vm, this, a| hit(vm, this, a, |b, p, q, _| b.on_stroke(p, q))),
    ("createLinearGradient", 4, |vm, this, a| match nums(vm, a)? { Some(v) => grad(vm, this, Way::Line(v)), None => bad(vm, "createLinearGradient") }), ("createRadialGradient", 6, |vm, this, a| match nums::<6>(vm, a)? { Some(v) => { radius(vm, "createRadialGradient", v[2].min(v[5]))?; grad(vm, this, Way::Ring(v)) } None => bad(vm, "createRadialGradient") }), ("createConicGradient", 3, |vm, this, a| match nums(vm, a)? { Some(v) => grad(vm, this, Way::Cone(v)), None => bad(vm, "createConicGradient") }), ("createPattern", 2, pattern),
];
fn hit(vm: &mut Vm, this: V, a: A, f: impl FnOnce(&Board, &Path, P, bool) -> bool) -> R { let k = matches!(draw(vm, vm.a(a, 0)), Some(Draw::Road(_))) as usize; let q = (num(vm, a, k)?, num(vm, a, k + 1)?); if !(q.0.is_finite() && q.1.is_finite()) { return Ok(V::Bool(false)); } shape(vm, this, a, 2, |b, p, e| V::Bool(f(b, p, q, e))) }

/// Los prototipos; se crean la primera vez que hacen falta: casi ninguna página los usa.
pub fn protos(vm: &mut Vm) -> Protos {
    if let Some(p) = vm.d.draw { return p; } let c = vm.iface("CanvasRenderingContext2D", None); vm.defs(c, ROADS); vm.defs(c, CONTEXT);
    let (_, r) = vm.class("Path2D", 0, |vm, _, a| {
        if vm.nt == V::Undef { return vm.te("Failed to construct 'Path2D': Please use the 'new' operator, this DOM object constructor cannot be called as a function."); } let d = protos(vm)[1]; let pr = vm.new_proto(d)?; let v = vm.a(a, 0); let mut p = if let Some(Draw::Road(p)) = draw(vm, v) { let mut q = board::moved(p, &UNIT); q.tol = 0.01; q } else { board::road(0.01) };
        if !matches!(v, V::Undef) && p.v.is_empty() && !matches!(v, V::Obj(_)) { let s = vm.text(v)?; p.read(s.as_bytes()); } vm.h.bytes += p.n * 16; Ok(V::Obj(vm.h.alloc(Kind::Draw(Box::new(Draw::Road(p))), Some(pr))))
    }, None); vm.tag(r, "Path2D"); vm.defs(r, ROADS);
    vm.defs(r, &[("addPath", 1, |vm, this, a| { let v = vm.a(a, 0); let m = if vm.a(a, 1).nullish() { UNIT } else { match matrix(vm, A { b: a.b + 1, n: a.n - 1 })? { Some(m) => m, None => return Ok(V::Undef) } }; let Some(Draw::Road(q)) = draw(vm, v) else { return vm.te("Failed to execute 'addPath' on 'Path2D': parameter 1 is not of type 'Path2D'.") }; let q = board::moved(q, &m); pen(vm, this, |p, _| { p.n += q.n; if p.n <= crate::svg::POINTS { p.v.extend(q.v); } }) })]);
    let g = vm.iface("CanvasGradient", None); vm.defs(g, &[("addColorStop", 2, |vm, this, a| {
        let at = num(vm, a, 0)?; let s = text(vm, a, 1)?; if !at.is_finite() { return vm.te("Failed to execute 'addColorStop' on 'CanvasGradient': The provided double value is non-finite."); } if !(0. ..=1.).contains(&at) { return dex(vm, "IndexSizeError", &format!("Failed to execute 'addColorStop' on 'CanvasGradient': The provided value ({at}) is outside the range (0.0, 1.0).")); }
        let Some(c) = color(vm, NONE, &s) else { return dex(vm, "SyntaxError", &format!("Failed to execute 'addColorStop' on 'CanvasGradient': The value provided ('{s}') could not be parsed as a color.")) }; let Some(Draw::Dye(Fill::Grad(g))) = draw(vm, this) else { return vm.te("Illegal invocation") }; g.borrow_mut().stop(at, c); Ok(V::Undef)
    })]);
    let t = vm.iface("CanvasPattern", None); vm.defs(t, &[("setTransform", 0, |vm, this, a| { let m = matrix(vm, a)?; let Some(Draw::Dye(Fill::Tile(t))) = draw(vm, this) else { return vm.te("Illegal invocation") }; if let Some(m) = m { t.m.set(m); } Ok(V::Undef) })]);
    let x = vm.iface("TextMetrics", None); let p = [c, r, g, t, x]; vm.d.draw = Some(p); p
}

// ---------- lo que usa `pagina.js` ----------
/// Un lienzo que ya no se puede leer no se deja leer.
pub fn open(vm: &mut Vm, n: Id, what: &str) -> R<()> { if make(pg!(vm), n).tainted { dex(vm, "SecurityError", &format!("Failed to execute '{what}': The canvas has been tainted by cross-origin data.")) } else { Ok(()) } }
fn int(vm: &mut Vm, a: A, i: usize) -> R<i64> { let v = vm.a(a, i); let v = vm.to_num(v)?; Ok(if v.is_finite() { v.clamp(-1e9, 1e9) as i64 } else { 0 }) }
pub const NATIVE: &Defs = &[
    ("draw", 0, |vm, _, _| Ok(V::Obj(protos(vm)[0]))),
    // el contexto de un `<canvas>`: (nodo, sin transparencia)
    ("board", 2, |vm, _, a| { let v = vm.a(a, 0); let n = id(vm, v)?; let solid = vm.truthy(vm.a(a, 1)); let b = make(pg!(vm), n); if !b.live { b.live = true; b.solid = solid; } let c = b.w.saturating_mul(b.h * 4).min(8 << 20); vm.h.bytes += c; let p = protos(vm)[0]; Ok(V::Obj(vm.h.alloc(Kind::Draw(Box::new(Draw::Board(v))), Some(p)))) }),
    ("pixels", 5, |vm, _, a| { let v = vm.a(a, 0); let n = id(vm, v)?; let (x, y, w, h) = (int(vm, a, 1)?, int(vm, a, 2)?, int(vm, a, 3)?.max(0) as usize, int(vm, a, 4)?.max(0) as usize); open(vm, n, "getImageData' on 'CanvasRenderingContext2D")?; vm.room(w.saturating_mul(h).saturating_mul(4))?; let b = work(vm, |vm| Ok(make(pg!(vm), n).read(x, y, w, h)))?; Ok(super::base::bytes_of(vm, 2, &b)) }),
    // (nodo, bytes, ancho, x, y, trozo que se pone: x, y, x final, y final)
    ("unpixels", 9, |vm, _, a| { let v = vm.a(a, 0); let n = id(vm, v)?; let v = vm.a(a, 1); let Some(b) = super::base::as_bytes(vm, v) else { return vm.te("The object can not be cloned.") }; let w = int(vm, a, 2)?.max(0) as usize; let mut l = [0i64; 6]; for (i, l) in l.iter_mut().enumerate() { *l = int(vm, a, i + 3)?; } work(vm, |vm| { make(pg!(vm), n).write(&b, w, l[0], l[1], [l[2], l[3], l[4], l[5]]); Ok(V::Undef) }) }),
    ("png", 1, |vm, _, a| { let v = vm.a(a, 0); let n = id(vm, v)?; open(vm, n, "toDataURL' on 'HTMLCanvasElement")?; let b = make(pg!(vm), n); let c = b.w.saturating_mul(b.h * 4); if c == 0 || c > board::AREA * 4 { return Ok(V::Null); } vm.room(c)?; let b = work(vm, |vm| Ok(make(pg!(vm), n).png()))?; Ok(super::base::bytes_of(vm, 1, &b)) }),
    // una foto que sale de unos datos de la propia página: (dirección, bytes)
    ("photo", 2, |vm, _, a| { let u = text(vm, a, 0)?; let v = vm.a(a, 1); let b = super::base::as_bytes(vm, v).unwrap_or_default(); let p = pg!(vm); let Some(i) = p.im.id(u.as_bytes()) else { return Ok(V::Undef) }; let full = p.im.bytes() > crate::page::PIXELS_MAX; let im = &mut p.im.v[i]; im.clean = true; im.open(if full { vec![] } else { b }); let ok = !im.failed(); p.layout_dirty = true; let l = std::mem::take(&mut vm.d.fresh); let p = pg!(vm); vm.d.fresh = l.into_iter().filter(|&n| crate::page::img_src(&p.dom, n) != u.as_bytes()).collect(); super::web::image_done(vm, i, ok); Ok(V::Undef) }),
    ("want", 1, |vm, _, a| { let v = vm.a(a, 0); let n = id(vm, v)?; want(vm, n); Ok(V::Undef) }),   // la pide aunque no se vea
    ("bare", 1, |vm, _, a| { let v = vm.a(a, 0); let n = id(vm, v)?; let Some((px, ..)) = bare(pg!(vm), n) else { return Ok(V::Undef) }; let b: Vec<u8> = px.iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8, (c >> 24) as u8]).collect(); vm.room(b.len())?; Ok(super::base::bytes_of(vm, 2, &b)) }),
    // pasa los puntos de un lienzo a otro, que se queda de su tamaño: (de, a)
    ("flat", 2, |vm, _, a| { let v = vm.a(a, 0); let n = id(vm, v)?; let k = int(vm, a, 1)?; let b = make(pg!(vm), n); if k > 0 { b.flat = k as u8; } Ok(V::Num(b.flat as f64)) }),   // sin segundo, solo pregunta
    ("give", 2, |vm, _, a| { let (v, w) = (vm.a(a, 0), vm.a(a, 1)); let (n, to) = (id(vm, v)?, id(vm, w)?); let p = pg!(vm); let b = make(p, n); let dirty = b.tainted; if let Some(q) = b.take() { let c = make(p, to); c.give(q); c.tainted = dirty; } Ok(V::Undef) }),
];
