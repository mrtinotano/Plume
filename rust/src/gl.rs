//! El dibujo en 3D de las webs (WebGL 1 y 2), hecho con el procesador: coloca los vértices, recorta, rellena triángulos y mezcla colores.
//! Lo que se manda dibujar se va apuntando y se hace de una vez, por bandas y entre pocos hilos, cuando hace falta verlo. La fila 0 de todas las imágenes es la de abajo.
use crate::card::{self, Far, Id};
use crate::glsl::{B, Shader, Ty};
use crate::lanes::{self, Env, L, W};
use crate::texel::{self, Img, Px, Unit, Way};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

pub const ENUM: u32 = 0x500; pub const VALUE: u32 = 0x501; pub const OPER: u32 = 0x502; pub const MEMORY: u32 = 0x505; pub const FRAME: u32 = 0x506;
/// El lado mayor de una textura, y cuánto puede tardar lo apuntado antes de darlo por colgado.
pub const SIDE: usize = 8192; const PATIENCE: Duration = Duration::from_secs(4); const STRIP: i32 = 32; const NONE: u32 = u32::MAX; const GUARD: f32 = 4.;

/// Datos que manda la página (vértices, índices…). Lo que ocupan cuenta para su tope, como las texturas.
#[derive(Default)] pub struct Bytes { v: Vec<u8>, n: usize, /** cómo los conoce la tarjeta gráfica, si los tiene */ pub far: Option<Arc<Id>>, /** para qué dice la página que los quiere */ pub usage: u32, /** 1: son índices; 2: son otra cosa; 0: aún no se sabe */ pub kind: u8 }
impl Bytes {
    pub fn new(n: usize, make: impl FnOnce(usize) -> Vec<u8>) -> Option<Bytes> { texel::weigh(n).then(|| Bytes { v: make(n), n, far: None, usage: 0x88E4, kind: 0 }) }
    /// Los que solo están en la tarjeta.
    pub fn far(n: usize) -> Option<Bytes> { texel::weigh(n / 4).then(|| Bytes { v: vec![], n, far: None, usage: 0x88E4, kind: 0 }) }
    pub fn len(&self) -> usize { self.n } pub fn away(&self) -> bool { self.v.len() < self.n } fn cost(&self) -> usize { if self.away() { self.n / 4 } else { self.n } }
    /// La tarjeta ha escrito en ellos: los de aquí ya no valen.
    pub fn leave(&mut self) { texel::shed(self.cost()); self.v = vec![]; crate::page::PIXELS.fetch_add(self.cost(), std::sync::atomic::Ordering::Relaxed); }
    /// Los trae de la tarjeta.
    pub fn fill(&mut self, v: Vec<u8>) { texel::shed(self.cost()); self.v = v; crate::page::PIXELS.fetch_add(self.cost(), std::sync::atomic::Ordering::Relaxed); }
}
impl Drop for Bytes { fn drop(&mut self) { texel::shed(self.cost()); } }
impl std::ops::Deref for Bytes { type Target = [u8]; fn deref(&self) -> &[u8] { &self.v } }
impl std::ops::DerefMut for Bytes { fn deref_mut(&mut self) -> &mut [u8] { &mut self.v } }
pub type Buf = Rc<RefCell<Bytes>>; pub type TexR = Rc<RefCell<TexObj>>; pub type Rb = Rc<RefCell<Option<Arc<Img>>>>; pub type FbR = Rc<RefCell<Fb>>; pub type ShR = Rc<RefCell<Sh>>; pub type ProgR = Rc<RefCell<Prog>>; pub type VaoR = Rc<RefCell<Vao>>; pub type SampR = Rc<RefCell<Look>>; pub type SaveR = Rc<RefCell<Saver>>;
/// Dónde guardar lo que calculan los vértices (`transform feedback`): las memorias, desde dónde y cuánto; si está en marcha, con qué forma; cuántos lleva, y si está en pausa.
#[derive(Default)] pub struct Saver { /** el de la página, 0; los demás, del 1 en adelante */ pub id: usize, pub to: [(Option<Buf>, usize, usize); 4], pub on: Option<u32>, pub n: usize, pub rest: bool }
/// Algo de lo que hay que guardar de cada vértice: nombre, tipo y cuántos, como los conoce la página; en qué memoria, desde qué byte y qué números.
pub struct Saved { pub name: String, pub ty: u32, pub n: u32, pub slot: usize, pub at: usize, pub regs: Vec<u32> }
/// Cómo se mira una textura.
#[derive(Clone, PartialEq)] pub struct Look { pub mag: u32, pub min: u32, pub wrap: [u32; 3], pub cmp: bool, pub func: u32, pub lod: [f32; 2] }
impl Default for Look { fn default() -> Look { Look { mag: 0x2601, min: 0x2702, wrap: [0x2901; 3], cmp: false, func: 0x203, lod: [-1000., 1000.] } } }
#[derive(Default)] pub struct TexObj { pub dim: Option<u8>, pub img: Vec<Vec<Option<Arc<Img>>>>, pub look: Look, pub base: usize, pub max: usize, pub fixed: bool, view: Option<Arc<Unit>>, full: Cell<Option<Full>> }
/// Lo que se sabe de los niveles de una textura: si vale el primero, si valen todos hasta el último, y cuál es.
#[derive(Clone, Copy)] pub struct Full { pub one: bool, pub all: bool, pub top: usize }
#[derive(Clone, Default)] pub enum Att { #[default] No, Tex(TexR, /** cara */ usize, /** nivel */ usize, /** capa */ usize), Rb(Rb) }
#[derive(Default)] pub struct Fb { pub col: [Att; 4], pub dep: Att, pub st: Att, /** a qué color va cada salida */ pub to: [u8; 4], pub read: usize, /** en la versión 1, lo puesto para la profundidad, la plantilla y las dos juntas: son sitios distintos */ pub three: [Att; 3] }
#[derive(Default)] pub struct Sh { pub frag: bool, pub src: String, pub log: String, pub ok: Option<Arc<Shader>>, /** en cuántos programas está */ pub held: usize }
#[derive(Default)] pub struct Prog { pub sh: [Option<ShR>; 2], pub binds: Vec<(String, u32)>, pub log: String, pub link: Option<Arc<Linked>>, pub uni: Arc<Vec<u32>>, pub turn: u32, pub block: Vec<u32>, /** lo que hay que guardar de los vértices desde la próxima vez que se una, y si cada cosa en su memoria */ pub want: (Vec<String>, bool) }
#[derive(Clone)] pub struct Attr { pub on: bool, pub n: u8, pub ty: u32, pub norm: bool, pub int: bool, pub stride: u32, pub off: usize, pub div: u32, pub buf: Option<Buf> }
impl Default for Attr { fn default() -> Attr { Attr { on: false, n: 4, ty: 0x1406, norm: false, int: false, stride: 0, off: 0, div: 0, buf: None } } }
#[derive(Default)] pub struct Vao { pub at: [Attr; 16], pub el: Option<Buf> }
/// Algo que manda la página, por su nombre: dónde está en cada mitad del programa.
pub struct Active { pub name: String, pub b: B, pub c: u8, pub r: u8, pub n: u32, pub at: [u32; 2], pub block: i32, pub byte: u32, pub step: u32, pub row: bool }
pub struct Linked { pub vs: Arc<Shader>, pub fs: Arc<Shader>, pub act: Vec<Active>, pub attrs: Vec<(String, Ty, u32, Vec<u32>)>, /** de dónde sale y a dónde va cada número que pasa de los vértices a los puntos */ pub vary: Vec<(u32, u32, bool)>, pub outs: [Option<[u32; 4]>; 4], /** texturas: sitio y clase */ pub samps: Vec<(u32, B)>, /** qué números da cada salida, como en `texel::sign`; 9: no la hay */ pub gives: [u8; 4], pub blocks: Vec<(String, u32, [i32; 2])>, early: bool, pub dot: bool, pub flat: bool, pub binds: Vec<(String, u32)>, /** cómo lo conoce la tarjeta */ pub far: OnceLock<Arc<Id>>, pub save: Vec<Saved>, /** bytes de cada vértice en cada memoria */ pub steps: Vec<u32>, pub apart: bool }
#[derive(Clone, Copy, PartialEq, Default)] pub struct Sten { pub func: u32, pub re: i32, pub mask: u32, pub ops: [u32; 3], pub wm: u32 }
/// Lo que se puede cambiar entre un dibujo y otro.
#[derive(Clone, PartialEq)] pub struct Pipe { pub depth: bool, pub dmask: bool, pub dfunc: u32, pub scissor: bool, pub box_: [i32; 4], pub blend: bool, pub eq: [u32; 2], pub fac: [u32; 4], pub color: [f32; 4], pub mask: [bool; 4], pub stencil: bool, pub st: [Sten; 2], pub offset: bool, pub off: [f32; 2], pub cull: bool, pub side: u32, pub cw: bool, pub drop: bool, /** la opacidad dice cuántos de los cuatro puntos de cada uno se pintan */ pub cover: bool, /** `SAMPLE_COVERAGE` */ pub shown: bool }
impl Default for Pipe { fn default() -> Pipe { let s = Sten { func: 0x207, re: 0, mask: !0, ops: [0x1E00; 3], wm: !0 }; Pipe { depth: false, dmask: true, dfunc: 0x201, scissor: false, box_: [0; 4], blend: false, eq: [0x8006; 2], fac: [1, 0, 1, 0], color: [0.; 4], mask: [true; 4], stencil: false, st: [s; 2], offset: false, off: [0.; 2], cull: false, side: 0x405, cw: false, drop: false, cover: false, shown: false } } }

#[derive(Clone, Copy)] struct Vtx { x: i32, y: i32, z: f32, iw: f32 }
struct Tri { v: [u32; 3], d: u32, front: bool }
struct Draw { link: Arc<Linked>, uni: Arc<Vec<u32>>, units: Arc<Vec<Option<Arc<Unit>>>>, pipe: Arc<Pipe>, stride: usize, v0: u32, a0: usize, clip: [i32; 4], to: [u8; 4] }
/// Lo apuntado y aún sin dibujar.
#[derive(Default)] struct Queue { pos: Vec<Vtx>, vary: Vec<u32>, tris: Vec<Tri>, draws: Vec<Draw>, bins: Vec<Vec<u32>>, area: u64 }
#[derive(Clone, Copy, PartialEq, Debug)] pub struct Opts { pub alpha: bool, pub depth: bool, pub stencil: bool, pub wet: bool, pub keep: bool, /** bordes suavizados */ pub soft: bool }
pub struct Gl {
    pub two: bool, pub w: usize, pub h: usize, pub opts: Opts, pub home: FbR, pub err: u32, pub lost: bool, /** ya se ha avisado de que la tarjeta no está */ pub said: bool, /** las fotos se suben con los colores de las pantallas P3 */ pub p3: bool, pub pipe: Arc<Pipe>, pub view: [i32; 4], pub range: [f32; 2], pub ink: [f32; 4], pub far: f32, pub mark: i32, pub way: Way, pub pack: [usize; 4],
    pub arr: [Option<Buf>; 8], pub ubo: Vec<(Option<Buf>, usize, usize)>, pub tex: Vec<[Option<TexR>; 4]>, pub samp: Vec<Option<SampR>>, pub unit: usize, pub vao: VaoR, pub vao0: VaoR, pub gen_: [[u32; 4]; 16], pub dfb: Option<FbR>, pub rfb: Option<FbR>, pub prog: Option<ProgR>, q: Queue, /** se ha dibujado algo desde la última vez que se enseñó */ pub fresh: bool, vr: Vec<L>, cl: Vec<([f32; 4], u8)>, ix: Vec<u32>, /** con tarjeta gráfica */ pub card: Option<Rc<Far>>, /** donde se prepara lo que se enseña */ pub shot: Option<Arc<Img>>, pub tf: SaveR, pub tf0: SaveR, /** cuántas formas se han guardado en total */ pub wrote: u32, /** cuántos dibujos han podido manchar algo */ pub drawn: u32, /** lo que ha pedido la página, de `EXTS` */ pub ext: u32, /** con qué números se dio cada dato fijo de los vértices, como en `texel::sign` */ pub gent: [u8; 16], /** lo que no cambia nada, pero se puede preguntar: grosor de línea, `sampleCoverage` y las dos preferencias de `hint` */ pub line: f32, pub cov: (f32, bool), pub hints: [u32; 2], pub dither: bool, /** las fotos, sin arreglar los colores */ pub raw: bool,
}

pub fn dims(t: u32) -> Option<(u8, usize)> { Some(match t { 0xDE1 => (0, 0), 0x8513 => (1, 0), 0x8515..=0x851A => (1, t as usize - 0x8515), 0x806F => (2, 0), 0x8C1A => (3, 0), _ => return None }) }
/// Con qué formato se guarda de verdad lo que pide la página.
pub fn sized(ifmt: u32, ty: u32) -> u32 { match (ifmt, ty) { (0x1908, 0x8033) => 0x8056, (0x1908, 0x8034) => 0x8057, (0x1907, 0x8363) => 0x8D62, (0x1908, 0x1406) => 0x8814, (0x1908, 0x140B | 0x8D61) => 0x881A, (0x1907, 0x1406) => 0x8815, (0x1907, 0x140B | 0x8D61) => 0x881B, (0x1906 | 0x1909 | 0x190A, 0x1406 | 0x140B | 0x8D61) => 0x8816 + (ifmt - 0x1906 - (ifmt > 0x1906) as u32) + if ty == 0x1406 { 0 } else { 6 }, (0x1903, 0x1406) => 0x822E, (0x1903, _) => 0x8229, (0x8227, 0x1406) => 0x8230, (0x8227, _) => 0x822B, _ => ifmt } }
fn img(w: usize, h: usize, d: usize, fmt: u32) -> Option<Arc<Img>> { let (c, n, _) = texel::class(fmt)?; Img::new(w, h, d, c, fmt, c == 3 && n == 9).map(|mut m| { let (_, fill) = texel::holds(fmt); if let (Px::B(v), true) = (&mut m.px, fill != 0) { v.fill(fill); } Arc::new(m) }) }
/// El número con el que la página conoce un tipo.
pub fn type_of(b: B, c: u8, r: u8) -> u32 { match (b, c, r) { (B::Float, 1, 1) => 0x1406, (B::Float, 1, r) => 0x8B50 + r as u32 - 2, (B::Float, 2, 2) => 0x8B5A, (B::Float, 3, 3) => 0x8B5B, (B::Float, 4, 4) => 0x8B5C, (B::Float, 2, 3) => 0x8B65, (B::Float, 2, 4) => 0x8B66, (B::Float, 3, 2) => 0x8B67, (B::Float, 3, 4) => 0x8B68, (B::Float, 4, 2) => 0x8B69, (B::Float, ..) => 0x8B6A, (B::Int, _, 1) => 0x1404, (B::Int, _, r) => 0x8B53 + r as u32 - 2, (B::Uint, _, 1) => 0x1405, (B::Uint, _, r) => 0x8DC6 + r as u32 - 2, (B::Bool, _, 1) => 0x8B56, (B::Bool, _, r) => 0x8B57 + r as u32 - 2,
    (B::Samp(d, s, k), ..) => match (k, d, s) { (0, 0, false) => 0x8B5E, (0, 2, _) => 0x8B5F, (0, 1, false) => 0x8B60, (0, 0, true) => 0x8B62, (0, 3, false) => 0x8DC1, (0, 3, true) => 0x8DC4, (0, 1, true) => 0x8DC5, (1, 0, _) => 0x8DCA, (1, 2, _) => 0x8DCB, (1, 1, _) => 0x8DCC, (1, _, _) => 0x8DCF, (_, 0, _) => 0x8DD2, (_, 2, _) => 0x8DD3, (_, 1, _) => 0x8DD4, _ => 0x8DD7 }, _ => 0 } }

