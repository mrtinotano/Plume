//! Una página abierta: DOM, hojas, imágenes, formularios y el resultado de maquetarla.
use crate::charset::{Charset, UTF8};
use crate::css::{self, Env, Styles};
use crate::dial;
use crate::ext::Extension;
use crate::html::{self, DOC, Dom, ON, Sheet};
use crate::layout::{self, Lay};
use crate::moves::{FULL, Moves, join};
use crate::media::Player;
use crate::paint::Webs;
use crate::util::*;
use crate::js::{self, Vm};
use crate::{a, is, net, pics, sw};
use std::cell::RefCell;
use std::time::{Duration, Instant};
use std::collections::HashSet;
use std::hash::BuildHasherDefault;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
use crate::csp::Csp;
use std::sync::{Arc, atomic::{AtomicBool, AtomicUsize, Ordering}};

pub struct Bitmap { pub w: i32, pub h: i32, pub px: Vec<u32>, pub alpha: bool }
impl Bitmap { /** Nada si entre todas ya ocupan demasiado. */ pub fn new(w: i32, h: i32, px: Vec<u32>) -> Option<Bitmap> { if PIXELS.load(Ordering::Relaxed) + px.len() * 4 > PIXELS_MAX { return None; } PIXELS.fetch_add(px.len() * 4, Ordering::Relaxed); Some(Bitmap { w, h, px, alpha: true }) } }
/// Lo que ocupan las imágenes ya dibujables de todas las páginas, y el máximo: una web no puede agotar la memoria a base de imágenes enormes.
pub static PIXELS: AtomicUsize = AtomicUsize::new(0); pub const PIXELS_MAX: usize = 512 << 20;
impl Drop for Bitmap { fn drop(&mut self) { PIXELS.fetch_sub(self.px.len() * 4, Ordering::Relaxed); } }
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Load { #[default] Idle, Asked, Ready, Failed }
#[derive(Default)]
pub struct Image { pub url: String, /** se puede leer desde un guion: es de este sitio o el suyo ha dado permiso */ pub clean: bool, /** hay que pedirla con ese permiso */ pub cors: bool, /** un guion la necesita aunque no se vea */ pub now: bool, bytes: Vec<u8>, pub w: i32, pub h: i32, pub state: Load, cache: Vec<Bitmap>, /** si se mueve */ pub reel: Option<Box<crate::reel::Reel>> }
impl Image {
    pub fn failed(&self) -> bool { self.state == Load::Failed }
    /// Lee solo la cabecera.
    pub fn open(&mut self, data: Vec<u8>) {
        self.state = Load::Failed; if data.is_empty() { return; }
        if let Some((w, h)) = pics::size(&data) { self.w = w as i32; self.h = h as i32; self.bytes = data; self.bytes.shrink_to_fit(); self.state = Load::Ready; self.reel = crate::reel::Reel::of(&self.bytes); self.cache = vec![]; }
    }
    /// Si algo se transparenta, los puntos sin multiplicar: así no se pierde el color de lo que casi no se ve.
    pub fn bare(&mut self) -> Option<Vec<u32>> { let (w, h) = (self.w, self.h); if !self.clean || !self.at(w, h)?.alpha { return None; } pics::bare(&self.bytes, w, h) }
    /// Si es de las que se mueven y le toca, pasa al cuadro siguiente. Dice si ha cambiado.
    pub fn step(&mut self, t: f64) -> bool { let Some(r) = &mut self.reel else { return false }; let new = r.step(&self.bytes, t); if new { r.shown = false; self.cache = vec![]; } new }
    /// Decodifica al tamaño exacto en pantalla.
    pub fn at(&mut self, w: i32, h: i32) -> Option<&Bitmap> {
        if self.state != Load::Ready || w < 1 || h < 1 || w as i64 * h as i64 > 40_000_000 { return None; }
        if let Some(r) = &mut self.reel { r.shown = true; } let i = match self.cache.iter().position(|c| c.w == w && c.h == h) {
            Some(i) => i,
            None => {   // límite: decodifica en el hilo de la interfaz; pasarlo a segundo plano si se notan tirones con fotos enormes
                if self.cache.len() >= 3 { self.cache.remove(0); } if PIXELS.load(Ordering::Relaxed) + w as usize * h as usize * 4 > PIXELS_MAX { self.cache = vec![]; return None; }
                let Some(px) = (match self.reel.as_ref().and_then(|r| r.px.as_ref()) { Some(m) => pics::fit(&m.px, m.w as usize, m.h as usize, w as usize, h as usize), None => pics::decode(&self.bytes, w, h) }) else { self.state = Load::Failed; return None };
                let alpha = px.iter().any(|p| p >> 24 != 255); PIXELS.fetch_add(px.len() * 4, Ordering::Relaxed); self.cache.push(Bitmap { w, h, px, alpha }); self.cache.len() - 1
            }
        };
        Some(&self.cache[i])
    }
}
/// Imágenes de la página. Se buscan por el texto tal como aparece en el HTML o el CSS.
#[derive(Default)]
pub struct Images { base: String, cs: Charset, pub v: Vec<Image>, ix: Map<u64, u32>, /** los reproductores de sus vídeos y sonidos */ pub av: Map<Id, Player>, /** en lo que se ha dibujado: un lienzo por `<canvas>` */ pub boards: Map<Id, crate::board::Board> }
/// ¿Es de la página lo que hay en esa dirección? Lo de otros sitios se puede enseñar, pero no leer.
pub fn mine(page: &str, u: &str) -> bool { u.starts_with("data:") || u.starts_with("blob:") || { let o = net::origin(page); o != "null" && o == net::origin(u) } }
impl Images {
    /// La foto de un `<img>`. Con `crossorigin` se pide con permiso para leerla; si ya estaba sin él, se vuelve a pedir.
    // límite: la comparten todos los que ponen esa dirección; si el sitio no da permiso, se queda sin ella también quien no lo necesitaba
    pub fn ask(&mut self, d: &Dom, n: Id) -> Option<usize> { let i = self.of(d, n)?; let im = &mut self.v[i]; if !im.cors && d.has(n, a!("crossorigin")) { im.cors = true; if im.state == Load::Ready && !im.clean { im.state = Load::Idle; } } Some(i) }
    /// La de un elemento, contando desde su documento.
    pub fn of(&mut self, d: &Dom, n: Id) -> Option<usize> { let r = img_src(d, n); match d.site_of(n) { Some(s) if !r.is_empty() && !r.starts_with(b"blob:") => { let u = net::link(&s.base, r, s.cs, false); self.id(u.as_bytes()) } _ => self.id(r) } }
    pub fn id(&mut self, r: &[u8]) -> Option<usize> {
        if r.is_empty() { return None; } let h = exact(r);
        let i = match self.ix.get(&h) {
            Some(&i) => i,
            None => { let url = if r.starts_with(b"blob:") { r.text() } else { net::link(&self.base, r, self.cs, false) }; let i = if url.is_empty() { NONE } else { let v = &mut self.v; *self.ix.entry(exact(url.as_bytes())).or_insert_with(|| { v.push(Image { url, ..Default::default() }); v.len() as u32 - 1 }) }; self.ix.insert(h, i); i }
        };
        (i != NONE).then_some(i as usize)
    }
    pub fn bytes(&self) -> usize { self.v.iter().map(|i| i.url.len() + i.bytes.len() + i.cache.iter().map(|b| b.px.len() * 4).sum::<usize>()).sum() }
    /// Suelta lo ya dibujable; se vuelve a sacar al pintar.
    pub fn shed(&mut self) { for i in &mut self.v { i.cache = vec![]; } }
    pub fn get_of(&mut self, d: &Dom, n: Id) -> Option<&mut Image> { let i = self.of(d, n)?; Some(&mut self.v[i]) }
    pub fn get(&mut self, r: &[u8]) -> Option<&mut Image> { let i = self.id(r)?; Some(&mut self.v[i]) }
}
pub fn img_src(d: &Dom, n: Id) -> &[u8] {
    let s = d.attr(n, a!("src"));
    if s.is_empty() || istarts(s, b"data:") { for k in [a!("data-src"), a!("data-original"), a!("data-lazy-src")] { let v = d.attr(n, k); if !v.is_empty() { return v; } } }   // carga diferida que haría JS
    if s.is_empty() { let v = d.attr(n, a!("srcset")).trim_ascii(); return &v[..v.iter().position(|&c| c == b' ' || c == b',').unwrap_or(v.len())]; }
    s
}

/// Estado de un control de formulario.
#[derive(Default)]
pub struct Ctl { pub value: String, /** de dónde a dónde está seleccionado lo escrito, en letras de JavaScript */ pub at: [u32; 2], pub checked: bool, /** cuántos archivos ha elegido */ pub sel: usize, /** las opciones elegidas de una lista, si alguien ha elegido (`choose`) */ many: Vec<Id>, /** la han dejado sin ninguna: cuántas tenía entonces, y una más */ bare: usize, /** ya lo ha tocado alguien: cambiar el atributo no lo cambia */ pub dirty: bool }
impl Ctl { fn state(&self) -> State { (self.value.clone(), self.checked, self.sel, self.many.clone()) } }
type State = (String, bool, usize, Vec<Id>);
/// Las opciones elegidas de la lista `n`, en su orden. `c`: su control, si lo tiene.
pub fn chosen(d: &Dom, c: Option<&Ctl>, n: Id) -> Vec<Id> {
    let l = d.options(n); let c = c.filter(|c| c.dirty); let r: Vec<Id> = c.map_or(vec![], |c| l.iter().copied().filter(|o| c.many.contains(o)).collect()); if !r.is_empty() || c.is_some_and(|c| c.bare == l.len() + 1) { return r; }
    let mut r: Vec<Id> = l.iter().copied().filter(|&o| d.has(o, a!("selected"))).collect(); if !d.has(n, a!("multiple")) && r.len() > 1 { r.drain(..r.len() - 1); } if r.is_empty() && !d.listy(n) { r.extend(l.iter().find(|&&o| !d.has(o, a!("disabled"))).or(l.first())); } r
}
/// Una fecha o un color solo pueden tener su forma: lo demás es como no poner nada.
fn tidy(d: &Dom, n: Id, s: String) -> String { let t = atom(d.attr(n, a!("type"))); if let Some(k) = crate::dates::kind(t) { return crate::dates::read(k, &s).map_or(String::new(), |w| w.iso(k)); } if is!(t, "color") { return if s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|c| c.is_ascii_hexdigit()) { s.to_ascii_lowercase() } else { "#000000".into() }; } s }
fn ctl_of(d: &Dom, n: Id) -> Ctl {
    let mut c = Ctl::default(); if d.picks(n) { return c; }   // los archivos los elige la persona, no la página
    sw!(d.n[n].tag;
        "textarea" => c.value = d.text_of(n).text(),
        "select" => {},
        _ => { c.checked = d.has(n, a!("checked")); c.value = match d.attr_opt(n, a!("value")) { Some(v) => v.text(), None => sw!(atom(d.attr(n, a!("type"))); "submit" => crate::say::say("Enviar"), "reset" => crate::say::say("Restablecer"), _ => "".into()).into() }; if dial::is(d, n) { c.value = dial::Dial::of(d, n).clean(&c.value); } else { c.value = tidy(d, n, std::mem::take(&mut c.value)); } });
    c
}

