//! El dibujo en 3D con la tarjeta gráfica. La web se queda con todo lo que sabe WebGL (`gl.rs`) y manda órdenes sencillas; quien habla con la tarjeta es otro proceso, uno por cada web y encerrado en su caja.
//! Ese proceso no se fía de nada de lo que le llega: los programas se los traduce él desde el texto, y cada número se comprueba. Si algo va mal, se cierra, y la web sigue dibujando con el procesador.
use crate::gl::{self, Att, Attr, Buf, Bytes, Gl, Linked, Pipe, Prog, Saves};
use crate::glsl::B;
use crate::texel::{self, Img, Px};
use crate::wire::{Do, Feed, Onto, Seat, Spy, Wire};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::rc::Rc;
use std::sync::{Arc, Mutex, atomic::{AtomicU32, Ordering::Relaxed}};

const NONE: u32 = u32::MAX; /** respuesta que quiere decir que no */ const NO: u32 = u32::MAX;
/// El número con el que las dos partes conocen algo. Cuando nadie lo usa en la web, se le dice a la tarjeta que lo suelte.
pub struct Id { pub n: u32, kind: u8 }
static NEXT: AtomicU32 = AtomicU32::new(1); static GONE: Mutex<Vec<(u8, u32)>> = Mutex::new(vec![]);
impl Id { pub fn new(kind: u8) -> Arc<Id> { Arc::new(Id { n: NEXT.fetch_add(1, Relaxed), kind }) } }
impl Drop for Id { fn drop(&mut self) { if let Ok(mut g) = GONE.lock() { g.push((self.kind, self.n)); } } }
const MEM: u8 = 0; const TEX: u8 = 1; const PROG: u8 = 2; /** una imagen con los bordes suavizados */ pub const SOFT: u8 = 3;
/// Lo que ocupa un punto en la tarjeta, según su formato: clase, bytes, y si guarda decimales de los largos.
fn grain(fmt: u32) -> (u8, usize, bool) { let c = texel::class(fmt).map_or(0, |c| c.0); let wide = matches!(fmt, 0x8814..=0x8819 | 0x822E | 0x8230); (c, match c { 0 | 3 => 4, 1 if !wide => 8, _ => 16 }, wide) }

/// Lo que ocupa un nivel en la tarjeta.
fn room(fmt: u32, [w, h, d]: [usize; 3]) -> Option<usize> { let (w, h, n) = match texel::block(fmt) { Some((n, _)) => (w.div_ceil(4), h.div_ceil(4), n), None => (w, h, grain(fmt).1) }; w.checked_mul(h)?.checked_mul(d)?.checked_mul(n) }