fn kind_of(b: B) -> u8 { match b { B::Int => 1, B::Uint => 2, _ => 0 } }
/// Si se puede dibujar en ese formato.
fn paints(fmt: u32, two: bool, ext: u32) -> bool {
    match fmt { 0x1907 | 0x1908 | 0x8056 | 0x8057 | 0x8D62 | 0x8058 | 0x8C43 => true, 0x8C42 => ext & X_SRGB != 0, 0x8814 => ext & X_COLF != 0, 0x881A => ext & (X_COLF | X_COLH) != 0, 0x881B => !two && ext & X_COLH != 0, 0x822D | 0x822F => two && ext & (X_COLF | X_COLH) != 0, 0x822E | 0x8230 | 0x8C3A => two && ext & X_COLF != 0, 0x8229 | 0x822B | 0x8051 | 0x8059 => two, _ => two && texel::class(fmt).is_some_and(|c| c.0 == 2 && c.1 != 3) }
}
/// Si puede ser el formato de un `renderbuffer`.
pub fn rb_ok(fmt: u32, two: bool, ext: u32) -> bool { match fmt { 0x81A5 | 0x8D48 | 0x84F9 => true, 0x81A6 | 0x8CAC | 0x88F0 | 0x8CAD => two, 0x1907 | 0x1908 | 0x8C40 | 0x8C42 | 0x8D94 | 0x8228 | 0x8D98 | 0x8D99 => false, 0x8058 => two, 0x8C43 => two || ext & X_SRGB != 0, _ => texel::block(fmt).is_none() && paints(fmt, two, ext) } }
/// Lo que la página puede pedir aparte (`getExtension`) y cambia lo que se la deja hacer: cada cosa, un bit de `Gl::ext`, en este orden.
pub const EXTS: [&str; 18] = ["OES_texture_float", "OES_texture_half_float", "OES_texture_float_linear", "OES_texture_half_float_linear", "EXT_color_buffer_float", "EXT_color_buffer_half_float", "EXT_float_blend", "WEBGL_depth_texture", "EXT_sRGB", "EXT_blend_minmax", "OES_element_index_uint", "OES_vertex_array_object", "ANGLE_instanced_arrays", "WEBGL_draw_buffers", "OES_standard_derivatives", "EXT_frag_depth", "EXT_shader_texture_lod", "WEBGL_debug_renderer_info"];
pub const X_FLOAT: u32 = 1; pub const X_HALF: u32 = 2; pub const X_FLOATL: u32 = 4; pub const X_HALFL: u32 = 8; pub const X_COLF: u32 = 16; pub const X_COLH: u32 = 32; pub const X_BLEND: u32 = 64; pub const X_DEPTH: u32 = 128; pub const X_SRGB: u32 = 256; pub const X_MINMAX: u32 = 512; pub const X_UINT: u32 = 1024; pub const X_VAO: u32 = 2048; pub const X_INST: u32 = 4096; pub const X_BUFS: u32 = 8192; pub const X_SLOPE: u32 = 1 << 14; pub const X_INFO: u32 = 1 << 17;
/// Dónde guardar lo de los vértices de un dibujo, y cuántos de cada copia.
pub type Saves = (Vec<(Buf, usize)>, usize);
impl TexObj {
    pub fn new() -> TexR { Rc::new(RefCell::new(TexObj { max: 1000, ..TexObj::default() })) }
    pub fn slot(&mut self, f: usize, l: usize) -> &mut Option<Arc<Img>> { self.view = None; self.full.set(None); let n = if self.dim == Some(1) { 6 } else { 1 }; if self.img.len() < n { self.img.resize(n, vec![]); } let v = &mut self.img[f.min(n - 1)]; if v.len() <= l { v.resize(l + 1, None); } &mut v[l] }
    pub fn set_look(&mut self, l: Look) { if self.look != l { self.look = l; self.view = None; } }
    pub fn set_levels(&mut self, base: Option<usize>, max: Option<usize>) { self.base = base.unwrap_or(self.base); self.max = max.unwrap_or(self.max); self.view = None; self.full.set(None); }
    /// El primer nivel que se usa.
    pub fn lo(&self) -> usize { if self.fixed { self.base.min(self.img.first().map_or(1, |l| l.len()) - 1) } else { self.base.min(15) } }
    /// Cómo está de completa. Se calcula una vez y vale hasta que cambie algo.
    pub fn full(&self) -> Full {
        if let Some(f) = self.full.get() { return f; } let b = self.lo(); let max = if self.fixed { self.max.clamp(b, self.img[0].len() - 1) } else { self.max }; let faces = if self.dim == Some(1) { 6 } else { 1 }; let deep = self.dim == Some(2); let mut r = Full { one: false, all: false, top: b };
        if let Some(m) = self.at(0, b).filter(|m| b <= max && (faces == 1 || m.w == m.h)) { let id = |m: &Img| if let Px::Far(i, _) = &m.px { i.n } else { 0 }; let same = |f: usize, l: usize, n: [usize; 3]| self.at(f, l).is_some_and(|o| [o.w, o.h, o.d] == n && o.fmt == m.fmt && id(o) == id(m)); r.one = (1..faces).all(|f| same(f, b, [m.w, m.h, m.d])); r.top = (b + m.w.max(m.h).max(if deep { m.d } else { 1 }).ilog2() as usize).min(max); r.all = r.one && (b + 1..=r.top).all(|l| { let k = l - b; let n = [(m.w >> k).max(1), (m.h >> k).max(1), if deep { (m.d >> k).max(1) } else { m.d }]; (0..faces).all(|f| same(f, l, n)) }); }
        self.full.set(Some(r)); r
    }
    /// Si se puede mirar así: hasta qué nivel. Si no, la norma dice que se ve negra.
    pub fn fits(&self, k: &Look, two: bool, ext: u32) -> Option<usize> {
        let f = self.full(); let mips = !matches!(k.min, 0x2600 | 0x2601); if !(if mips { f.all } else { f.one }) { return None; } let m = self.at(0, self.lo())?; let (c, ..) = texel::class(m.fmt)?;
        if k.mag == 0x2601 || !matches!(k.min, 0x2600 | 0x2700) { let mixes = match c { 2 => false, 1 => match m.fmt { 0x8814..=0x8819 | 0x822E | 0x8230 => ext & X_FLOATL != 0, 0x881A..=0x881F if !two => ext & X_HALFL != 0, _ => true }, 3 => !two || k.cmp || matches!(m.fmt, 0x1902 | 0x84F9), _ => true }; if !mixes { return None; } }
        if !two && !(m.w.is_power_of_two() && m.h.is_power_of_two()) && (mips || k.wrap[..2] != [0x812F; 2]) { return None; } Some(f.top)
    }
    pub fn at(&self, f: usize, l: usize) -> Option<&Arc<Img>> { self.img.get(f)?.get(l)?.as_ref() }
    /// La textura de la tarjeta en la que va un nivel nuevo: la que ya tenga los que encajan con él, si encajan todos. En la tarjeta son todo uno, así que los de otras medidas se perderían.
    fn id(&self, f: usize, l: usize, n: [usize; 3], fmt: u32) -> Option<Arc<Id>> {
        let all = || self.img.iter().enumerate().flat_map(|(g, v)| v.iter().enumerate().filter_map(move |(k, m)| { let m = m.as_ref()?; if let Px::Far(i, _) = &m.px { Some((g, k, m, i)) } else { None } })); if let Some(x) = all().find(|x| (x.0, x.1) == (f, l) && ([x.2.w, x.2.h, x.2.d], x.2.fmt) == (n, fmt)) { return Some(x.3.clone()); }
        let fits = |k: usize, m: &Img| { let m_ = [m.w, m.h, m.d]; let (a, b, s) = if k < l { (m_, n, l - k) } else { (n, m_, k - l) }; m.fmt == fmt && (0..3).all(|i| if i == 2 && self.dim != Some(2) { a[i] == b[i] } else { (a[i] >> s).max(1) == b[i] }) }; let rest = || all().filter(|x| (x.0, x.1) != (f, l));
        rest().find(|x| fits(x.1, x.2) && rest().all(|y| !Arc::ptr_eq(x.3, y.3) || fits(y.1, y.2)))
            // Un nivel suelto ocupa lo que su textura entera: si es enorme, o no hay nada que perder, se queda con la que hubiera.
            .or_else(|| { let side = |v: usize| (v << l).min(SIDE); if side(n[0]) * side(n[1]) > 1 << 22 && l > 0 || rest().next().is_none() { rest().next().or_else(|| all().next()) } else { None } }).map(|x| x.3.clone())
    }
    /// Lo mismo que `unit`, para la tarjeta.
    pub fn spy(&self, k: &Look, unit: u8, two: bool, ext: u32) -> Option<crate::wire::Spy> { let mut top = self.fits(k, two, ext)?; let base = self.lo(); let m = self.at(0, base)?; let Px::Far(id, _) = &m.px else { return None }; let min = lens(k.min); if min & 2 == 0 { top = base; } let min = if top == base { min & 1 } else { min }; Some(crate::wire::Spy { unit, dim: self.dim?, id: id.n, base: base as u8, top: top as u8, plane: 0, mag: k.mag == 0x2601, min, wrap: k.wrap.map(|w| match w { 0x2901 => 0, 0x8370 => 2, _ => 1 }), cmp: if k.cmp { k.func } else { 0 }, lod: k.lod }) }
    fn unit(&self, k: &Look, two: bool, ext: u32) -> Option<Unit> {
        let mut top = self.fits(k, two, ext)?; let base = self.lo(); let m = self.at(0, base)?; if matches!(m.px, Px::Far(..)) { return None; } let min = lens(k.min); if min & 2 == 0 { top = base; } let min = if top == base { min & 1 } else { min };
        Some(Unit { img: self.img.clone(), dim: self.dim?, mag: k.mag == 0x2601, min, wrap: k.wrap.map(|w| match w { 0x2901 => 0, 0x8370 => 2, _ => 1 }), cmp: if k.cmp { k.func } else { 0 }, base, top, lod: k.lod, srgb: texel::class(m.fmt).is_some_and(|c| c.2) })
    }
}
/// Cómo se mira de lejos: 1 mezcla, 2 usa los niveles, 4 mezcla entre niveles.
fn lens(min: u32) -> u8 { match min { 0x2600 => 0, 0x2601 => 1, 0x2700 => 2, 0x2701 => 3, 0x2702 => 6, _ => 7 } }
impl Att {
    /// La imagen, sacada de su sitio para dibujar en ella.
    fn grab(&self) -> Option<Arc<Img>> { match self { Att::No => None, Att::Tex(t, f, l, _) => { let mut t = t.borrow_mut(); if t.at(*f, *l).is_none() { return None; } t.slot(*f, *l).take() } Att::Rb(r) => r.borrow_mut().take() } }
    fn back(&self, m: Arc<Img>) { match self { Att::Tex(t, f, l, _) => *t.borrow_mut().slot(*f, *l) = Some(m), Att::Rb(r) => *r.borrow_mut() = Some(m), Att::No => {} } }
    pub fn peek<T>(&self, f: impl FnOnce(&Img) -> T) -> Option<T> { match self { Att::No => None, Att::Tex(t, c, l, _) => t.borrow().at(*c, *l).map(|m| f(m)), Att::Rb(r) => r.borrow().as_ref().map(|m| f(m)) } }
    pub fn layer(&self) -> usize { if let Att::Tex(_, _, _, k) = self { *k } else { 0 } }
    pub fn same(&self, o: &Att) -> bool { match (self, o) { (Att::Tex(a, f, l, k), Att::Tex(b, g, m, n)) => Rc::ptr_eq(a, b) && (f, l, k) == (g, m, n), (Att::Rb(a), Att::Rb(b)) => Rc::ptr_eq(a, b), _ => false } }
    fn of(&self, t: &TexR) -> bool { matches!(self, Att::Tex(a, ..) if Rc::ptr_eq(a, t)) }
}
impl Fb {
    /// Lo que mide, o por qué no se puede dibujar en él.
    pub fn size(&self, two: bool, ext: u32) -> Result<(usize, usize), u32> {
        let (mut o, mut many): (Option<(usize, usize)>, _) = (None, None); let mut odd = false; for (i, a) in self.col.iter().chain([&self.dep, &self.st]).enumerate() {
            if matches!(a, Att::No) { continue; } let Some((s, fmt, d)) = a.peek(|m| ((m.w, m.h), m.fmt, m.d)) else { return Err(0x8CD6) }; if s.0 * s.1 == 0 { return Err(0x8CD6); } let (c, n) = texel::class(fmt).map_or((9, 0), |c| (c.0, c.1)); let both = !two && !matches!(self.three[2], Att::No);
            let ok = if i < 4 { c < 3 && texel::block(fmt).is_none() && paints(fmt, two, ext) } else { c == 3 && if both { fmt == 0x84F9 } else if i == 4 { fmt != 0x8D48 && (two || n == 1) } else { n == 9 && (two || fmt == 0x8D48) } };
            // De una textura, solo un nivel que se use, y si no es el primero, con todos los demás en su sitio.
            let whole = match a { Att::Tex(t, _, l, _) => { let t = t.borrow(); t.fixed || t.lo() <= t.max && { let f = t.full(); if *l == t.lo() { t.dim != Some(1) || f.one } else { *l <= f.top && *l > t.lo() && f.all } } } _ => true };
            if !ok || !whole || a.layer() >= d { return Err(0x8CD6); } if o.is_some_and(|o| o != s) { odd = true; } o = Some(s); let k = a.peek(card::soft); if many.is_some() && many != k { return Err(0x8D56); } many = k;
        }
        if odd { return Err(0x8CD9); } let no = |a: &Att| matches!(a, Att::No); let clash = if two { !no(&self.dep) && !no(&self.st) && !self.dep.same(&self.st) } else { self.three.iter().filter(|a| !no(a)).count() > 1 }; if clash || (1..4).any(|i| self.col[..i].iter().any(|a| a.same(&self.col[i]))) { return Err(0x8CDD); } o.ok_or(0x8CD7)
    }
    /// Lo que mide de ancho, aunque no valga.
    fn wide(&self) -> usize { self.col.iter().chain([&self.dep, &self.st]).find_map(|a| a.peek(|m| m.w)).unwrap_or(1) }
}

