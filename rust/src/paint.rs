//! Fuentes, lienzo y pintado de la página por software. Sin GPU: ahorra el controlador gráfico en memoria (decenas de MB).
use crate::css::{self, Layer, Style, Styles};
use crate::dial;
use crate::grad::Blend;
use crate::html::Dom;
use crate::layout::{Bx, Eye, Frag, Go, Lay, Roll, Ty, Walk};
use crate::moves::Fx;
use crate::page::{Ctl, Images, Load, Page, img_src};
use crate::plat;
use crate::shade;
use crate::shape;
use crate::svg;
use crate::ttf::{self, Bits, Blob, Cut, Face};
use crate::veil::Veil;
use crate::util::*;
use crate::{a, is, sw};
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::UNIX_EPOCH;

// ---------- fuentes ----------
/// Cómo se dibuja un signo suelto: archivo, dibujo dentro de él, avance en píxeles, y si hay que engordarlo (1) o inclinarlo (2).
#[derive(Clone, Copy)]
struct One { face: u16, g: u16, adv: f32, fake: u8 }
/// El campo de archivos: lo que pone en el botón, y al lado.
pub fn pick() -> std::borrow::Cow<'static, str> { crate::say::say("Elegir archivo") }
pub fn picked(c: Option<&Ctl>) -> String { match c { Some(c) if c.sel > 1 => crate::say::say(&format!("{} archivos", c.sel)).into(), Some(c) if !c.value.is_empty() => c.value.clone(), _ => crate::say::say("Ninguno").into() } }
const HOLE: u16 = u16::MAX;   // no se ve
/// Un trozo que se coloca entero: cada dibujo, dónde va respecto a la pluma y cuánto la mueve.
struct Run { face: u16, fake: u8, w: f32, v: Vec<(u16, f32, f32, f32)> }
pub struct Font { pub asc: i32, pub desc: i32, pub gap: i32, /** con qué se ha abierto: familia, tamaño, grosor y cursiva */ pub spec: (u16, i32, u16, bool), main: Option<(Rc<Face>, u8)>, /** archivos de la web donde buscar antes, familia a familia, y qué hay que fingir con ellos */ web: Vec<(Vec<usize>, u8)>, /** escribe iconos con palabras: «search» es una lupa */ icons: bool, ascii: [Cell<One>; 128], rest: RefCell<Map<u32, One>>, runs: RefCell<Map<u64, Rc<Run>>> }
/// Un archivo del índice: ruta, dónde empieza dentro de él, grosor y si es cursiva.
type Spot = (&'static str, usize, (u16, u16), bool);
#[derive(Default)]
struct Fonts { fams: Vec<Fam>, webs: Vec<Option<Web>>, /** la página cuyos estilos se están calculando, y cuántas ha habido */ scope: u32, scopes: u32, /** ha hecho falta un signo de un archivo que aún no ha llegado; 2: y no hay que poner otro en su lugar */ late: u8, by_list: Map<u64, u16>, all: Map<u64, Rc<Font>>, last: Option<(u64, Rc<Font>)>, book: Map<Atom, Vec<Spot>>, faces: Vec<Option<Rc<Face>>>, open: Map<u64, u16>, bits: Map<u64, Option<Bits>>, held: usize }
/// Una familia de una lista CSS: las de la web, por orden, y la primera de este equipo.
#[derive(Default, PartialEq, Clone)]
struct Fam { name: String, web: Vec<(u32, Atom)> }
/// Un `@font-face`: familia, archivo, entre qué grosores va, si es cursiva y qué signos tiene.
#[derive(PartialEq, Clone, Debug)]
pub struct Rule { pub fam: Atom, pub url: String, pub w: (u16, u16), pub it: bool, /** mientras no llegue, mejor nada que otra letra */ pub hide: bool, pub range: Vec<(u32, u32)> }
enum Got { Idle, Wanted, Asked, Failed, /** el archivo, y lo que se ha abierto de él para cada grosor */ Ready(Blob, Vec<(u16, u16)>) }
struct Web { scope: u32, rule: Rule, got: Got }
/// Las letras de una página: se van con ella.
#[derive(Default)]
pub struct Webs(u32);
impl Drop for Webs { fn drop(&mut self) { if self.0 != 0 { let _ = FONTS.try_with(|f| if let Ok(mut f) = f.try_borrow_mut() { f.declare(self.0, &[]); }); } } }
/// Memoria que pueden ocupar las letras que han traído las páginas de un proceso.
const WEB_MAX: usize = 48 << 20;
impl Webs {
    /// Las que dicen ahora sus hojas de estilo; las que ya estaban se quedan como estén.
    pub fn declare(&mut self, l: &[Rule]) { FONTS.with_borrow_mut(|f| { if self.0 == 0 { if l.is_empty() { return; } f.scopes += 1; self.0 = f.scopes; } f.declare(self.0, l); }); }
    /// Desde ahora, y hasta que se diga otra cosa, `font_family` busca también entre ellas.
    pub fn enter(&self, on: bool) { FONTS.with_borrow_mut(|f| f.scope = if on { self.0 } else { 0 }); }
    /// Las que ha hecho falta y no se han pedido. `fix`: cómo queda la dirección al pedirla.
    pub fn wanted(&self, fix: impl Fn(&str) -> String) -> Vec<String> { if self.0 == 0 { return vec![]; } FONTS.with_borrow_mut(|f| { let mut l: Vec<String> = vec![]; for w in f.webs.iter_mut().flatten().filter(|w| w.scope == self.0) { if matches!(w.got, Got::Wanted) { l.push(w.rule.url.clone()); } } l.sort(); l.dedup(); for w in f.webs.iter_mut().flatten().filter(|w| w.scope == self.0 && matches!(w.got, Got::Idle | Got::Wanted) && l.contains(&w.rule.url)) { w.got = Got::Asked; } l.into_iter().map(|u| fix(&u)).collect() }) }
    /// Ha llegado un archivo, o no va a llegar. Dice si cambia algo.
    pub fn arrived(&self, url: &str, fix: impl Fn(&str) -> String, b: Option<&[u8]>) -> bool {
        let full = FONTS.with_borrow(|f| f.webs.iter().flatten().map(|w| if let Got::Ready(b, _) = &w.got { b.len() } else { 0 }).sum::<usize>()) > WEB_MAX; let b = b.filter(|_| !full).and_then(crate::woff::open).and_then(|b| { let b = Blob::Web(Rc::new(b)); Face::new(b.clone(), 0, HOLE).is_some().then_some(b) });
        FONTS.with_borrow_mut(|f| { let mut any = false; for w in f.webs.iter_mut().flatten().filter(|w| w.scope == self.0 && matches!(w.got, Got::Asked) && fix(&w.rule.url) == url) { any = true; w.got = b.clone().map_or(Got::Failed, |b| Got::Ready(b, vec![])); } if any { f.forget(self.0); } any })
    }
}
thread_local! { static FONTS: RefCell<Fonts> = RefCell::default(); static TINT: RefCell<Vec<Option<Box<[u8; 256]>>>> = const { RefCell::new(vec![]) }; }

/// Qué letras hay en este equipo y en qué archivo está cada una: una línea por letra. A las webs se lo da la ventana.
static INDEX: OnceLock<String> = OnceLock::new();
pub fn index() -> &'static str { INDEX.get_or_init(|| list_fonts(&font_files().0)) }
pub fn set_index(s: String) { let _ = INDEX.set(s); }
/// El índice guardado en `dir`, si desde entonces no ha cambiado nada; si no, lo hace y lo guarda.
pub fn keep_index(dir: &Path) { INDEX.get_or_init(|| { let (l, mark) = font_files(); let f = dir.join("datos").join("letras.txt"); if let Some(s) = std::fs::read_to_string(&f).ok().and_then(|s| s.strip_prefix(&mark).map(str::to_string)) { return s; } let s = list_fonts(&l); crate::kept::write(&f, Some((mark + &s).as_bytes())); s }); }
fn font_files() -> (Vec<PathBuf>, String) {
    let (mut l, mut dirs, mut size, mut late) = (vec![], plat::font_dirs().into_iter().map(|d| (d, 0)).collect::<Vec<_>>(), 0, 0);
    while let Some((d, deep)) = dirs.pop() { for f in std::fs::read_dir(d).into_iter().flatten().flatten() { let Ok(m) = f.metadata() else { continue }; let p = f.path(); if m.is_dir() { if deep < 4 { dirs.push((p, deep + 1)); } } else if p.extension().is_some_and(|e| ["ttf", "ttc", "otf"].iter().any(|x| e.eq_ignore_ascii_case(x))) { size += m.len(); late = late.max(m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |t| t.as_secs())); l.push(p); } } }
    l.sort(); let mark = format!("3 {} {size} {late}\n", l.len()); (l, mark)
}
fn list_fonts(l: &[PathBuf]) -> String { let mut o = String::new(); for p in l.iter().map(PathBuf::as_path).chain(plat::OWN.iter().map(Path::new)) { let (Some(n), Some(b)) = (p.to_str(), plat::map(p)) else { continue }; for (fam, at, w, it) in ttf::about(b) { o += &format!("{fam}\t{n}\t{at}\t{}\t{}\t{}\n", w.0, w.1, it as u8); } } o }