// ---------- la web ----------
#[derive(Default)] struct Was { pipe: Option<Arc<Pipe>>, into: Option<Onto>, view: Option<([i32; 4], [f32; 2])>, spy: Vec<Spy>, feed: Vec<Feed>, uni: HashMap<u32, Arc<Vec<u32>>> }
/// El hilo que une una web con su proceso de la tarjeta.
pub struct Far { r: RefCell<Box<dyn Read + Send>>, w: RefCell<Box<dyn Write + Send>>, out: RefCell<Vec<u8>>, pub dead: Cell<bool>, was: RefCell<Was>, sheet: Option<crate::plat::Sheet>, tools: RefCell<HashMap<&'static str, Rc<RefCell<Prog>>>> }
thread_local! { static FAR: RefCell<Option<Option<Rc<Far>>>> = const { RefCell::new(None) }; /** en las pruebas: 1 con tarjeta */ #[cfg(test)] pub static TRY: Cell<bool> = const { Cell::new(false) }; }
/// La tarjeta, si se puede usar. Se pide una vez; si alguna vez falla, esta web ya no vuelve a usarla.
pub fn link() -> Option<Rc<Far>> { let old = FAR.with_borrow(|f| f.clone()); let f = old.unwrap_or_else(|| { let f = join(); FAR.set(Some(f.clone())); f }); f.filter(|f| !f.dead.get()) }
fn join() -> Option<Rc<Far>> {
    #[cfg(test)] if !TRY.get() && std::env::var_os("NAV_TARJETA").is_none() { return None; } let ((r, w), sheet) = crate::plat::card()?; let f = Far { r: RefCell::new(r), w: RefCell::new(w), out: RefCell::default(), dead: Cell::new(false), was: RefCell::default(), sheet, tools: RefCell::default() }; f.answer()?; Some(Rc::new(f))   // lo primero que dice es si ha podido
}
#[cfg(test)] pub fn part() { FAR.set(None); }
impl Far {
    pub fn say(&self, d: &Do) { let mut o = self.out.borrow_mut(); if let Ok(mut g) = GONE.lock() { if !g.is_empty() { let l = std::mem::take(&mut *g); drop(g); let mut w = self.was.borrow_mut(); for (k, n) in &l { if *k == PROG { w.uni.remove(n); } } note(&mut o, &Do::Gone(l)); } } note(&mut o, d); if o.len() > 1 << 15 { drop(o); self.push(); } }
    /// Manda ya lo que haya.
    pub fn push(&self) { let mut o = self.out.borrow_mut(); if !o.is_empty() && !self.dead.get() && self.w.borrow_mut().write_all(&o).is_err() { self.dead.set(true); } o.clear(); if o.capacity() > 4 << 20 { *o = vec![]; } }
    fn answer(&self) -> Option<Vec<u8>> { let mut n = [0; 4]; let mut r = self.r.borrow_mut(); let mut b = vec![]; let ok = r.read_exact(&mut n).is_ok() && { let n = u32::from_le_bytes(n); if n == NO { return None; } Read::take(&mut *r, n as u64).read_to_end(&mut b).is_ok() && b.len() == n as usize }; if !ok { self.dead.set(true); return None; } Some(b) }
    /// Manda puntos comprimidos, tal cual, por filas de bloques para que ningún mensaje sea enorme.
    pub fn bricks(&self, id: u32, to: [u8; 2], at: [usize; 3], n: [usize; 3], size: usize, b: &[u8]) { let row = n[0].div_ceil(4) * size; let rows = n[1].div_ceil(4); let some = ((4 << 20) / row).max(1); for z in 0..n[2] { for y in (0..rows).step_by(some) { let k = some.min(rows - y); let o = (z * rows + y) * row; self.say(&Do::Put((id, to, [at[0], at[1] + y * 4, at[2] + z].map(|v| v as u32), [n[0], (k * 4).min(n[1] - y * 4), 1].map(|v| v as u32), b[o..o + k * row].to_vec()))); } } }
    fn ask(&self, d: &Do) -> Option<Vec<u8>> { self.say(d); self.push(); if self.dead.get() { return None; } self.answer() }
}
fn note(o: &mut Vec<u8>, d: &Do) { let at = o.len(); o.extend([0; 4]); d.put(o); let n = (o.len() - at - 4) as u32; o[at..at + 4].copy_from_slice(&n.to_le_bytes()); }
pub fn seat(a: &Att) -> Seat { match a { Att::No => Seat::default(), _ => { let id = a.peek(|m| if let Px::Far(i, _) = &m.px { i.n } else { 0 }).unwrap_or(0); let (f, l, k) = if let Att::Tex(_, f, l, k) = a { (*f as u8, *l as u8, *k as u32) } else { (0, 0, 0) }; Seat { id, face: f, level: l, layer: k } } } }
/// Los puntos de una imagen, como los guarda la tarjeta.
fn bytes(m: &Img, fmt: u32) -> Vec<u8> { match &m.px { Px::B(v) => v.iter().flat_map(|v| v.to_le_bytes()).collect(), Px::F(v) => if grain(fmt).2 { v.iter().flatten().flat_map(|v| v.to_le_bytes()).collect() } else { v.iter().flatten().flat_map(|v| texel::to_half(*v).to_le_bytes()).collect() }, Px::I(v) => v.iter().flatten().flat_map(|v| v.to_le_bytes()).collect(), Px::D(v) => v.iter().flat_map(|v| v.to_le_bytes()).collect(), Px::Far(..) => vec![] } }
fn image(w: usize, h: usize, fmt: u32, b: &[u8]) -> Option<Img> {
    let mut m = Img::new(w, h, 1, grain(fmt).0, fmt, false)?; let u = |b: &[u8]| u32::from_le_bytes([b[0], b[1], b[2], b[3]]); match &mut m.px { Px::B(v) => for (o, b) in v.iter_mut().zip(b.chunks_exact(4)) { *o = u(b); }, Px::D(v) => for (o, b) in v.iter_mut().zip(b.chunks_exact(4)) { *o = f32::from_bits(u(b)); }, Px::I(v) => for (o, b) in v.iter_mut().zip(b.chunks_exact(16)) { *o = std::array::from_fn(|k| u(&b[k * 4..])); }, Px::F(v) => if grain(fmt).2 { for (o, b) in v.iter_mut().zip(b.chunks_exact(16)) { *o = std::array::from_fn(|k| f32::from_bits(u(&b[k * 4..]))); } } else { for (o, b) in v.iter_mut().zip(b.chunks_exact(8)) { *o = std::array::from_fn(|k| texel::half(u16::from_le_bytes([b[k * 2], b[k * 2 + 1]]))); } }, Px::Far(..) => {} } Some(m)
}
/// Un nivel nuevo de una imagen que está en la tarjeta; aquí solo queda su ficha.
pub fn ghost(f: &Far, id: &Arc<Id>, [dim, face, level]: [u8; 3], n: [usize; 3], fmt: u32, levels: u8, clean: bool) -> Option<Arc<Img>> {
    let levels = if id.kind == SOFT && grain(fmt).0 != 2 { levels | 128 } else { levels }; texel::class(fmt)?; let size = room(fmt, n)?; if !texel::weigh(size / 4) { return None; } f.say(&Do::Tex((id.n, [dim, face, level], (fmt, levels, clean), n.map(|v| v as u32)))); Some(Arc::new(Img { w: n[0], h: n[1], d: n[2], px: Px::Far(id.clone(), size), st: vec![], fmt }))
}
pub fn new_tex() -> Arc<Id> { Id::new(TEX) }
/// Si en esta imagen se dibuja con los bordes suavizados.
pub fn soft(m: &Img) -> bool { matches!(&m.px, Px::Far(i, _) if i.kind == SOFT) && grain(m.fmt).0 != 2 }
/// El programa con el que se hace cada cosa que la tarjeta no sabe hacer sola: pintar un trozo, copiar con otro tamaño y enseñar lo dibujado.
const TOOLS: [(&str, &str); 6] = [
    ("fill", "uniform highp vec4 c; out highp vec4 o; void main() { o = c; }"), ("filli", "uniform highp uvec4 c; out highp uvec4 o; void main() { o = c; }"), ("deep", "uniform highp vec4 c; void main() { gl_FragDepth = c.x; }"),
    ("blit", "uniform highp vec4 k; uniform highp vec4 s; uniform highp vec4 c; uniform highp sampler2DArray t; out highp vec4 o; void main() { highp vec2 p = gl_FragCoord.xy * k.xy + k.zw; if (p.x < 0. || p.y < 0. || p.x >= s.x || p.y >= s.y) discard; o = c.x > 0. ? textureLod(t, vec3(p / s.xy, 0.), 0.) : texelFetch(t, ivec3(ivec2(p), 0), 0); }"),
    ("blitz", "uniform highp vec4 k; uniform highp vec4 s; uniform highp sampler2DArray t; void main() { highp vec2 p = gl_FragCoord.xy * k.xy + k.zw; if (p.x < 0. || p.y < 0. || p.x >= s.x || p.y >= s.y) discard; gl_FragDepth = texelFetch(t, ivec3(ivec2(p), 0), 0).x; }"),
    ("show", "uniform highp vec4 s; uniform highp sampler2DArray t; out highp vec4 o; void main() { highp vec4 c = texelFetch(t, ivec3(int(gl_FragCoord.x), int(s.y) - 1 - int(gl_FragCoord.y), 0), 0); if (s.z > 0.) c.xyz *= c.w; o = vec4(c.zyx, s.w > 0. ? 1. : c.w); }"),
];
const COVER: &str = "#version 300 es\nvoid main() { gl_Position = vec4(float(gl_VertexID & 1) * 4. - 1., float(gl_VertexID >> 1) * 4. - 1., 0., 1.); }";
impl Gl {
    /// Dice a la tarjeta lo que haya cambiado desde lo último que se dibujó, y qué programa toca.
    fn dress(&self, f: &Far, link: &Arc<Linked>, uni: &Arc<Vec<u32>>, pipe: &Arc<Pipe>, into: Onto, view: ([i32; 4], [f32; 2]), spy: Vec<Spy>, feed: Vec<Feed>) -> u32 {
        let id = link.far.get_or_init(|| { let id = Id::new(PROG); f.say(&Do::Prog((id.n, link.vs.src.to_string(), link.fs.src.to_string(), link.binds.clone(), (link.save.iter().map(|s| s.name.clone()).collect(), link.apart, [link.vs.mode, link.fs.mode])))); id }).n;
        let mut w = self.was(f); if w.pipe.as_ref().is_none_or(|p| !Arc::ptr_eq(p, pipe) && **p != **pipe) { drop(w); f.say(&Do::Pipe((**pipe).clone())); w = self.was(f); } w.pipe = Some(pipe.clone());
        macro_rules! same { ($n:ident, $v:expr, $say:expr) => { if w.$n != $v { drop(w); f.say(&$say); w = self.was(f); w.$n = $v; } } } same!(into, Some(into.clone()), Do::Onto(into.clone())); same!(view, Some(view), Do::View(view)); same!(spy, spy, Do::Spy(spy.clone())); same!(feed, feed, Do::Feed(feed.clone()));
        let old = w.uni.get(&id).cloned(); if old.as_ref().is_none_or(|o| !Arc::ptr_eq(o, uni)) { w.uni.insert(id, uni.clone()); drop(w); let (lo, hi) = match &old { None => (uni.iter().position(|v| *v != 0).unwrap_or(uni.len()), uni.len()), Some(o) => match o.iter().zip(uni.iter()).position(|(a, b)| a != b) { None => (0, 0), Some(lo) => (lo, uni.len() - o.iter().rev().zip(uni.iter().rev()).position(|(a, b)| a != b).unwrap_or(0)) } }; if lo < hi { f.say(&Do::Uni((id, lo as u32, uni[lo..hi].to_vec()))); } } id
    }
    fn was<'a>(&self, f: &'a Far) -> std::cell::RefMut<'a, Was> { f.was.borrow_mut() }
    fn onto(&self, fb: &gl::Fb, w: usize, h: usize) -> Onto { Onto { col: [0, 1, 2, 3].map(|i| if fb.to[i] < 4 { seat(&fb.col[fb.to[i] as usize]) } else { Seat::default() }), dep: seat(&fb.dep), st: seat(&fb.st), w: w as u32, h: h as u32 } }
    /// Dibuja con la tarjeta. Lo que se podía comprobar ya se ha comprobado.
    pub(crate) fn far_draw(&mut self, f: &Rc<Far>, link: &Arc<Linked>, (fw, fh): (usize, usize), mode: u32, ix: Option<(u32, usize)>, first: usize, count: usize, inst: usize, saves: Option<Saves>) {
        if self.pipe.drop && saves.is_none() { return; } let prog = self.prog.clone().unwrap(); for i in 0..link.blocks.len() { let b = prog.borrow().block.get(i).copied(); if let Some(b) = b.and_then(|b| self.ubo.get(b as usize)?.0.clone()) { self.hold(&b); } } let mut uni = prog.borrow().uni.clone(); if !link.blocks.is_empty() { let u: &mut Vec<u32> = Arc::make_mut(&mut uni); self.blocks(link, &prog.borrow().block, u); let was = self.was(f); if let Some(o) = link.far.get().and_then(|i| was.uni.get(&i.n)) { if **o == *u { uni = o.clone(); } } }
        let mut spy: Vec<Spy> = vec![]; for &(at, k) in &link.samps { let u = uni[at as usize]; let B::Samp(dim, ..) = k else { continue }; if u > 31 { continue; } if spy.iter().any(|s| s.unit as u32 == u && s.dim == dim) { continue; } let Some(t) = &self.tex[u as usize][dim as usize] else { continue }; let t = t.borrow(); let samp = self.samp[u as usize].as_ref().map(|s| s.borrow()); if let Some(s) = t.spy(samp.as_deref().unwrap_or(&t.look), u as u8, self.two, self.ext) { spy.push(s); } }
        let vao = self.vao.clone(); let vao = vao.borrow(); let mut feed = vec![]; for (_, t, loc, _) in &link.attrs { for l in *loc..*loc + t.c as u32 { let a = &vao.at[l as usize]; let buf = a.buf.as_ref().filter(|_| a.on).map(|b| self.lend(f, b, false)); feed.push(self.feed(a, l as u8, buf)); } }
        let ix = ix.map_or((0, 0, 0), |(ty, off)| (self.lend(f, vao.el.as_ref().unwrap(), true), ty, off as u32)); let fb = self.target(); let into = self.onto(&fb.borrow(), fw, fh); let pipe = self.pipe.clone(); let id = self.dress(f, link, &uni, &pipe, into, (self.view, self.range), spy, feed);
        if let Some((to, n)) = saves { let mut l = [(0, 0); 4]; for (l, (b, at)) in l.iter_mut().zip(&to) { *l = (self.lend(f, b, false), *at as u32); b.borrow_mut().leave(); } f.say(&Do::Save((id, (first as u32, n as u32, inst as u32), l))); if pipe.drop { self.lost |= f.dead.get(); return; } }
        f.say(&Do::Draw((id, mode as u8 | (self.two as u8) << 7, ix, (first as u32, count.min(u32::MAX as usize) as u32, inst.min(u32::MAX as usize) as u32)))); if self.dfb.is_none() { self.fresh = true; } self.lost |= f.dead.get();
    }
    fn feed(&self, a: &Attr, loc: u8, buf: Option<u32>) -> Feed { let size = match a.ty { 0x1400 | 0x1401 => 1, 0x1402 | 0x1403 | 0x140B => 2, _ => 4 }; match buf { None => Feed { loc, fixed: self.gen_[loc as usize], ..Feed::default() }, Some(buf) => Feed { loc, buf, ty: a.ty, n: a.n, norm: a.norm, int: a.int, stride: if a.stride > 0 { a.stride } else if matches!(a.ty, 0x8368 | 0x8D9F) { 4 } else { a.n as u32 * size }, off: a.off.min(1 << 31) as u32, div: a.div, fixed: [0; 4] } } }
    /// Un programa de los nuestros, a toda la imagen (o al trozo `cut`).
    fn tool(&mut self, f: &Rc<Far>, name: &'static str, vals: &[(&str, [u32; 4])], t: Option<(Seat, bool)>, into: Onto, cut: [i32; 4], pipe: Pipe) {
        let old = f.tools.borrow().get(name).cloned(); let p = old.unwrap_or_else(|| { let src = format!("#version 300 es\n{}", TOOLS.iter().find(|t| t.0 == name).unwrap().1); let sh = |s: &str, frag| { let k = gl::Sh { frag, ok: crate::glsl::compile(s, frag).ok().map(Arc::new), ..gl::Sh::default() }; Some(Rc::new(RefCell::new(k))) }; let mut p = Prog { sh: [sh(COVER, false), sh(&src, true)], ..Prog::default() }; gl::link(&mut p); let p = Rc::new(RefCell::new(p)); f.tools.borrow_mut().insert(name, p.clone()); p }); let mut p = p.borrow_mut(); let Some(link) = p.link.clone() else { return };
        for (n, v) in vals { if let Some((i, el)) = p.find(n) { let k = link.act[i].b; p.set(i, el, 4, k, v); } } let spy = t.map(|(s, soft)| Spy { unit: 0, dim: 3, id: s.id, base: s.level, top: s.level, plane: s.layer + s.face as u32 + 1, mag: soft, min: soft as u8, wrap: [1; 3], cmp: 0, lod: [0., 0.] }).into_iter().collect(); let (w, h) = (into.w, into.h); let pipe = Pipe { scissor: true, box_: [cut[0], cut[1], cut[2] - cut[0], cut[3] - cut[1]], ..pipe };
        let id = self.dress(f, &link, &p.uni, &Arc::new(pipe), into, ([0, 0, w as i32, h as i32], [0., 1.]), spy, vec![]); f.say(&Do::Draw((id, 4, (0, 0, 0), (0, 3, 1))));
    }
    /// Cómo conoce la tarjeta unos datos; si aún no los tiene, se le mandan.
    fn lend(&self, f: &Far, b: &Buf, index: bool) -> u32 { let mut b = b.borrow_mut(); if let Some(i) = &b.far { return i.n; } let id = Id::new(MEM); f.say(&Do::Buf((id.n, index, b.len() as u32, b.to_vec()))); let n = id.n; b.far = Some(id); n }
    /// Pinta de un color un trozo (o todo) de una de las imágenes en las que se dibuja.
    pub(crate) fn far_wipe(&mut self, f: &Rc<Far>, i: usize, v: [u32; 4]) {
        let fb = self.target(); let a = fb.borrow().col[i].clone(); let Some((w, h, fmt)) = a.peek(|m| (m.w, m.h, m.fmt)) else { return }; let cut = self.cut(w, h).map(|v| v as i32); if cut[0] >= cut[2] || cut[1] >= cut[3] { return; } if self.dfb.is_none() { self.fresh = true; } let whole = grain(fmt).0 == 2; let mask = self.pipe.mask;
        // Los niveles que no son el primero se pintan: el controlador de AMD se salta el borrado de uno si el anterior se borró del mismo color.
        if !whole && mask == [true; 4] && cut == [0, 0, w as i32, h as i32] && seat(&a).level == 0 { return f.say(&Do::Wipe((seat(&a), v.map(f32::from_bits)))); } let into = Onto { col: [seat(&a), Seat::default(), Seat::default(), Seat::default()], w: w as u32, h: h as u32, ..Onto::default() }; self.tool(f, if whole { "filli" } else { "fill" }, &[("c", v)], None, into, cut, Pipe { mask, ..Pipe::default() });
    }
    pub(crate) fn far_wipe_depth(&mut self, f: &Rc<Far>, z: Option<f32>, s: Option<i32>) {
        let fb = self.target(); let (dep, st) = { let f = fb.borrow(); (f.dep.clone(), f.st.clone()) }; let z = z.filter(|_| self.pipe.dmask && !matches!(dep, Att::No)); let wm = self.pipe.st[0].wm & 255; let s = s.filter(|_| wm != 0 && !matches!(st, Att::No)); let a = if matches!(dep, Att::No) { st } else { dep }; let Some((w, h)) = a.peek(|m| (m.w, m.h)) else { return }; let cut = self.cut(w, h).map(|v| v as i32); if cut[0] >= cut[2] || cut[1] >= cut[3] || z.is_none() && s.is_none() { return; }
        if cut == [0, 0, w as i32, h as i32] && (s.is_none() || wm == 255) { return f.say(&Do::WipeDeep((seat(&a), z.map(|z| z.clamp(0., 1.)), s.map(|s| s as u8)))); } let into = Onto { dep: seat(&a), st: seat(&a), w: w as u32, h: h as u32, ..Onto::default() }; let sten = gl::Sten { func: 0x207, re: s.unwrap_or(0) & 255, mask: !0, ops: [0x1E01; 3], wm }; self.tool(f, "deep", &[("c", [z.unwrap_or(0.).clamp(0., 1.).to_bits(), 0, 0, 0])], None, into, cut, Pipe { depth: true, dmask: z.is_some(), dfunc: 0x207, stencil: s.is_some(), st: [sten; 2], ..Pipe::default() });
    }
    /// Trae un trozo de una imagen. Lo de fuera, a cero.
    pub(crate) fn far_read(&mut self, f: &Rc<Far>, a: &Att, [x, y]: [i32; 2], w: usize, h: usize, o: &mut dyn FnMut(Option<(&Img, usize)>)) -> bool {
        let Some((iw, ih, fmt)) = a.peek(|m| (m.w as i64, m.h as i64, m.fmt)) else { return false }; let (x0, y0) = ((x as i64).clamp(0, iw), (y as i64).clamp(0, ih)); let (x1, y1) = ((x as i64 + w as i64).clamp(x0, iw), (y as i64 + h as i64).clamp(y0, ih)); let (cw, ch) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let m = if cw * ch == 0 { None } else { let b = f.ask(&Do::Read((seat(a), [x0, y0, x1, y1].map(|v| v as u32)))); if b.is_none() { self.lost |= f.dead.get(); } b.and_then(|b| image(cw, ch, fmt, &b)) }; for j in 0..h as i64 { for i in 0..w as i64 { let (px, py) = (x as i64 + i - x0, y as i64 + j - y0); o(m.as_ref().filter(|_| px >= 0 && py >= 0 && px < cw as i64 && py < ch as i64).map(|m| (m, py as usize * cw + px as usize))); } } true
    }
    pub(crate) fn far_blit(&mut self, f: &Rc<Far>, s: [i32; 4], d: [i32; 4], bits: u32, soft: bool) {
        let (from, to) = (self.source(), self.target()); let k = [(s[2] - s[0]) as f32 / (d[2] - d[0]) as f32, (s[3] - s[1]) as f32 / (d[3] - d[1]) as f32]; let flat = k.map(f32::abs) == [1.; 2]; let k = [k[0], k[1], s[0] as f32 - d[0] as f32 * k[0], s[1] as f32 - d[1] as f32 * k[1]].map(f32::to_bits); let cut = |g: &Gl, w: usize, h: usize| { let c = g.cut(w, h); [d[0].min(d[2]).max(c[0] as i32), d[1].min(d[3]).max(c[1] as i32), d[0].max(d[2]).min(c[2] as i32), d[1].max(d[3]).min(c[3] as i32)] };
        if bits & 0x4000 != 0 { let a = { let f = from.borrow(); f.col[f.read.min(3)].clone() }; let l = { let t = to.borrow(); t.to.iter().filter(|&&i| i < 4).map(|&i| t.col[i as usize].clone()).collect::<Vec<_>>() }; if let Some((sw, sh, sf)) = a.peek(|m| (m.w, m.h, m.fmt)) { for t in l { let Some((w, h, tf)) = t.peek(|m| (m.w, m.h, m.fmt)) else { continue }; let c = cut(self, w, h); if c[0] >= c[2] || c[1] >= c[3] { continue; }
            // Lo más corriente: copiar tal cual, que la tarjeta lo hace sola.
            let plain = flat && k[0] == 1f32.to_bits() && k[1] == k[0] && grain(sf) == grain(tf) && texel::holds(sf) == texel::holds(tf); let at = [c[0] as i64 + (s[0] - d[0]) as i64, c[1] as i64 + (s[1] - d[1]) as i64]; if plain && at[0] >= 0 && at[1] >= 0 && at[0] + (c[2] - c[0]) as i64 <= sw as i64 && at[1] + (c[3] - c[1]) as i64 <= sh as i64 && !a.same(&t) && t.peek(self::soft) != Some(true) { f.say(&Do::Copy((seat(&a), [at[0] as u32, at[1] as u32, (c[2] - c[0]) as u32, (c[3] - c[1]) as u32], seat(&t), [c[0] as u32, c[1] as u32]))); continue; }
            if grain(sf).0 == 2 || grain(tf).0 == 2 { continue; } let into = Onto { col: [seat(&t), Seat::default(), Seat::default(), Seat::default()], w: w as u32, h: h as u32, ..Onto::default() }; self.tool(f, "blit", &[("k", k), ("s", [sw as f32, sh as f32, 0., 0.].map(f32::to_bits)), ("c", [if soft && !flat { 1f32.to_bits() } else { 0 }, 0, 0, 0])], Some((seat(&a), soft && !flat)), into, c, Pipe::default()); } } }
        if bits & 0x500 != 0 { let (a, t) = (from.borrow().dep.clone(), to.borrow().dep.clone()); let (a, t) = if matches!(a, Att::No) { (from.borrow().st.clone(), to.borrow().st.clone()) } else { (a, t) }; if let (Some((sw, sh, sf)), Some((w, h, tf))) = (a.peek(|m| (m.w, m.h, m.fmt)), t.peek(|m| (m.w, m.h, m.fmt))) { let c = cut(self, w, h); if a.same(&t) || c[0] >= c[2] || c[1] >= c[3] { return; }
            // límite: la plantilla solo se copia entera; con un trozo, la tarjeta no sabe sin suavizado de por medio.
            let both = bits & 0x500 == 0x500 || texel::class(tf).is_none_or(|c| c.1 != 9); if (both || bits & 0x400 != 0) && (sw, sh, grain(sf)) == (w, h, grain(tf)) && texel::class(sf).map(|c| c.1) == texel::class(tf).map(|c| c.1) && c == [0, 0, w as i32, h as i32] && s == d && t.peek(self::soft) != Some(true) { let whole = |a: &Att, t: &Att| f.say(&Do::Copy((seat(a), [0, 0, w as u32, h as u32], seat(t), [0; 2])));
                // Van juntas: para cambiar solo la plantilla se guarda la profundidad que había y se vuelve a poner.
                let keep = if both { None } else { let Some(m) = self.img(None, [0; 3], [w, h, 1], tf, 1, false) else { return }; let m = Att::Rb(Rc::new(RefCell::new(Some(m)))); whole(&t, &m); Some(m) }; whole(&a, &t); if let Some(m) = keep { let into = Onto { dep: seat(&t), w: w as u32, h: h as u32, ..Onto::default() }; self.tool(f, "blitz", &[("k", k), ("s", [sw as f32, sh as f32, 0., 0.].map(f32::to_bits))], Some((seat(&m), false)), into, c, Pipe { depth: true, dfunc: 0x207, ..Pipe::default() }); } } else if bits & 0x100 != 0 { let into = Onto { dep: seat(&t), w: w as u32, h: h as u32, ..Onto::default() }; self.tool(f, "blitz", &[("k", k), ("s", [sw as f32, sh as f32, 0., 0.].map(f32::to_bits))], Some((seat(&a), false)), into, c, Pipe { depth: true, dfunc: 0x207, ..Pipe::default() }); } } } if self.dfb.is_none() { self.fresh = true; }
    }
    /// Copia un trozo de lo dibujado a una textura sin pasar por aquí, si las dos se guardan igual. Falso: no se puede.
    pub(crate) fn far_copy(&mut self, f: &Rc<Far>, t: &Att, at: [usize; 2], [x, y]: [i32; 2], [w, h]: [usize; 2]) -> bool { let a = { let s = self.source(); let s = s.borrow(); s.col[s.read.min(3)].clone() }; let (Some((sw, sh, sf)), Some((tw, th, tf))) = (a.peek(|m| (m.w, m.h, m.fmt)), t.peek(|m| (m.w, m.h, m.fmt))) else { return false }; if grain(sf) != grain(tf) || texel::block(tf).is_some() || texel::holds(tf) != (!0, 0) && texel::holds(sf) != texel::holds(tf) || (6..=7).contains(&texel::class(tf).map_or(0, |c| c.1)) || a.same(t) || x < 0 || y < 0 || x as usize + w > sw || y as usize + h > sh || at[0] + w > tw || at[1] + h > th { return false; } f.say(&Do::Copy((seat(&a), [x as u32, y as u32, w as u32, h as u32], seat(t), [at[0] as u32, at[1] as u32]))); true }
    pub(crate) fn far_put(&mut self, f: &Far, id: u32, [face, level]: [u8; 2], fmt: u32, at: [usize; 3], n: [usize; 3], format: u32, ty: u32, b: &[u8]) -> bool {
        let (class, _, _) = grain(fmt); let way = self.way; let Some((_, size)) = texel::shape(format, ty) else { return false }; if b.len() < way.span(n, size).3 { return false; } let Some(mut m) = Img::new(n[0], n[1], n[2], class, fmt, false) else { self.fail(gl::MEMORY); return true }; if !texel::put(&mut m, [0; 3], n, format, ty, b, &way) { return false; } if class == 3 { return true; }   // límite: profundidades hechas por la página, no; ninguna de las probadas las manda
        // A trozos, para que ningún mensaje sea enorme.
        let row = n[0] * grain(fmt).1; let all = bytes(&m, fmt); drop(m); let some = ((4 << 20) / row.max(1)).max(1); for z in 0..n[2] { let mut y = 0; while y < n[1] { let k = some.min(n[1] - y); let o = (z * n[1] + y) * row; f.say(&Do::Put((id, [face, level], [at[0], at[1] + y, at[2] + z].map(|v| v as u32), [n[0] as u32, k as u32, 1], all[o..o + k * row].to_vec()))); y += k; } } true
    }
    pub(crate) fn far_show(&mut self, f: &Rc<Far>, o: &mut Vec<u32>) -> bool {
        let (w, h) = (self.w, self.h); let old = self.shot.take().filter(|s| (s.w, s.h) == (w, h)); let Some(shot) = old.or_else(|| ghost(f, &new_tex(), [0; 3], [w, h, 1], 0x8058, 1, false)) else { return false }; let Px::Far(id, _) = &shot.px else { return false }; let s = Seat { id: id.n, ..Seat::default() }; self.shot = Some(shot.clone());
        let a = seat(&self.home.borrow().col[0]); let into = Onto { col: [s.clone(), Seat::default(), Seat::default(), Seat::default()], w: w as u32, h: h as u32, ..Onto::default() }; let vals = [w as f32, h as f32, if self.opts.alpha && !self.opts.wet { 1. } else { 0. }, if self.opts.alpha { 0. } else { 1. }].map(f32::to_bits); self.tool(f, "show", &[("s", vals)], Some((a, false)), into, [0, 0, w as i32, h as i32], Pipe::default());
        let Some(b) = f.ask(&Do::Shot((s, w as u32, h as u32))) else { self.lost |= f.dead.get(); return false }; o.clear(); o.resize(w * h, 0); if b.is_empty() { if let Some(m) = &f.sheet { m.get(0, o); } } else { for (o, b) in o.iter_mut().zip(b.chunks_exact(4)) { *o = u32::from_le_bytes([b[0], b[1], b[2], b[3]]); } } true
    }

    // ---------- los datos que manda la página ----------
    /// Datos nuevos para un sitio; sin ellos, `n` ceros. `target`: para qué los quiere. Los vértices y los índices, que son los más, no se quedan en este proceso.
    pub fn buf_data(&mut self, target: u32, x: &Buf, b: Option<&[u8]>, n: usize) {
        let kind = x.borrow().kind; let far = self.card.clone().filter(|_| matches!(target, 0x8892 | 0x8893 | 0x8C8E)); let Some(f) = far else { match Bytes::new(n, |n| b.map_or_else(|| vec![0; n], |b| b.to_vec())) { Some(mut b) => { b.kind = kind; *x.borrow_mut() = b; } None => self.fail(gl::MEMORY) } return };
        let Some(mut k) = Bytes::far(n) else { return self.fail(gl::MEMORY) }; let id = match x.borrow_mut().far.take() { Some(i) => i, None => Id::new(MEM) }; f.say(&Do::Buf((id.n, target == 0x8893, n as u32, b.map_or(vec![], |b| b.to_vec())))); k.far = Some(id); k.kind = kind; *x.borrow_mut() = k;
    }
    pub fn buf_sub(&mut self, x: &Buf, at: usize, s: &[u8]) -> bool { let mut b = x.borrow_mut(); if at.checked_add(s.len()).is_none_or(|e| e > b.len()) { return false; } if let Some(d) = b.get_mut(at..at + s.len()) { d.copy_from_slice(s); } if let (Some(i), Some(f)) = (&b.far, &self.card) { f.say(&Do::Sub((i.n, at as u32, s.to_vec()))); } true }
    /// Trae los datos a este proceso, si no estaban.
    pub fn hold(&mut self, x: &Buf) { let mut b = x.borrow_mut(); if !b.away() { return; } if let (Some(i), Some(f)) = (&b.far, &self.card) { let n = b.len(); if let Some(v) = f.ask(&Do::Take((i.n, 0, n as u32))).filter(|v| v.len() == n) { b.fill(v); } } }
}

// ---------- el proceso de la tarjeta ----------
#[cfg(windows)] pub use serve::serve;
#[cfg(windows)] #[path = "loom.rs"] mod serve;