/// Une las dos mitades de un programa.
pub fn link(p: &mut Prog) {
    p.link = None; p.turn += 1; p.log.clear(); let get = |s: &Option<ShR>| s.as_ref().and_then(|s| s.borrow().ok.clone()); let (Some(vs), Some(fs)) = (get(&p.sh[0]), get(&p.sh[1])) else { p.log = "Both a compiled vertex shader and fragment shader must be attached.".into(); return }; if vs.es3 != fs.es3 { p.log = "Versions of linked shaders have to match.".into(); return; }
    let mut vary = vec![]; for i in &fs.ins { if i.regs.iter().all(|&r| r == NONE) { continue; } let Some(o) = vs.outs.iter().find(|o| o.name == i.name) else { p.log = format!("Input of fragment shader '{}' not declared in vertex shader", i.name); return }; if o.sig != i.sig { p.log = format!("Types of varying '{}' differ between VERTEX and FRAGMENT shaders.", i.name); return; } if !fs.es3 && fs.inv.contains(&i.name) != vs.inv.contains(&i.name) { p.log = format!("Invariance of varying '{}' differs between VERTEX and FRAGMENT shaders.", i.name); return; } for (&a, &b) in o.regs.iter().zip(&i.regs) { if b != NONE { vary.push((a, b, i.flat)); } } } if vary.len() > 124 || !crate::glsl::packs(30, fs.ins.iter().filter(|i| i.regs.iter().any(|&r| r != NONE)).map(|i| (i.ty.c, i.ty.r, i.regs.len() as u32 / (i.ty.c as u32 * i.ty.r as u32).max(1)))) { p.log = "Varyings over maximum register limit".into(); return; }
    for (a, b) in [("gl_FragCoord", "gl_Position"), ("gl_PointCoord", "gl_PointSize")] { if fs.inv.contains(a) && !vs.inv.contains(b) { p.log = format!("Invariance of '{a}' differs between VERTEX and FRAGMENT shaders."); return; } } if let Some(x) = vs.sigs.iter().find(|x| fs.sigs.iter().any(|y| x.0 == y.0 && x.1 != y.1)) { p.log = format!("Types or precisions of uniform '{}' differ between VERTEX and FRAGMENT shaders.", x.0.trim_start_matches('{')); return; }
    let mut act: Vec<Active> = vec![]; let mut blocks: Vec<(String, u32, [i32; 2])> = vec![]; let mut samps = vec![];
    for (k, s) in [&vs, &fs].into_iter().enumerate() { let base = if k == 1 { vs.nuni } else { 0 };
        for (i, b) in s.blocks.iter().enumerate() { match blocks.iter_mut().find(|x| x.0 == b.name) { Some(x) => x.2[k] = i as i32, None => { let mut at = [-1; 2]; at[k] = i as i32; blocks.push((b.name.clone(), b.size, at)); } } }
        for u in &s.unis { let at = base + u.off; if let B::Samp(..) = u.b { samps.extend((0..u.n.max(1)).map(|i| (at + i, u.b))); } let bl = if u.block >= 0 { blocks.iter().position(|b| b.2[k] == u.block).map_or(-1, |i| i as i32) } else { -1 }; match act.iter_mut().find(|a| a.name == u.name) { Some(a) if (a.b, a.c, a.r) == (u.b, u.c, u.r) => { a.at[k] = at; a.n = a.n.max(u.n); } Some(a) => { p.log = format!("Types of uniform '{}' differ between VERTEX and FRAGMENT shaders.", a.name); return; } None => { let mut x = [NONE; 2]; x[k] = at; act.push(Active { name: u.name.clone(), b: u.b, c: u.c, r: u.r, n: u.n, at: x, block: bl, byte: u.byte, step: u.step, row: u.row }); } } } }
    let mut attrs: Vec<(String, Ty, u32, Vec<u32>)> = vec![]; let mut used = 0u32; let live: Vec<_> = vs.ins.iter().filter(|i| i.regs.iter().any(|&r| r != NONE)).collect(); for pass in 0..2 { if pass == 1 && vs.es3 { for i in vs.ins.iter().filter(|i| i.regs.iter().all(|&r| r == NONE)) { if let Some(l) = if i.loc >= 0 { Some(i.loc as u32) } else { p.binds.iter().rev().find(|b| b.0 == i.name).map(|b| b.1) } { let bits = ((1 << i.ty.c) - 1) << l.min(16); if used & bits != 0 { p.log = format!("Attribute '{}' aliases another attribute at location {l}", i.name); return; } used |= bits; } } } for i in &live { let n = i.ty.c as u32; let given = if i.loc >= 0 { Some(i.loc as u32) } else { p.binds.iter().rev().find(|b| b.0 == i.name).map(|b| b.1) }; let loc = match (pass, given) { (0, Some(l)) => l, (1, None) => (0..=16 - n).find(|l| used >> l & ((1 << n) - 1) == 0).unwrap_or(99), _ => continue }; if loc + n > 16 { p.log = "Too many attributes".into(); return; } let bits = ((1 << n) - 1) << loc; if used & bits != 0 { p.log = format!("Attribute '{}' aliases another attribute at location {loc}", i.name); return; } used |= bits; attrs.push((i.name.clone(), i.ty.clone(), loc, i.regs.clone())); } }
    if vs.es3 { if fs.outs.len() > 1 && fs.outs.iter().any(|o| o.loc < 0) { p.log = "Must explicitly specify all locations when using multiple fragment outputs".into(); return; } }
    let mut outs = [None; 4]; let mut gives = [9; 4]; let four = |r: &[u32]| [0, 1, 2, 3].map(|i| r.get(i).copied().unwrap_or(NONE)); if let Some(r) = fs.sys.get("color") { let all = if fs.on & X_BUFS != 0 { 4 } else { 1 }; for i in 0..all { (outs[i], gives[i]) = (Some(four(r)), 0); } } if let Some(r) = fs.sys.get("data") { for (i, r) in r.chunks(4).enumerate().take(4) { (outs[i], gives[i]) = (Some(four(r)), 0); } } let mut next = 0; for o in &fs.outs { let n = (o.ty.c as usize * o.ty.r as usize).max(1); for r in o.regs.chunks(n) { let i = if o.loc >= 0 { o.loc as usize } else { next }; if let Some(x) = outs.get_mut(i) { *x = Some(four(r)); gives[i] = kind_of(o.ty.b); } next = i + 1; } }
    let (mut save, mut steps): (Vec<Saved>, Vec<u32>) = (vec![], vec![]); let apart = p.want.1; for w in &p.want.0 {
        let sys = |k: &str, n: usize| (n as u32, 1, vs.sys.get(k).map_or(vec![NONE; n], |r| r[..n].to_vec())); let (stem, el) = match w.strip_suffix(']').and_then(|w| w.rsplit_once('[')) { Some((s, k)) => (s, k.parse::<usize>().ok()), None => (&w[..], None) };
        let got = match &w[..] { "gl_Position" => { let s = sys("pos", 4); Some((0x8B52, s.1, s.2)) } "gl_PointSize" => { let s = sys("size", 1); Some((0x1406, s.1, s.2)) } _ => vs.outs.iter().find(|o| o.name == stem).and_then(|o| { let one = (o.ty.c as usize * o.ty.r as usize).max(1); let ty = type_of(o.ty.b, o.ty.c, o.ty.r); match el { Some(k) => o.regs.chunks(one).nth(k).map(|r| (ty, 1, r.to_vec())), None => Some((ty, (o.regs.len() / one) as u32, o.regs.clone())) } }) };
        let Some((ty, n, regs)) = got else { p.log = format!("Transform feedback varying '{w}' does not exist in the vertex shader."); return }; if save.iter().any(|s| s.name == *w) { p.log = format!("Two transform feedback varyings specify the same output variable '{w}'."); return; } let slot = if apart { save.len() } else { 0 }; if steps.len() <= slot { steps.push(0); } let at = steps[slot]; steps[slot] += regs.len() as u32 * 4; if steps[slot] > if apart { 16 } else { 256 } || slot > 3 { p.log = "Transform feedback varying total components exceed the limit.".into(); return; } save.push(Saved { name: w.clone(), ty, n, slot, at: at as usize, regs });
    }
    let early = !fs.kills && !fs.sys.contains_key("depth"); let dot = fs.sys.get("dot").is_some_and(|d| d.iter().any(|&r| r != NONE)); p.uni = Arc::new(vec![0; (vs.nuni + fs.nuni) as usize]); p.block = vec![0; blocks.len()]; let flat = vary.iter().any(|v| v.2); p.link = Some(Arc::new(Linked { vs, fs, act, attrs, vary, outs, samps, gives, blocks, early, dot, flat, binds: p.binds.clone(), far: OnceLock::new(), save, steps, apart }));
}
impl Prog {
    /// Busca `nombre` o `nombre[3]`: cuál es y qué elemento.
    pub fn find(&self, name: &str) -> Option<(usize, u32)> { let l = self.link.as_ref()?; let (stem, k) = match name.strip_suffix(']').and_then(|n| n.rsplit_once('[')) { Some((s, k)) => (s, k.parse::<u32>().ok()), None => (name, None) }; l.act.iter().position(|a| a.block < 0 && (a.name == name || a.n > 0 && a.name.strip_suffix("[0]") == Some(name))).map(|i| (i, 0)).or_else(|| { let k = k?; l.act.iter().position(|a| a.block < 0 && a.n > k && a.name.strip_suffix("[0]") == Some(stem)).map(|i| (i, k)) }) }
    /// Guarda lo que manda la página. `kind`: con decimales, entero o sin signo. Devuelve el error, o 0.
    pub fn set(&mut self, i: usize, el: u32, n: usize, kind: B, v: &[u32]) -> u32 {
        let Some(l) = self.link.clone() else { return OPER }; let Some(a) = l.act.get(i) else { return OPER }; let len = a.c as usize * a.r as usize; if n != len || !(a.b == kind || a.b == B::Bool || kind == B::Int && matches!(a.b, B::Samp(..))) || v.len() > n && a.n == 0 { return OPER; } if matches!(a.b, B::Samp(..)) && v.iter().any(|&v| v > 31) { return VALUE; }
        for (k, v) in v.chunks_exact(n).enumerate().take((a.n.max(1) - el.min(a.n.max(1))) as usize) { let b; let v = if a.b == B::Bool { b = v.iter().map(|&x| if x == 0 || kind == B::Float && f32::from_bits(x) == 0. { 0 } else { !0 }).collect::<Vec<u32>>(); &b[..] } else { v }; for at in a.at { if at == NONE { continue; } let at = at as usize + (el as usize + k) * len; if self.uni[at..at + len] != *v { Arc::make_mut(&mut self.uni)[at..at + len].copy_from_slice(v); } } } 0
    }
    pub fn read(&self, i: usize, el: u32) -> Vec<u32> { let Some(a) = self.link.as_ref().and_then(|l| l.act.get(i)) else { return vec![] }; let len = a.c as usize * a.r as usize; let at = a.at.iter().find(|&&a| a != NONE).map_or(0, |&a| a as usize) + el as usize * len; self.uni.get(at..at + len).map_or(vec![], |v| v.to_vec()) }
}

/// Un vértice, llevado a la imagen; y por qué lados se sale (64: hay que recortar).
#[inline(always)] fn place(p: [f32; 4], v: &[f32; 6]) -> (Vtx, u8) {
    let [x, y, z, w] = p; let mut c = 0; for (i, out) in [!(x >= -w), !(x <= w), !(y >= -w), !(y <= w), !(z >= -w), !(z <= w)].into_iter().enumerate() { c |= (out as u8) << i; } if !(w > 1e-7) || c & 48 != 0 || !(x.abs() <= w * GUARD) || !(y.abs() <= w * GUARD) { c |= 64; }
    let iw = 1. / w; let f = |v: f32| (v * 256.).round().clamp(-8_000_000., 8_000_000.) as i32; (Vtx { x: f(v[0] + x * iw * v[1]), y: f(v[2] + y * iw * v[3]), z: v[4] + z * iw * v[5], iw }, c)
}
/// Cuánto le sobra a un vértice para salirse por un lado.
fn room(p: [f32; 4], k: u8) -> f32 { let [x, y, z, w] = p; match k { 0 => w - 1e-6, 1 => z + w, 2 => w - z, 3 => GUARD * 0.99 * w + x, 4 => GUARD * 0.99 * w - x, 5 => GUARD * 0.99 * w + y, _ => GUARD * 0.99 * w - y } }
/// Lee un atributo de los vértices para 64 a la vez.
fn fetch(a: &Attr, b: &[u8], ids: &L, o: &mut [L; 4]) {
    let n = a.n as usize; let size = match a.ty { 0x1400 | 0x1401 => 1, 0x1402 | 0x1403 | 0x140B => 2, _ => 4 }; let packed = matches!(a.ty, 0x8368 | 0x8D9F); let step = if a.stride > 0 { a.stride as usize } else if packed { 4 } else { n * size }; *o = [[0; W], [0; W], [0; W], [if a.int { 1 } else { 0x3F80_0000 }; W]];
    macro_rules! each { ($n:literal, $b:ident => $e:expr) => { for i in 0..W { let at = a.off + ids[i] as usize * step; for k in 0..n { if let Some(s) = b.get(at + k * $n..at + k * $n + $n) { let $b: [u8; $n] = s.try_into().unwrap(); o[k][i] = $e; } } } } }
    if packed { for i in 0..W { let at = a.off + ids[i] as usize * step; if let Some(s) = b.get(at..at + 4) { let c = u32::from_le_bytes(s.try_into().unwrap()); for k in 0..4 { let bits = if k == 3 { 2 } else { 10 }; let v = c >> (k * 10); o[k][i] = if a.ty == 0x8D9F { let v = ((v << (32 - bits)) as i32 >> (32 - bits)) as f32; if a.norm { (v / ((1 << (bits - 1)) - 1) as f32).max(-1.) } else { v } } else { let v = (v & ((1 << bits) - 1)) as f32; if a.norm { v / ((1 << bits) - 1) as f32 } else { v } }.to_bits(); } } } return; }
    match (a.ty, a.int, a.norm) {
        (0x1406, ..) => each!(4, s => u32::from_le_bytes(s)), (0x1400, true, _) => each!(1, s => s[0] as i8 as i32 as u32), (0x1401, true, _) => each!(1, s => s[0] as u32), (0x1402, true, _) => each!(2, s => i16::from_le_bytes(s) as i32 as u32), (0x1403, true, _) => each!(2, s => u16::from_le_bytes(s) as u32), (_, true, _) => each!(4, s => u32::from_le_bytes(s)),
        (0x1400, _, true) => each!(1, s => (s[0] as i8 as f32 / 127.).max(-1.).to_bits()), (0x1401, _, true) => each!(1, s => (s[0] as f32 / 255.).to_bits()), (0x1402, _, true) => each!(2, s => (i16::from_le_bytes(s) as f32 / 32767.).max(-1.).to_bits()), (0x1403, _, true) => each!(2, s => (u16::from_le_bytes(s) as f32 / 65535.).to_bits()),
        (0x1400, ..) => each!(1, s => (s[0] as i8 as f32).to_bits()), (0x1401, ..) => each!(1, s => (s[0] as f32).to_bits()), (0x1402, ..) => each!(2, s => (i16::from_le_bytes(s) as f32).to_bits()), (0x1403, ..) => each!(2, s => (u16::from_le_bytes(s) as f32).to_bits()), (0x140B, ..) => each!(2, s => texel::half(u16::from_le_bytes(s)).to_bits()),
        (0x1404, _, n) => each!(4, s => { let v = i32::from_le_bytes(s) as f32; if n { v / 2_147_483_600. } else { v }.to_bits() }), (_, _, n) => each!(4, s => { let v = u32::from_le_bytes(s) as f32; if n { v / 4_294_967_300. } else { v }.to_bits() }),
    }
}

impl Gl {
    pub fn new(two: bool, w: usize, h: usize, opts: Opts) -> Option<Gl> {
        let home: FbR = Default::default(); let vao: VaoR = Default::default(); let mut g = Gl { two, w: 0, h: 0, opts, home, err: 0, lost: false, said: false, p3: false, pipe: Default::default(), view: [0, 0, w.min(SIDE) as i32, h.min(SIDE) as i32], range: [0., 1.], ink: [0.; 4], far: 1., mark: 0, way: Way { align: 4, row: 0, tall: 0, skip: [0; 3], flip: false, wet: false }, pack: [4, 0, 0, 0], arr: Default::default(), ubo: vec![(None, 0, 0); 24], tex: vec![Default::default(); 32], samp: vec![None; 32], unit: 0, vao: vao.clone(), vao0: vao, gen_: [[0, 0, 0, 0x3F80_0000]; 16], dfb: None, rfb: None, prog: None, q: Queue::default(), fresh: false, vr: vec![], cl: vec![], ix: vec![], card: card::link(), shot: None, tf: Default::default(), tf0: Default::default(), wrote: 0, drawn: 0, ext: if two { !(X_FLOATL | X_COLF | X_COLH | X_BLEND | X_INFO) } else { 0 }, gent: [0; 16], line: 1., cov: (1., false), hints: [0x1100; 2], dither: true, raw: false }; g.tf = g.tf0.clone();
        g.pipe = Arc::new(Pipe { box_: g.view, ..Pipe::default() }); g.resize(w, h).then_some(g)
    }
    pub fn resize(&mut self, w: usize, h: usize) -> bool {
        if self.card.as_ref().is_some_and(|f| f.dead.get()) { self.card = card::link(); self.shot = None; }   // sin tarjeta: a partir de ahora, con el procesador
        self.q.reset(); let (w, h) = (w.clamp(1, SIDE), h.clamp(1, SIDE)); let o = self.opts; { let mut f = self.home.borrow_mut(); *f = Fb { to: [0, 9, 9, 9], ..Fb::default() }; } let id = || o.soft.then(|| Id::new(card::SOFT)); let Some(c) = self.img(id(), [0; 3], [w, h, 1], if o.alpha { 0x8058 } else { 0x8051 }, 1, true) else { self.lost = true; return false }; let mut f = Fb { to: [0, 9, 9, 9], ..Fb::default() }; f.col[0] = Att::Rb(Rc::new(RefCell::new(Some(c))));
        if o.depth || o.stencil { let Some(mut d) = self.img(id(), [0; 3], [w, h, 1], if o.stencil { 0x88F0 } else { 0x81A6 }, 1, false) else { self.lost = true; return false }; if let Some(Img { px: Px::D(v), .. }) = Arc::get_mut(&mut d) { v.fill(1.); } let d = Att::Rb(Rc::new(RefCell::new(Some(d)))); if o.stencil { f.st = d.clone(); } if o.depth { f.dep = d; } } *self.home.borrow_mut() = f; (self.w, self.h) = (w, h); self.fresh = true; if self.card.is_some() { let (d, p) = (self.dfb.take(), std::mem::take(&mut self.pipe)); self.wipe_depth(Some(1.), Some(0)); self.dfb = d; self.pipe = p; } true
    }
    /// Una imagen nueva, a cero: en la tarjeta, si la hay. `at`: clase, cara y nivel; `id`: la textura de la que es parte.
    pub(crate) fn img(&self, id: Option<Arc<Id>>, at: [u8; 3], n: [usize; 3], fmt: u32, levels: u8, clean: bool) -> Option<Arc<Img>> { match &self.card { Some(f) => card::ghost(f, &id.unwrap_or_else(card::new_tex), at, n, fmt, levels, clean), None => img(n[0], n[1], n[2], fmt) } }
    pub fn fail(&mut self, e: u32) { if self.err == 0 && !self.lost { self.err = e; } }
    /// Lo que se puede leer de lo dibujado además de lo de siempre: formato y tipo.
    pub fn offers(&self, fmt: u32) -> (u32, u32) { match texel::feeds(fmt) { Some((f, t)) if self.two => (f, t[0]), _ => (0x1908, if texel::class(fmt).is_some_and(|c| c.0 == 1) { 0x1406 } else { 0x1401 }) } }
    pub fn pipe(&mut self) -> &mut Pipe { Arc::make_mut(&mut self.pipe) }
    /// Si donde se dibuja ahora tiene los bordes suavizados.
    pub fn soft(&self) -> bool { let f = self.target(); let f = f.borrow(); f.col.iter().chain([&f.dep, &f.st]).any(|a| a.peek(card::soft) == Some(true)) }
    pub fn target(&self) -> FbR { self.dfb.clone().unwrap_or(self.home.clone()) }
    pub fn source(&self) -> FbR { self.rfb.clone().unwrap_or(self.home.clone()) }