impl Fonts {
    fn book(&mut self) -> &Map<Atom, Vec<Spot>> { if self.book.is_empty() { for l in index().lines() { let mut f = l.split('\t'); if let (Some(n), Some(p), Some(at), Some(lo), Some(hi), Some(it)) = (f.next(), f.next(), f.next().and_then(|v| v.parse().ok()), f.next().and_then(|v| v.parse().ok()), f.next().and_then(|v| v.parse::<u16>().ok()), f.next()) { self.book.entry(atom(n.as_bytes())).or_default().push((p, at, (lo, hi.max(lo)), it == "1")); } } self.book.entry(0).or_default(); } &self.book }
    /// Olvida las letras ya preparadas que miran a una página.
    fn forget(&mut self, scope: u32) { let fams = &self.fams; self.all.retain(|k, _| !fams[(k >> 32) as usize].web.iter().any(|w| w.0 == scope)); self.last = None; }
    fn declare(&mut self, scope: u32, l: &[Rule]) {
        let mine = |w: &Option<Web>| w.as_ref().is_some_and(|w| w.scope == scope); if self.webs.iter().filter(|w| mine(w)).map(|w| &w.as_ref().unwrap().rule).eq(l) { return; } self.forget(scope); self.by_list.clear(); let mut had = vec![]; let mut old = false;
        for w in self.webs.iter_mut().filter(|w| mine(w)) { let w = w.take().unwrap(); if l.contains(&w.rule) { had.push(w); } else if let Got::Ready(_, v) = &w.got { for f in v { if let Some(x) = self.faces.get_mut(f.1 as usize) { *x = None; old = true; } } } } if old { self.bits = Map::default(); self.held = 0; }
        for r in l.iter().take(600) { let w = had.iter().position(|w| w.rule == *r).map_or_else(|| Web { scope, rule: r.clone(), got: Got::Idle }, |k| had.swap_remove(k)); match self.webs.iter_mut().find(|w| w.is_none()) { Some(x) => *x = Some(w), None => self.webs.push(Some(w)) } } if l.is_empty() { for f in &mut self.fams { if f.web.iter().any(|w| w.0 == scope) { *f = Fam::default(); } } }
    }
    fn add(&mut self, f: impl FnOnce(u16) -> Option<Face>) -> Option<u16> { let i = self.faces.iter().position(|f| f.is_none()).unwrap_or(self.faces.len()); if i >= HOLE as usize { return None; } let f = Some(Rc::new(f(i as u16)?)); if i == self.faces.len() { self.faces.push(f); } else { self.faces[i] = f; } Some(i as u16) }
    /// De los archivos de una familia de la web, los que mejor van con ese grosor; el último que se declara, primero.
    fn choose(&self, (scope, fam): (u32, Atom), w: u16, it: bool) -> (Vec<usize>, u8) {
        let mut best = ((true, i32::MAX), vec![], 0); for (i, x) in self.webs.iter().enumerate() { let Some(x) = x.as_ref().filter(|x| x.scope == scope && x.rule.fam == fam) else { continue }; let r = &x.rule; let k = (r.it != it, far(w.clamp(r.w.0, r.w.1), w)); if k < best.0 { best = (k, vec![], (w >= 600 && r.w.1 < 600) as u8 | ((it && !r.it) as u8) << 1); } if k == best.0 { best.1.insert(0, i); } } (best.1, best.2)
    }
    /// Un archivo de la web que tenga todos esos signos; si aún no ha llegado, se apunta que hace falta.
    fn webbed(&mut self, l: &[usize], c: &[char], w: u16, ask: bool) -> Option<Rc<Face>> {
        for &i in l {
            let Some(x) = self.webs[i].as_mut() else { continue }; if !c.iter().all(|&c| hidden(c) || x.rule.range.is_empty() || x.rule.range.iter().any(|r| (r.0..=r.1).contains(&(c as u32)))) { continue; } let w = w.clamp(x.rule.w.0, x.rule.w.1);
            let id = match &x.got { Got::Failed => continue, Got::Ready(b, v) => match v.iter().find(|f| f.0 == w) { Some(f) => f.1, None => { let b = b.clone(); let id = self.add(|i| Some(Face::new(b, 0, i)?.weigh(w))).unwrap_or(HOLE); if let Some(Web { got: Got::Ready(_, v), .. }) = &mut self.webs[i] { v.push((w, id)); } id } }, _ => { if ask { if matches!(x.got, Got::Idle) { x.got = Got::Wanted; } self.late = self.late.max(1 + x.rule.hide as u8); } continue; } };
            if let Some(Some(f)) = self.faces.get(id as usize) { if c.iter().all(|&c| hidden(c) || f.gid(c) != 0) { return Some(f.clone()); } }
        } None
    }
    /// El archivo más parecido de una familia, y lo que le falta: engordar o inclinar.
    fn open(&mut self, fam: Atom, w: u16, it: bool) -> Option<(Rc<Face>, u8)> {
        let &(path, at, (lo, hi), fit) = self.book().get(&fam)?.iter().min_by_key(|s| (s.3 != it, far(w.clamp(s.2.0, s.2.1), w)))?; let fw = w.clamp(lo, hi); let key = exact(path.as_bytes()) ^ ((at as u64) << 16 | if lo < hi { fw as u64 } else { 0 }).wrapping_mul(0x9E37_79B9_7F4A_7C15); let fake = (w >= 600 && fw < 600) as u8 | ((it && !fit) as u8) << 1;
        let i = match self.open.get(&key) { Some(&i) => i, None => { let i = plat::map(Path::new(path)).and_then(|b| self.add(|i| Face::new(Blob::Here(b), at, i).map(|f| if lo < hi { f.weigh(fw) } else { f }))).unwrap_or(HOLE); self.open.insert(key, i); i } }; Some((self.faces.get(i as usize)?.clone()?, fake))
    }
    /// Un archivo que tenga todos esos signos: el de la fuente, uno pensado para esa escritura o cualquiera de los de repuesto.
    fn cover(&mut self, font: &Font, l: &[char]) -> Option<(Rc<Face>, u8)> {
        let (main, w, it) = (font.main.clone(), font.spec.2, font.spec.3); let c = l[0]; let has = |f: &Face| l.iter().all(|&c| hidden(c) || f.gid(c) != 0); let color = l.contains(&'\u{FE0F}') || (emoji(c) && !l.contains(&'\u{FE0E}')); if !color { for (v, fake) in &font.web { if let Some(f) = self.webbed(v, l, w, true) { return Some((f, *fake)); } } if let Some(m) = main.as_ref().filter(|m| has(&m.0)) { return Some(m.clone()); } }
        let mut some = None; for &(a, z, n) in std::iter::once(&(0, u32::MAX, plat::EMOJI)).filter(|_| color).chain(plat::SPARE) { if !(a..=z).contains(&(c as u32)) { continue; } if let Some(f) = self.open(atom(n.as_bytes()), w, it) { if has(&f.0) { return Some(f); } if some.is_none() && f.0.gid(c) != 0 { some = Some(f); } } } some.or(main)
    }
}
/// Lo que se aleja un grosor `x` del que se quiere.
fn far(x: u16, w: u16) -> i32 { let (x, w) = (x as i32, w as i32); if (400..=500).contains(&w) { if x >= w && x <= 500 { x - w } else if x < w { 1000 + w - x } else { 2000 + x } } else if w < 400 { if x <= w { w - x } else { 1000 + x } } else if x >= w { x - w } else { 1000 + w - x } }
/// Signos que ocupan sitio en el texto pero no en la pantalla.
fn hidden(c: char) -> bool { matches!(c as u32, 0..=0x1F | 0x7F..=0x9F | 0xAD | 0x200B..=0x200F | 0x2028..=0x202E | 0x2060..=0x2069 | 0xFE00..=0xFE0F | 0xFEFF | 0xE0000..=0xE0FFF) }
/// Los que por sí solos se ven en color.
pub(crate) fn emoji(c: char) -> bool { matches!(c as u32, 0x1F000..=0x1FAFF) || c > '\u{2300}' && c < '\u{2B60}' && "⌚⌛⏩⏪⏫⏬⏰⏳◽◾☔☕♈♉♊♋♌♍♎♏♐♑♒♓♿⚓⚡⚪⚫⚽⚾⛄⛅⛎⛔⛪⛲⛳⛵⛺⛽✅✊✋✨❌❎❓❔❕❗➕➖➗➰➿⬛⬜⭐⭕".contains(c) }