pub type Set = HashSet<Id, BuildHasherDefault<IdHash>>;
/// Una hoja escrita regla a regla. `raw`: el texto entero, sin partir todavía.
pub struct Own { pub l: Vec<Box<str>>, pub raw: bool }
impl Own { fn text(&self) -> Vec<u8> { self.l.join("\n").into_bytes() } }
/// Las hojas sin etiqueta se numeran a partir de aquí.
pub const HIGH: Id = 1 << 31;
pub struct Page {
    pub url: String, pub base: String, pub title: String, /** qué foto es su icono, ya mandado, y cuándo se miró */ pub icon: (u32, Option<Instant>), pub dom: Dom, pub sheets: Vec<Sheet>, pub im: Images, pub ctls: Map<Id, Ctl>, /** lo que la página le reprocha a cada control (`setCustomValidity`) */ pub scold: Map<Id, String>, /** cuántos estaban usados y mal la última vez */ pub judged: (usize, usize), /** cuántas cosas escritas por la persona tiene aún que ver el JavaScript */ pub owed: u32, /** controles que ha tocado la persona y cómo estaban */ typed: Map<Id, State>, /** lo que ha escrito para entrar */ pub login: Option<Box<crate::app::Typed>>,
    /// CSS de extensiones y del bloqueador, clases e identificadores que oculta, y elementos cuya descarga se bloqueó.
    pub injected: Vec<u8>, pub hide: Vec<Atom>, /** lo que dicen las listas de esta página */ pub rules: Veil, /** cuánto de `injected` no es del bloqueador, y versión del árbol con la que se calculó lo suyo */ pub own_css: usize, pub hide_ver: u32, pub gone: Set, pub blocked: usize, pub filter: bool,
    pub sty: Styles, memo: css::Parsed, /** letras que trae */ pub webs: Webs, nsty: usize, /** transiciones y animaciones, y su reloj: el de verdad o, en las pruebas, uno fijo */ pub moves: Moves, born: Instant, pub clock: Option<f64>, /** elementos a los que un script solo ha cambiado el atributo `style`, y los que hay que volver a calcular por otros cambios */ soft: Vec<Id>, /** lo que se ha quitado del documento desde la última vez */ went: Vec<Id>, /** estilos que dejó el último paso de una animación, y de qué elementos */ tail: Option<(Vec<Id>, usize, usize)>, pub lay: Lay, pub env: Env, pub style_dirty: bool, pub layout_dirty: bool, /** hay algo nuevo que pintar */ pub fresh: bool, /** de qué pestaña es y qué número de página, para lo que se pide sin soltar el turno */ pub tag: (u32, u32), pub alive: Arc<AtomicBool>,
    /// Extensión de la que es esta página, máquinas de JavaScript de las extensiones que entran en ella, lo de las que esperan a que otra acabe, y elemento con el foco.
    pub ext: Option<Rc<Extension>>, pub worlds: Vec<World>, /** los trabajadores que ha contratado la página */ pub crew: Vec<Option<Box<Vm>>>, pub lent: Vec<js::web::Shared>, pub active: Id,
    /// JavaScript de la página, lo que ha escrito en la consola, dónde está el desplazamiento y lo guardado por el sitio.
    pub js: Option<Box<Vm>>, pub log: Vec<String>, /** viene de internet, no de este equipo ni de la red de casa */ pub public: bool, /** lo que se prohíbe a sí misma */ pub csp: Arc<Csp>, pub scroll: (f32, f32), /** lo desplazado dentro de cada elemento con barra propia */ pub rolled: Map<Id, [f32; 2]>, pub store: Rc<RefCell<js::dom::Store>>, pub jar: net::Jar,
    /// Hay que volver a mirar los `<style>` y `<link>`; reglas añadidas a mano a cada uno; atributos que miran las hojas; versión del árbol con los controles al día.
    pub sheets_dirty: bool, pub cs: Charset, running: bool, /** la persona ha hecho algo en ella: ya puede sonar sola */ pub acted: bool, /** hojas cambiadas regla a regla desde un script, enteras */ pub extra: Map<Id, Own>, /** cuándo cambió cada hoja por última vez */ pub stamps: Map<Id, u32>, stamp: u32, /** hojas sin etiqueta puestas desde un script, y en qué árbol */ pub adopted: Vec<(Id, Id)>, /** hojas apagadas con `disabled` */ pub off: Set, seen: Map<Atom, bool>, seen_len: usize, ver: u32,
    /// Lo que quiere en sus marcos, según se lo ha dicho a la ventana, y versión del árbol con la que se miró; dónde están, cuáles se ven, y de qué color se pinta el hueco. Quién la contiene a ella, si va dentro de otra, y el color que tiene detrás.
    pub nest: Map<Id, crate::wire::Inner>, /** marcos de este mismo sitio que aún no han cargado: la página no está cargada hasta que lo estén */ pub due: Set, /** marcos a los que se ha llevado a un sitio que no es el que pone en su `src` */ pub led: Set, /** marcos que llevan algo que esta página no puede ver, aunque su dirección sea de la casa */ pub far: Set, pub nest_ver: u32, pub spots: Vec<crate::wire::Spot>, pub holes: Set, pub hole: u32, pub kin: Option<crate::wire::Kin>, pub back: u32,
    /// Lo que ha seleccionado la persona, y lo que está buscando.
    pub sel: Option<crate::marks::Sel>, /** dónde va el cursor de escribir, si se escribe en la propia página: x, y y alto */ pub caret: Option<[f32; 3]>, /** cuántas veces ha cambiado lo seleccionado */ pub stir: u32, /** qué selección de los guiones se está enseñando */ pub(crate) pick_seen: u32, pub seek: crate::marks::Seek, /** si lo que enseña es un PDF */ pub pdf: Option<Box<crate::pdf::view::View>>,
}
/// Memoria que puede usar cada JavaScript de una extensión: la mitad que una página.
const EXT_MEM: usize = js::MEM / 2;
pub use crate::wire::{Inject, Veil};
/// El JavaScript de una extensión dentro de una página: no comparte con ella más que el árbol.
/// Los números de máquina a partir de este son de trabajadores.
pub const CREW: u32 = 1 << 16;
pub struct World { pub ext: Rc<Extension>, pub js: Option<Box<Vm>>, pub log: Vec<String> }
impl Drop for Page { fn drop(&mut self) { self.alive.store(false, Ordering::Relaxed); } }
impl Page {
    pub fn new(url: &str, src: Vec<u8>, env: Env) -> Page {
        let r = html::parse(src, url); let ver = r.dom.ver; let mut p = Page { url: url.into(), scold: Map::default(), judged: (0, 0), owed: 0, im: Images { base: r.base.clone(), ..Default::default() }, base: r.base, title: r.title, dom: r.dom, sheets: r.sheets, ctls: Map::default(), typed: Map::default(), login: None, icon: (NONE, None), injected: vec![], hide: vec![], rules: Veil::default(), own_css: 0, hide_ver: 0, gone: Set::default(), blocked: 0, filter: false, sty: Styles::default(), memo: Default::default(), webs: Webs::default(), nsty: 0, moves: Moves::default(), born: Instant::now(), clock: None, soft: vec![], went: vec![], tail: None, lay: Lay::default(), env, style_dirty: true, layout_dirty: true, fresh: true, tag: (0, 0), alive: Arc::new(AtomicBool::new(true)),
            sel: None, caret: None, stir: 0, pick_seen: 0, seek: Default::default(), pdf: None, ext: None, worlds: vec![], crew: vec![], lent: vec![], active: NONE, js: None, log: vec![], public: false, csp: Default::default(), scroll: (0., 0.), rolled: Map::default(), store: Rc::default(), jar: Default::default(), sheets_dirty: false, cs: UTF8, running: false, acted: false, extra: Map::default(), stamps: Map::default(), stamp: 0, adopted: vec![], off: Set::default(), seen: Map::default(), seen_len: 0, ver, nest: Map::default(), due: Set::default(), led: Set::default(), far: Set::default(), nest_ver: !ver, spots: vec![], holes: Set::default(), hole: 0xFF00_0000, kin: None, back: 0xFFFF_FFFF }; p.controls(); p.aim(); p
    }
    /// En qué estaba escrita: cambia lo que preguntan sus enlaces y cómo se leen sus guiones, sus hojas y lo que manda.
    pub fn written(&mut self, cs: Charset) { if cs == UTF8 { return; } self.cs = cs; self.im.cs = cs; for s in &mut self.sheets { if !s.url.is_empty() && !s.asked { s.url = net::link(&self.base, self.dom.attr(s.node, a!("href")), cs, false); } } }
    /// Dirección, base, codificación y normas del documento `d`.
    pub fn url_of(&self, d: Id) -> &str { self.dom.site(d).map_or(&self.url, |s| &s.url) }
    pub fn base_of(&self, d: Id) -> &str { self.dom.site(d).map_or(&self.base, |s| &s.base) }
    pub fn cs_of(&self, d: Id) -> Charset { self.dom.site(d).map_or(self.cs, |s| s.cs) }
    pub fn csp_of(&self, d: Id) -> &Arc<Csp> { self.dom.site(d).map_or(&self.csp, |s| &s.csp) }
    /// Lo mismo que `link`, contando desde el documento del nodo `n`.
    pub fn link_of(&self, n: Id, r: &[u8]) -> String { match self.dom.site_of(n) { Some(s) => net::link(&s.base, r, s.cs, false), None => self.link(r) } }
    /// A dónde lleva lo que pone en un `href` o un `src`.
    pub fn link(&self, r: &[u8]) -> String { net::link(&self.base, r, self.cs, false) }
    /// Aplica lo que la web se prohíbe a sí misma, por la cabecera y por los `<meta>`.
    /// límite: un `<meta>` vale para toda la página, también para lo que tenga por delante, y los atributos `style` no se miran.
    pub fn confine(&mut self, url: &str, head: &str) {
        let mut c = Csp::new(url); c.add(head, false); let d = &self.dom; for n in d.all(d.head).filter(|&n| is!(d.n[n].tag, "meta") && ieq(d.attr(n, a!("http-equiv")), b"content-security-policy")) { c.add(&d.attr(n, a!("content")).text(), true); }
        if c.none() { return; } if !c.runs() { c.add("script-src 'none'", false); } if self.base != self.url && !c.url("base-uri", &self.base, false) { self.base = self.url.clone(); self.im.base = self.url.clone(); self.sheets.clear(); } self.csp = Arc::new(c); self.sync_sheets();
    }
    pub fn note(&mut self, s: String) { if self.log.len() < 1000 { self.log.push(s); } }
    /// Crea el estado de los controles que aún no lo tengan.
    fn controls(&mut self) { let l: Vec<Id> = self.dom.page().filter(|&n| is!(self.dom.n[n].tag, "input" | "textarea" | "select") && !self.ctls.contains_key(&n)).collect(); for n in l { self.ctl(n); } self.ver = self.dom.ver; }
    /// Recalcula solo lo que esté sucio; dice si ha cambiado algo.
    pub fn update(&mut self) -> bool {
        // Lo que depende de lo que mide un contenedor no se sabe hasta colocar la página: se mira y, si ha cambiado, se repite lo de dentro.
        let mut did = self.refresh(); if did && !self.ctls.is_empty() && self.memo.picky() && crate::check::judge(self) { self.style_dirty = true; did |= self.refresh(); } if did && self.memo.boxed() { for _ in 0..4 {   // límite: cuatro contenedores uno dentro de otro; los de más adentro se ajustan en la vuelta siguiente
            let mut l = vec![]; for (n, o) in self.sty.of.iter().enumerate() { let Some(s) = self.sty.v.get(o[0] as usize).filter(|s| s.cont > 0) else { continue }; let n = n as Id; let Some(b) = self.lay.box_of(n) else { continue }; let b = &self.lay.b[b]; let w = [b.w - b.bd[1] - b.bd[3] - b.p[1] - b.p[3], b.h - b.bd[0] - b.bd[2] - b.p[0] - b.p[2]]; if self.memo.wide.insert(n, w).is_none_or(|q| (0..s.cont as usize).any(|i| (q[i] - w[i]).abs() > 0.5)) { l.push(n); } }
            if l.is_empty() { break; } self.soft.extend(l); self.refresh();
        } } did
    }
    fn refresh(&mut self) -> bool {
        self.point(2, self.active);
        if self.sheets_dirty || self.dom.shut { self.sync_sheets(); } let mut l = std::mem::take(&mut self.soft); if self.style_dirty { self.went.clear(); } else if !l.is_empty() || !self.went.is_empty() { self.fresh_nodes(); for n in &mut l { if let Some(h) = self.dom.owner(*n) { *n = h; } } l.sort_unstable(); l.dedup(); l.retain(|&n| self.dom.attached(n)); self.patch(&l, false); } if !self.style_dirty && !self.layout_dirty { self.follow(); return false; } if self.ver != self.dom.ver { self.controls(); }
        self.tick(); if self.style_dirty {
            let (key, old) = (self.memo.key, std::mem::take(&mut self.sty)); self.lay = Lay::default(); self.tail = None; let new = self.fresh_nodes();
            self.styles(); let env = self.local(); let was = |n: Id, k: usize| old.of.get(n as usize).map(|o| o[k]).filter(|&i| i != NONE && !new.contains_key(&n)).map(|i| (&old.v[i as usize], &old.strs));
            let again = self.moves.sync(&env, &self.dom, &self.sty, &self.memo, if key == self.memo.key { Some(&was) } else { None }, None); drop(old);   // al llegar una hoja nueva, o cambiar la ventana, nada va poco a poco
            if !again.is_empty() && css::redo(&self.dom, &self.hide, &self.base, self.env, &mut self.memo, &self.webs, &mut self.sty, &mut self.moves, &again).is_none() { self.styles(); }
            if !self.has_js() && !self.running && !self.memo.boxed() && !self.memo.alive() && self.moves.none() { self.memo = Default::default(); self.sty.forget_vars(); } self.nsty = self.sty.v.len(); self.style_dirty = false;
        }
        self.lay = Lay::default(); let env = self.local(); self.lay = layout::layout(&self.dom, &mut self.sty, self.nsty, &mut self.im, &self.ctls, &self.gone, env); self.lay.roll(&self.sty.v, &mut self.rolled); self.place(&env); self.layout_dirty = false; self.fresh = true; self.replaced(); true
    }
    /// Desplaza lo de dentro de un elemento hasta ahí; lo que no sea un número se queda como está. Dice si se ha movido.
    pub fn roll(&mut self, n: Id, to: [f32; 2]) -> bool {
        let was = self.rolled.get(&n).copied().unwrap_or_default(); let to = [0, 1].map(|i| if to[i].is_nan() { was[i] } else { to[i] }); if to == was || !self.lay.box_of(n).is_some_and(|b| self.sty.v[self.lay.b[b].st as usize].clip) { return false; }
        self.rolled.insert(n, to); self.lay.roll(&self.sty.v, &mut self.rolled); let did = self.rolled.get(&n).copied().unwrap_or_default() != was; self.fresh |= did; if did && self.caret.is_some() { self.recaret(); } did
    }
    /// Lo mismo, a mano: solo hacia donde la página deja. Mueve el primero de esos elementos que pueda.
    pub fn nudge(&mut self, l: &[Id], by: [f32; 2]) -> Option<Id> { l.iter().copied().find(|&n| self.lay.box_of(n).and_then(|b| self.lay.rolls.get(&b)).copied().is_some_and(|r| self.roll(n, [0, 1].map(|i| if r.can[i] { r.at[i] + by[i] } else { r.at[i] })))) }
    fn styles(&mut self) { self.sty = css::compute(&self.dom, &self.sheets, &self.injected, &self.hide, &self.base, self.env, &mut self.memo, &mut self.webs, &mut self.moves); }
    fn local(&self) -> Env { Env { rem: self.sty.rem, ..self.env } }
    /// Pone lo animado en las cajas de lo que se ve, y un poco más.
    fn place(&mut self, env: &Env) -> Option<[f32; 2]> { let y = self.scroll.1; self.moves.place(env, &self.sty, &mut self.lay, if env.paper { crate::moves::FULL } else { [y - 100., y + env.vh + 100.] }) }
    /// La coloca de otra manera mientras dura `f`, y la deja como estaba. Lo que se mueve ya ha acabado de moverse, y no hay nada seleccionado. Nada, si algo ha fallado.
    pub fn on_paper<T>(&mut self, env: Env, f: impl FnOnce(&mut Page) -> T) -> Option<T> {
        self.update(); let was = (self.env, std::mem::take(&mut self.moves), self.clock, self.rolled.clone(), self.sel.take(), std::mem::take(&mut self.seek));
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| { (self.env, self.clock, self.style_dirty) = (env, Some(0.), true); self.update(); if !self.moves.none() { (self.clock, self.style_dirty) = (Some(1e10), true); self.update(); } f(self) })).ok();
        (self.env, self.moves, self.clock, self.rolled, self.sel, self.seek) = was; self.im.shed(); self.style_dirty = true; self.update(); r
    }
    pub fn tick(&mut self) { self.moves.now = self.clock.unwrap_or_else(|| self.born.elapsed().as_secs_f64() * 1000.); }
    /// Pone al día los números de orden y olvida lo que se sabía de los que han pasado de un nodo a otro.
    fn fresh_nodes(&mut self) -> Map<Id, ()> {
        self.dom.fix(); let new: Map<Id, ()> = std::mem::take(&mut self.dom.reborn).into_iter().map(|n| (n, ())).collect(); self.dom.tops.retain(|t| !new.contains_key(&t.0)); if new.contains_key(&self.dom.full) { self.dom.full = NONE; } for n in new.keys() { self.dom.used.remove(n); self.scold.remove(n); self.moves.forget(*n); self.rolled.remove(n); if let Some(o) = self.sty.of.get_mut(*n as usize) { *o = [NONE; 4]; } } new
    }
    /// Han entrado (o, si `out`, han salido) esos nodos en `par`, entre `prev` y `next`. Solo se vuelve a calcular lo que puede haber cambiado.
    pub fn moved(&mut self, par: Id, l: &[Id], prev: Id, next: Id, out: bool) {
        if out && !self.dom.tops.is_empty() { let d = &self.dom; let l: Vec<(Id, u8)> = d.tops.iter().copied().filter(|t| d.attached(t.0)).collect(); self.dom.tops = l; if self.dom.full != NONE && !self.dom.attached(self.dom.full) { self.dom.full = NONE; } }
        self.layout_dirty = true; if self.style_dirty { return; } if let Some(h) = self.dom.slotting(par, l) { self.soft.push(h); } if self.soft.len() + l.len() > 2000 || !self.memo.moved(&self.dom, par, l, prev, next, &mut self.soft) { self.style_dirty = true; } else if out { self.went.extend(l); } else { self.soft.extend(l); }
    }
    /// Pone o quita un elemento de lo que va por encima de todo.
    pub fn raise(&mut self, n: Id, kind: u8, on: bool) { let l = &mut self.dom.tops; l.retain(|t| t != &(n, kind)); if on { l.push((n, kind)); } self.changed(n, a!("nav-top"), &[]); self.redo(n); }
    /// Hay que volver a mirar ese elemento y todo lo que se ve dentro.
    pub fn redo(&mut self, n: Id) { self.layout_dirty = true; if !self.style_dirty { self.soft.push(n); } }
    /// Ha cambiado el atributo `k`, que alguna regla mira. `was`: las clases y el identificador de antes.
    pub fn changed(&mut self, n: Id, k: Atom, was: &[Atom]) {
        let named = is!(k, "class" | "id"); self.layout_dirty |= !named; if self.style_dirty { return; } let now: Vec<Atom> = self.dom.classes(n).iter().copied().chain([self.dom.n[n].id]).collect(); let mut l = vec![k]; if named { l.extend(now.iter().filter(|a| !was.contains(a)).chain(was.iter().filter(|a| !now.contains(a)))); }
        if self.soft.len() > 2000 || !self.memo.changed(&self.dom, n, &l, &mut self.soft) { self.style_dirty = true; }
    }
    /// Vuelve a calcular unos pocos elementos y lo que cuelga de ellos. `run`: porque se están moviendo, no porque haya cambiado algo.
    fn patch(&mut self, l: &[Id], run: bool) {
        if self.sty.heavy() { self.style_dirty = true; return; } if !run { self.tick(); } let start = self.sty.v.len(); let tail = self.tail.take(); let env = self.local(); let mut again = vec![];
        let mut gone = vec![]; for r in std::mem::take(&mut self.went) { if self.dom.attached(r) { continue; } for x in std::iter::once(r).chain(self.dom.every(r)) { if let Some(o) = self.sty.of.get_mut(x as usize).filter(|o| o[0] != NONE) { gone.push((x, std::mem::replace(o, [NONE; 4]))); } } }
        let mut was = match css::redo(&self.dom, &self.hide, &self.base, self.env, &mut self.memo, &self.webs, &mut self.sty, &mut self.moves, l) { Some(w) => w, None => { self.style_dirty = true; return; } }; was.extend(gone);
        if !run { let old = |n: Id, k: usize| was.get(&n).map(|o| o[k]).filter(|&i| i != NONE).map(|i| (&self.sty.v[i as usize], &self.sty.strs)); again = self.moves.sync(&env, &self.dom, &self.sty, &self.memo, Some(&old), Some(&was)); }
        if !again.is_empty() { let Some(w) = css::redo(&self.dom, &self.hide, &self.base, self.env, &mut self.memo, &self.webs, &mut self.sty, &mut self.moves, &again) else { self.style_dirty = true; return }; for (n, o) in w { was.entry(n).or_insert(o); } }
        let mut same = !self.layout_dirty && css::same(&self.sty, &was); let mut l2 = vec![];
        if same { for (i, k) in self.lay.b.0.iter_mut().enumerate().filter(|(_, k)| !k.anon) { if let Some(o) = was.get(&k.node) { match o.iter().position(|&s| s == k.st && s != NONE) { Some(j) => k.st = self.sty.of[k.node as usize][j], None => same = false } if k.ty != layout::Ty::Text { l2.push(i as Id); } } } }
        if run {   // lo del paso anterior ya no lo usa nadie
            let mut at = start; if !same { self.cut(self.nsty, start, &was); at = self.nsty; } if let Some((_, a, b)) = tail.filter(|t| t.0 == l && t.2 == at) { self.cut(a, b, &was); at = a; } self.tail = Some((l.to_vec(), at, self.sty.v.len()));
        }
        self.nsty = self.sty.v.len(); if !same { self.layout_dirty = true; return; } for b in l2 { self.lay.still(&env, &self.sty, b); } self.place(&env); self.fresh |= !run;
    }
    /// Quita los estilos de `a` a `b`, que solo usaban cajas que se van a rehacer.
    fn cut(&mut self, a: usize, b: usize, was: &Map<Id, css::Four>) { let f = |s: &mut u32| if *s != NONE && *s >= b as u32 { *s -= (b - a) as u32; }; for &n in was.keys() { self.sty.of[n as usize].iter_mut().for_each(f); } self.lay.b.0.iter_mut().for_each(|k| f(&mut k.st)); self.sty.v.drain(a..b); }
    /// Cuánto falta para que haya que mover algo.
    pub fn due(&mut self) -> Option<Duration> { if self.moves.none() && self.moves.news.is_empty() { return None; } self.tick(); if self.moves.news.is_empty() { self.moves.next().map(|m| Duration::from_secs_f64(m.min(1e7) / 1000.)) } else { Some(Duration::ZERO) } }
    /// Da un paso a lo que se mueve. Devuelve entre qué alturas de la página hay que repintar.
    pub fn animate(&mut self) -> Option<[f32; 2]> {
        self.update(); self.tick(); let env = self.local(); let l = self.moves.step(&env); let mut rows = None; if !l.is_empty() {
            for &n in &l { if let Some(b) = self.dom.way(n).find_map(|p| self.lay.box_of(p)) { rows = join(rows, Some(self.lay.rows(&self.sty.v, b, true, self.sty.halo))); } }
            self.patch(&l, true); if self.stale() { self.update(); return Some(FULL); }
        } join(rows, self.place(&env))
    }
    /// Un script ha cambiado el atributo `style` de un elemento, y nada más.
    pub fn restyle(&mut self, n: Id) { if self.memo.styled || self.soft.len() > 500 { self.style_dirty = true; } else { self.soft.push(n); } }
    /// Ancho que ocuparía si nada la limitara. Hay que maquetarla después.
    pub fn natural(&mut self) -> f32 { self.layout_dirty = true; let env = Env { rem: self.sty.rem, ..self.env }; layout::natural(&self.dom, &mut self.sty, self.nsty, &mut self.im, &self.ctls, &self.gone, env) }
    /// El ratón (0), la pulsación (1) o el foco (2) están ahora en `n`: recalcula solo lo que cambie por eso. Dice si hay algo nuevo que pintar.
    pub fn point(&mut self, k: usize, n: Id) -> bool {
        let was = std::mem::replace(&mut self.dom.point[k], n); if was == n || self.style_dirty || self.sheets_dirty { return false; } let l = self.memo.touched(&self.dom, k, was, n); if l.is_empty() { return false; }
        self.patch(&l, false); true
    }
    /// Pone al día la lista de reproductores. ¿Hay alguno?
    pub fn avs(&mut self) -> bool { if self.dom.av.is_empty() && self.im.av.is_empty() { return false; } for n in std::mem::take(&mut self.dom.av) { let mut m = Player::new(); m.muted = self.dom.has(n, a!("muted")); self.im.av.insert(n, m); } let d = &self.dom; self.im.av.retain(|&n, _| is!(d.n[n].tag, "video" | "audio")); !self.im.av.is_empty() }
    pub fn player(&mut self, n: Id) -> &mut Player { self.avs(); self.im.av.entry(n).or_insert_with(Player::new) }
    /// Qué archivo pone un `<video>`: el suyo o el primero de sus `<source>` que se sepa leer (error: hay, pero ninguno vale).
    pub fn av_src(&self, n: Id) -> Option<Result<String, ()>> {
        let d = &self.dom; let to = |k: Id| d.attr_opt(k, a!("src")).map(|s| s.trim_ascii()).filter(|s| !s.is_empty()).map(|s| if s.starts_with(b"blob:") { s.text() } else { self.link(s) }); if let Some(u) = to(n) { return Some(Ok(u)); }
        let l: Vec<Id> = d.kids(n).filter(|&k| is!(d.n[k].tag, "source") && d.has(k, a!("src"))).collect(); if l.is_empty() { return None; } Some(l.into_iter().find(|&k| { let t = d.attr(k, a!("type")); t.is_empty() || crate::media::can(&t.text(), false) > 0 }).and_then(to).ok_or(()))
    }
    /// En segundo plano solo queda el DOM.
    pub fn sleep(&mut self) { self.moves.sleep(); self.tail = None; self.soft.clear(); self.went.clear(); self.sty = Styles::default(); self.lay = Lay::default(); self.memo = Default::default(); self.webs = Webs::default(); self.im.shed(); self.style_dirty = true; }
    pub fn css_var(&self, n: Id, name: &str) -> String { self.sty.var(&self.memo, self.sty.of.get(n as usize).map_or(NONE, |x| x[0]), name) }
    pub fn stale(&self) -> bool { self.style_dirty || self.layout_dirty || self.sheets_dirty || !self.soft.is_empty() || !self.went.is_empty() || self.pick_seen != self.dom.pick_ver }
    pub fn dirty(&self) -> bool { self.stale() || self.fresh || self.dom.point[2] != self.active }
    /// Cambia la dirección sin cargar nada: `history.pushState` y las almohadillas.
    pub fn set_url(&mut self, u: &str) { if self.base == self.url { self.base = u.into(); } self.url = u.into(); self.aim(); }
    pub fn knows(&self, op: u8) -> bool { self.memo.minds(op) }
    /// El elemento al que apunta la dirección, para `:target`.
    fn aim(&mut self) { let g = self.url.split_once('#').map_or(0, |(_, h)| if h.is_empty() { 0 } else { crate::util::exact(&net::unpct(h.as_bytes())) }); if self.dom.goal != g { self.dom.goal = g; self.style_dirty |= self.memo.minds(b't'); } }
    pub fn memo_bytes(&self) -> usize { self.memo.bytes() + self.sty.bytes() + self.lay.bytes() }

    // ---------- formularios ----------
    pub fn ctl(&mut self, n: Id) -> &mut Ctl { let d = &mut self.dom; self.ctls.entry(n).or_insert_with(|| { let c = ctl_of(d, n); if c.checked { d.n[n].fl |= ON; } c }) }
    /// Lo que hay escrito en un campo. Si pasa de vacío a lleno, o al revés, puede cambiar su aspecto.
    pub fn write(&mut self, n: Id, mut s: String) { if dial::is(&self.dom, n) { s = dial::Dial::of(&self.dom, n).clean(&s); let c = self.ctl(n); if c.value != s { c.value = s; self.fresh = true; } return; } if is!(self.dom.n[n].tag, "input") { s = tidy(&self.dom, n, s); } let (c, on) = (self.ctl(n), !s.is_empty()); if c.value != s { c.at = [s.encode_utf16().count() as u32; 2]; c.value = s; self.layout_dirty = true; } let f = &mut self.dom.n[n].fl; if (*f & html::FULL != 0) != on { *f ^= html::FULL; self.style_dirty = true; } }
    pub fn check(&mut self, n: Id, on: bool) { self.ctl(n).checked = on; let f = &mut self.dom.n[n].fl; if on { *f |= ON; } else { *f &= !ON; } self.style_dirty = true; }
    pub fn ticks(&self, n: Id) -> Vec<Id> { chosen(&self.dom, self.ctls.get(&n), n) }
    /// Deja elegidas esas opciones de la lista `n`, y ninguna más.
    pub fn choose(&mut self, n: Id, l: Vec<Id>) {
        let all = self.dom.options(n); let mut new = vec![]; let was = self.ticks(n); for &o in &all { let f = &mut self.dom.n[o].fl; if l.contains(&o) { *f |= ON; } else { *f &= !ON; } if l.contains(&o) != was.contains(&o) { new.push(o); } }
        self.dom.n[n].fl |= ON; let c = self.ctl(n); c.bare = if l.is_empty() { all.len() + 1 } else { 0 }; c.many = l; c.dirty = true; self.layout_dirty = true; if self.dom.listy(n) { for o in new { self.restyle(o); } }
    }
    /// La persona va a cambiar este control: se apunta cómo estaba.
    pub fn touch(&mut self, n: Id) { let was = self.ctl(n).state(); self.typed.entry(n).or_insert(was); }
    /// Un clic en una casilla o en una etiqueta puede cambiar cualquiera de ellas.
    pub fn touch_boxes(&mut self, n: Id) {
        let d = &self.dom; let bx = |n: Id| is!(d.n[n].tag, "input") && is!(atom(d.attr(n, a!("type"))), "checkbox" | "radio"); if n == NONE || !d.way(n).any(|k| is!(d.n[k].tag, "label") || bx(k)) { return; } let l: Vec<Id> = self.ctls.keys().copied().filter(|&n| d.attached(n) && bx(n)).collect(); for n in l { self.touch(n); }
    }
    /// Lo que ha escrito la persona, con el cursor donde lo ha dejado.
    pub fn put(&mut self, n: Id, s: String, at: [u32; 2]) { self.write(n, s); let c = self.ctl(n); c.dirty = true; c.at = at; self.owed = self.owed.saturating_sub(1); }
    pub fn by_hand(&self, n: Id) -> bool { self.typed.contains_key(&n) }
    /// ¿Hay algo escrito o marcado a mano que se perdería?
    pub fn unsaved(&self) -> bool { self.typed.iter().any(|(&n, was)| self.dom.attached(n) && self.ctls.get(&n).is_some_and(|c| c.state() != *was)) }
    /// Marca un botón de radio y suelta los demás de su grupo. Devuelve el que estaba marcado.
    pub fn pick_radio(&mut self, n: Id) -> Id {
        let d = &self.dom; let (nm, f) = (d.attr(n, a!("name")), js::dom::form(d, n)); let l: Vec<Id> = d.all(d.tree(n)).filter(|&k| k != n && is!(d.n[k].tag, "input") && !nm.is_empty() && d.attr(k, a!("name")) == nm && ieq(d.attr(k, a!("type")), b"radio") && js::dom::form(d, k) == f).collect(); let mut was = if self.ctl(n).checked { n } else { NONE };
        for k in l { if self.ctl(k).checked { was = k; self.check(k, false); } } self.check(n, true); was
    }
    /// Con qué letras se manda: las que pida el formulario o, si no, las de la página.
    pub fn form_set(&self, form: Id) -> Charset { self.dom.attr(form, a!("accept-charset")).text().split_ascii_whitespace().find_map(Charset::of).unwrap_or(self.cs_of(self.dom.doc_of(form))).out() }
    /// Lo que envía un formulario, en orden; `by` es el botón pulsado. Si es de archivos, también el campo: lo que hay en ellos lo sabe el JavaScript.
    pub fn form_data(&mut self, form: Id, by: Id) -> Vec<(String, String, Id)> {
        let l: Vec<Id> = self.dom.all(self.dom.tree(form)).filter(|&c| (is!(self.dom.n[c].tag, "input" | "textarea" | "select" | "button") || self.given(c)) && js::dom::form(&self.dom, c) == form).collect(); let mut o = vec![];
        for c in l {
            let d = &self.dom; if d.has(c, a!("disabled")) || d.up(c).any(|p| is!(d.n[p].tag, "fieldset") && d.has(p, a!("disabled"))) { continue; } let nm = d.attr(c, a!("name")).text(); if nm.is_empty() { continue; } let (tag, ty, val) = (d.n[c].tag, atom(d.attr(c, a!("type"))), d.attr_opt(c, a!("value")).map(|v| v.text())); let opts = if is!(tag, "select") { self.ticks(c) } else { vec![] }; let own = self.given(c); let k = self.ctl(c); if own { o.push((nm, k.value.clone(), NONE)); continue; }
            sw!(tag;
                "input" => sw!(ty; "checkbox" | "radio" => if k.checked { o.push((nm, val.unwrap_or("on".into()), NONE)); }, "submit" => if c == by { if let Some(v) = val { o.push((nm, v, NONE)); } }, "button" | "image" | "reset" => {}, "file" => o.push((nm, k.value.clone(), c)), "hidden" => { let v = if nm.eq_ignore_ascii_case("_charset_") && val.is_none() { self.form_set(form).name().to_string() } else { k.value.clone() }; o.push((nm, v, NONE)); }, _ => o.push((nm, k.value.clone(), NONE))),
                "textarea" => o.push((nm, k.value.replace('\n', "\r\n"), NONE)), "select" => for p in opts { let d = &self.dom; if d.has(p, a!("disabled")) { continue; } o.push((nm.clone(), d.attr_opt(p, a!("value")).map_or_else(|| d.text_of(p).text().trim().to_string(), |v| v.text()), NONE)); }, _ => if c == by { o.push((nm, val.unwrap_or_default(), NONE)); });
        } o
    }
    /// Un elemento propio de la página que ha dicho qué envía (`setFormValue`).
    fn given(&self, n: Id) -> bool { self.ctls.contains_key(&n) && self.dom.spell(self.dom.n[n].tag).contains('-') }
    pub fn reset(&mut self, form: Id) { let l: Vec<Id> = self.ctls.keys().copied().filter(|&c| js::dom::form(&self.dom, c) == form).collect(); for c in l { self.ctls.remove(&c); self.dom.n[c].fl &= !ON; self.dom.used.remove(&c); self.typed.remove(&c); self.ctl(c); } self.style_dirty = true; }

    // ---------- cambios hechos desde JavaScript ----------
    pub fn retitle(&mut self) { let d = &self.dom; let t = d.all(DOC).find(|&c| is!(d.n[c].tag, "title") && d.n[c].fl & html::SVG == 0); self.title = t.map_or(String::new(), |t| d.text_of(t).text().split_whitespace().collect::<Vec<_>>().join(" ")); }
    /// ¿Puede cambiar el aspecto este atributo? Los de datos, solo si alguna hoja los nombra.
    pub fn matters(&mut self, k: Atom, name: &str) -> bool {
        if name.starts_with("on") { return false; } if !(name.starts_with("data-") || name.starts_with("aria-") || is!(k, "value" | "name" | "title" | "alt" | "for" | "role" | "tabindex" | "content" | "action" | "method")) { return true; }
        let n = self.sheets.iter().map(|s| s.text.len()).sum::<usize>() + self.injected.len(); if n != self.seen_len { self.seen.clear(); self.seen_len = n; } let Page { seen, sheets, injected, .. } = self; *seen.entry(k).or_insert_with(|| { let n = name.as_bytes(); is!(k, "value" | "title" | "for" | "role" | "name") || injected.has(n) || sheets.iter().any(|s| s.text.has(n)) })
    }
    /// Rehace la lista de hojas a partir de los `<style>` y `<link>` que hay ahora, aprovechando las que no han cambiado.
    pub fn sync_sheets(&mut self) {
        (self.sheets_dirty, self.dom.shut) = (false, false); self.style_dirty = true; let mut old: Map<Id, Vec<Sheet>> = Map::default(); for s in std::mem::take(&mut self.sheets) { old.entry(s.node).or_default().push(s); } let l: Vec<Id> = self.dom.page().filter(|&n| is!(self.dom.n[n].tag, "style") || html::is_sheet(&self.dom, n)).collect();
        for n in l {
            let d = &self.dom; if (d.has(n, a!("disabled")) && is!(d.n[n].tag, "link")) || self.off.contains(&n) { continue; } let media = d.attr(n, a!("media")).to_vec(); let was = old.remove(&n).unwrap_or_default(); let own = self.extra.get(&n).map(Own::text);
            if is!(d.n[n].tag, "style") {
                let mut text = own.unwrap_or_else(|| d.text_of(n)); let csp = d.site_of(n).map_or(&self.csp, |s| &s.csp); if !csp.none() && d.n[n].fl & html::MINE == 0 && !self.extra.contains_key(&n) && !csp.inline("style", &d.attr(n, a!("nonce")).text(), &text) { text.clear(); } if let Some(s) = was.last().filter(|s| s.text == text) { if s.media == media { self.sheets.extend(was); continue; } } self.sheets.push(Sheet { node: n, text, media, ready: true, ..Default::default() }); let i = self.sheets.len() - 1; self.imports(i);
            } else {
                let url = self.link_of(n, d.attr(n, a!("href"))); let same = |u: &str| u == url || u.strip_prefix("https:") == url.strip_prefix("http:"); let mut was = was;
                match was.last_mut().filter(|s| same(&s.url) && (s.media == media || !s.text.is_empty())) { Some(s) => { s.media = media; if let Some(t) = own { s.text = t; } self.sheets.extend(was); } None => self.sheets.push(Sheet { node: n, url, media, ..Default::default() }) }
            }
        }
        let mut l: Vec<(Id, Vec<Id>)> = vec![]; let mut at = Map::default(); for &(t, k) in self.adopted.iter().filter(|a| !self.off.contains(&a.1) && self.dom.attached(a.0)) { let i = *at.entry(k).or_insert_with(|| { l.push((k, vec![])); l.len() - 1 }); l[i].1.push(t); }
        for (node, of) in l { if let Some(e) = self.extra.get(&node) { self.sheets.push(Sheet { node, of, text: e.text(), ready: true, ..Default::default() }); } }
    }
    /// El documento de un marco vacío, que se hace la primera vez que un script lo pide.
    /// ¿Va a estar lo de ese marco en esta misma página, a la vista de sus guiones? Solo lo del mismo sitio, y si no se le prohíbe nada.
    pub fn homely(&self, n: Id) -> bool { let d = &self.dom; self.houses(n) && (d.has(n, a!("srcdoc")) || { let o = net::origin(&self.url); o != "null" && o == net::origin(&crate::app::upgrade(&self.url, self.link_of(n, d.attr(n, a!("src"))))) }) }
    /// ¿Lo estaría, si lo que lleva es del mismo sitio?
    pub fn houses(&self, n: Id) -> bool { let d = &self.dom; is!(d.n[n].tag, "iframe") && !d.has(n, a!("sandbox")) && !self.gone.contains(&n) && !self.kin.as_ref().is_some_and(|k| k.opaque) }
    /// ¿Tiene que esperar la página por él para decir que ha cargado? Sin ventana que lo traiga no llegaría nunca.
    pub fn awaits(&self, n: Id) -> bool { crate::wire::link().is_some() && !self.dom.blank(n) && self.homely(n) }
    /// Pone un documento en un marco, con sus guiones y sus estilos. Nada: quita el que hubiera.
    pub fn lodge(slot: &mut Option<Box<Page>>, n: Id, got: Option<(html::Site, Vec<u8>)>) {
        let Some(p) = slot else { return }; p.dom.evict(n); (p.style_dirty, p.layout_dirty, p.sheets_dirty) = (true, true, true);
        let Some((mut s, src)) = got else { p.far.insert(n); Page::js(slot, |v| v.leave_rooms()); return }; p.far.remove(&n); p.due.remove(&n); let g = html::document(&mut p.dom, &src); p.dom.adopt(n, g); let d = &p.dom;
        let mut c = (*s.csp).clone(); for n in d.all(g).filter(|&n| is!(d.n[n].tag, "meta") && ieq(d.attr(n, a!("http-equiv")), b"content-security-policy")) { c.add(&d.attr(n, a!("content")).text(), true); } if !c.runs() { c.add("script-src 'none'", false); } s.csp = Arc::new(c);
        if let Some(b) = d.all(g).find(|&n| is!(d.n[n].tag, "base") && d.has(n, a!("href"))) { let u = net::link(&s.base, d.attr(b, a!("href")), s.cs, false); if !u.is_empty() && s.csp.url("base-uri", &u, false) { s.base = u; } } p.dom.sites.insert(g, s);
        if p.js.is_none() && !p.url.starts_with("about:") && p.dom.all(g).any(|n| is!(p.dom.n[n].tag, "script")) { Page::boot(slot, vec![]); } Page::js(slot, |v| js::web::house(v, g));
    }
    pub fn guest(&mut self, n: Id) -> Id { if let Some(g) = self.dom.guest(n) { return g; } let g = html::document(&mut self.dom, b""); self.dom.adopt(n, g); self.style_dirty = true; self.layout_dirty = true; g }
    /// Una hoja ha cambiado: quien la tuviera leída debe volver a leerla.
    pub fn stamp(&mut self, n: Id) -> u32 { self.stamp += 1; self.stamps.insert(n, self.stamp); self.sheets_dirty = true; self.style_dirty = true; self.stamp }
    /// Vuelve a mandar lo que diga la etiqueta, no lo que cambiaron los scripts.
    pub fn unsheet(&mut self, n: Id) { self.extra.remove(&n); self.off.remove(&n); self.stamp(n); }
    /// Texto actual de una hoja, si ya ha llegado.
    pub fn sheet_text(&self, n: Id) -> Option<Vec<u8>> { if let Some(e) = self.extra.get(&n) { return Some(e.text()); } if n >= HIGH { return None; } if is!(self.dom.n[n].tag, "style") { return Some(self.dom.text_of(n)); } self.sheets.iter().rfind(|s| s.node == n && s.ready && !s.bad).map(|s| s.text.clone()) }
    /// Mete una regla en el sitio `i`, o quita la que hay.
    pub fn edit_sheet(&mut self, n: Id, i: usize, t: Option<&str>) -> u32 {
        if !self.extra.get(&n).is_some_and(|e| !e.raw) { let t = self.sheet_text(n).unwrap_or_default(); let l = css::split_rules(&t, false).into_iter().map(|(h, b)| match b { Some(b) => format!("{h} {{ {b} }}"), None => h + ";" }.into()).collect(); self.extra.insert(n, Own { l, raw: false }); }
        let l = &mut self.extra.get_mut(&n).unwrap().l; match t { Some(t) => l.insert(i.min(l.len()), t.into()), None => if i < l.len() { l.remove(i); } } self.stamp(n)
    }
    /// `@import` al principio de una hoja: se convierte en otra hoja anterior.
    pub fn imports(&mut self, i: usize) {
        let p = self; if p.sheets.len() > 200 { return; } let s = &p.sheets[i].text[..]; let node = p.sheets[i].node; let b = if p.sheets[i].url.is_empty() { &p.base } else { &p.sheets[i].url }; let (mut add, mut q): (Vec<Sheet>, usize) = (vec![], 0);
        loop {
            while ws(s.at(q)) { q += 1; } let r = s.from(q); if r.starts_with(b"/*") { let Some(e) = s.find(b"*/", q + 2) else { break }; q = e + 2; continue; }
            if istarts(r, b"@charset") || istarts(r, b"@layer") { match r.iter().position(|c| b";{".contains(c)) { Some(e) if r[e] == b';' => { q += e + 1; continue; } _ => break } }
            if !istarts(r, b"@import") { break; } let Some(e) = r.findc(b';', 0) else { break }; q += e + 1; let r = r.cut(7, e).trim_ascii();
            let (u, m) = if istarts(r, b"url(") { let Some(c) = r.findc(b')', 0) else { continue }; (r.cut(4, c).trim_ascii().unquote(), r.from(c + 1)) } else { let Some(c) = r.first().and_then(|&k| r.findc(k, 1)) else { continue }; (r.cut(1, c), r.from(c + 1)) };
            let url = net::resolve(b, u); if !url.is_empty() && !p.sheets.iter().any(|o| o.url == url) { add.push(Sheet { node, url, media: m.trim_ascii().to_vec(), ..Default::default() }); }
        }
        p.sheets.splice(i..i, add);
    }

    // ---------- JavaScript ----------
    /// ¿Hay algo que ejecutar?
    pub fn wants_js(&self) -> bool { !self.url.starts_with("about:") && (self.ext.is_some() || self.dom.scripted() || self.dom.all(DOC).any(|n| self.dom.picks(n))) }
    /// Máquina número `who`: 0 la de la página y, detrás, las de las extensiones.
    pub fn seat(&mut self, who: u32) -> Option<&mut Option<Box<Vm>>> { if who == 0 { Some(&mut self.js) } else if who >= CREW { self.crew.get_mut((who - CREW) as usize) } else { self.worlds.get_mut(who as usize - 1).map(|w| &mut w.js) } }
    /// Las máquinas que están quietas, con su número.
    pub fn vms(&self) -> impl Iterator<Item = (u32, &Vm)> { self.js.as_deref().map(|v| (0, v)).into_iter().chain(self.worlds.iter().enumerate().filter_map(|(i, w)| Some((i as u32 + 1, w.js.as_deref()?)))) }
    /// Todas las quietas, también los trabajadores que ya han empezado.
    pub fn all(&self) -> impl Iterator<Item = (u32, &Vm)> { self.vms().chain(self.hands()) }
    pub fn hands(&self) -> impl Iterator<Item = (u32, &Vm)> { self.crew.iter().enumerate().filter_map(|(i, v)| Some((CREW + i as u32, v.as_deref()?))) }
    pub fn has_js(&self) -> bool { self.vms().next().is_some() }
    /// ¿Queda alguna extensión por ejecutar lo que va antes que los scripts de la página?
    /// ¿Hay un script a medias? Lo que lleve dibujado no se enseña hasta que acabe su turno: se vería (y en 3D se borraría) a medio hacer.
    pub fn drawing(&self) -> bool { self.vms().any(|(_, v)| v.midway()) }
    pub fn starting(&self) -> bool { self.vms().any(|(_, v)| v.d.starting(!v.fr.is_empty())) }
    /// Lo que se sabe de todas las demás, también de las que esperan.
    pub fn shared(&self) -> impl Iterator<Item = &js::web::Shared> { self.all().map(|x| &x.1.d.out).chain(&self.lent) }
    pub fn shared_mut(&mut self) -> impl Iterator<Item = &mut js::web::Shared> { self.js.iter_mut().chain(self.worlds.iter_mut().filter_map(|w| w.js.as_mut())).chain(self.crew.iter_mut().flatten()).map(|v| &mut v.d.out).chain(&mut self.lent) }
    /// Una máquina vuelve a su sitio; si ha fallado o se ha apagado, solo queda lo que escribió.
    pub fn settle(&mut self, who: u32, mut vm: Box<Vm>, failed: bool) {
        if who >= CREW { if failed { vm.dead = true; } if !vm.dead { if let Some(s) = self.seat(who) { *s = Some(vm); } return; } let boss = vm.d.job.as_ref().map_or(0, |j| j.boss); let _ = catch_unwind(AssertUnwindSafe(|| drop(vm))); js::crew::fire(self, who); js::crew::post(self, who, boss, "\x03The worker was stopped.".into(), vec![]); return; }
        if failed { vm.say(if who == 0 { "El motor de JavaScript ha fallado; la página sigue sin él." } else { "El motor de JavaScript ha fallado; la página sigue sin esta extensión." }.into()); vm.dead = true; } if !vm.dead { if let Some(s) = self.seat(who) { *s = Some(vm); } return; }
        let log = std::mem::take(&mut vm.log); if who == 0 { self.log = log; for w in self.worlds.iter_mut().filter_map(|w| w.js.as_mut()) { w.d.stage = 3; } } else if let Some(w) = self.worlds.get_mut(who as usize - 1) { w.log = log; } let _ = catch_unwind(AssertUnwindSafe(|| drop(vm)));
    }
    /// Prepara el JavaScript: monta sus objetos y pide los scripts. No se ejecuta nada hasta que la página se vea.
    pub fn boot(slot: &mut Option<Box<Page>>, l: Vec<Inject>) { if let Some(p) = slot { let mut v = Vm::new(&p.url); if p.ext.is_some() { v.h.max = EXT_MEM; } v.d.ext = p.ext.clone(); v.noeval = !p.csp.eval() || p.ext.as_ref().is_some_and(|e| !(e.v2 && e.manifest.contains("unsafe-eval"))); v.w.off = !p.csp.wasm() || p.ext.as_ref().is_some_and(|e| !e.manifest.contains("unsafe-eval")); p.js = Some(Box::new(v)); Page::js(slot, |v| { js::web::init(v); js::web::inject(v, l); }); } }
    /// Mete en la página el JavaScript de una extensión, en su propia máquina.
    pub fn enter(slot: &mut Option<Box<Page>>, ext: Rc<Extension>, l: Vec<Inject>) { let Some(p) = slot else { return }; let mut v = Vm::new(&p.url); v.h.max = EXT_MEM; v.d.ext = Some(ext.clone()); v.d.world = true; v.d.stage = p.js.as_ref().map_or(3, |m| m.d.phase); p.worlds.push(World { ext, js: Some(Box::new(v)), log: vec![] }); let who = p.worlds.len() as u32; Page::vm(slot, who, |v| { js::web::init(v); js::web::inject(v, l); }); }
    /// Usa la máquina de JavaScript, que mientras tanto se queda con la página. Si falla, la página sigue sin ella.
    pub fn js<T>(slot: &mut Option<Box<Page>>, f: impl FnOnce(&mut Vm) -> T) -> Option<T> { Page::vm(slot, 0, f) }
    pub fn vm<T>(slot: &mut Option<Box<Page>>, who: u32, f: impl FnOnce(&mut Vm) -> T) -> Option<T> {
        let mut vm = slot.as_mut()?.seat(who)?.take()?; let mut p = slot.take()?; p.running = true; vm.d.pg = Some(p); vm.lim = js::parse::here().saturating_sub(js::STACK); let r = catch_unwind(AssertUnwindSafe(|| f(&mut vm))); let mut p = vm.d.pg.take()?; p.running = false;
        p.settle(who, vm, r.is_err()); *slot = Some(p); r.ok()
    }
}