    /// Lo que mide el sitio donde se dibuja, o por qué no se puede.
    fn ready(&self) -> Result<(usize, usize), u32> { match &self.dfb { None => Ok((self.w, self.h)), Some(f) => f.borrow().size(self.two, self.ext) } }
    /// El color que se lee ahora: de dónde y con qué formato. O el error que toca.
    pub fn eye(&self) -> Result<(Att, u32), u32> { let f = self.source(); let f = f.borrow(); if self.rfb.is_some() { if f.size(self.two, self.ext).is_err() { return Err(FRAME); } if f.col.iter().any(|a| a.peek(card::soft) == Some(true)) { return Err(OPER); } } let a = f.col.get(f.read).cloned().unwrap_or_default(); let fmt = a.peek(|m| m.fmt).ok_or(OPER)?; Ok((a, fmt)) }

    // ---------- dibujar ----------
    /// En la versión 1, dibujar copias necesita algún dato que cambie en cada vértice.
    pub fn lonely(&self) -> bool { let Some(l) = self.prog.as_ref().and_then(|p| p.borrow().link.clone()) else { return false }; let v = self.vao.borrow(); !self.two && !l.attrs.iter().any(|(_, t, loc, _)| (*loc..loc + t.c as u32).any(|l| v.at[l as usize].div == 0)) }
    /// Lo que la norma no deja dibujar: el error, o 0. Se mira en cada dibujo, así que nada de esto puede ser lento.
    fn vet(&self, link: &Linked) -> u32 {
        let v = self.vao.borrow(); if v.at.iter().any(|a| a.on && a.buf.is_none()) { return OPER; }
        for (_, t, loc, _) in &link.attrs { let want = kind_of(t.b); for l in *loc..loc + t.c as u32 { let a = &v.at[l as usize]; let k = if !a.on { self.gent[l as usize] } else if !a.int { 0 } else if matches!(a.ty, 0x1400 | 0x1402 | 0x1404) { 1 } else { 2 }; if k != want { return OPER; } } }
        let p = self.prog.as_ref().unwrap().borrow(); for (b, &at) in link.blocks.iter().zip(&p.block) { let room = self.ubo.get(at as usize).and_then(|u| u.0.as_ref().map(|b| b.borrow().len().saturating_sub(u.1).min(u.2))); if room.is_none_or(|n| n < b.1 as usize) { return OPER; } }
        let fb = self.target(); let fb = fb.borrow(); let pipe = &*self.pipe; if !pipe.drop { for (i, &t) in fb.to.iter().enumerate() { let Some(f) = fb.col.get(t as usize).and_then(|a| a.peek(|m| m.fmt)) else { continue }; if link.gives[i] == 9 { if pipe.mask.contains(&true) { return OPER; } } else if link.gives[i] != texel::sign(f) { return OPER; } if pipe.blend && self.ext & X_BLEND == 0 && matches!(f, 0x8814 | 0x822E | 0x8230) { return OPER; } } }
        let [a, b] = &pipe.st; if pipe.stencil && !matches!(fb.st, Att::No) && (a.re.clamp(0, 255) != b.re.clamp(0, 255) || a.mask & 255 != b.mask & 255 || a.wm & 255 != b.wm & 255) { return OPER; }
        // Cada sitio de textura, para una sola clase; con la clase de números que toca; y sin mirar la imagen en la que se está dibujando.
        let mut seen: [Option<B>; 32] = [None; 32]; for &(at, k) in &link.samps {
            let u = p.uni[at as usize] as usize; let B::Samp(dim, cmp, kind) = k else { continue }; let Some(s) = seen.get_mut(u) else { continue }; if s.is_some_and(|s| s != k) { return OPER; } *s = Some(k); let Some(t) = &self.tex[u][dim as usize] else { continue }; let t = t.borrow(); let own = self.samp[u].as_ref().map(|s| s.borrow()); let look = own.as_deref().unwrap_or(&t.look); let Some(m) = t.at(0, t.lo()) else { continue }; let deep = texel::class(m.fmt).is_some_and(|c| c.0 == 3); let Some(top) = t.fits(look, self.two, self.ext) else { continue };
            if texel::sign(m.fmt) != kind || cmp != (deep && look.cmp) { return OPER; } let top = if matches!(look.min, 0x2600 | 0x2601) { t.lo() } else { top }; let loops = |a: &Att| matches!(a, Att::Tex(x, _, l, _) if std::ptr::eq(x.as_ptr(), self.tex[u][dim as usize].as_ref().unwrap().as_ptr()) && (t.lo()..=top).contains(l));
            if self.dfb.is_some() && (fb.col.iter().any(&loops) || loops(&fb.dep) && (pipe.depth || pipe.stencil) || loops(&fb.st) && pipe.stencil) { return OPER; }
        } 0
    }
    /// Si a algún dato de los vértices le falta memoria: hasta qué vértice se lee (nada: no se sabe) y cuántas copias.
    // límite: con índices solo se miran los de cada copia; los demás, si se salen, valen cero
    fn short(&self, link: &Linked, last: Option<usize>, inst: usize) -> bool {
        let v = self.vao.borrow(); link.attrs.iter().any(|(_, t, loc, _)| v.at[*loc as usize..*loc as usize + t.c as usize].iter().any(|a| { let (Some(b), Some(n)) = (a.buf.as_ref().filter(|_| a.on), if a.div > 0 { Some((inst - 1) / a.div as usize) } else { last }) else { return false }; let size = match a.ty { 0x1400 | 0x1401 => a.n as usize, 0x1402 | 0x1403 | 0x140B => a.n as usize * 2, 0x8368 | 0x8D9F => 4, _ => a.n as usize * 4 }; let step = if a.stride > 0 { a.stride as usize } else { size }; n.saturating_mul(step).saturating_add(a.off).saturating_add(size) > b.borrow().len() }))
    }
    /// Si en esa memoria se van a guardar vértices y a la vez está puesta en otro sitio: entonces no se puede tocar.
    pub fn tied(&self, b: &Buf) -> bool { let is = |x: &Option<Buf>| x.as_ref().is_some_and(|x| Rc::ptr_eq(x, b)); self.tf.borrow().to.iter().any(|x| is(&x.0)) && (self.arr.iter().enumerate().any(|(i, x)| i != 5 && is(x)) || self.ubo.iter().any(|x| is(&x.0))) }
    /// Si hay que guardar lo que calculen los vértices de este dibujo: en qué memorias y desde dónde, y cuántos de cada copia.
    fn saves(&mut self, link: &Linked, mode: u32, has: bool, count: usize, inst: usize) -> Result<Option<Saves>, u32> {
        let t = self.tf.clone(); let mut t = t.borrow_mut(); let kind = t.on.filter(|_| !t.rest); if t.to.iter().all(|x| x.0.is_none()) { return if kind.is_some() { Err(OPER) } else { Ok(None) }; }
        // De esas memorias no se puede leer a la vez, ni pueden estar puestas para otra cosa.
        let same = |b: &Option<Buf>| b.as_ref().is_some_and(|b| t.to.iter().any(|x| x.0.as_ref().is_some_and(|x| Rc::ptr_eq(x, b)))); { let v = self.vao.borrow(); let p = self.prog.as_ref().map_or(vec![], |p| p.borrow().block.clone()); if link.attrs.iter().any(|(_, t, loc, _)| (*loc..loc + t.c as u32).any(|l| v.at.get(l as usize).is_some_and(|a| a.on && same(&a.buf)))) || p.iter().any(|&b| self.ubo.get(b as usize).is_some_and(|u| same(&u.0))) { return Err(OPER); } }
        let Some(kind) = kind else { return Ok(None) }; drop(t); if self.tf.borrow().to.iter().any(|x| x.0.as_ref().is_some_and(|b| self.tied(b))) { return Err(OPER); } let t = self.tf.clone(); let mut t = t.borrow_mut(); if has || mode != kind { return Err(OPER); } let per = match kind { 0 => 1, 1 => 2, _ => 3 }; let n = count / per * per; let all = n.checked_mul(inst).ok_or(OPER)?; let mut to: Vec<(Buf, usize)> = vec![];
        for (&s, (b, off, size)) in link.steps.iter().zip(&t.to) { let (Some(b), s) = (b, s as usize) else { return Err(OPER) }; let room = b.borrow().len().saturating_sub(*off).min(*size); if t.n.saturating_add(all).saturating_mul(s) > room { return Err(OPER); } to.push((b.clone(), off + t.n * s)); }
        t.n += all; self.wrote = self.wrote.wrapping_add((all / per) as u32); Ok(Some((to, n)))
    }
    /// `ix`: tipo y sitio de los índices, o ninguno.
    pub fn draw(&mut self, mode: u32, ix: Option<(u32, usize)>, first: usize, count: usize, inst: usize) {
        if self.lost { return; } if mode > 6 { return self.fail(ENUM); } if let Some((ty, off)) = ix { let size = match ty { 0x1401 => 1, 0x1403 => 2, 0x1405 if self.ext & X_UINT != 0 => 4, _ => return self.fail(ENUM) }; if off % size != 0 || self.vao.borrow().el.is_none() { return self.fail(OPER); } } let Some(link) = self.prog.as_ref().and_then(|p| p.borrow().link.clone()) else { return self.fail(OPER) }; let fb = self.target(); let (fw, fh) = match self.ready() { Ok(s) => s, Err(_) => return self.fail(FRAME) }; let e = self.vet(&link); if e != 0 { return self.fail(e); } if count == 0 || inst == 0 { return; } if self.short(&link, if ix.is_none() { Some(first + count - 1) } else { None }, inst) { return self.fail(OPER); } let c = self.cut(fw, fh); if !self.pipe.drop && c[0] < c[2] && c[1] < c[3] { self.drawn = self.drawn.wrapping_add(1); } let saves = match self.saves(&link, mode, ix.is_some(), count, inst) { Ok(s) => s, Err(e) => return self.fail(e) }; if let Some(f) = self.card.clone() { if let Some((ty, off)) = ix { let v = self.vao.borrow(); let size = match ty { 0x1401 => 1, 0x1403 => 2, _ => 4 }; let ok = v.el.as_ref().is_some_and(|b| off.checked_add(count.saturating_mul(size)).is_some_and(|e| e <= b.borrow().len())); drop(v); if !ok { return self.fail(OPER); } } return self.far_draw(&f, &link, (fw, fh), mode, ix, first, count, inst, saves); } let until = Instant::now() + PATIENCE;
        // los vértices que hacen falta, y en qué orden
        let mut list = std::mem::take(&mut self.ix); list.clear(); let vao = self.vao.clone(); let vao = vao.borrow(); if vao.el.iter().filter(|_| ix.is_some()).chain(vao.at.iter().filter(|a| a.on).filter_map(|a| a.buf.as_ref())).chain(saves.iter().flat_map(|s| s.0.iter().map(|b| &b.0))).any(|b| b.borrow().away()) { self.ix = list; return self.fail(OPER); }   // se quedaron en una tarjeta que ya no está
        let (mut lo, mut hi) = (first as u32, (first + count - 1).min(NONE as usize - 1) as u32); let has = ix.is_some();
        if let Some((ty, off)) = ix {
            let Some(b) = &vao.el else { self.ix = list; return self.fail(OPER) }; let b = b.borrow(); let size = match ty { 0x1401 => 1, 0x1403 => 2, _ => 4 }; if off.checked_add(count.saturating_mul(size)).is_none_or(|e| e > b.len()) { drop(b); self.ix = list; return self.fail(OPER); } let s = &b[off..off + count * size];
            match size { 1 => list.extend(s.iter().map(|&v| if v == 255 && self.two { NONE } else { v as u32 })), 2 => list.extend(s.chunks_exact(2).map(|v| { let v = u16::from_le_bytes([v[0], v[1]]); if v == 0xFFFF && self.two { NONE } else { v as u32 } })), _ => list.extend(s.chunks_exact(4).map(|v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]))) }
            (lo, hi) = (NONE, 0); for &i in &list { if i != NONE { lo = lo.min(i); hi = hi.max(i); } } if lo > hi { self.ix = list; return; }
        }
        // Si los índices están muy repartidos, se hace cada vértice por separado.
        let span = (hi - lo) as usize + 1; let sparse = has && span > count * 3 + 256; let nv = if sparse { count } else { span }; if nv > 6_000_000 { self.ix = list; return self.fail(MEMORY); }
        // lo que ve el programa
        let prog = self.prog.clone().unwrap(); let mut uni = prog.borrow().uni.clone(); if !link.blocks.is_empty() { let u: &mut Vec<u32> = Arc::make_mut(&mut uni); self.blocks(&link, &prog.borrow().block, u); } let mut units: Vec<Option<Arc<Unit>>> = vec![]; for &(at, k) in &link.samps { let u = uni[at as usize] as usize; let B::Samp(kind, ..) = k else { continue }; if u >= 32 || units.get(u).is_some_and(|u| u.is_some()) { continue; } let Some(t) = &self.tex[u][kind as usize] else { continue }; let mut t = t.borrow_mut(); let x = match &self.samp[u] { Some(s) => t.unit(&s.borrow(), self.two, self.ext).map(Arc::new), None => { if t.view.is_none() { let k = t.look.clone(); t.view = t.unit(&k, self.two, self.ext).map(Arc::new); } t.view.clone() } }; if units.len() <= u { units.resize(u + 1, None); } units[u] = x; }
        let units = Arc::new(units); let points = mode == 0; let stride = link.vary.len() + if points && link.dot { 2 } else { 0 }; let bufs: Vec<Option<std::cell::Ref<Bytes>>> = link.attrs.iter().flat_map(|(_, t, loc, _)| (0..t.c as usize).map(|c| *loc as usize + c)).map(|l| vao.at[l].buf.as_ref().filter(|_| vao.at[l].on).map(|b| b.borrow())).collect();
        let p = self.pipe.clone(); let mut clip = [0, 0, fw as i32, fh as i32]; if p.scissor { let b = p.box_; clip = [b[0].max(0), b[1].max(0), b[0].saturating_add(b[2]).min(clip[2]), b[1].saturating_add(b[3]).min(clip[3])]; } let hide = clip[0] >= clip[2] || clip[1] >= clip[3] || p.drop; if hide && saves.is_none() { self.ix = list; return; }
        let v = self.view.map(|v| v as f32); let vp = [v[0] + v[2] * 0.5, v[2] * 0.5, v[1] + v[3] * 0.5, v[3] * 0.5, (self.range[0] + self.range[1]) * 0.5, (self.range[1] - self.range[0]) * 0.5]; let env = Env { uni: &uni[..link.vs.nuni as usize], units: &units, until }; let mut vr = std::mem::take(&mut self.vr); lanes::setup(&link.vs.code, &mut vr, &env);
        let reg = |k: &str, i: usize| link.vs.sys.get(k).and_then(|r| r.get(i)).copied().unwrap_or(NONE); let (pos, size, vid, iid) = ([0, 1, 2, 3].map(|i| reg("pos", i)), reg("size", 0), reg("vid", 0), reg("iid", 0)); let one = [1f32.to_bits(); W]; let step = (400_000 / nv).clamp(1, inst); let to = fb.borrow().to; let mut done = 0;
        'all: while done < inst {
            let some = step.min(inst - done); if self.q.pos.len() + nv * some > 1_500_000 || self.q.tris.len() > 700_000 || self.q.vary.len() > 24_000_000 || self.q.draws.len() > 20_000 { self.flush(); if self.lost { break; } } self.q.ready(fh);
            let (v0, a0) = (self.q.pos.len(), self.q.vary.len()); self.q.pos.reserve(nv * some); self.q.vary.resize(a0 + nv * some * stride, 0); self.cl.clear(); let (mut k, mut n) = (0, done as u32); let total = nv * some; let mut at = 0; let mut sizes: Vec<f32> = vec![];
            while at < total {
                let m = (total - at).min(W); let (mut ids, mut ins) = ([0u32; W], [0u32; W]); for i in 0..W { ids[i] = if sparse { let x = list[k]; if x == NONE { lo } else { x } } else { lo + k as u32 }; ins[i] = n; if i + 1 < m { k += 1; if k == nv { k = 0; n += 1; } } } if m == W { k += 1; if k == nv { k = 0; n += 1; } }
                let mut b = bufs.iter(); for (_, t, loc, regs) in &link.attrs { for c in 0..t.c as usize { let l = *loc as usize + c; let a = &vao.at[l]; let buf = b.next().unwrap(); let mut o = self.gen_[l].map(|v| [v; W]); if let Some(b) = buf { if a.div > 0 { fetch(a, b, &ins.map(|i| i / a.div), &mut o); } else { fetch(a, b, &ids, &mut o); } } for r in 0..t.r as usize { let g = regs[c * t.r as usize + r]; if g != NONE { vr[g as usize] = o[r]; } } } }
                if vid != NONE { vr[vid as usize] = ids; } if iid != NONE { vr[iid as usize] = ins; } if !lanes::run(&link.vs.code, &link.vs.code.ops, &mut vr, &env) || at & 0xFFFF == 0 && Instant::now() > until { self.lost = true; break 'all; }
                if let Some((to, n)) = &saves { for s in &link.save { let (b, at) = &to[s.slot]; let mut b = b.borrow_mut(); for i in 0..m { let k = (ids[i] - lo) as usize; if k >= *n { continue; } let o = at + (ins[i] as usize * n + k) * link.steps[s.slot] as usize + s.at; for (o, &r) in b[o..o + s.regs.len() * 4].chunks_exact_mut(4).zip(&s.regs) { o.copy_from_slice(&if r == NONE { 0 } else { vr[r as usize][i] }.to_le_bytes()); } } } }
                let g = |r: u32, d: &L| if r == NONE { *d } else { vr[r as usize] }; let z = [0; W]; let c = [g(pos[0], &z), g(pos[1], &z), g(pos[2], &z), g(pos[3], &one)]; for i in 0..m { let q = [0, 1, 2, 3].map(|k| f32::from_bits(c[k][i])); let (v, code) = place(q, &vp); self.q.pos.push(v); self.cl.push((q, code)); }
                for (s, &(r, ..)) in link.vary.iter().enumerate() { if r == NONE { continue; } let r = &vr[r as usize]; let o = &mut self.q.vary[a0 + at * stride + s..]; for i in 0..m { o[i * stride] = r[i]; } } if points { if size == NONE { sizes.resize(sizes.len() + m, 1.); } else { let s = &vr[size as usize]; sizes.extend(s[..m].iter().map(|&s| f32::from_bits(s))); } } at += m;
            }
            let d = self.q.draws.len() as u32; self.q.draws.push(Draw { link: link.clone(), uni: uni.clone(), units: units.clone(), pipe: p.clone(), stride, v0: v0 as u32, a0, clip, to }); let mut a = Asm { q: &mut self.q, cl: &mut self.cl, d, vp, flat: link.flat }; let before = a.q.tris.len();
            for i in 0..if hide { 0 } else { some } {
                let o = (i * nv) as u32; let g = |k: usize| if !has { o + k as u32 } else if list[k] == NONE { NONE } else if sparse { o + k as u32 } else { o + list[k] - lo };
                match mode {
                    0 => for k in 0..count { let v = g(k); if v != NONE { a.point(v, sizes[v as usize], link.dot); } }, 1 => for k in 0..count / 2 { a.line(g(k * 2), g(k * 2 + 1)); }, 2 | 3 => { let mut s = NONE; for k in 0..count { let v = g(k); if v == NONE { if mode == 2 && k > 0 { a.line(g(k - 1), s); } s = NONE; continue; } if s == NONE { s = v; } else { a.line(g(k - 1), v); } } if mode == 2 { a.line(g(count - 1), s); } }
                    4 => for k in 0..count / 3 { a.tri(g(k * 3), g(k * 3 + 1), g(k * 3 + 2)); }, 5 => { let mut s = 0; for k in 0..count { if g(k) == NONE { s = k + 1; } else if k >= s + 2 { let (x, y) = if (k - s) % 2 == 0 { (k - 2, k - 1) } else { (k - 1, k - 2) }; a.tri(g(x), g(y), g(k)); } } } _ => { let mut s = 0; for k in 0..count { if g(k) == NONE { s = k + 1; } else if k >= s + 2 { a.tri(g(s), g(k - 1), g(k)); } } }
                }
                if i & 255 == 0 && Instant::now() > until { self.lost = true; break 'all; }
            }
            if self.q.tris.len() == before { self.q.draws.pop(); self.q.pos.truncate(v0); self.q.vary.truncate(a0); } done += some;
        }
        self.vr = vr; self.ix = list; if self.dfb.is_none() && !hide { self.fresh = true; } if self.q.area > 60_000_000 { self.flush(); }
    }
    /// Copia lo que hay en los bloques de datos (`uniform` agrupados) a su sitio.
    pub(crate) fn blocks(&self, l: &Linked, bind: &[u32], uni: &mut [u32]) {
        let bufs: Vec<_> = l.blocks.iter().zip(bind).map(|(_, &b)| self.ubo.get(b as usize).and_then(|u| u.0.as_ref().map(|b| (b.borrow(), u.1, u.2)))).collect();
        for a in &l.act { if a.block < 0 { continue; } let Some(Some((b, off, size))) = bufs.get(a.block as usize) else { continue }; let end = b[..].len().min(off.saturating_add(*size)); for e in 0..a.n.max(1) as usize { for c in 0..a.c as usize { for r in 0..a.r as usize { let (major, minor) = if a.row { (r, c) } else { (c, r) }; let o = off + a.byte as usize + e * a.step as usize + major * 16 + minor * 4; let v = if o + 4 <= end { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) } else { 0 }; let v = if a.b == B::Bool && v != 0 { !0 } else { v }; for at in a.at { if at != NONE { uni[at as usize + (e * a.c as usize + c) * a.r as usize + r] = v; } } } } } }
    }
    /// Dibuja lo apuntado.
    pub fn flush(&mut self) {
        if self.q.tris.is_empty() || self.lost { self.q.reset(); return; } let fb = self.target(); let fb = fb.borrow(); let w = fb.wide(); let mut col: Vec<Option<Arc<Img>>> = vec![]; for (i, a) in fb.col.iter().enumerate() { col.push(if fb.to.contains(&(i as u8)) { a.grab() } else { None }); } let mut dep = fb.dep.grab(); let mut st = if fb.st.same(&fb.dep) { None } else { fb.st.grab() }; let both = fb.st.same(&fb.dep);
        let ok = { let q = &self.q; let mut cols: Vec<_> = col.iter_mut().zip(&fb.col).map(|(m, a)| m.as_mut().map(|m| { let m = Arc::make_mut(m); let (n, w) = (m.w * m.h, m.w * STRIP as usize); let r = a.layer() * n..(a.layer() + 1) * n; let f = m.fmt; (match &mut m.px { Px::B(v) => Rows::B(v[r].chunks_mut(w)), Px::F(v) => Rows::F(v[r].chunks_mut(w)), Px::I(v) => Rows::I(v[r].chunks_mut(w)), _ => Rows::No }, f) })).collect();
            let mut zs = None; let mut ss = None; if let Some(m) = &mut dep { let m = Arc::make_mut(m); let n = m.w * m.h; let r = fb.dep.layer() * n..(fb.dep.layer() + 1) * n; if let Px::D(v) = &mut m.px { zs = Some(v[r.clone()].chunks_mut(w * STRIP as usize)); } if both && !m.st.is_empty() { ss = Some(m.st[r].chunks_mut(w * STRIP as usize)); } } if let Some(m) = &mut st { let m = Arc::make_mut(m); if !m.st.is_empty() { ss = Some(m.st.chunks_mut(w * STRIP as usize)); } }
            let mut strips = vec![]; for (i, list) in q.bins.iter().enumerate() { let s = Strip { y: i as i32 * STRIP, w, col: [0, 1, 2, 3].map(|k| cols[k].as_mut().and_then(|(r, f)| r.next().map(|c| (c, *f)))), z: zs.as_mut().and_then(|z| z.next()).unwrap_or(&mut []), st: ss.as_mut().and_then(|z| z.next()).unwrap_or(&mut []), list }; if !list.is_empty() { strips.push(s); } }
            // límite: como mucho cuatro hilos y la mitad del procesador, para no estorbar; más si algún juego lo pide.
            let until = Instant::now() + PATIENCE; let n = if q.area < 60_000 { 1 } else { std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4) }.min(strips.len()); let todo = Mutex::new(strips.into_iter()); let job = || { let mut regs = vec![]; loop { let Some(s) = todo.lock().unwrap().next() else { return true }; if !crate::plat::fast(Work { q, s, until, regs: &mut regs, b: Batch::default(), cur: NONE }) { return false; } } };
            if n < 2 { job() } else { std::thread::scope(|s| { let l: Vec<_> = (1..n).map(|_| s.spawn(job)).collect(); let a = job(); l.into_iter().fold(a, |a, t| t.join().unwrap_or(false) && a) }) }
        };
        for (a, m) in fb.col.iter().chain([&fb.dep, &fb.st]).zip(col.into_iter().chain([dep, st])) { if let Some(m) = m { a.back(m); } } self.q.reset(); if !ok { self.lost = true; }
    }

    // ---------- borrar, copiar y leer ----------
    /// Las imágenes en las que se dibuja, para tocarlas a mano. `what`: 0 a 3 los colores, 4 la profundidad, 5 la plantilla.
    fn touch(&mut self, fb: &FbR, what: usize, f: impl FnOnce(&mut Img, usize)) { self.flush(); let fb = fb.borrow(); let a = match what { 4 => &fb.dep, 5 => &fb.st, i => &fb.col[i] }; if let Some(mut m) = a.grab() { f(Arc::make_mut(&mut m), a.layer()); a.back(m); } }
    pub(crate) fn cut(&self, w: usize, h: usize) -> [usize; 4] { let mut c = [0, 0, w as i32, h as i32]; let p = &self.pipe; if p.scissor { let b = p.box_; c = [b[0].clamp(0, c[2]), b[1].clamp(0, c[3]), b[0].saturating_add(b[2]).clamp(0, c[2]), b[1].saturating_add(b[3]).clamp(0, c[3])]; } c.map(|v| v as usize) }
    /// Borra un color: con decimales o, si es de enteros, tal cual.
    pub fn wipe(&mut self, i: usize, v: [u32; 4]) {
        if self.lost { return; } if let Some(f) = self.card.clone() { return self.far_wipe(&f, i, v); } let fb = self.target(); let mask = self.pipe.mask; let c = v.map(f32::from_bits); let me = self.cut(SIDE, SIDE); self.touch(&fb, i, |m, k| { let (w, h) = (m.w, m.h); let (keep, fill) = texel::holds(m.fmt); let [x0, y0, x1, y1] = [me[0].min(w), me[1].min(h), me[2].min(w), me[3].min(h)]; if x0 >= x1 || y0 >= y1 { return; } let all = mask == [true; 4]; let bits = (0..4).fold(0, |b, i| b | if mask[i] { 255u32 << (i * 8) } else { 0 }); let srgb = texel::class(m.fmt).is_some_and(|c| c.2); let c8 = texel::pack(if srgb { [texel::srgb(c[0]), texel::srgb(c[1]), texel::srgb(c[2]), c[3]] } else { c }) & keep | fill; let n = w * h * k;
            for y in y0..y1 { let r = n + y * w + x0..n + y * w + x1; match &mut m.px { Px::B(p) => if all { p[r].fill(c8); } else { for p in &mut p[r] { *p = *p & !(bits & keep) | c8 & bits & keep; } }, Px::F(p) => { let c = texel::only(m.fmt, c); for p in &mut p[r] { for i in 0..4 { if mask[i] { p[i] = c[i]; } } } }, Px::I(p) => for p in &mut p[r] { for i in 0..4 { if mask[i] { p[i] = v[i]; } } }, _ => {} } } }); if self.dfb.is_none() { self.fresh = true; }
    }
    pub fn wipe_depth(&mut self, z: Option<f32>, s: Option<i32>) {
        if self.lost { return; } if let Some(f) = self.card.clone() { return self.far_wipe_depth(&f, z, s); } let fb = self.target(); let me = self.cut(SIDE, SIDE); let wm = self.pipe.st[0].wm as u8; let rows = |m: &Img, k: usize| { let [x0, y0, x1, y1] = [me[0].min(m.w), me[1].min(m.h), me[2].min(m.w), me[3].min(m.h)]; let (w, n) = (m.w, m.w * m.h * k); (y0..y1.max(y0)).filter(move |_| x0 < x1).map(move |y| n + y * w + x0..n + y * w + x1).collect::<Vec<_>>() };
        if let (Some(z), true) = (z, self.pipe.dmask) { self.touch(&fb, 4, |m, k| for r in rows(m, k) { if let Px::D(v) = &mut m.px { v[r].fill(z.clamp(0., 1.)); } }); } if let (Some(s), true) = (s, wm != 0) { self.touch(&fb, 5, |m, k| for r in rows(m, k) { if !m.st.is_empty() { for v in &mut m.st[r] { *v = *v & !wm | s as u8 & wm; } } }); }
    }
    pub fn clear(&mut self, bits: u32) { if bits & !0x4500 != 0 { return self.fail(VALUE); } let fb = self.target(); if self.ready().is_err() { return self.fail(FRAME); } if self.pipe.drop { return; } if bits & 0x4000 != 0 && { let f = fb.borrow(); f.to.iter().any(|&t| f.col.get(t as usize).and_then(|a| a.peek(|m| texel::sign(m.fmt))).is_some_and(|s| s != 0)) } { return self.fail(OPER); } if bits & 0x4000 != 0 { let to = fb.borrow().to; let c = self.ink.map(f32::to_bits); for i in to { if i < 4 { self.wipe(i as usize, c); } } } self.wipe_depth((bits & 0x100 != 0).then_some(self.far), (bits & 0x400 != 0).then_some(self.mark)); }
    /// Lee puntos; los de fuera de la imagen salen a cero.
    pub fn read(&mut self, x: i32, y: i32, w: usize, h: usize, format: u32, ty: u32) -> Vec<u8> {
        self.flush(); let Some((_, size)) = texel::shape(format, ty) else { self.fail(ENUM); return vec![] }; let fb = self.source(); let fb = fb.borrow(); let Some(a) = fb.col.get(fb.read) else { self.fail(OPER); return vec![] }; let mut o = Vec::with_capacity(w * h * size); if let Some(f) = self.card.clone() { let a = a.clone(); drop(fb); if !self.far_read(&f, &a, [x, y], w, h, &mut |p| match p { Some((m, i)) => texel::write(&mut o, m, i, format, ty), None => o.resize(o.len() + size, 0) }) { self.fail(FRAME); return vec![]; } return o; } let k = a.layer();
        let r = a.peek(|m| for j in 0..h as i32 { for i in 0..w as i32 { let (px, py) = (x.saturating_add(i), y.saturating_add(j)); if px < 0 || py < 0 || px as usize >= m.w || py as usize >= m.h { o.resize(o.len() + size, 0); } else { texel::write(&mut o, m, (k * m.h + py as usize) * m.w + px as usize, format, ty); } } }); if r.is_none() { self.fail(FRAME); return vec![]; } o
    }
    /// Si se puede copiar así: el error, y lo que de verdad hay que copiar, que es lo que haya en los dos lados.
    fn blit_ok(&self, s: [i32; 4], d: [i32; 4], bits: u32, soft: bool) -> (u32, u32) {
        if bits & !0x4500 != 0 || [s, d].iter().any(|r| (0..2).any(|i| r[i + 2].checked_sub(r[i]).is_none_or(|n| n == i32::MIN))) { return (VALUE, 0); } if soft && bits & 0x500 != 0 { return (OPER, 0); } let (from, to) = (self.source(), self.target()); if self.rfb.is_some() && from.borrow().size(self.two, self.ext).is_err() || self.ready().is_err() { return (FRAME, 0); } let (from, to) = (from.borrow(), to.borrow());
        let many = |f: &Fb| f.col.iter().chain([&f.dep, &f.st]).any(|a| a.peek(card::soft) == Some(true)); if many(&to) { return (OPER, 0); } let many = many(&from); let flat = |f| match f { 0x1908 => 0x8058, 0x1907 => 0x8051, f => f }; let mut out = bits; let mut bad = false;
        if bits & 0x4000 != 0 { let a = from.col.get(from.read).cloned().unwrap_or_default(); match a.peek(|m| m.fmt) { None => { out &= !0x4000; bad |= to.to.iter().any(|&t| to.col.get(t as usize).is_some_and(|a| !matches!(a, Att::No))); } Some(f) => for t in to.to.iter().filter_map(|&t| to.col.get(t as usize)) { if let Some(g) = t.peek(|m| m.fmt) { bad |= texel::sign(f) != texel::sign(g) || soft && texel::sign(f) != 0 || a.same(t) || many && flat(f) != flat(g); } } } }
        for (bit, a, b) in [(0x100, &from.dep, &to.dep), (0x400, &from.st, &to.st)] { if bits & bit != 0 { match (a.peek(|m| m.fmt), b.peek(|m| m.fmt)) { (Some(f), Some(g)) => bad |= texel::bits(f)[4..] != texel::bits(g)[4..] || a.same(b), (None, Some(_)) => bad = true, _ => out &= !bit } } } if bad || many && out != 0 && (s != d && [s[2], s[3], s[0], s[1]] != d) { return (OPER, 0); } (0, out)
    }
    /// Copia un trozo de una imagen a otra, con otro tamaño si hace falta.
    pub fn blit(&mut self, s: [i32; 4], d: [i32; 4], bits: u32, soft: bool) {
        let e = self.blit_ok(s, d, bits, soft); if e.0 != 0 { return self.fail(e.0); } let bits = e.1; if bits == 0 { return; }
        if let Some(f) = self.card.clone() { if d[0] != d[2] && d[1] != d[3] { self.far_blit(&f, s, d, bits, soft); } return; } self.flush(); let (from, to) = (self.source(), self.target()); let cut = self.cut(SIDE, SIDE); let (x0, x1, y0, y1) = (d[0].min(d[2]), d[0].max(d[2]), d[1].min(d[3]), d[1].max(d[3])); let (sw, sh) = ((s[2] - s[0]) as f32 / (d[2] - d[0]) as f32, (s[3] - s[1]) as f32 / (d[3] - d[1]) as f32); if x0 == x1 || y0 == y1 { return; }
        for what in 0..3 { if bits & [0x4000, 0x100, 0x400][what] == 0 { continue; } let a = { let f = from.borrow(); match what { 0 => f.col[f.read.min(3)].clone(), 1 => f.dep.clone(), _ => f.st.clone() } }; let Some(src) = a.peek(|m| m.clone()) else { continue }; let base = a.layer() * src.w * src.h; let tos: Vec<usize> = if what == 0 { to.borrow().to.iter().filter(|&&t| t < 4).map(|&t| t as usize).collect() } else { vec![what + 3] };
            for t in tos { self.touch(&to, t, |m, k| { let n = k * m.w * m.h; let (_, fill) = texel::holds(m.fmt); for y in y0.max(cut[1] as i32)..y1.min(m.h.min(cut[3]) as i32) { for x in x0.max(cut[0] as i32)..x1.min(m.w.min(cut[2]) as i32) {
                let (u, v) = (s[0] as f32 + (x as f32 + 0.5 - d[0] as f32) * sw, s[1] as f32 + (y as f32 + 0.5 - d[1] as f32) * sh); if u < 0. || v < 0. || u >= src.w as f32 || v >= src.h as f32 { continue; } let i = base + v as usize * src.w + u as usize; let o = n + y as usize * m.w + x as usize;
                match (&mut m.px, &src.px) { (Px::B(o_), Px::B(s)) => o_[o] = if soft && (sw.abs() != 1. || sh.abs() != 1.) { let g = |x: f32, y: f32| texel::open(s[base + (y as usize).min(src.h - 1) * src.w + (x as usize).min(src.w - 1)]); let (u, v) = ((u - 0.5).max(0.), (v - 0.5).max(0.)); let (fx, fy) = (u.fract(), v.fract()); let (a, b, c, e) = (g(u, v), g(u + 1., v), g(u, v + 1.), g(u + 1., v + 1.)); texel::pack(std::array::from_fn(|k| (a[k] * (1. - fx) + b[k] * fx) * (1. - fy) + (c[k] * (1. - fx) + e[k] * fx) * fy)) } else { s[i] } | fill, (Px::F(o_), Px::F(s)) => o_[o] = s[i], (Px::I(o_), Px::I(s)) => o_[o] = s[i], (Px::B(o_), Px::F(s)) => o_[o] = texel::pack(s[i]) | fill, (Px::F(o_), Px::B(s)) => o_[o] = texel::open(s[i]), (Px::D(o_), Px::D(s)) if what == 1 => o_[o] = s[i], _ => if what == 2 && !m.st.is_empty() && !src.st.is_empty() { m.st[o] = src.st[i]; } }
            } } }); } } if self.dfb.is_none() { self.fresh = true; }
    }
    /// Lo dibujado, como lo quiere el lienzo: de arriba abajo, con la opacidad ya multiplicada.
    pub fn show(&mut self, o: &mut Vec<u32>) {
        if let Some(f) = self.card.clone() { if !self.far_show(&f, o) { o.clear(); o.resize(self.w * self.h, if self.opts.alpha { 0 } else { 0xFF00_0000 }); } return; } self.flush(); o.clear(); o.reserve(self.w * self.h); let wet = self.opts.wet || !self.opts.alpha; let solid = if self.opts.alpha { 0 } else { 0xFF00_0000 }; let w = self.w;
        self.home.borrow().col[0].peek(|m| if let Px::B(v) = &m.px { for r in v.chunks_exact(w).rev() { if wet { o.extend(r.iter().map(|&c| c & 0xFF00_FF00 | c >> 16 & 255 | (c & 255) << 16 | solid)); } else { o.extend(r.iter().map(|&c| { let a = c >> 24; let f = |v: u32| ((v & 255) * a + 127) / 255; a << 24 | f(c) << 16 | f(c >> 8) << 8 | f(c >> 16) })); } } }); o.resize(self.w * self.h, solid);
    }
    /// Después de enseñarlo se empieza en limpio, si la página no pidió otra cosa.
    pub fn shown(&mut self, all: bool) { self.fresh = false; if self.opts.keep && !all { return; } let (d, p) = (self.dfb.take(), self.pipe.clone()); self.pipe = Arc::new(Pipe::default()); self.wipe(0, [0; 4]); self.wipe_depth(Some(1.), Some(0)); self.dfb = d; self.pipe = p; self.fresh = false; }

    // ---------- texturas ----------
    /// Antes de cambiar una textura: si lo apuntado la usa y es grande, se dibuja ya; si es pequeña, se copia al cambiarla.
    pub fn stir(&mut self, t: &TexR) { if self.q.tris.is_empty() { return; } let on = { let f = self.target(); let f = f.borrow(); f.col.iter().chain([&f.dep, &f.st]).any(|a| a.of(t)) }; let big = { let t = t.borrow(); t.view.as_ref().is_some_and(|v| Arc::strong_count(v) > 1) && t.img.iter().flatten().flatten().map(|m| m.px.len()).sum::<usize>() > 1 << 19 }; if on || big { self.flush(); } }
    pub fn bound(&self, target: u32) -> Option<(TexR, usize)> { let (d, f) = dims(target)?; self.tex[self.unit][d as usize].clone().map(|t| (t, f)) }
    /// Si la página puede mandar esos datos para ese formato: 0, o el error que toca. `old`: el formato del nivel que ya hay, cuando solo cambia un trozo.
    pub fn takes(&self, ifmt: u32, format: u32, ty: u32, old: Option<u32>) -> u32 {
        let x = |b| self.ext & b != 0; let two = self.two; let known = |f: u32| matches!(f, 0x1906..=0x190A) || x(X_DEPTH) && matches!(f, 0x1902 | 0x84F9) || !two && x(X_SRGB) && matches!(f, 0x8C40 | 0x8C42);
        if old.is_none() && !(known(ifmt) || two && texel::feeds(ifmt).is_some()) { return VALUE; } if !(known(format) || two && matches!(format, 0x1903 | 0x8227 | 0x8228 | 0x8D94 | 0x8D98 | 0x8D99)) { return ENUM; }
        if !(matches!(ty, 0x1401 | 0x8033 | 0x8034 | 0x8363) || if two { matches!(ty, 0x1400..=0x1406 | 0x140B | 0x8368 | 0x8C3B | 0x8C3E | 0x84FA | 0x8DAD) } else { ty == 0x1406 && x(X_FLOAT) || ty == 0x8D61 && x(X_HALF) || x(X_DEPTH) && matches!(ty, 0x1403 | 0x1405 | 0x84FA) }) { return ENUM; }
        // Los formatos sin tamaño: los datos son del mismo, y cada uno tiene sus tipos.
        let plain = |f: u32| match f { 0x1908 => matches!(ty, 0x1401 | 0x8033 | 0x8034), 0x1907 => matches!(ty, 0x1401 | 0x8363), 0x1906 | 0x1909 | 0x190A | 0x8C40 | 0x8C42 => ty == 0x1401, 0x1902 => matches!(ty, 0x1403 | 0x1405), 0x84F9 => ty == 0x84FA, _ => false }; let sized = |f: u32| texel::feeds(f).is_some_and(|(g, l)| g == format && l.contains(&ty)); let float = matches!(ty, 0x1406 | 0x8D61);
        let ok = match old { None if two && !known(ifmt) => sized(ifmt), None => ifmt == format && (plain(ifmt) || !two && float && (0x1906..=0x190A).contains(&ifmt)), Some(f) if two => sized(f) || f == format && plain(f), Some(f) => match f { 0x8814..=0x881F => float && self::sized(format, ty) == f, 0x8056 | 0x8057 | 0x8D62 => sized(f) && ty != 0x1401, _ => f == format && plain(f) && (f == 0x1902 || matches!(ty, 0x1401 | 0x84FA)) } }; if ok { 0 } else { OPER }
    }
    /// Si cabe un nivel de esas medidas.
    pub fn holds(&self, target: u32, level: usize, [w, h, d]: [usize; 3]) -> bool { let deep = target == 0x806F; let side = if deep { 2048 } else { SIDE }; level <= side.ilog2() as usize && w.max(h) <= side >> level && d <= if deep { side >> level } else { 2048 } && (dims(target).is_none_or(|t| t.0 != 1) || w == h) && (self.two || level == 0 || [w, h].iter().all(|v| *v == 0 || v.is_power_of_two())) }
    /// Crea o cambia entero un nivel. `ty` y `format` son los de los datos, ya comprobados.
    pub fn tex_image(&mut self, target: u32, level: usize, ifmt: u32, [w, h, d]: [usize; 3], format: u32, ty: u32, data: Option<&[u8]>) {
        let Some((t, f)) = self.bound(target) else { return self.fail(OPER) }; if t.borrow().fixed { return self.fail(OPER); } if !self.holds(target, level, [w, h, d]) { return self.fail(VALUE); } self.stir(&t); let fmt = sized(ifmt, ty); if texel::block(fmt).is_some() { return self.fail(VALUE); } if texel::class(fmt).is_none() || texel::shape(format, ty).is_none() { return self.fail(ENUM); } if w * h * d == 0 { *t.borrow_mut().slot(f, level) = None; return; }
        { let mut t = t.borrow_mut(); let (dim, id) = (t.dim.unwrap_or(0), t.id(f, level, [w, h, d], fmt)); let s = t.slot(f, level); let same = s.as_ref().is_some_and(|m| (m.w, m.h, m.d, m.fmt) == (w, h, d, fmt)); if !same || data.is_none() || self.card.is_none() && Arc::get_mut(s.as_mut().unwrap()).is_none() { *s = None; let Some(m) = self.img(id, [dim, f as u8, level as u8], [w, h, d], fmt, 0, data.is_none()) else { drop(t); return self.fail(MEMORY) }; *s = Some(m); } } if let Some(b) = data { self.tex_sub(target, level, [0; 3], [w, h, d], format, ty, b); }
    }
    /// Deja el nivel de ese tamaño y formato, sin tocarlo si ya lo era: lo que viene detrás lo rellena entero.
    pub fn tex_fit(&mut self, target: u32, level: usize, ifmt: u32, n: [usize; 3], format: u32, ty: u32) { let same = self.bound(target).is_some_and(|(t, f)| { let t = t.borrow(); !t.fixed && t.at(f, level).is_some_and(|m| [m.w, m.h, m.d] == n && m.fmt == sized(ifmt, ty)) }); if !same { self.tex_image(target, level, ifmt, n, format, ty, None); } }
    /// El formato de un nivel, si un trozo así cabe en él; si no, el error.
    pub fn part(&self, target: u32, level: usize, at: [usize; 3], n: [usize; 3]) -> Result<u32, u32> { let (t, f) = self.bound(target).ok_or(OPER)?; if level > 13 { return Err(VALUE); } let t = t.borrow(); let m = t.at(f, level).ok_or(OPER)?; if at[0].saturating_add(n[0]) > m.w || at[1].saturating_add(n[1]) > m.h || at[2].saturating_add(n[2]) > m.d { return Err(VALUE); } if texel::block(m.fmt).is_some() { return Err(OPER); } Ok(m.fmt) }
    pub fn tex_sub(&mut self, target: u32, level: usize, at: [usize; 3], n: [usize; 3], format: u32, ty: u32, b: &[u8]) {
        if let Err(e) = self.part(target, level, at, n) { return self.fail(e); } let Some((t, f)) = self.bound(target) else { return }; self.stir(&t); let way = self.way; let ok = if let Some(fa) = self.card.clone() { let id = t.borrow().at(f, level).and_then(|m| if let Px::Far(id, _) = &m.px { Some((id.n, m.fmt)) } else { None }); id.is_some_and(|(id, fmt)| self.far_put(&fa, id, [f as u8, level as u8], fmt, at, n, format, ty, b)) } else { let mut t = t.borrow_mut(); t.slot(f, level).as_mut().is_some_and(|m| texel::put(Arc::make_mut(m), at, n, format, ty, b, &way)) }; if !ok { self.fail(OPER); }
    }
    /// Un trozo de una textura comprimida o, con `whole`, un nivel entero.
    pub fn tex_block(&mut self, target: u32, level: usize, whole: bool, fmt: u32, at: [usize; 3], n: [usize; 3], b: &[u8]) {
        let Some((size, _)) = texel::block(fmt) else { return self.fail(ENUM) }; let Some((t, f)) = self.bound(target) else { return self.fail(OPER) }; if level > 13 || n[0].max(n[1]) > SIDE >> level || n[2] > 2048 { return self.fail(VALUE); } let dim = t.borrow().dim.unwrap_or(0); if dim == 2 || whole && t.borrow().fixed { return self.fail(OPER); }
        // Los trozos son de bloques enteros, salvo en el borde; los niveles pueden no serlo si el primero sí lo es.
        let old = t.borrow().at(f, level).map(|m| ([m.w, m.h, m.d], m.fmt)); let fits = if whole { if !self.two && level > 0 && n[..2].iter().any(|v| !v.is_power_of_two()) { return self.fail(VALUE); } (0..2).all(|i| (n[i] << level) % 4 == 0) } else { let Some((m, _)) = old.filter(|o| o.1 == fmt) else { return self.fail(OPER) }; if (0..3).any(|i| at[i].saturating_add(n[i]) > m[i]) { return self.fail(VALUE); } (0..2).all(|i| at[i] % 4 == 0 && (n[i] % 4 == 0 || at[i] + n[i] == m[i])) }; if !fits { return self.fail(OPER); } if b.len() != n[0].div_ceil(4) * n[1].div_ceil(4) * n[2] * size { return self.fail(VALUE); } self.stir(&t); if n[0] * n[1] * n[2] == 0 { if whole { *t.borrow_mut().slot(f, level) = None; } return; }
        let id = t.borrow().id(f, level, n, fmt); if whole && old != Some((n, fmt)) { *t.borrow_mut().slot(f, level) = None; let Some(m) = self.img(id, [dim, f as u8, level as u8], n, fmt, 0, false) else { return self.fail(MEMORY) }; *t.borrow_mut().slot(f, level) = Some(m); }
        let mut t = t.borrow_mut(); let Some(m) = t.slot(f, level) else { return }; if let (Some(fa), Px::Far(id, _)) = (&self.card, &m.px) { fa.bricks(id.n, [f as u8, level as u8], at, n, size, b); } else { crate::brick::put(Arc::make_mut(m), at, n, b); }
    }
    pub fn tex_storage(&mut self, target: u32, levels: usize, fmt: u32, [w, h, d]: [usize; 3]) {
        let Some((t, _)) = self.bound(target) else { return self.fail(OPER) }; let block = texel::block(fmt).is_some(); if !block && texel::feeds(fmt).is_none() { return self.fail(ENUM); } if levels == 0 || w * h * d == 0 || !self.holds(target, 0, [w, h, d]) { return self.fail(VALUE); } let dim = t.borrow().dim.unwrap_or(0); let deep = texel::class(fmt).is_some_and(|c| c.0 == 3); if t.borrow().fixed || levels > w.max(h).max(if dim == 2 { d } else { 1 }).ilog2() as usize + 1 || (block || deep) && dim == 2 || block && (w % 4 != 0 || h % 4 != 0) { return self.fail(OPER); } self.stir(&t); let mut t = t.borrow_mut(); let id = self.card.is_some().then(card::new_tex); t.img.clear();
        for f in 0..if dim == 1 { 6 } else { 1 } { for l in 0..levels { let Some(m) = self.img(id.clone(), [dim, f as u8, l as u8], [(w >> l).max(1), (h >> l).max(1), if dim == 2 { (d >> l).max(1) } else { d }], fmt, levels as u8, true) else { drop(t); return self.fail(MEMORY) }; *t.slot(f, l) = Some(m); } } t.fixed = true;
    }
    pub fn mips(&mut self, target: u32) {
        let Some((t, _)) = self.bound(target) else { return self.fail(OPER) }; self.stir(&t); let mut t = t.borrow_mut(); let (dim, base) = (t.dim, t.lo()); let max = if t.fixed { t.full().top } else { t.max.min(13) }; let Some(m) = t.at(0, base).cloned() else { return self.fail(OPER) };
        let (c, ..) = texel::class(m.fmt).unwrap_or((9, 0, false)); let no = c > 1 || texel::block(m.fmt).is_some() || matches!(m.fmt, 0x8C3D | 0x8C40..=0x8C42) || self.two && self.ext & X_FLOATL == 0 && matches!(m.fmt, 0x8814 | 0x8815 | 0x822E | 0x8230) || !self.two && !(m.w.is_power_of_two() && m.h.is_power_of_two()); if no || dim == Some(1) && !t.full().one { return self.fail(OPER); }
        let far = if let (Some(f), Px::Far(id, _)) = (self.card.clone(), &m.px) { Some((f, id.clone())) } else { None }; for f in 0..if dim == Some(1) { 6 } else { 1 } {
            let mut l = base; if let Some((_, id)) = &far { let mut n = [m.w, m.h, m.d]; while l < max && (n[0] > 1 || n[1] > 1 || dim == Some(2) && n[2] > 1) { l += 1; n = [(n[0] / 2).max(1), (n[1] / 2).max(1), if dim == Some(2) { (n[2] / 2).max(1) } else { n[2] }]; *t.slot(f, l) = Some(Arc::new(Img { w: n[0], h: n[1], d: n[2], px: Px::Far(id.clone(), 0), st: vec![], fmt: m.fmt })); } continue; }
            while l < max { let Some(m) = t.at(f, l).cloned() else { break }; let Some(s) = texel::smaller(&m, dim == Some(2)) else { break }; l += 1; *t.slot(f, l) = Some(Arc::new(s)); }
        } if let Some((f, id)) = far { f.say(&crate::wire::Do::Mips((id.n, base as u8))); }
    }
    /// Copia lo dibujado a una textura. `whole`: el nivel entero, con ese formato.
    pub fn tex_copy(&mut self, target: u32, level: usize, whole: Option<u32>, mut at: [usize; 3], [mut x, mut y]: [i32; 2], [mut w, mut h]: [usize; 2]) {
        let Some((t, c)) = self.bound(target) else { return self.fail(OPER) }; if t.borrow().fixed && whole.is_some() { return self.fail(OPER); } let (a, from) = match self.eye() { Ok(a) => a, Err(e) => return self.fail(e) };
        let to = match whole { Some(f) => { if !(matches!(f, 0x1906..=0x190A) || self.two && texel::feeds(f).is_some_and(|g| !matches!(g.0, 0x1902 | 0x84F9))) { return self.fail(ENUM); } if !self.holds(target, level, [w, h, 1]) { return self.fail(VALUE); } f } None => match self.part(target, level, at, [w, h, 1]) { Ok(f) => f, Err(e) => return self.fail(e) } };
        // Lo dibujado tiene que tener todas las partes que pide la textura, y de la misma clase; y no puede ser la misma imagen.
        let (Some(s), Some(d)) = (texel::class(from), texel::class(to)) else { return }; let n = match d.1 { 5 | 7 => 4, 6 => 1, n => n }; let has = if s.1 == 5 { 0 } else { s.1 }; let (p, q) = (texel::bits(from), texel::bits(to)); let sized = whole.is_some() && texel::feeds(to).is_some(); let same = Att::Tex(t.clone(), c, level, at[2]).same(&a);
        if d.0 == 3 || has < n || texel::sign(from) != texel::sign(to) || sized && (s.0 != d.0 || (0..4).any(|i| q[i] != 0 && q[i] != p[i])) || self.two && s.2 != d.2 || same || matches!(to, 0x8C3D | 0x8F94..=0x8F97) { return self.fail(OPER); }
        let (format, ty) = match s.0 { 1 => (0x1908, 0x1406), 2 => (0x8D99, 0x1405), _ => (0x1908, 0x1401) }; let (sw, sh) = a.peek(|m| (m.w as i64, m.h as i64)).unwrap_or((0, 0)); let (x0, y0) = ((x as i64).max(0), (y as i64).max(0)); let (x1, y1) = ((x as i64 + w as i64).min(sw), (y as i64 + h as i64).min(sh)); let some = x0 < x1 && y0 < y1;
        // Si es de la misma textura, se lee antes de cambiarla.
        let early = (whole.is_some() && some && a.of(&t)).then(|| self.read(x0 as i32, y0 as i32, (x1 - x0) as usize, (y1 - y0) as usize, format, ty)); let float = s.0 == 1; if let Some(f) = whole { let ty = if float && d.0 == 0 && !sized { 0x1406 } else { 0x1401 }; let fmt = self::sized(f, ty); self.tex_image(target, level, fmt, [w, h, 1], 0x1908, 0x1401, None); if self.lost || w * h == 0 { return; } }
        // Lo que cae fuera de lo dibujado no se toca.
        if !some { return; } at[0] += (x0 - x as i64) as usize; at[1] += (y0 - y as i64) as usize; (x, y, w, h) = (x0 as i32, y0 as i32, (x1 - x0) as usize, (y1 - y0) as usize);
        if let Some(f) = self.card.clone().filter(|_| early.is_none()) { if self.far_copy(&f, &Att::Tex(t, c, level, at[2]), [at[0], at[1]], [x, y], [w, h]) { return; } } let mut b = early.unwrap_or_else(|| self.read(x, y, w, h, format, ty)); if b.is_empty() { return; }
        // Las que no guardan todas las partes: solo opacidad, o el gris en las tres y, si no tiene opacidad, opaco.
        if (5..=7).contains(&d.1) { let k = b.len() / (w * h) / 4; let one = if float { 1f32.to_le_bytes() } else { [255; 4] }; for c in b.chunks_exact_mut(k * 4) { if d.1 == 5 { c[..k * 3].fill(0); } else { for i in k..k * 3 { c[i] = c[i - k]; } if d.1 == 6 { c[k * 3..].copy_from_slice(&one[..k]); } } } }
        let old = std::mem::replace(&mut self.way, Way { align: 1, row: 0, tall: 0, skip: [0; 3], flip: false, wet: false }); self.tex_sub(target, level, at, [w, h, 1], format, ty, &b); self.way = old;
    }
    pub fn rb_storage(&mut self, r: &Rb, fmt: u32, w: usize, h: usize, soft: bool) {
        if !rb_ok(fmt, self.two, self.ext) { return self.fail(ENUM); } if w.max(h) > SIDE { return self.fail(VALUE); } if soft && texel::sign(fmt) != 0 { return self.fail(OPER); }
        self.flush(); *r.borrow_mut() = None; if w * h == 0 { *r.borrow_mut() = Some(Arc::new(Img { w, h, d: 1, px: Px::B(vec![]), st: vec![], fmt })); return; } let Some(m) = self.img(soft.then(|| Id::new(card::SOFT)), [0; 3], [w, h, 1], fmt, 1, true) else { return self.fail(MEMORY) };
        // La profundidad nace como recién borrada: lo más lejos.
        let deep = texel::class(fmt).is_some_and(|c| c.0 == 3); let mut m = m; if let Some(Px::D(v)) = Arc::get_mut(&mut m).filter(|_| deep).map(|m| &mut m.px) { v.fill(1.); } *r.borrow_mut() = Some(m); if let Some(f) = self.card.clone().filter(|_| deep) { f.say(&crate::wire::Do::WipeDeep((card::seat(&Att::Rb(r.clone())), Some(1.), Some(0)))); }
    }
}
impl Queue {
    fn reset(&mut self) { self.pos.clear(); self.vary.clear(); self.tris.clear(); self.draws.clear(); for b in &mut self.bins { b.clear(); } self.area = 0; if self.vary.capacity() > 8 << 20 { self.vary = vec![]; self.pos = vec![]; self.tris = vec![]; self.bins = vec![]; } }
    fn ready(&mut self, h: usize) { let n = h.div_ceil(STRIP as usize); if self.tris.is_empty() { self.bins.resize(n, vec![]); } }
}