pub fn family_name(i: u16) -> String { FONTS.with_borrow(|f| f.fams.get(i as usize).map(|f| f.name.clone()).unwrap_or_default()) }
/// Primera familia instalada de una lista CSS.
pub fn font_family(list: &[u8]) -> u16 {
    FONTS.with_borrow_mut(|f| {
        let scope = f.scope; let key = atom(list) ^ (scope as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15); if let Some(&i) = f.by_list.get(&key) { return i; } let of: Vec<Atom> = f.webs.iter().flatten().filter(|w| scope != 0 && w.scope == scope).map(|w| w.rule.fam).collect(); let mut web = vec![]; let book = f.book(); let have = |n: &str| book.contains_key(&atom(n.as_bytes())); let std = |k: usize| { let l = plat::FONTS[k]; l.iter().find(|n| have(n)).unwrap_or(&l[0]).to_string() };
        let pick = list.split(|&c| c == b',').find_map(|n| { let n = n.trim_ascii().unquote(); let a = atom(n); if of.contains(&a) { if !web.contains(&(scope, a)) { web.push((scope, a)); } return None; } sw!(a;
            "" => None, "serif" | "ui-serif" | "times new roman" | "times" => Some(std(0)), "sans-serif" | "arial" | "helvetica" | "helvetica neue" => Some(std(1)), "monospace" | "ui-monospace" => Some(std(2)), "system-ui" | "-apple-system" | "blinkmacsystemfont" | "ui-sans-serif" => Some(std(3)), "cursive" => Some(std(4)), "fantasy" => Some(std(5)),
            _ => Some(n.text()).filter(|n| have(n))) }).unwrap_or_else(|| std(0));
        let pick = Fam { name: pick, web }; let i = f.fams.iter().position(|x| *x == pick).unwrap_or_else(|| { let i = f.fams.iter().position(|x| x.name.is_empty()).unwrap_or_else(|| { f.fams.push(Fam::default()); f.fams.len() - 1 }); f.fams[i] = pick; i }) as u16; f.by_list.insert(key, i); i
    })
}
pub fn font_at(fam: u16, px: i32, weight: u16, italic: bool) -> Rc<Font> {
    FONTS.with_borrow_mut(|f| {
        let px = px.clamp(1, 2000); let key = (fam as u64) << 32 | (px as u64) << 16 | (weight as u64) << 1 | italic as u64;
        if let Some((k, l)) = &f.last { if *k == key { return l.clone(); } }   // casi siempre se pide la misma fuente seguida
        if f.all.len() > 800 && !f.all.contains_key(&key) { f.all.retain(|_, r| Rc::strong_count(r) > 1); }
        if !f.all.contains_key(&key) {
            let of = f.fams.get(fam as usize).cloned().unwrap_or_default(); let name = atom(of.name.as_bytes()); let web: Vec<_> = of.web.iter().map(|&w| f.choose(w, weight, italic)).collect(); let main = f.open(name, weight, italic).or_else(|| plat::FONTS[1].iter().find_map(|n| f.open(atom(n.as_bytes()), weight, italic))); let tall = web.iter().find_map(|w| f.webbed(&w.0, &[' '], weight, false)).or(main.as_ref().map(|m| m.0.clone())); let icons = web.iter().any(|w| f.webbed(&w.0, &['e'], weight, false).is_some_and(|f| shape::names(&f))); let (asc, desc, gap) = tall.map_or_else(|| { let a = px * 9 / 10; (a, (px * 23 / 20 - a).max(1), 0) }, |m| m.heights(px));
            const NEW: One = One { face: 0, g: 0, adv: -1., fake: 0 }; f.all.insert(key, Rc::new(Font { asc, desc, gap, spec: (fam, px, weight, italic), main, web, icons, ascii: [const { Cell::new(NEW) }; 128], rest: RefCell::default(), runs: RefCell::default() }));
        }
        let r = f.all[&key].clone(); f.last = Some((key, r.clone())); r
    })
}
pub fn font(s: &Style) -> Rc<Font> { font_at(s.i.family, round(s.i.font_px), s.i.weight, s.i.italic) }
/// Escrituras en las que cada letra depende de las de al lado: se colocan enteras. Los números árabes van aparte, de izquierda a derecha.
fn joined(c: char) -> bool { matches!(c as u32, 0x590..=0x65F | 0x66A..=0x6EF | 0x6FA..=0x109F | 0x1780..=0x18AF | 0xA8E0..=0xA8FF | 0xA9E0..=0xA9FF | 0xAA60..=0xAA7F | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFE) }
/// Dónde acaba el trozo que empieza en `i`, y si hay que colocarlo entero.
fn piece(icons: bool, s: &str, i: usize) -> (usize, bool) {
    if icons { let n = s.as_bytes()[i..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count(); if n > 1 { return (i + n, true); } }
    let mut it = s[i..].char_indices().map(|(k, c)| (i + k, c)).peekable(); let (_, c) = it.next().unwrap(); let end = |it: &mut std::iter::Peekable<_>| it.peek().map_or(s.len(), |x: &(usize, char)| x.0); let flag = |c: char| ('\u{1F1E6}'..='\u{1F1FF}').contains(&c);
    if joined(c) { while it.peek().is_some_and(|x| joined(x.1) || matches!(x.1, '\u{200C}' | '\u{200D}')) { it.next(); } return (end(&mut it), true); } if flag(c) && it.peek().is_some_and(|x| flag(x.1)) { it.next(); return (end(&mut it), true); }
    let mut any = false; while let Some(&(_, n)) = it.peek() { match n { '\u{200D}' if c > '\u{2000}' => { it.next(); it.next(); } '\u{FE0E}' | '\u{FE0F}' | '\u{1F3FB}'..='\u{1F3FF}' | '\u{E0020}'..='\u{E007F}' => { it.next(); } n if shape::mark(n) => { it.next(); } _ => break } any = true; } (end(&mut it), any)
}
impl Font {
    fn small(&self, face: &Face, v: i32) -> f32 { (v as f32 * self.spec.1 as f32 * 64. / face.em).round() / 64. }   // en sesentaicuatroavos: sumadas en cualquier orden dan lo mismo
    fn one(&self, c: char) -> One {
        if let Some(k) = self.ascii.get(c as usize) { let o = k.get(); if o.adv >= 0. { return o; } let o = self.find(c); k.set(o); return o; } if let Some(o) = self.rest.borrow().get(&(c as u32)) { return *o; } let o = self.find(c); self.rest.borrow_mut().insert(c as u32, o); o
    }
    fn find(&self, c: char) -> One {
        if hidden(c) { return One { face: HOLE, g: 0, adv: 0., fake: 0 }; } let (f, late) = FONTS.with_borrow_mut(|x| { x.late = 0; (x.cover(self, &[c]), x.late) }); let own = matches!(c, '\u{E000}'..='\u{F8FF}'); if late == 2 || (late == 1 && own) { return One { face: HOLE, g: 0, adv: self.spec.1 as f32 / 2., fake: 0 }; }   // un icono que está al llegar: mejor nada que un hueco
        if own && !f.as_ref().is_some_and(|f| f.0.gid(c) != 0 && (matches!(f.0.b, Blob::Web(_)) || self.main.as_ref().is_some_and(|m| m.0.id == f.0.id))) { return One { face: HOLE, g: 0, adv: 0., fake: 0 }; }   // y el que no trae nadie, que no estorbe
        let Some((f, fake)) = f else { return One { face: HOLE, g: (c != ' ') as u16, adv: (self.spec.1 / 2).max(1) as f32, fake: 0 } };
        let f = &*f; let g = f.gid(c); if g == 0 && c.is_whitespace() { return One { face: HOLE, g: 0, adv: self.small(f, f.adv(f.gid(' '))), fake: 0 }; } One { face: f.id, g, adv: self.small(f, f.adv(g)).max(0.), fake }
    }
    fn run(&self, s: &str) -> Rc<Run> {
        let key = exact(s.as_bytes()); if let Some(r) = self.runs.borrow().get(&key) { return r.clone(); }
        let l: Vec<char> = s.chars().collect(); let r = Rc::new(match FONTS.with_borrow_mut(|x| x.cover(self, &l)) {
            Some((f, fake)) => { let f = &*f; let mut w = 0.; let v = shape::shape(f, s).into_iter().map(|g| { let a = self.small(f, g.adv); w += a; (g.g, self.small(f, g.dx), self.small(f, g.dy), a) }).collect(); Run { face: f.id, fake, w, v } }
            None => { let a = (self.spec.1 / 2).max(1) as f32; Run { face: HOLE, fake: 0, w: a * l.len() as f32, v: l.iter().map(|_| (1, 0., 0., a)).collect() } }
        });
        let mut m = self.runs.borrow_mut(); if m.len() > 2000 { m.clear(); } m.insert(key, r.clone()); r
    }
    pub fn width(&self, s: &str) -> f32 {
        let (mut w, mut i) = (0f32, 0); let b = s.as_bytes(); let plain = |k: usize| b.get(k).is_none_or(|&c| c < 0xCC);   // a partir de ahí empiezan los signos que modifican al anterior
        while i < b.len() {
            if b[i] < 128 && !self.icons && plain(i + 1) { w += self.one(b[i] as char).adv; i += 1; continue; }
            let (e, whole) = piece(self.icons, s, i); w += if whole { self.run(&s[i..e]).w } else { self.one(s[i..].chars().next().unwrap()).adv }; i = e;
        }
        w
    }
    /// Los contornos de un texto, para los dibujos SVG: polígonos con la pluma en el origen, y cuánto avanza.
    pub fn outline(&self, s: &str) -> (Vec<Vec<(f32, f32)>>, f32) {
        let (mut o, mut pen, mut i) = (vec![], 0., 0); let mut put = |f: u16, g: u16, x: f32, y: f32| if f != HOLE { if let Some(f) = FONTS.with_borrow(|k| k.faces.get(f as usize).cloned().flatten()) { f.outline(g, self.spec.1 as f32, x, y, &mut o); } };
        while i < s.len() { let (e, whole) = piece(self.icons, s, i); if whole { let r = self.run(&s[i..e]); for &(g, dx, dy, adv) in &r.v { put(r.face, g, pen + dx, -dy); pen += adv; } } else { let k = self.one(s[i..].chars().next().unwrap()); put(k.face, k.g, pen, 0.); pen += k.adv; } i = e; } (o, pen)
    }
}

// ---------- lienzo ----------
/// Rectángulos: izquierda, arriba, derecha, abajo.
pub type Rect = [i32; 4];
pub struct Canvas { /** 0xAARRGGBB, por filas */ pub px: Vec<u32>, pub w: i32, pub h: i32, pub clip: Rect, /** letras sin color en los bordes: lo que se pinta luego se gira o se agranda */ pub(crate) gray: bool }
pub(crate) fn mix(d: u32, s: u32, a: u32) -> u32 {
    let ia = 255 - a; let rb = (d & 0xFF00FF) * ia + (s & 0xFF00FF) * a; let g = (d >> 8 & 0xFF) * ia + (s >> 8 & 0xFF) * a;
    (rb + 0x800080 + (rb >> 8 & 0xFF00FF)) >> 8 & 0xFF00FF | ((g + 128 + (g >> 8)) >> 8) << 8
}
/// Pone `p`, ya multiplicado por su alfa, encima de `d`.
pub(crate) fn over(d: u32, p: u32) -> u32 { let ia = 255 - (p >> 24); let rb = (d & 0xFF00FF) * ia; let g = (d >> 8 & 0xFF) * ia; (p & 0xFF_FFFF).wrapping_add((rb + 0x800080 + (rb >> 8 & 0xFF00FF)) >> 8 & 0xFF00FF | ((g + 128 + (g >> 8)) >> 8) << 8) }
/// Lo deja en `a` partes de 256.
pub(crate) fn thin(p: u32, a: u32) -> u32 { (p & 0xFF00FF) * a >> 8 & 0xFF00FF | (p >> 8 & 0xFF00FF) * a & 0xFF00FF00 }
/// Los radios de las esquinas, encogidos hasta que quepan, y el mayor.
pub(crate) fn snug(r: &[f32; 4], w: f32, h: f32) -> ([f32; 4], f32) { let mut k = 1f32; for i in 0..4 { let s = r[i] + r[(i + 1) & 3]; let e = if i & 1 == 1 { h } else { w }; if s > e { k = k.min(e / s); } } let r = r.map(|q| q * k); (r, r.iter().fold(0f32, |m, &v| m.max(v))) }
/// Cobertura de un píxel por un rectángulo redondeado (distancia a la esquina).
pub(crate) fn cover(px: f32, py: f32, [x, y, w, h]: [f32; 4], r: &[f32; 4]) -> f32 {
    if px < x - 0.5 || py < y - 0.5 || px > x + w + 0.5 || py > y + h + 0.5 { return 0.; }
    let (rt, bt) = (px > x + w / 2., py > y + h / 2.); let q = r[match (bt, rt) { (false, false) => 0, (false, true) => 1, (true, true) => 2, (true, false) => 3 }]; let (dx, dy) = (if rt { x + w - px } else { px - x }, if bt { y + h - py } else { py - y });
    if dx < q && dy < q { (q - ((q - dx) * (q - dx) + (q - dy) * (q - dy)).sqrt() + 0.5).clamp(0., 1.) } else { (dx.min(dy) + 0.5).clamp(0., 1.) }
}
/// Cuánta tinta poner para cada cobertura: se mezcla como mezcla la luz, suponiendo detrás un fondo que contraste, y se refuerza un poco lo oscuro.
fn tint(lum: f32) -> Box<[u8; 256]> {
    const GAMMA: f32 = 1.4; const CONTRAST: f32 = 0.55; let (src, dst) = (lum, 1. - lum); let (ls, ld) = (src.powf(GAMMA), dst.powf(GAMMA)); let more = CONTRAST * ld;
    Box::new(std::array::from_fn(|i| { let a = i as f32 / 255.; let a = a + (1. - a) * more * a; let v = if (dst - src).abs() < 0.05 { a } else { ((ls * a + ld * (1. - a)).powf(1. / GAMMA) - dst) / (src - dst) }; (v.clamp(0., 1.) * 255. + 0.5) as u8 }))
}
/// Pone en el orden en que se ven los trozos de derecha a izquierda que hay dentro de un texto de izquierda a derecha. Los números de dentro no se dan la vuelta.
fn order(l: &mut [(&str, bool, u8)]) {
    let mut i = 0;
    while i < l.len() {
        if l[i].2 != 1 { i += 1; continue; } let mut e = i + 1; for k in i + 1..l.len() { match l[k].2 { 0 => break, 1 | 2 => e = k + 1, _ => {} } } let s = &mut l[i..e]; s.reverse(); for t in s.iter_mut() { if let Some(k) = ["(", ")", "[", "]", "{", "}", "<", ">", "«", "»"].iter().position(|x| *x == t.0) { t.0 = [")", "(", "]", "[", "}", "{", ">", "<", "»", "«"][k]; } }
        let mut a = 0; while a < s.len() { if s[a].2 != 2 { a += 1; continue; } let mut z = a + 1; while z < s.len() && (s[z].2 == 2 || (matches!(s[z].0, "." | "," | ":" | "/") && s.get(z + 1).is_some_and(|n| n.2 == 2))) { z += 1; } s[a..z].reverse(); a = z; } i = e;
    }
}
/// Un texto con la pluma en (x, base), de color `ink` sobre `back`: solo el trozo `r`.
#[allow(clippy::too_many_arguments)]
pub fn marks(f: &Font, s: &str, x: f32, base: i32, r: Rect, ink: u32, back: u32, letter: f32) -> Vec<u32> { let Some(mut c) = Canvas::new(r[2] - r[0], r[3] - r[1]) else { return vec![] }; c.gray = true; c.px.fill(back); c.text(f, x - r[0] as f32, (base - f.asc - r[1]) as f32, s, ink, letter); c.px }
impl Canvas {
    pub fn new(w: i32, h: i32) -> Option<Canvas> { let (w, h) = (w.max(1), h.max(1)); Some(Canvas { px: vec![0; w as usize * h as usize], w, h, clip: [0, 0, w, h], gray: false }) }
    pub fn set_clip(&mut self, r: Rect) { let l = r[0].max(0); let t = r[1].max(0); self.clip = [l, t, r[2].min(self.w).max(l), r[3].min(self.h).max(t)]; }
    pub fn no_clip(&mut self) { self.set_clip([0, 0, self.w, self.h]); }
    pub(crate) fn row(&mut self, y: i32, l: i32, r: i32) -> &mut [u32] { if r <= l { return &mut []; } let o = y as usize * self.w as usize; &mut self.px[o + l as usize..o + r as usize] }   // un recorte vacío puede empezar fuera del lienzo
    pub fn fill(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, c: u32) {
        let a = c >> 24; if a == 0 { return; } let q = |v: f32| v.clamp(-1e6, 1e6).round() as i32; let k = self.clip; let (l, r) = (q(x0).max(k[0]), q(x1).min(k[2])); if r <= l { return; }
        for y in q(y0).max(k[1])..q(y1).min(k[3]) { let p = self.row(y, l, r); if a == 255 { p.fill(c); } else { for d in p { *d = mix(*d, c, a); } } }
    }
    /// Rectángulo redondeado; con `bw` pinta solo el borde.
    pub fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, rr: &[f32; 4], c: u32, bw: Option<&[f32; 4]>) { self.round(x, y, w, h, rr, [c; 4], bw); }
    /// Con `bw`, solo el borde de esos gruesos, que puede tener un color en cada lado.
    fn round(&mut self, x: f32, y: f32, w: f32, h: f32, rr: &[f32; 4], cs: [u32; 4], bw: Option<&[f32; 4]>) {
        let c = cs[0]; if cs.iter().all(|c| c >> 24 == 0) || w <= 0. || h <= 0. { return; } let (x, y, w, h) = (x.round(), snap(y), w.round(), h.round()); let (r, mxr) = snug(rr, w, h);
        if mxr < 1. && bw.is_none() { self.fill(x, y, x + w, y + h, c); return; }
        let inner = bw.map(|b| ([x + b[3], y + b[0], w - b[1] - b[3], h - b[0] - b[2]], std::array::from_fn::<f32, 4, _>(|i| (r[i] - b[i].max(b[(i + 3) & 3])).max(0.)))); let k = self.clip; let (l, t, rt, bt) = ((x as i32).max(k[0]), (y as i32).max(k[1]), ((x + w) as i32).min(k[2]), ((y + h) as i32).min(k[3])); let one = cs.iter().all(|&q| q == c);
        for j in t..bt {
            let fj = j as f32; if bw.is_none() && fj >= y + mxr && fj < y + h - mxr { self.fill(x, fj, x + w, fj + 1., c); continue; }
            let mut i = l;
            while i < rt {
                let fi = i as f32;
                if bw.is_none() && fi > x + mxr && fi < x + w - mxr { let e = ((x + w - mxr) as i32).min(rt).max(i + 1); self.fill(fi, fj, e as f32, fj + 1., c); i = e; continue; }
                if let Some((n, _)) = &inner { if fi > n[0] + mxr && fi < n[0] + n[2] - mxr && fj >= n[1] && fj < n[1] + n[3] { i = i.max((n[0] + n[2] - mxr) as i32); if i >= rt { break; } } }
                let mut a = cover(i as f32 + 0.5, fj + 0.5, [x, y, w, h], &r); if let Some((n, ir)) = &inner { if n[2] > 0. && n[3] > 0. { a -= cover(i as f32 + 0.5, fj + 0.5, *n, ir); } }
                if a > 0. {
                    let c = match bw { Some(b) if !one => { let d = [fj + 0.5 - y, x + w - fi - 0.5, y + h - fj - 0.5, fi + 0.5 - x]; let far = |k: usize| if b[k] > 0. { d[k] / b[k] } else { f32::MAX }; cs[(1..4).fold(0, |m, k| if far(k) < far(m) { k } else { m })] } _ => c };   // cada lado llega hasta la diagonal de su esquina
                    let p = &mut self.row(j, i, i + 1)[0]; *p = mix(*p, c, ((c >> 24) as f32 * a.min(1.) + 0.5) as u32);
                } i += 1;
            }
        }
    }
    pub fn text(&mut self, f: &Font, x: f32, y: f32, s: &str, c: u32, letter: f32) {
        if c >> 24 == 0 || s.is_empty() || !x.is_finite() || !(-1e6..1e6).contains(&y) { return; } let base = round(y) + f.asc; if base + f.desc < self.clip[1] - f.spec.1 || base - f.asc > self.clip[3] + f.spec.1 { return; } let mut pen = x;
        if s.is_ascii() && !f.icons { for b in s.bytes() { let o = f.one(b as char); self.glyph(f, o.face, o.g, o.fake, pen, base, c); pen += o.adv + letter; if pen > self.clip[2] as f32 && letter >= 0. { return; } } return; }
        // trozos en el orden en que se escriben: 0 de izquierda a derecha, 1 de derecha a izquierda, 2 número, 3 ni lo uno ni lo otro
        let mut l: Vec<(&str, bool, u8)> = vec![]; let (mut i, mut back) = (0, false);
        while i < s.len() { let (e, whole) = piece(f.icons, s, i); let c = s[i..].chars().next().unwrap(); let k = if shape::rtl(c) && !c.is_numeric() { back = true; 1 } else if c.is_numeric() { 2 } else if c.is_alphabetic() || whole { 0 } else { 3 }; l.push((&s[i..e], whole, k)); i = e; }
        if back { order(&mut l); }
        for (t, whole, _) in l {
            if whole { let r = f.run(t); for &(g, dx, dy, adv) in &r.v { self.glyph(f, r.face, g, r.fake, pen + dx, base - round(dy), c); pen += adv; } pen += letter * t.chars().count() as f32; } else { let o = f.one(t.chars().next().unwrap()); self.glyph(f, o.face, o.g, o.fake, pen, base, c); pen += o.adv + letter; }
        }
    }
    fn glyph(&mut self, f: &Font, face: u16, g: u16, fake: u8, x: f32, base: i32, c: u32) {
        let px = f.spec.1; if face == HOLE { if g != 0 { let (x, w) = (x.round(), (px / 2).max(1) as f32); self.fill(x, (base - px * 5 / 9) as f32, x + w - 1., base as f32, c); } return; }
        if x > self.clip[2] as f32 + px as f32 || x < self.clip[0] as f32 - 4. * px as f32 { return; } let q = (x * 4.).round() as i32; let (ix, sub) = (q >> 2, q & 3); let key = (face as u64) << 36 | (g as u64) << 20 | (px as u64) << 6 | (sub as u64) << 4 | fake as u64;
        FONTS.with_borrow_mut(|k| {
            if !k.bits.contains_key(&key) { let b = k.faces.get(face as usize).and_then(|f| f.as_ref()?.draw(g, &Cut { px: px as f32, sub: sub as f32 / 4., bold: fake & 1 != 0, slant: fake & 2 != 0, lcd: plat::LCD })); let n = 64 + b.as_ref().map_or(0, |b| b.a.len()); if k.held + n > 1500 << 10 { k.bits = Map::default(); k.held = 0; } k.held += n; k.bits.insert(key, b); }
            if let Some(Some(b)) = k.bits.get(&key) { self.stamp(b, ix + b.x, base + b.y, c); }
        });
    }
    /// Pone una letra ya dibujada. La mezcla se corrige según sea clara u oscura: si no, el texto negro saldría flaco y el blanco gordo.
    fn stamp(&mut self, b: &Bits, x: i32, y: i32, c: u32) {
        let k = self.clip; let (l, r) = (x.max(k[0]), (x + b.w).min(k[2])); if l >= r { return; } let (al, w) = (c >> 24, b.w as usize); let ink = [c >> 16 & 0xFF, c >> 8 & 0xFF, c & 0xFF];
        TINT.with_borrow_mut(|t| {
            if t.is_empty() { t.resize_with(16, || None); } let lum = (ink[0] * 54 + ink[1] * 183 + ink[2] * 19) >> 12; let t = t[lum as usize].get_or_insert_with(|| tint(lum as f32 / 15.));
            for j in y.max(k[1])..(y + b.h).min(k[3]) {
                let at = (j - y) as usize * w + (l - x) as usize; let row = &mut self.px[(j * self.w + l) as usize..(j * self.w + r) as usize];
                if b.color { for (d, s) in row.iter_mut().zip(b.a[at * 4..].chunks_exact(4)) { let ia = 255 - s[3] as u32 * al / 255; let f = |k: u32, s: u8| ((*d >> k & 0xFF) * ia + s as u32 * al + 127) / 255; *d = f(16, s[0]).min(255) << 16 | f(8, s[1]).min(255) << 8 | f(0, s[2]).min(255); } continue; }
                for (d, s) in row.iter_mut().zip(b.a[at * 3..].chunks_exact(3)) {
                    if s[0] | s[1] | s[2] == 0 { continue; } let m; let s = if self.gray { m = [((s[0] as u32 + s[1] as u32 + s[2] as u32) / 3) as u8; 3]; &m[..] } else { s }; let f = |i: usize, k: u32| { let a = t[s[i] as usize] as u32 * al; let a = (a + 128 + (a >> 8)) >> 8; let v = (*d >> k & 0xFF) * (255 - a) + ink[i] * a + 128; (v + (v >> 8)) >> 8 }; *d = f(0, 16) << 16 | f(1, 8) << 8 | f(2, 0);
                }
            }
        });
    }
    /// Pone una imagen a ese tamaño; con `ink`, solo su forma, de ese color.
    #[allow(clippy::too_many_arguments)]
    pub fn image(&mut self, im: &mut crate::page::Image, fx: f32, fy: f32, w: f32, h: f32, alpha: f32, ink: Option<u32>) {
        let (x, y) = (round(fx), round(fy)); let k = self.clip; if x >= k[2] || y >= k[3] || fx + w <= k[0] as f32 || fy + h <= k[1] as f32 { return; }
        if let Some(b) = im.at(round(w), round(h)) { self.put(&b.px, x, y, b.w, b.alpha, (alpha * 255. + 0.5) as u32, ink); }
    }
    /// Rellena una caja con un degradado.
    fn shade(&mut self, b: &Blend, x: f32, y: f32, w: f32, h: f32) {
        let [l, t, r, e] = inter(self.clip, x, y, w, h); let (x, y) = (x.round(), snap(y)); for j in t..e { let v = j as f32 + 0.5 - y; let row = self.row(j, l, r); if b.level() { let c = b.at(0., v); if c >> 24 == 255 { row.fill(c); } else { for d in row { *d = over(*d, c); } } } else { for (i, d) in row.iter_mut().enumerate() { *d = over(*d, b.at((l + i as i32) as f32 + 0.5 - x, v)); } } }
    }
    /// Pone puntos de color, ya multiplicados por su alfa, en filas de `w`.
    #[allow(clippy::too_many_arguments)]
    fn put(&mut self, px: &[u32], x: i32, y: i32, w: i32, see: bool, ga: u32, ink: Option<u32>) {
        let k = self.clip; let (l, r) = (x.max(k[0]), (x + w).min(k[2])); if r <= l { return; } let h = (px.len() / w as usize) as i32;
        for j in y.max(k[1])..(y + h).min(k[3]) {
            let o = (j - y) as usize * w as usize; let src = &px[o + (l - x) as usize..o + (r - x) as usize]; let dst = self.row(j, l, r);
            if let Some(c) = ink { for (d, &p) in dst.iter_mut().zip(src) { if p >> 24 != 0 { *d = mix(*d, c, (p >> 24) * (c >> 24) / 255); } } continue; } if !see && ga == 255 { dst.copy_from_slice(src); continue; }
            for (d, &p) in dst.iter_mut().zip(src) {
                *d = over(*d, if ga != 255 { thin(p, ga) } else { p });
            }
        }
    }
}