/// Junta vértices en triángulos, los recorta y los reparte por bandas.
struct Asm<'a> { q: &'a mut Queue, cl: &'a mut Vec<([f32; 4], u8)>, d: u32, vp: [f32; 6], flat: bool }
impl Asm<'_> {
    fn tri(&mut self, a: u32, b: u32, c: u32) {
        if a == NONE || b == NONE || c == NONE { return; } let k = [a, b, c].map(|v| self.cl[v as usize].1); if k[0] & k[1] & k[2] & 63 != 0 { return; } let v0 = self.q.draws[self.d as usize].v0; if (k[0] | k[1] | k[2]) & 64 == 0 { return self.add([a + v0, b + v0, c + v0], true); }
        let mut p = vec![a, b, c]; for k in 0..7 { p = self.trim(&p, k, true); if p.len() < 3 { return; } } if self.flat { p = p.into_iter().map(|v| self.twin(v, c)).collect(); } for i in 1..p.len() - 1 { self.add([p[0] + v0, p[i] + v0, p[i + 1] + v0], true); }
    }
    /// Corta por un lado, y crea los vértices de los cortes.
    fn trim(&mut self, p: &[u32], k: u8, shut: bool) -> Vec<u32> {
        let mut o = Vec::with_capacity(p.len() + 1); let n = p.len(); for i in 0..n { let (a, b) = (p[i], p[(i + 1) % n]); let (ra, rb) = (room(self.cl[a as usize].0, k), room(self.cl[b as usize].0, k)); if ra >= 0. { o.push(a); } if (ra >= 0.) != (rb >= 0.) && (shut || i + 1 < n) { let t = ra / (ra - rb); o.push(self.between(a, b, t)); } } o
    }
    fn between(&mut self, a: u32, b: u32, t: f32) -> u32 {
        let (pa, pb) = (self.cl[a as usize].0, self.cl[b as usize].0); let p = std::array::from_fn(|i| pa[i] + (pb[i] - pa[i]) * t); let (v, c) = place(p, &self.vp); let d = &self.q.draws[self.d as usize]; let (n, a0) = (d.stride, d.a0); let i = self.cl.len(); self.cl.push((p, c & !64)); self.q.pos.push(v); for k in 0..n { let g = |v: u32| f32::from_bits(self.q.vary[a0 + v as usize * n + k]); let x = g(a) + (g(b) - g(a)) * t; self.q.vary.push(x.to_bits()); } i as u32
    }
    /// Un vértice igual, con lo que no se mezcla tomado de otro.
    fn twin(&mut self, v: u32, of: u32) -> u32 { let d = &self.q.draws[self.d as usize]; let (n, a0, l) = (d.stride, d.a0, d.link.clone()); let i = self.cl.len(); self.cl.push(self.cl[v as usize]); let p = self.q.pos[d.v0 as usize + v as usize]; self.q.pos.push(p); for k in 0..n { let from = if l.vary.get(k).is_some_and(|v| v.2) { of } else { v }; let x = self.q.vary[a0 + from as usize * n + k]; self.q.vary.push(x); } i as u32 }
    fn line(&mut self, a: u32, b: u32) {
        if a == NONE || b == NONE { return; } let k = [a, b].map(|v| self.cl[v as usize].1); if k[0] & k[1] & 63 != 0 { return; } let mut p = vec![a, b]; if (k[0] | k[1]) & 64 != 0 { for k in 0..7 { p = self.trim(&p, k, false); if p.len() < 2 { return; } } } let l: Vec<u32> = [p[0], p[1], p[1], p[0]].into_iter().map(|v| self.twin(v, b)).collect(); let v0 = self.q.draws[self.d as usize].v0;
        let l = l.into_iter().map(|v| v + v0).collect::<Vec<_>>(); let (a, b) = (self.q.pos[l[0] as usize], self.q.pos[l[1] as usize]); let flat = (a.x - b.x).abs() >= (a.y - b.y).abs(); for (i, &v) in l.iter().enumerate() { let v = &mut self.q.pos[v as usize]; let s = if i < 2 { -128 } else { 128 }; if flat { v.y += s; } else { v.x += s; } } self.add([l[0], l[1], l[2]], false); self.add([l[0], l[2], l[3]], false);
    }
    fn point(&mut self, v: u32, size: f32, dot: bool) {
        if self.cl[v as usize].1 & !64 != 0 || !(size > 0.) { return; } let half = (size.clamp(1., 1024.) * 128.) as i32; let l: Vec<u32> = (0..4).map(|_| self.twin(v, v)).collect(); let d = &self.q.draws[self.d as usize]; let (v0, n, a0) = (d.v0, d.stride, d.a0);
        for (i, &v) in l.iter().enumerate() { let (x, y) = ([-1, 1, 1, -1][i], [-1, -1, 1, 1][i]); let p = &mut self.q.pos[(v0 + v) as usize]; p.x += x * half; p.y += y * half; if dot { let o = a0 + (v as usize + 1) * n; self.q.vary[o - 2] = ((x + 1) as f32 * 0.5).to_bits(); self.q.vary[o - 1] = ((1 - y) as f32 * 0.5).to_bits(); } } self.add([l[0] + v0, l[1] + v0, l[2] + v0], false); self.add([l[0] + v0, l[2] + v0, l[3] + v0], false);
    }
    /// Un triángulo ya en su sitio: se mira hacia dónde da y en qué bandas cae.
    fn add(&mut self, mut v: [u32; 3], sided: bool) {
        let [a, b, c] = v.map(|i| self.q.pos[i as usize]); let area = (b.x - a.x) as i64 * (c.y - a.y) as i64 - (c.x - a.x) as i64 * (b.y - a.y) as i64; if area == 0 { return; } let d = &self.q.draws[self.d as usize]; let front = !sided || (area > 0) != d.pipe.cw; if sided && d.pipe.cull && (d.pipe.side == 0x408 || (d.pipe.side == 0x404) == front) { return; } if area < 0 { v.swap(0, 1); }
        let k = d.clip; let y0 = ((a.y.min(b.y).min(c.y) + 127) >> 8).max(k[1]); let y1 = ((a.y.max(b.y).max(c.y) - 128) >> 8).min(k[3] - 1); let x0 = ((a.x.min(b.x).min(c.x) + 127) >> 8).max(k[0]); let x1 = ((a.x.max(b.x).max(c.x) - 128) >> 8).min(k[2] - 1); if y0 > y1 || x0 > x1 { return; }
        self.q.area += ((x1 - x0 + 1) as i64 * (y1 - y0 + 1) as i64).min(area.abs() >> 17) as u64 + 16; let i = self.q.tris.len() as u32; self.q.tris.push(Tri { v, d: self.d, front }); for s in y0 / STRIP..=y1 / STRIP { self.q.bins[s as usize].push(i); }
    }
}