// ---------- pintado de la página ----------
struct Painter<'a> { d: &'a Dom, st: &'a [Style], sty: &'a Styles, l: &'a Lay, ctls: &'a Map<Id, Ctl>, im: &'a mut Images, c: &'a mut Canvas, env: &'a css::Env, sc: f32, /** la caja cuyo fondo ya se ha extendido por toda la ventana */ root: Id, /** con qué se rellenan las letras que dejan ver el fondo, y dónde empieza */ glow: Option<(Blend, f32, f32)>, /** cuántas cajas algo transparentes, y cuántas transformadas, hay unas dentro de otras */ deep: (u8, u8), /** puntos guardados para redondear: hay un tope, por si anidan sin fin */ saved: usize, /** los marcos por los que se ve otra página, y de qué color dejarlos */ holes: (&'a crate::page::Set, u32) }
pub fn fade(c: u32, a: f32) -> u32 { if a >= 1. { c } else { (((c >> 24) as f32 * a) as u32) << 24 | c & 0xFF_FFFF } }
pub fn inter(a: Rect, x: f32, y: f32, w: f32, h: f32) -> Rect { let r = [a[0].max(round(x)), a[1].max(round(y.max(-1e6))), a[2].min(round(x + w)), a[3].min(round((y + h).min(1e6)))]; [r[0], r[1], r[2].max(r[0]), r[3].max(r[1])] }
/// Dónde queda algo de tamaño `n` dentro de una caja, según `object-fit`.
fn fitted(fit: u8, [x, y, w, h]: [f32; 4], n: (f32, f32)) -> [f32; 4] { if fit == 0 || n.0 <= 0. || n.1 <= 0. { return [x, y, w, h]; } let (a, b) = (w / n.0, h / n.1); let r = match fit { 1 => a.min(b), 2 => a.max(b), 3 => 1., _ => a.min(b).min(1.) }; let (nw, nh) = (n.0 * r, n.1 * r); [x + (w - nw) / 2., y + (h - nh) / 2., nw, nh] }
fn marker(n: i32, t: u8) -> String {
    if t <= 4 || n < 1 { return format!("{n}."); } let (mut n, mut r) = (n, String::new());
    if t <= 6 { while n > 0 { r.insert(0, (if t == 5 { b'a' } else { b'A' } + ((n - 1) % 26) as u8) as char); n = (n - 1) / 26; } }
    else if n < 4000 { for (v, s) in [(1000, "m"), (900, "cm"), (500, "d"), (400, "cd"), (100, "c"), (90, "xc"), (50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] { while n >= v { r += s; n -= v; } } if t == 8 { r.make_ascii_uppercase(); } }
    r + "."
}
impl Painter<'_> {
    /// Lo seleccionado y lo encontrado, detrás de sus letras.
    fn marks(&mut self, f: &Frag, s: &Style, ft: &Font, x: f32, y: f32) {
        let (t, l) = (self.l.txt(f.off, f.len), &self.l.marks); let end = f.off + f.len; let first = l.partition_point(|m| m.1 <= f.off);
        for &(a, b, c) in l[first..].iter().take_while(|m| m.0 < end).chain(&self.l.mark) { let space = if b > end && self.l.text.as_bytes().get(end as usize) == Some(&b' ') && !self.l.starts(f.b, end) { ft.width(" ") } else { 0. }; let (a, b) = (a.max(f.off), b.min(end)); if a >= b { continue; } let at = |o: u32| if o == end { f.w + space } else { t.get(..(o - f.off) as usize).map_or(0., |t| crate::marks::wide(ft, t, s.i.letter)) }; self.c.fill(x + at(a), y, x + at(b), y + f.h, c); }
    }
    fn off(&self, y: f32, h: f32) -> bool { y > self.c.clip[3] as f32 || y + h < self.c.clip[1] as f32 }
    fn clipped(&mut self, r: Rect, f: impl FnOnce(&mut Self)) { let keep = self.c.clip; self.c.set_clip(r); f(self); self.c.set_clip(keep); }
    /// Una imagen de fondo o, con `ink`, ese color con la forma de la imagen.
    fn bg_image(&mut self, s: &Layer, of: &Style, ink: Option<u32>, [x, y, w, h]: [f32; 4]) {
        let url = self.sty.strs.get(s.url); let i = if s.grad { 0 } else { match self.im.id(url) { Some(i) if self.im.v[i].state == Load::Ready => i, _ => return } }; let alpha = if ink.is_some() { 1. } else { of.i.alpha }; let (mut iw, mut ih) = if s.grad { (w, h) } else { let im = &self.im.v[i]; (im.w as f32 * self.sc, im.h as f32 * self.sc) };
        if s.grad { if s.w.set() { iw = s.w.at(w); } if s.h.set() { ih = s.h.at(h); } } else if s.fit > 0 { let k = if s.fit == 1 { (w / iw).max(h / ih) } else { (w / iw).min(h / ih) }; iw *= k; ih *= k; } else { let r = ih / iw; let (a, b) = (s.w.set(), s.h.set()); if a { iw = s.w.at(w); if !b { ih = iw * r; } } if b { ih = s.h.at(h); if !a { iw = ih / r; } } }
        if !(iw >= 1. && ih >= 1.) { return; } let dye = if s.grad { let Some(b) = Blend::new(self.env, url, of.i.font_px, of.i.color, alpha, (iw, ih)) else { return }; Some(b) } else { None }; let (px, py) = (s.x.px + s.x.pct * (w - iw), s.y.px + s.y.pct * (h - ih));
        self.clipped(inter(self.c.clip, x, y, w, h), |z| {
            let (mut x0, mut yy) = (x + px, y + py); if s.repeat & 1 != 0 { x0 -= (px / iw).ceil() * iw; } if s.repeat & 2 != 0 { yy -= (py / ih).ceil() * ih; } let mut guard = 0; let bot = (y + h).min(z.c.clip[3] as f32);
            while yy < bot && guard < 20000 { if yy + ih > z.c.clip[1] as f32 { let mut xx = x0; while xx < x + w && guard < 20000 { guard += 1; if let Some(b) = &dye { z.c.shade(b, xx, yy, iw, ih); } else { z.c.image(&mut z.im.v[i], xx, yy, iw, ih, alpha, ink); } if s.repeat & 1 == 0 { break; } xx += iw; } } else { guard += 1; } if s.repeat & 2 == 0 { break; } yy += ih; }
        });
    }
    /// Fondo y bordes.
    /// Lo que pinte `f` en esa caja, con las esquinas redondas: después se devuelve lo que había en ellas.
    fn rounded(&mut self, bx: [f32; 4], r: &[f32; 4], f: impl FnOnce(&mut Self)) {
        let bx = bx.map(f32::round); let [x, y, w, h] = bx; let (r, top) = snug(r, w, h); let mut was = vec![];
        if top >= 1. && self.saved < 16 << 20 { for (i, q) in r.iter().map(|q| q.ceil()).enumerate() { let k = inter(self.c.clip, if i == 1 || i == 2 { x + w - q } else { x }, if i > 1 { y + h - q } else { y }, q, q); if k[2] > k[0] { self.saved += ((k[2] - k[0]) * (k[3] - k[1]).max(0)) as usize; was.push((k, (k[1]..k[3]).flat_map(|j| self.c.row(j, k[0], k[2]).to_vec()).collect::<Vec<u32>>())); } } }
        f(self); for (k, px) in was { let mut px = px.into_iter(); for j in k[1]..k[3] { for (i, d) in (k[0]..).zip(self.c.row(j, k[0], k[2])) { let (Some(o), a) = (px.next(), cover(i as f32 + 0.5, j as f32 + 0.5, bx, &r)) else { return }; if a < 1. { *d = mix(o, *d, (a * 255. + 0.5) as u32); } } } }
    }
    fn backs(&mut self, s: &Style, bx: [f32; 4], r: &[f32; 4]) { if s.back.iter().any(|b| !b.url.is_empty()) { self.rounded(bx, r, |z| for b in s.back.iter().rev().filter(|b| !b.url.is_empty()) { z.bg_image(b, s, None, bx); }); } }
    /// Letras por las que se ve el fondo: se dibujan en negro sobre blanco y lo oscuro dice cuánto poner.
    fn glowing(&mut self, f: &Font, x: f32, y: f32, w: f32, t: &str, s: &Style) {
        let Some((b, gx, gy)) = self.glow.take() else { return }; let em = s.i.font_px; let k = inter(self.c.clip, x - em / 2., y - em / 2., w + em, (f.asc + f.desc) as f32 + em); let was: Vec<u32> = (k[1]..k[3]).flat_map(|j| self.c.row(j, k[0], k[2]).to_vec()).collect();
        self.clipped(k, |z| { z.c.fill(k[0] as f32, k[1] as f32, k[2] as f32, k[3] as f32, 0xFFFF_FFFF); z.c.text(f, x, y, t, 0xFF00_0000, s.i.letter); }); let mut was = was.into_iter();
        for j in k[1]..k[3] { for (i, d) in (k[0]..).zip(self.c.row(j, k[0], k[2])) { let Some(o) = was.next() else { return }; let a = 255 - (*d >> 8 & 255); *d = if a == 0 { o } else { over(o, thin(b.at(i as f32 + 0.5 - gx, j as f32 + 0.5 - gy), a + (a >> 7))) }; } } self.glow = Some((b, gx, gy));
    }
    /// Una foto en su caja, encajada como pida `object-fit`. límite: siempre centrada (`object-position` no se mira)
    fn photo(&mut self, i: usize, s: &Style, inside: [f32; 4]) { let im = &self.im.v[i]; let [x, y, w, h] = fitted(s.fit, inside, (im.w as f32 * self.sc, im.h as f32 * self.sc)); let [bx, by, bw, bh] = inside; let r = if s.fit > 1 { inter(self.c.clip, bx, by, bw, bh) } else { self.c.clip }; self.clipped(r, |z| z.c.image(&mut z.im.v[i], x, y, w, h, s.i.alpha, None)); }
    /// Lo dibujado en un `<canvas>`, a la medida de su caja.
    fn sketch(&mut self, n: Id, s: &Style, inside: [f32; 4]) {
        let Some(b) = self.im.boards.get(&n) else { return }; let Some(p) = b.pic() else { return }; let f = fitted(s.fit, inside, (b.w as f32 * self.sc, b.h as f32 * self.sc)); let (x, y) = (round(f[0]), round(f[1])); let (w, h) = (round(f[0] + f[2]) - x, round(f[1] + f[3]) - y); let ga = (s.i.alpha * 255. + 0.5) as u32;
        let k = inter(self.c.clip, inside[0], inside[1], inside[2], inside[3]); let r = [k[0].max(x), k[1].max(y), k[2].min(x + w), k[3].min(y + h)]; if r[2] <= r[0] || r[3] <= r[1] { return; } let was = self.c.clip; self.c.set_clip(r);
        if (w, h) == (b.w as i32, b.h as i32) { self.c.put(&p.px, x, y, w, !b.solid, ga, None); } else { let px = b.show(w, h, [r[0] - x, r[1] - y, r[2] - x, r[3] - y], s.i.pen & 128 == 0); self.c.put(&px, r[0], r[1], r[2] - r[0], !b.solid, ga, None); } self.c.set_clip(was);
    }
    fn film(&mut self, n: Id, s: &Style, inside: [f32; 4]) {
        let [bx, by, bw, bh] = inside; let clip = inter(self.c.clip, bx, by, bw, bh); if clip[2] <= clip[0] || clip[3] <= clip[1] { return; }
        if is!(self.d.n[n].tag, "video") {
            let size = self.im.av.get(&n).filter(|m| m.pictured()).map(|m| (m.size.0 as f32 * self.sc, m.size.1 as f32 * self.sc)); if let Some(z) = size { let f = fitted(s.fit, inside, z); let (x, y) = (round(f[0]), round(f[1])); let (w, h) = (round(f[0] + f[2]) - x, round(f[1] + f[3]) - y); let ga = (s.i.alpha * 255. + 0.5) as u32; self.clipped(clip, |z| { let c = &mut *z.c; if let Some(m) = z.im.av.get_mut(&n) { m.view(w, h, &mut |px| c.put(px, x, y, w, false, ga, None)); } }); }
            else if let Some(i) = self.im.id(self.d.attr(n, a!("poster"))).filter(|&i| self.im.v[i].state == Load::Ready) { self.photo(i, &Style { fit: s.fit.max(1), ..*s }, inside); }
        }
        if !self.d.has(n, a!("controls")) { return; } let sc = self.sc; let b = crate::media::BAR * sc; let y = by + bh - b; let (on, muted, t, len) = self.im.av.get(&n).map_or((false, false, 0., f64::NAN), |m| (!m.paused, m.muted, m.time(), m.length())); let film = is!(self.d.n[n].tag, "video"); let bw = if film { bw - 32. * sc } else { bw }; let (x0, x1) = crate::media::track(bw, sc); let white = 0xFFFF_FFFF;
        self.clipped(clip, |z| {
            let c = &mut *z.c; c.fill(bx, y, bx + bw + if film { 32. * sc } else { 0. }, by + bh, 0xB000_0000); if film { let (u, v, q, e) = (bx + bw + 2. * sc, y + b / 2. - 6. * sc, 14. * sc, 4. * sc); let t = 2. * sc; for (x, w) in [(u, 1.), (u + q, -1.)] { for (y, h) in [(v, 1.), (v + 12. * sc, -1.)] { let (a, b) = (x + w * e, y + h * t); c.fill(x.min(a), y.min(b), x.max(a), y.max(b), white); let (a, b) = (x + w * t, y + h * e); c.fill(x.min(a), y.min(b), x.max(a), y.max(b), white); } } } let m = y + b / 2.; let q = 6. * sc; if on { c.fill(bx + 14. * sc, m - q, bx + 18. * sc, m + q, white); c.fill(bx + 22. * sc, m - q, bx + 26. * sc, m + q, white); } else { let k = round(2. * q); for i in 0..k { let v = i as f32; c.fill(bx + 14. * sc, m - q + v, bx + 14. * sc + (q - (v + 0.5 - q).abs()) * 2., m - q + v + 1., white); } }
            let say = |v: f64| if v.is_finite() { let v = v as u32; if v >= 3600 { format!("{}:{:02}:{:02}", v / 3600, v / 60 % 60, v % 60) } else { format!("{}:{:02}", v / 60, v % 60) } } else { "-:--".into() }; let f = font_at(font_family(b"system-ui"), round(12. * sc), 400, false); c.text(&f, bx + 38. * sc, m - (f.asc + f.desc) as f32 / 2., &format!("{} / {}", say(t), say(len)), white, 0.);
            if x1 > x0 { c.fill(bx + x0, m - 2. * sc, bx + x1, m + 2. * sc, 0x60FF_FFFF); let p = if len.is_finite() && len > 0. { (t / len).clamp(0., 1.) as f32 } else { 0. }; let e = bx + x0 + (x1 - x0) * p; c.fill(bx + x0, m - 2. * sc, e, m + 2. * sc, white); let d = 10. * sc; c.rrect(e - d / 2., m - d / 2., d, d, &[d / 2.; 4], white, None); }
            let v = bx + bw - 30. * sc; c.fill(v, m - 3. * sc, v + 4. * sc, m + 3. * sc, white); for i in 0..round(6. * sc) { let e = i as f32; c.fill(v + 4. * sc + e, m - 3. * sc - e, v + 5. * sc + e, m + 3. * sc + e, white); } if muted { for i in 0..round(12. * sc) { let e = i as f32; c.fill(v + 1. * sc + e, m - 7. * sc + e, v + 4. * sc + e, m - 5. * sc + e, 0xFFFF_5555); } } else { c.fill(v + 13. * sc, m - 4. * sc, v + 15. * sc, m + 4. * sc, white); }
        });
    }
    /// En papel, los colores claros se oscurecen: detrás no llevan su fondo.
    fn ink(&self, s: &Style, c: u32) -> u32 { if !self.env.paper || s.i.exact { return c; } let [b, g, r, a] = c.to_le_bytes().map(u32::from); let l = (r * 3 + g * 6 + b) / 10; if l < 150 { return c; } let k = |v: u32| v * 100 / l; a << 24 | k(r).min(255) << 16 | k(g).min(255) << 8 | k(b).min(255) }
    /// Lo que ya está pintado debajo de una caja de cristal, por su filtro. Más allá de sus bordes sigue el color del borde.
    fn pane(&mut self, s: &Style, bx: [f32; 4], r: &[f32; 4]) {
        let v = crate::veil::glass(self.env, self.sty.strs.get(s.glass), s.i.font_px); if v.acts.is_empty() || s.i.alpha <= 0. { return; } let [x, y, w, h] = bx.map(f32::round); let on = inter(self.c.clip, x, y, w, h); if on[0] >= on[2] || on[1] >= on[3] { return; }
        let (far, me) = (v.far().min(200.).ceil() as i32, inter([0, 0, self.c.w, self.c.h], x, y, w, h)); let all = [on[0] - far, on[1] - far, on[2] + far, on[3] + far]; let (aw, ah) = ((all[2] - all[0]) as usize, (all[3] - all[1]) as usize); if aw * ah > 24 << 20 { return; }
        let mut px = Vec::with_capacity(aw * ah); for j in all[1]..all[3] { let l = self.c.row(j.clamp(me[1], me[3] - 1), me[0], me[2]); px.extend((all[0]..all[2]).map(|i| l[(i.clamp(me[0], me[2] - 1) - me[0]) as usize] | 0xFF00_0000)); } v.run(&mut px, aw, ah);
        self.rounded(bx, r, |z| for j in on[1]..on[3] { let at = (j - all[1]) as usize * aw + (on[0] - all[0]) as usize; let hole = (!z.holes.0.is_empty()).then_some(z.holes.1); for (d, p) in z.c.row(j, on[0], on[2]).iter_mut().zip(&px[at..]) { if Some(*d) != hole { *d = *d & 0xFF00_0000 | p & 0xFF_FFFF; } } });
    }
    fn deco(&mut self, s: &Style, x: f32, y: f32, w: f32, h: f32) {
        let bare; let s = if self.env.paper && !s.i.exact { bare = Style { bg: 0, back: [css::BARE; css::LAYERS], shade: shade::NONE, btext: false, ..*s }; &bare } else { s };
        let (r, al) = (s.radius.map(|l| l.at(w.min(h))), s.i.alpha); let far = shade::far(&s.shade); if far > 0. && !self.off(y - far, h + 2. * far) { for q in s.shade.iter().rev().filter(|q| !q.inset) { self.c.shadow([x, y, w, h], &r, &s.bw, q, al); } } if self.off(y, h) { return; } if !s.glass.is_empty() && !self.env.paper { self.pane(s, [x, y, w, h], &r); }
        if s.btext { let b = s.back.iter().find(|b| b.grad).and_then(|b| Blend::new(self.env, self.sty.strs.get(b.url), s.i.font_px, s.i.color, al, (w, h))); self.glow = Some((b.unwrap_or_else(|| Blend::flat(if s.bg >> 24 != 0 { s.bg } else { 0xFF80_8080 }, al)), x, y)); }   // límite: letras rellenas con una foto, en gris
        else if !s.mask.url.is_empty() && !s.mask.grad { if s.bg >> 24 != 0 { self.bg_image(&s.mask, s, Some(fade(s.bg, al)), [x, y, w, h]); } } else { self.c.rrect(x, y, w, h, &r, fade(s.bg, al), None); self.backs(s, [x, y, w, h], &r); }
        for q in s.shade.iter().rev().filter(|q| q.inset) { self.c.shadow([x, y, w, h], &r, &s.bw, q, al); }
        let b = &s.bw; if b.iter().all(|&v| v == 0.) { return; }
        if r.iter().any(|&v| v >= 1.) { self.c.round(x, y, w, h, &r, s.bc.map(|c| fade(c, al)), Some(b)); return; }
        for i in 0..4 {
            let col = fade(s.bc[i], al); if b[i] == 0. || col >> 24 == 0 { continue; } let (x0, y0, x1, y1) = (if i == 1 { x + w - b[1] } else { x }, if i == 2 { y + h - b[2] } else { y }, if i == 3 { x + b[3] } else { x + w }, if i == 0 { y + b[0] } else { y + h });
            if w <= b[1] + b[3] && h <= b[0] + b[2] && b[1] + b[3] > 0. && b[0] + b[2] > 0. { self.triangle(b, [x, y, w, h], i, col); continue; }   // truco de los triángulos con bordes
            if s.bs[i] == 1 { self.c.fill(x0, y0, x1, y1, col); continue; } let st = b[i] * if s.bs[i] == 2 { 3. } else { 1. }; let k = self.c.clip.map(|v| v as f32);
            if i & 1 == 1 { let mut q = y0.max(y0 + ((k[1] - y0) / (2. * st)).floor() * 2. * st); while q < y1.min(k[3]) { self.c.fill(x0, q, x1, (q + st).min(y1), col); q += 2. * st; } } else { let mut q = x0.max(x0 + ((k[0] - x0) / (2. * st)).floor() * 2. * st); while q < x1.min(k[2]) { self.c.fill(q, y0, (q + st).min(x1), y1, col); q += 2. * st; } }
        }
    }
    fn triangle(&mut self, b: &[f32; 4], [x, y, w, h]: [f32; 4], side: usize, col: u32) {
        let (cx, cy) = (x + b[3], y + b[0]); let v = side == 0 || side == 2;
        for k in 0..(if v { h } else { w }).min(1e4) as i32 {
            let k = k as f32;
            if v { let yy = y + k + 0.5; if (side == 0) != (yy < cy) { continue; } let t = if side == 0 { (cy - yy) / (cy - y).max(1.) } else { (yy - cy) / (y + h - cy).max(1.) }; self.c.fill(cx - (cx - x) * t, y + k, cx + (x + w - cx) * t, y + k + 1., col); }
            else { let xx = x + k + 0.5; if (side == 3) != (xx < cx) { continue; } let t = if side == 3 { (cx - xx) / (cx - x).max(1.) } else { (xx - cx) / (x + w - cx).max(1.) }; self.c.fill(x + k, cy - (cy - y) * t, x + k + 1., cy + (y + h - cy) * t, col); }
        }
    }
    fn slider(&mut self, n: Id, v: &str, s: &Style, inside: [f32; 4]) {
        let (l, of, sc) = (self.st, self.sty.of[n as usize], self.sc); let st = [1, 2].map(|k| l.get(of[k] as usize)); let p = dial::parts(s, st, dial::Dial::of(self.d, n).part(v), [inside[2], inside[3]], sc); let off = dial::off(self.d, n); let c = |c: u32| fade(c, s.i.alpha); let (grey, on) = (c(if off { 0xFFCB_CBCB } else { 0xFFB2_B2B2 }), c(if off { 0xFFCB_CBCB } else { s.i.accent }));
        let at = |r: [f32; 4]| [r[0] + inside[0], r[1] + inside[1], r[2], r[3]]; let ([x, y, w, h], [tx, ty, tw, th]) = (at(p.rail), at(p.thumb)); if !s.plain {   // el carril de siempre, lleno hasta el tirador
            let (q, b) = ((8. * sc).round(), sc.round().max(1.)); let r = if p.tall { [(x + (w - q) / 2.).round(), snap(y), q, h.round()] } else { [x.round(), snap(y + (h - q) / 2.), w.round(), q] }; self.c.rrect(r[0], r[1], r[2], r[3], &[q; 4], grey, None); self.c.rrect(r[0] + b, r[1] + b, r[2] - 2. * b, r[3] - 2. * b, &[q; 4], c(0xFFEF_EFEF), None);
            let mid = [tx + tw / 2., ty + th / 2.]; let f = match (p.tall, p.back) { (false, false) => [r[0], r[1], mid[0] - r[0], q], (false, true) => [mid[0], r[1], r[0] + r[2] - mid[0], q], (true, false) => [r[0], r[1], q, mid[1] - r[1]], _ => [r[0], mid[1], q, r[1] + r[3] - mid[1]] }; self.c.rrect(f[0], f[1], f[2], f[3], &[q; 4], on, None);
        }
        if let Some(k) = st[0].filter(|k| k.display != css::Display::None) { self.deco(k, x, y, w, h); }
        match st[1] { Some(k) if k.plain => if k.display != css::Display::None { self.deco(k, tx, ty, tw, th); }, _ => self.c.rrect(tx, ty, tw, th, &[tw; 4], on, None) }
    }
    fn control(&mut self, k: &Bx, s: &Style, x: f32, y: f32, [ix, iy, iw, ih]: [f32; 4]) {
        let (d, n) = (self.d, k.node); let Some(ct) = self.ctls.get(&n) else { return }; let f = font(s); let t = if is!(d.n[n].tag, "input") { atom(d.attr(n, a!("type"))) } else { d.n[n].tag }; let mut col = fade(self.ink(s, s.i.color), s.i.alpha); let mid = iy + (ih - (f.asc + f.desc) as f32) / 2.;
        if is!(t, "range") { let r = if s.clip { inter(self.c.clip, ix - k.p[3], iy - k.p[0], iw + k.p[1] + k.p[3], ih + k.p[0] + k.p[2]) } else { self.c.clip }; self.clipped(r, |z| z.slider(n, &ct.value, s, [ix, iy, iw, ih])); return; }
        if is!(t, "file") { let (em, r) = (f.width("0"), if s.clip { inter(self.c.clip, ix, iy, iw + 1., ih) } else { self.c.clip }); let w = f.width(&pick()) + em * 1.6; self.clipped(r, |z| { z.c.rrect(ix, iy, w, ih, &[3.; 4], fade(0xFF76_7676, s.i.alpha), None); z.c.rrect(ix + 1., iy + 1., w - 2., ih - 2., &[2.; 4], fade(0xFFEF_EFEF, s.i.alpha), None); z.c.text(&f, ix + em * 0.8, mid, &pick(), fade(0xFF00_0000, s.i.alpha), 0.); z.c.text(&f, ix + w + em * 0.6, mid, &picked(Some(ct)), col, 0.); }); return; }
        if is!(t, "checkbox" | "radio") { if ct.checked && !s.plain {
                if is!(t, "radio") { let q = (k.w * 0.2).max(2.); self.c.rrect(x + q, y + q, k.w - 2. * q, k.h - 2. * q, &[k.w; 4], s.i.accent, None); return; }
                self.c.rrect(x, y, k.w, k.h, &[k.w * 0.15; 4], s.i.accent, None); let u = k.w / 13.; for i in 0..14 { let i = i as f32 * 0.5; let (px, py) = if i < 2.5 { (2.8 + i, 6.2 + i) } else { (2.8 + i, 11.2 - i) }; self.c.fill(x + px * u, y + py * u, x + (px + 1.1) * u, y + (py + 1.9) * u, 0xFFFF_FFFF); }
            } return; }
        if is!(t, "color") { let v = u32::from_str_radix(ct.value.get(1..).unwrap_or("0"), 16).unwrap_or(0); self.c.rrect(ix, iy, iw, ih, &[2.; 4], fade(0xFF00_0000 | v, s.i.alpha), None); return; }
        let when = if is!(d.n[n].tag, "input") { crate::dates::kind(t) } else { None };
        let btn = is!(t, "submit" | "button" | "reset"); let sel = is!(t, "select"); let mut v = if sel { crate::page::chosen(d, Some(ct), n).first().map_or(String::new(), |&o| d.text_of(o).text().trim().to_string()) } else if is!(t, "password") { "●".repeat(ct.value.chars().count()) } else if let Some(k) = when { crate::dates::show(k, &ct.value) } else { ct.value.clone() };
        if v.is_empty() && !btn && !sel { v = when.map_or_else(|| d.attr(n, a!("placeholder")).text(), |k| crate::dates::model(k).into()); col = fade(if s.hint != 0 { s.hint } else { 0xFF75_7575 }, s.i.alpha); }
        self.clipped(inter(self.c.clip, ix, iy, iw + 1., ih), |z| {
            if is!(t, "textarea") {
                let (mut yy, lh) = (iy, (f.asc + f.desc + f.gap) as f32);
                for line in v.split('\n') { let mut p = 0; loop { let (mut e, mut w) = (p, 0.); for c in line[p..].chars() { let cw = f.width(c.encode_utf8(&mut [0; 4])); if w + cw > iw && e > p { break; } w += cw; e += c.len_utf8(); } z.c.text(&f, ix, yy, &line[p..e], col, 0.); yy += lh; p = e; if p >= line.len() || yy > iy + ih { break; } } if yy > iy + ih { break; } }
            } else { use crate::css::Al; let w = if btn || s.i.align != Al::Start { f.width(&v) } else { 0. }; let tx = if btn || s.i.align == Al::Center { ix + ((iw - w) / 2.).max(0.) } else if s.i.align == Al::End { ix + iw - w } else { ix }; z.c.text(&f, tx, mid, &v, col, 0.); }
        });
        if let Some(k) = when.filter(|_| !s.plain) { let g = font_at(font_family(crate::plat::ICONS), (14. * self.sc) as i32, 400, false); let t = if k == crate::dates::Kind::Time { "\u{E121}" } else { "\u{E787}" }; self.c.text(&g, ix + iw - g.width(t), iy + (ih - (g.asc + g.desc) as f32) / 2., t, fade(self.ink(s, s.i.color), s.i.alpha), 0.); }
        if sel && !s.plain { let u = self.sc; let (ax, ay) = (ix + iw - 8. * u, iy + ih / 2. - 2. * u); for k in 0..(4. * u) as i32 { let k = k as f32; self.c.fill(ax + k, ay + k, ax + 8. * u - k, ay + k + 1., col); } }
    }
}
impl Painter<'_> {
    /// Lo que pinte `f` en un lienzo aparte de ese tamaño, con su transparencia: se pinta sobre negro y sobre blanco, y lo que cambia de uno a otro es lo que se ve a través.
    fn apart(&mut self, w: i32, h: i32, f: &mut dyn FnMut(&mut Self)) -> Vec<u32> {
        let mut draw = |c: u32| -> Vec<u32> { let Some(mut t) = Canvas::new(w, h) else { return vec![0; (w * h) as usize] }; t.gray = true; t.px.fill(c); std::mem::swap(self.c, &mut t); let glow = self.glow.take(); self.deep.1 += 1; f(self); self.deep.1 -= 1; self.glow = glow; std::mem::swap(self.c, &mut t); t.px };
        let mut px = draw(0); let white = draw(0xFF_FFFF); for (d, w) in px.iter_mut().zip(white) { let a = 255 - (w >> 8 & 255).saturating_sub(*d >> 8 & 255); *d = if a == 0 { 0 } else { a << 24 | *d & 0xFF_FFFF }; } px
    }
    /// La raya de alrededor (`outline`).
    fn ring(&mut self, s: &Style, x: f32, y: f32, w: f32, h: f32) { if !s.rings() || self.env.paper { return; } let g = s.ol[0] + s.ol[1]; let r = s.radius.map(|l| match l.at(w.min(h)) { r if r > 0. => (r + g).max(0.), _ => 0. }); self.c.rrect(x - g, y - g, w + 2. * g, h + 2. * g, &r, fade(s.oc, s.i.alpha), Some(&[s.ol[0]; 4])); }
}
impl Eye for Painter<'_> {
    fn own(&mut self, b: Id, x: f32, y: f32, clip: Rect) {
        let k = &self.l.b[b]; let s = &self.st[k.st as usize]; if k.anon || matches!(k.ty, Ty::Inline | Ty::Text) || !s.i.visible { return; } self.c.set_clip(clip);
        let inside = [x + k.bd[3] + k.p[3], y + k.bd[0] + k.p[0], k.w - k.bd[1] - k.bd[3] - k.p[1] - k.p[3], k.h - k.bd[0] - k.bd[2] - k.p[0] - k.p[2]];
        if k.node == self.root { self.deco(&Style { bg: 0, back: [css::BARE; css::LAYERS], ..*s }, x, y, k.w, k.h); } else { self.deco(s, x, y, k.w, k.h); } self.ring(s, x, y, k.w, k.h); if k.ty == Ty::Ctl { self.control(k, s, x, y, inside); }
        if k.ty == Ty::Img && is!(self.d.n[k.node].tag, "video" | "audio") { self.film(k.node, s, inside); }
        if k.ty == Ty::Img && !self.env.paper && self.holes.0.contains(&k.node) { let [ix, iy, iw, ih] = inside; let (r, c) = (s.radius.map(|l| (l.at(k.w.min(k.h)) - (ix - x)).max(0.)), self.holes.1); self.rounded(inside, &r, |z| z.c.fill(ix, iy, ix + iw, iy + ih, c)); }
        if k.ty == Ty::Img && is!(self.d.n[k.node].tag, "canvas") { self.sketch(k.node, s, inside); }
        if k.ty == Ty::Img && is!(self.d.n[k.node].tag, "img") { if let Some(i) = self.im.id(img_src(self.d, k.node)) {
            let [ix, iy, iw, ih] = inside; let im = &mut self.im.v[i];
            if im.state == Load::Ready { let r = s.radius.map(|l| l.at(k.w.min(k.h)) - (ix - x)); self.rounded([ix, iy, iw, ih], &r.map(|q| q.max(0.)), |z| z.photo(i, s, inside)); } else if im.failed() && iw > 8. { let alt = self.d.attr(k.node, a!("alt")).text(); let f = font(s); self.clipped(inter(self.c.clip, ix, iy, iw + 1., ih), |z| z.c.text(&f, ix, iy, &alt, fade(0xFF66_6666, s.i.alpha), 0.)); }
        } }
        // límite: se dibuja cada vez que se pinta; guardarlo hecho, si una página con muchos va a tirones
        if k.ty == Ty::Img && is!(self.d.n[k.node].tag, "svg") { let [ix, iy, iw, ih] = inside; let (ox, oy) = (round(ix), round(iy)); let r = inter(clip, ix, iy, iw, ih); if r[2] > r[0] && r[3] > r[1] { let px = svg::draw(self.d, self.sty, k.node, (iw, ih), [r[0] - ox, r[1] - oy, r[2] - ox, r[3] - oy], self.sc); self.c.put(&px, r[0], r[1], r[2] - r[0], true, 255, None); } }
        if k.marker != 0 && s.i.list != 0 {
            let f = font(s); let (em, asc, col) = (s.i.font_px, f.asc as f32, fade(self.ink(s, s.i.color), s.i.alpha)); let bl = y + if k.base >= 0. { k.base } else { k.bd[0] + k.p[0] + asc };
            if s.i.list <= 3 { let d = (em * 0.36).round(); let r = if s.i.list == 3 { 0. } else { d }; let one = [self.sc; 4]; self.c.rrect(x - em * 0.95, bl - em * 0.28 - d / 2., d, d, &[r; 4], col, (s.i.list == 2).then_some(&one)); } else { let m = marker(k.marker, s.i.list); self.c.text(&f, x - f.width(&m) - em * 0.4, bl - asc, &m, col, 0.); }
        }
    }
    fn veil(&mut self, w: &Walk, b: Id, v: &Veil, (x, y): (f32, f32), clip: Rect, go: Go<Self>) {
        let size = |r: Rect| ((r[2] - r[0]) as usize, (r[3] - r[1]) as usize);
        if v.plain() {   // solo recorta: se pinta encima y se devuelve lo que había fuera de la forma
            let (n, m) = size(clip); if n * m > 16 << 20 || self.saved > 32 << 20 { return go(self, w, (0., 0.), clip); } let was: Vec<u32> = (clip[1]..clip[3]).flat_map(|j| self.c.row(j, clip[0], clip[2]).to_vec()).collect(); self.saved += n * m; go(self, w, (0., 0.), clip); let a = v.cover((x - clip[0] as f32, y - clip[1] as f32), n, m);
            for (j, (o, a)) in (clip[1]..clip[3]).zip(was.chunks(n).zip(a.chunks(n))) { for (d, (&o, &a)) in self.c.row(j, clip[0], clip[2]).iter_mut().zip(o.iter().zip(a)) { if a < 255 { *d = mix(o, *d, a as u32); } } } return;
        }
        // hace falta lo que se ve y, si se emborrona, lo de alrededor
        let (r, far) = (self.l.reach(self.st, b), v.far()); let to = inter(clip, x + r[0] - far - 1., y + r[1] - far - 1., r[2] - r[0] + 2. * far + 2., r[3] - r[1] + 2. * far + 2.); if to[2] <= to[0] || to[3] <= to[1] { return; }
        let e = far.ceil() as i32; let q = inter([to[0] - e, to[1] - e, to[2] + e, to[3] + e], x + r[0] - far - 1., y + r[1] - far - 1., r[2] - r[0] + 2. * far + 2., r[3] - r[1] + 2. * far + 2.); let (n, m) = size(q); if n * m > 12 << 20 || self.deep.1 > 3 { return go(self, w, (0., 0.), clip); } let (l, t) = (q[0] as f32, q[1] as f32); let all = [0, 0, n as i32, m as i32];
        let mut px = self.apart(n as i32, m as i32, &mut |z| go(z, &w.within(all, [w.at[0] - l, w.at[1] - t]), (-l, -t), all)); v.run(&mut px, n, m); let cut = |px: &mut [u32], a: &mut dyn Iterator<Item = u32>| for (p, a) in px.iter_mut().zip(a) { if a < 255 { *p = thin(*p, a); } };
        if !v.form.is_empty() { let a = v.cover((x - l, y - t), n, m); cut(&mut px, &mut a.iter().map(|&a| a as u32)); }
        if v.mask { let k = &self.l.b[b]; let (s, bx) = (&self.st[k.st as usize], [x - l, y - t, k.w, k.h]); let a = self.apart(n as i32, m as i32, &mut |z| z.bg_image(&s.mask, &{ let mut s = *s; s.i.alpha = 1.; s }, None, bx)); cut(&mut px, &mut a.iter().map(|a| a >> 24)); }
        for j in to[1]..to[3] { let o = (j - q[1]) as usize * n + (to[0] - q[0]) as usize; for (d, &p) in self.c.row(j, to[0], to[2]).iter_mut().zip(&px[o..]) { if p != 0 { *d = if v.blend == 0 { over(*d, p) } else { crate::board::blend(v.blend, *d | 0xFF00_0000, p) }; } } }
    }
    fn round(&mut self, b: Id, (x, y): (f32, f32), clip: Rect, f: &mut dyn FnMut(&mut Self)) {
        let k = &self.l.b[b]; let (m, e) = (k.w.min(k.h), k.bd); let r = self.st[k.st as usize].radius.map(|l| (l.at(m) - e[0]).max(0.)); self.c.set_clip(clip); self.rounded([x + e[3], y + e[0], k.w - e[1] - e[3], k.h - e[0] - e[2]], &r, |z| f(z));
    }
    /// Una raya fina a la derecha, que no quita sitio.
    fn bar(&mut self, b: Id, r: &Roll, (x, y): (f32, f32), clip: Rect) {
        let k = &self.l.b[b]; let s = self.sc; if self.env.paper || self.st[k.st as usize].roll >> 6 != 0 { return; } let Some((top, long)) = r.thumb(s) else { return };
        self.c.set_clip(clip); self.c.rrect(x + k.bd[3] + r.size[0] - 8. * s, y + k.bd[0] + top + 2. * s, 6. * s, long - 4. * s, &[3. * s; 4], 0x8080_8080, None);
    }
    fn frag(&mut self, f: &Frag, ax: f32, ay: f32, clip: Rect) {
        self.c.set_clip(clip); let k = &self.l.b[f.b]; let mut s = &self.st[k.st as usize]; let (al, mut t) = (self.l.faint(f.b), None); if al < 1. { t = Some(*s); } if let Some(t) = &mut t { t.i.alpha = al; s = t; } let (x, y) = (ax + f.x, ay + f.y); let far = shade::far(&s.i.shade); if !s.i.visible || self.off(y - far, f.h + 2. * far) { return; }
        if f.deco { self.deco(s, x, y, f.w, f.h); self.ring(s, x, y, f.w, f.h); return; } if k.ty != Ty::Text { return; }
        let ft = font(s); let col = fade(self.ink(s, s.i.color), s.i.alpha); if self.l.mark.is_some() || !self.l.marks.is_empty() { self.marks(f, s, &ft, x, y); } if far > 0. && (!self.env.paper || s.i.exact) { for q in s.i.shade.iter().rev() { self.c.text_shadow(&ft, x, y, f.w, self.l.txt(f.off, f.len), s.i.letter, q, s.i.alpha); } } if s.i.lit && s.i.color >> 24 < 255 && (!self.env.paper || s.i.exact) { let l = self.l; self.glowing(&ft, x, y, f.w, l.txt(f.off, f.len), s); } self.c.text(&ft, x, y, self.l.txt(f.off, f.len), col, s.i.letter);
        if s.i.deco != 0 { let (th, asc) = ((s.i.font_px / 14.).round().max(1.), ft.asc as f32); let base = snap(y) + asc; if s.i.deco & 1 != 0 { self.c.fill(x, base + th, x + f.w, base + 2. * th, col); } if s.i.deco & 2 != 0 { let m = snap(base - asc * 0.3); self.c.fill(x, m, x + f.w, m + th, col); } }
    }
    /// Lo algo transparente se pinta entero encima de lo que hay, y luego se deja ver parte de lo que había.
    /// Lo transformado se dibuja aparte, sobre negro y sobre blanco: lo que cambia de uno a otro es lo que tiene de transparente.
    // límite: se dibuja cada vez, al tamaño de antes de transformarlo; al agrandarlo mucho se ve borroso
    fn group(&mut self, w: &Walk, b: Id, f: &Fx, (x, y): (f32, f32), clip: Rect, go: Go<Self>) {
        let op = (f.op * 255. + 0.5) as u32; if op == 0 { return; } let r = self.l.reach(self.st, b); let q = f.bounds(r); let to = inter(clip, x + q[0] - 1., y + q[1] - 1., q[2] - q[0] + 2., q[3] - q[1] + 2.); if to[2] <= to[0] || to[3] <= to[1] { return; }
        if let Some((dx, dy)) = f.slide() {
            if self.deep.0 > 12 { return go(self, w, (dx, dy), to); } let was: Vec<u32> = (to[1]..to[3]).flat_map(|j| self.c.row(j, to[0], to[2]).to_vec()).collect(); self.deep.0 += 1; go(self, w, (dx, dy), to); self.deep.0 -= 1;
            for (j, o) in (to[1]..to[3]).zip(was.chunks((to[2] - to[0]) as usize)) { for (d, &o) in self.c.row(j, to[0], to[2]).iter_mut().zip(o) { if *d != o { *d = mix(o, *d, op); } } } return;
        }
        let Some(i) = svg::undo(&f.m) else { return }; let e = Fx { m: i, ..*f }.bounds([to[0] as f32 - x, to[1] as f32 - y, to[2] as f32 - x, to[3] as f32 - y]); let l = [(x + r[0].max(e[0])).floor() - 1., (y + r[1].max(e[1])).floor() - 1.]; let (wd, h) = ((x + r[2].min(e[2])).ceil() + 1. - l[0], (y + r[3].min(e[3])).ceil() + 1. - l[1]);
        if !(wd > 0. && h > 0. && wd * h < 12e6) || self.deep.1 > 3 { return; } let (wd, h) = (wd as i32, h as i32); let go = &mut *go;
        let px = self.apart(wd, h, &mut |z| go(z, &w.within([0, 0, wd, h], [w.at[0] - l[0], w.at[1] - l[1]]), (-l[0], -l[1]), [0, 0, wd, h]));
        let at = |x: i32, y: i32| if x < 0 || y < 0 || x >= wd || y >= h { 0 } else { px[(y * wd + x) as usize] }; let half = |a: u32, b: u32, t: u32| ((a & 0xFF_00FF) * (256 - t) + (b & 0xFF_00FF) * t) >> 8 & 0xFF_00FF | ((a >> 8 & 0xFF_00FF) * (256 - t) + (b >> 8 & 0xFF_00FF) * t) & 0xFF00_FF00;
        for j in to[1]..to[3] {
            let p = svg::to(&i, (to[0] as f32 + 0.5 - x, j as f32 + 0.5 - y)); let (mut u, mut v) = (p.0 + x - l[0] - 0.5, p.1 + y - l[1] - 0.5); for d in self.c.row(j, to[0], to[2]) {
                let (a, b) = (u.floor(), v.floor()); if a >= -1. && b >= -1. && a < wd as f32 && b < h as f32 { let (tu, tv) = (((u - a) * 256.) as u32, ((v - b) * 256.) as u32); let (a, b) = (a as i32, b as i32); let c = half(half(at(a, b), at(a + 1, b), tu), half(at(a, b + 1), at(a + 1, b + 1), tu), tv); if c != 0 { *d = over(*d, if op < 255 { thin(c, op) } else { c }); } } u += i[0]; v += i[1];
            }
        }
    }
}
/// Pinta en `c` una hoja, ya colocada para papel: dónde cae el principio de la página, y qué parte de `c` es suya. Lo fijo sale una vez, arriba del todo, y lo pegajoso no se mueve de su sitio.
pub fn paint_paper(p: &mut Page, c: &mut Canvas, [x, y]: [f32; 2], all: Rect) {
    c.px.fill(0xFFFF_FFFF); c.set_clip(all); let all = c.clip; if p.lay.b.0.is_empty() || all[3] <= all[1] { return; } let of = |n: Id| p.sty.of.get(n as usize).filter(|s| s[0] != NONE).map(|s| &p.sty.v[s[0] as usize]);
    if let Some(s) = [p.dom.html, p.dom.body].into_iter().filter_map(of).find(|s| s.i.exact && s.bg >> 24 != 0) { c.fill(all[0] as f32, all[1] as f32, all[2] as f32, all[3] as f32, s.bg); }
    let mut z = Painter { d: &p.dom, st: &p.sty.v, sty: &p.sty, l: &p.lay, ctls: &p.ctls, im: &mut p.im, c, env: &p.env, sc: p.env.s, root: p.dom.html, glow: None, deep: (0, 0), saved: 0, holes: (&p.holes, p.hole) };
    Walk { halo: p.sty.halo, port: (-1e9, 1e10, all), ..Walk::new(&p.lay, &p.sty.v, all, [x, y], p.env.vh) }.go(&mut z, x, y);
}
/// Pinta en `c` la franja de la página que empieza `top` píxeles por debajo de lo visible.
pub fn paint_page(p: &mut Page, c: &mut Canvas, sx: f32, sy: f32, top: f32) {
    let of = |n: Id| p.sty.of.get(n as usize).filter(|s| s[0] != NONE).map(|s| &p.sty.v[s[0] as usize]); let (mut cs, mut root) = (of(p.dom.html), p.dom.html); if cs.is_some_and(|s| s.bg >> 24 == 0 && s.back.iter().all(|b| b.url.is_empty())) { if let Some(b) = of(p.dom.body) { (cs, root) = (Some(b), p.dom.body); } }
    let (w, h) = (c.w as f32, c.h as f32); c.no_clip(); let night = of(p.dom.html).is_some_and(|s| s.i.dark == 1) && p.back == 0xFFFF_FFFF; c.fill(0., 0., w, h, if night { 0xFF12_1212 } else { p.back }); if let Some(s) = cs { c.fill(0., 0., w, h, s.bg); } if p.lay.b.0.is_empty() { return; }
    let mut z = Painter { d: &p.dom, st: &p.sty.v, sty: &p.sty, l: &p.lay, ctls: &p.ctls, im: &mut p.im, c, env: &p.env, sc: p.env.s, root, glow: None, deep: (0, 0), saved: 0, holes: (&p.holes, p.hole) };
    if let Some(s) = cs { z.backs(s, [-sx, -sy - top, p.lay.w, p.lay.h], &[0.; 4]); }
    Walk { halo: p.sty.halo, ..Walk::new(&p.lay, &p.sty.v, [0, 0, z.c.w, z.c.h], [0., -top], p.env.vh) }.go(&mut z, -sx, -sy - top);
}