// ---------- rellenar ----------
enum Rows<'a> { B(std::slice::ChunksMut<'a, u32>), F(std::slice::ChunksMut<'a, [f32; 4]>), I(std::slice::ChunksMut<'a, [u32; 4]>), No }
enum Cols<'a> { B(&'a mut [u32]), F(&'a mut [[f32; 4]]), I(&'a mut [[u32; 4]]) }
impl<'a> Rows<'a> { fn next(&mut self) -> Option<Cols<'a>> { match self { Rows::B(c) => c.next().map(Cols::B), Rows::F(c) => c.next().map(Cols::F), Rows::I(c) => c.next().map(Cols::I), Rows::No => None } } }
/// Una banda de la imagen, y los triángulos que la tocan.
struct Strip<'a> { y: i32, w: usize, col: [Option<(Cols<'a>, u32)>; 4], z: &'a mut [f32], st: &'a mut [u8], list: &'a [u32] }
/// Hasta 16 grupos de 2×2 puntos esperando a su color.
struct Batch { n: usize, x: [i32; 16], y: [i32; 16], tri: [u32; 16], l1: [f32; W], l2: [f32; W], z: [f32; W], iw: [f32; W], on: L }
impl Default for Batch { fn default() -> Batch { Batch { n: 0, x: [0; 16], y: [0; 16], tri: [0; 16], l1: [0.; W], l2: [0.; W], z: [0.; W], iw: [1.; W], on: [0; W] } } }
struct Work<'a> { q: &'a Queue, s: Strip<'a>, until: Instant, regs: &'a mut Vec<L>, b: Batch, cur: u32 }
#[inline(always)] fn passes(f: u32, a: f32, b: f32) -> bool { match f { 0x203 => a <= b, 0x201 => a < b, 0x207 => true, 0x200 => false, 0x202 => a == b, 0x204 => a > b, 0x205 => a != b, _ => a >= b } }
fn stir(op: u32, v: u8, re: i32) -> u8 { match op { 0 => 0, 0x1E01 => re.clamp(0, 255) as u8, 0x1E02 => v.saturating_add(1), 0x1E03 => v.saturating_sub(1), 0x8507 => v.wrapping_add(1), 0x8508 => v.wrapping_sub(1), 0x150A => !v, _ => v } }
/// Plantilla y profundidad de un punto: si pasa, y lo que deja escrito.
#[inline(always)] fn test(p: &Pipe, zb: &mut [f32], sb: &mut [u8], i: usize, z: f32, front: bool) -> bool {
    let mut near = true; let has = p.depth && !zb.is_empty(); if p.stencil && !sb.is_empty() { let s = &p.st[!front as usize]; let v = sb[i]; let (a, b) = ((s.re.clamp(0, 255) as u32 & s.mask) as f32, (v as u32 & s.mask) as f32); let ok = passes(s.func, a, b); if ok && has { near = passes(p.dfunc, z, zb[i]); } let op = if !ok { s.ops[0] } else if !near { s.ops[1] } else { s.ops[2] }; let n = stir(op, v, s.re); let m = s.wm as u8; sb[i] = v & !m | n & m; if !ok { return false; } } else if has { near = passes(p.dfunc, z, zb[i]); }
    if near && has && p.dmask { zb[i] = z; } near
}
impl crate::plat::Job for Work<'_> {
    type Out = bool;
    #[inline(always)]
    fn go(mut self) -> bool { let q = self.q; for &t in self.s.list { let tri = &q.tris[t as usize]; if tri.d != self.cur { if !self.shade() { return false; } self.cur = tri.d; let d = &q.draws[tri.d as usize]; lanes::setup(&d.link.fs.code, self.regs, &Env { uni: &d.uni[d.link.vs.nuni as usize..], units: &d.units, until: self.until }); } if !self.fill(t, tri) { return false; } } self.shade() }
}
impl Work<'_> {
    #[inline(always)]
    fn fill(&mut self, ti: u32, t: &Tri) -> bool {
        let q = self.q; let d = &q.draws[t.d as usize]; let p = &*d.pipe; let [a, b, c] = t.v.map(|i| q.pos[i as usize]); let k = d.clip; let (ylo, yhi) = (((a.y.min(b.y).min(c.y) + 127) >> 8).max(k[1]).max(self.s.y), ((a.y.max(b.y).max(c.y) - 128) >> 8).min(k[3] - 1).min(self.s.y + STRIP - 1)); let (xlo, xhi) = (((a.x.min(b.x).min(c.x) + 127) >> 8).max(k[0]) as i64, ((a.x.max(b.x).max(c.x) - 128) >> 8).min(k[2] - 1) as i64);
        // Cada lado: dentro está lo que queda a su izquierda; un punto justo en el borde es de uno solo de los dos triángulos.
        let ed = |p: Vtx, q: Vtx| { let (dx, dy) = ((q.x - p.x) as i64, (q.y - p.y) as i64); (dx, dy, p.x as i64, p.y as i64, if dy > 0 || dy == 0 && dx < 0 { 0 } else { -1 }) }; let e = [ed(b, c), ed(c, a), ed(a, b)]; let area = e[2].0 * (c.y - a.y) as i64 - e[2].1 * (c.x - a.x) as i64; let inv = 1. / area as f64;
        let (g1, g2) = ((-(e[1].1 * 256) as f64 * inv) as f32, (-(e[2].1 * 256) as f64 * inv) as f32); let (h1, h2) = (((e[1].0 * 256) as f64 * inv) as f32, ((e[2].0 * 256) as f64 * inv) as f32); let (z1, z2, w1, w2) = (b.z - a.z, c.z - a.z, b.iw - a.iw, c.iw - a.iw); let (zx, zy) = (g1 * z1 + g2 * z2, h1 * z1 + h2 * z2); let push = if p.offset { p.off[0] * zx.abs().max(zy.abs()) + p.off[1] * 1.2e-7 } else { 0. };
        let (w, y0) = (self.s.w, self.s.y); let early = d.link.early; let plain = p.depth && !self.s.z.is_empty(); let simple = plain && !p.stencil; let any = plain || p.stencil && !self.s.st.is_empty(); let peek = !early && simple && matches!(p.dfunc, 0x201 | 0x203) && !d.link.fs.sys.contains_key("depth");
        let mut y = ylo & !1; while y <= yhi {
            let mut row = [(1i64, 0i64); 2]; for r in 0..2 { let yy = y + r; if yy < ylo || yy > yhi { continue; } let yc = yy as i64 * 256 + 128; let (mut l, mut h) = (xlo, xhi); for &(dx, dy, px, py, bias) in &e { let v = dx * (yc - py) - dy * (128 - px) + bias; let s = dy * 256; if s > 0 { h = h.min(v.div_euclid(s)); } else if s < 0 { l = l.max(-v.div_euclid(-s)); } else if v < 0 { h = l - 1; } } row[r as usize] = (l, h); }
            let mut lo = i64::MAX; let mut hi = i64::MIN; for (l, h) in row { if l <= h { lo = lo.min(l); hi = hi.max(h); } } if lo > hi { y += 2; continue; } let lo = lo & !1; let (xc, yc) = (lo * 256 + 128, y as i64 * 256 + 128); let at = |e: &(i64, i64, i64, i64, i64)| ((e.0 * (yc - e.3) - e.1 * (xc - e.2)) as f64 * inv) as f32; let (r1, r2) = (at(&e[1]), at(&e[2]));
            let mut x = lo; while x <= hi {
                let mut on = [0u32; 4]; for r in 0..2 { for i in 0..2 { on[r * 2 + i] = ((x + i as i64 >= row[r].0 && x + i as i64 <= row[r].1) as u32).wrapping_neg(); } } let fx = (x - lo) as f32; let (q1, q2) = (r1 + g1 * fx, r2 + g2 * fx); let l1 = [q1, q1 + g1, q1 + h1, q1 + g1 + h1]; let l2 = [q2, q2 + g2, q2 + h2, q2 + g2 + h2]; let z: [f32; 4] = std::array::from_fn(|i| (a.z + l1[i] * z1 + l2[i] * z2 + push).max(0.).min(1.));
                if any { let o = (y - y0) as usize * w + x as usize; let mut left = 0; for i in 0..4 { if on[i] != 0 { let j = o + (i >> 1) * w + (i & 1); let ok = if early { test(p, self.s.z, self.s.st, j, z[i], t.front) } else if peek { passes(p.dfunc, z[i], self.s.z[j]) } else { true }; if !ok { on[i] = 0; } left |= on[i]; } } if left == 0 { x += 2; continue; } }
                let b = &mut self.b; let n = b.n; (b.x[n], b.y[n], b.tri[n]) = (x as i32, y, ti); let j = n * 4; for i in 0..4 { b.l1[j + i] = l1[i]; b.l2[j + i] = l2[i]; b.z[j + i] = z[i]; b.iw[j + i] = a.iw + l1[i] * w1 + l2[i] * w2; b.on[j + i] = on[i]; } b.n += 1; if b.n == 16 && !self.shade() { return false; } x += 2;
            }
            y += 2;
        } true
    }
    /// Calcula el color de los que esperan y lo escribe. Falso: se ha acabado el tiempo.
    #[inline(always)]
    fn shade(&mut self) -> bool {
        let n = std::mem::take(&mut self.b.n); if n == 0 { return true; } let q = self.q; let d = &q.draws[self.cur as usize]; let l = &*d.link; let b = &mut self.b; let r = &mut *self.regs; b.on[n * 4..].fill(0);
        if l.vary.len() > 0 || l.dot { let mut p1 = [0f32; W]; let mut p2 = [0f32; W]; let mut o = [[0usize; 3]; 16]; let (mut wb, mut wc) = ([0f32; W], [0f32; W]); for k in 0..n { let t = &q.tris[b.tri[k] as usize]; o[k] = t.v.map(|v| d.a0 + (v - d.v0) as usize * d.stride); wb[k * 4..][..4].fill(q.pos[t.v[1] as usize].iw); wc[k * 4..][..4].fill(q.pos[t.v[2] as usize].iw); } for i in 0..W { let k = 1. / b.iw[i]; p1[i] = b.l1[i] * wb[i] * k; p2[i] = b.l2[i] * wc[i] * k; }
            let dot = l.fs.sys.get("dot").filter(|_| d.stride > l.vary.len()); let m = l.vary.len(); let tips = [0, 1].map(|i| (dot.map_or(NONE, |d| d[i]), m + i, false)); for (g, s, flat) in l.vary.iter().enumerate().map(|(s, v)| (v.1, s, v.2)).chain(tips) { if g == NONE { continue; } let r = &mut r[g as usize]; for k in 0..n { let [a, b, c] = o[k].map(|o| q.vary[o + s]); let r = &mut r[k * 4..][..4]; if flat { r.fill(c); } else { let a = f32::from_bits(a); let (b, c) = (f32::from_bits(b) - a, f32::from_bits(c) - a); for i in 0..4 { r[i] = (a + p1[k * 4 + i] * b + p2[k * 4 + i] * c).to_bits(); } } } } }
        if let Some(c) = l.fs.sys.get("coord") { for k in 0..4 { if c[k] == NONE { continue; } let r = &mut r[c[k] as usize]; for i in 0..n * 4 { r[i] = match k { 0 => (b.x[i / 4] + (i as i32 & 1)) as f32 + 0.5, 1 => (b.y[i / 4] + (i as i32 >> 1 & 1)) as f32 + 0.5, 2 => b.z[i], _ => b.iw[i] }.to_bits(); } } }
        if let Some(f) = l.fs.sys.get("front").filter(|f| f[0] != NONE) { let r = &mut r[f[0] as usize]; for i in 0..n * 4 { r[i] = (q.tris[b.tri[i / 4] as usize].front as u32).wrapping_neg(); } } let alive = l.fs.sys.get("alive").map(|a| a[0] as usize).filter(|&a| a != NONE as usize); if let Some(a) = alive { r[a] = [!0; W]; }
        if !lanes::go(&l.fs.code, &l.fs.code.ops, r, &Env { uni: &d.uni[l.vs.nuni as usize..], units: &d.units, until: self.until }) { return false; } if let Some(a) = alive { for i in 0..W { b.on[i] &= r[a][i]; } }
        let mut at = [0usize; W]; let (w, y0) = (self.s.w, self.s.y); for i in 0..n * 4 { let k = i / 4; at[i] = (b.y[k] - y0) as usize * w + b.x[k] as usize + (i >> 1 & 1) * w + (i & 1); } let p = &*d.pipe;
        if !l.early { let z = l.fs.sys.get("depth").map(|z| z[0]); for i in 0..n * 4 { if b.on[i] != 0 { let v = match z { Some(g) => f32::from_bits(r[g as usize][i]).clamp(0., 1.), None => b.z[i] }; if !test(p, self.s.z, self.s.st, at[i], v, q.tris[b.tri[i / 4] as usize].front) { b.on[i] = 0; } } } }
        for (o, &to) in l.outs.iter().zip(&d.to) { let (Some(o), true) = (o, to < 4) else { continue }; let Some((c, fmt)) = &mut self.s.col[to as usize] else { continue }; let g = |k: usize| if o[k] == NONE { [if k == 3 { 0x3F80_0000 } else { 0 }; W] } else { r[o[k] as usize] }; let s = [g(0), g(1), g(2), g(3)]; ink(p, c, *fmt, &s, &at, &b.on, n * 4); } true
    }
}
#[inline(always)] fn factor(f: u32, s: &[f32; 4], d: &[f32; 4], c: &[f32; 4]) -> [f32; 4] { match f { 0 => [0.; 4], 1 => [1.; 4], 0x300 => *s, 0x301 => s.map(|v| 1. - v), 0x302 => [s[3]; 4], 0x303 => [1. - s[3]; 4], 0x304 => [d[3]; 4], 0x305 => [1. - d[3]; 4], 0x306 => *d, 0x307 => d.map(|v| 1. - v), 0x308 => { let k = s[3].min(1. - d[3]); [k, k, k, 1.] } 0x8001 => *c, 0x8002 => c.map(|v| 1. - v), 0x8003 => [c[3]; 4], 0x8004 => [1. - c[3]; 4], _ => [1.; 4] } }
#[inline(always)] fn join(eq: u32, s: f32, sf: f32, d: f32, df: f32) -> f32 { match eq { 0x8006 => s * sf + d * df, 0x800A => s * sf - d * df, 0x800B => d * df - s * sf, 0x8007 => s.min(d), _ => s.max(d) } }
/// Mezcla un color con el que había.
#[inline(always)] fn blend(p: &Pipe, s: [f32; 4], d: [f32; 4]) -> [f32; 4] { let c = &p.color; let (sf, df) = (factor(p.fac[0], &s, &d, c), factor(p.fac[1], &s, &d, c)); let (sa, da) = if p.fac[2] == p.fac[0] && p.fac[3] == p.fac[1] { (sf[3], df[3]) } else { (factor(p.fac[2], &s, &d, c)[3], factor(p.fac[3], &s, &d, c)[3]) }; [join(p.eq[0], s[0], sf[0], d[0], df[0]), join(p.eq[0], s[1], sf[1], d[1], df[1]), join(p.eq[0], s[2], sf[2], d[2], df[2]), join(p.eq[1], s[3], sa, d[3], da)] }
#[inline(always)]
fn ink(p: &Pipe, c: &mut Cols, fmt: u32, s: &[L; 4], at: &[usize; W], on: &L, n: usize) {
    let all = p.mask == [true; 4]; let f = |i: usize| [0, 1, 2, 3].map(|k: usize| f32::from_bits(s[k][i]));
    match c {
        Cols::B(v) => {
            let (keep, fill) = texel::holds(fmt); let srgb = texel::class(fmt).is_some_and(|c| c.2); let bits = (0..4).fold(0, |b, i| b | if p.mask[i] { 255u32 << (i * 8) } else { 0 }); let lin = p.eq == [0x8006; 2] && p.fac[1] == 0x303 && p.fac[3] == 0x303 && matches!(p.fac[0], 1 | 0x302) && matches!(p.fac[2], 1 | 0x302);
            // Lo normal, 64 a la vez: sin mezcla se escribe tal cual; con ella, de cuatro en cuatro, que nunca son el mismo punto.
            let mut u = [[0f32; W]; 4]; for k in 0..4 { for i in 0..W { u[k][i] = f32::from_bits(s[k][i]).max(0.).min(1.); } }
            if srgb || p.blend && !lin { for i in 0..n { if on[i] == 0 { continue; } let o = &mut v[at[i]]; let mut c = f(i).map(|v| v.max(0.).min(1.)); if p.blend { let mut d = texel::open(*o); if srgb { for k in 0..3 { d[k] = texel::LINEAR[(*o >> (k * 8) & 255) as usize]; } } c = blend(p, c, d); } if srgb { for k in 0..3 { c[k] = texel::srgb(c[k].max(0.)); } } let x = texel::pack(c) & keep | fill; *o = if all { x } else { *o & !bits | x & bits }; } return; }
            if p.blend { let (one, onea) = (p.fac[0] == 1, p.fac[2] == 1); for g in 0..n / 4 { let g = g * 4; if on[g] | on[g + 1] | on[g + 2] | on[g + 3] == 0 { continue; } let mut d = [0u32; 4]; for i in 0..4 { if on[g + i] != 0 { d[i] = v[at[g + i]]; } } for k in 0..4 { let s = k as u32 * 8; for i in 0..4 { let a = u[3][g + i]; let m = if k == 3 { onea } else { one }; let c = u[k][g + i]; let x = (if m { c } else { c * a }) + (d[i] >> s & 255) as f32 * (1. / 255.) * (1. - a); u[k][g + i] = if x < 1. { x } else { 1. }; } } for i in 0..4 { if on[g + i] != 0 { let x = [0, 1, 2, 3].iter().fold(0, |x, &k| x | ((u[k][g + i] * 255. + 0.5) as i32 as u32) << (k * 8)) & keep | fill; let o = &mut v[at[g + i]]; *o = if all { x } else { *o & !bits | x & bits }; } } } return; }
            let mut x = [0u32; W]; for k in 0..4 { let s = k as u32 * 8; for i in 0..W { x[i] |= ((u[k][i] * 255. + 0.5) as i32 as u32) << s; } } for i in 0..n { if on[i] != 0 { let x = x[i] & keep | fill; let o = &mut v[at[i]]; *o = if all { x } else { *o & !bits | x & bits }; } }
        }
        Cols::F(v) => for i in 0..n { if on[i] != 0 { let o = &mut v[at[i]]; let mut c = f(i); if p.blend { c = blend(p, c, *o); } let c = texel::only(fmt, c); for k in 0..4 { if p.mask[k] { o[k] = c[k]; } } } },
        Cols::I(v) => for i in 0..n { if on[i] != 0 { let o = &mut v[at[i]]; for k in 0..4 { if p.mask[k] { o[k] = s[k][i]; } } } },
    }
}
