//! Parser HTML: de bytes a árbol DOM, tolerante con HTML mal formado.
use crate::util::*;
use crate::{a, is, net, sw};
use std::borrow::Cow;
use std::sync::{Arc, OnceLock, Weak, atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}};
use std::{cell::RefCell, collections::HashMap};

#[derive(Clone)]
pub struct Node {
    /// 0 = nodo de texto
    pub tag: Atom,
    pub parent: Id, pub first: Id, pub last: Id, pub next: Id, pub prev: Id,
    attrs: u32, text: Span, pub id: Atom, cls: Span,
    /// Posición entre hermanos (desde 1) y número de hijos elemento.
    pub idx: u32, pub nelem: u32, /** formulario al que pertenece; en el contenido de un `<template>`, el propio template */ pub form: Id, pub fl: u8,
    /** qué es exactamente: de un texto, 0, `CDATA`, `PI`, `DOCTYPE` o `ATTR`; de un elemento, su espacio de nombres (0 el de HTML, o el de los dibujos si lleva `SVG`), `MATH` o `OTHER`; de un documento, `XML`, `QUIRKS` y `HALF` */ pub kind: u8,
}
/// Marcas de un nodo: de SVG, comentario, fragmento suelto, hueco libre y script que ya se ha lanzado (o que no hay que lanzar).
pub const SVG: u8 = 1; pub const COMMENT: u8 = 2; pub const FRAG: u8 = 4; pub const FREE: u8 = 8; pub const RAN: u8 = 16; /** casilla marcada */ pub const ON: u8 = 32; /** la ha hecho una extensión */ pub const MINE: u8 = 64; /** campo con algo escrito */ pub const FULL: u8 = 128;
const BLANK: Node = Node { tag: 0, parent: NONE, first: NONE, last: NONE, next: NONE, prev: NONE, attrs: NONE, text: Span { o: 0, l: 0 }, id: 0, cls: Span { o: 0, l: 0 }, idx: 0, nelem: 0, form: NONE, fl: 0, kind: 0 };
pub const CDATA: u8 = 4; pub const PI: u8 = 7; pub const DOCTYPE: u8 = 10; /** lleva su elemento en `form`, y en `id`, con qué se busca */ pub const ATTR: u8 = 2; pub const MATH: u8 = 2; pub const OTHER: u8 = 3; pub const XML: u8 = 1; pub const QUIRKS: u8 = 2; pub const HALF: u8 = 4; /** hecho con `new Document()` */ pub const PLAIN_DOC: u8 = 8; /** lo que separa el nombre de un elemento que no es de HTML del de uno que sí */ pub const ODD: Atom = 0x6F64_6420_6E61_6D65;
struct Attr { name: Atom, val: Span, next: u32, /** si su nombre no es de los corrientes, cuál es en `Dom::odd`, desde 1 */ odd: u32 }
/// Nombre fuera de lo corriente: con espacio de nombres, prefijo o mayúsculas. De un doctype: su identificador del sistema, el público y el nombre.
#[derive(Clone, PartialEq, Eq, Hash, Default)] pub struct Name { pub ns: Option<Box<str>>, pub prefix: Option<Box<str>>, pub local: Box<str> }
impl Name { pub fn new(ns: Option<&str>, prefix: Option<&str>, local: &str) -> Name { Name { ns: ns.map(Into::into), prefix: prefix.map(Into::into), local: local.into() } } pub fn full(&self) -> String { match &self.prefix { Some(p) => format!("{p}:{}", self.local), None => self.local.to_string() } } }
pub const HTML_NS: &str = "http://www.w3.org/1999/xhtml"; pub const SVG_NS: &str = "http://www.w3.org/2000/svg"; pub const MATH_NS: &str = "http://www.w3.org/1998/Math/MathML"; pub const XLINK_NS: &str = "http://www.w3.org/1999/xlink"; pub const XML_NS: &str = "http://www.w3.org/XML/1998/namespace"; pub const XMLNS_NS: &str = "http://www.w3.org/2000/xmlns/";
/// Un sitio del árbol: un nodo y cuánto hay antes dentro de él, en letras de JavaScript o en hijos.
pub type Spot = (Id, u32);
/// Los dos extremos de un rango. Lo tiene cogido su objeto de JavaScript, y el árbol los mueve con cada cambio.
pub struct Ends([AtomicU64; 2], /** no se mueve con los cambios (`StaticRange`) */ AtomicBool);
impl Ends { pub fn new(a: Spot, b: Spot) -> Ends { let e = Ends(Default::default(), false.into()); e.set(0, a); e.set(1, b); e } pub fn get(&self, i: usize) -> Spot { let v = self.0[i].load(Relaxed); ((v >> 32) as u32, v as u32) } pub fn set(&self, i: usize, (n, k): Spot) { self.0[i].store((n as u64) << 32 | k as u64, Relaxed); } pub fn fix(&self) { self.1.store(true, Relaxed); } fn shift(&self, f: impl Fn(Spot) -> Spot) { if self.1.load(Relaxed) { return; } for i in 0..2 { self.set(i, f(self.get(i))); } } }
/// Por dónde va un `NodeIterator`: su nodo, y si está justo delante (1) o detrás (0) de él.
pub struct Trek { pub root: Id, pub at: Ends }
/// Lo seleccionado en un documento: entre qué sitios, y si se hizo de atrás adelante.
pub struct Pick { pub ends: Arc<Ends>, pub back: bool }

/// A qué `<slot>` va cada hijo de un elemento con sombra, y qué enseña cada uno.
#[derive(Default)] struct Slots { of: Map<Id, Id>, by: Map<Id, Vec<Id>> }
/// Dirección de un documento de los que van en un marco, desde dónde cuentan las suyas, en qué está escrito y lo que se prohíbe.
#[derive(Clone)] pub struct Site { pub url: String, pub base: String, pub cs: crate::charset::Charset, pub csp: std::sync::Arc<crate::csp::Csp> }
#[derive(Default)]
pub struct Dom {
    pub n: Tree<Node>, attrs: Vec<Attr>, cls: Vec<Atom>, src: Vec<u8>, extra: Vec<u8>, pub html: Id, pub head: Id, pub body: Id,
    /// Texto de las etiquetas y atributos usados, contenido de cada `<template>`, padres con los hijos sin renumerar y huecos libres.
    names: Map<Atom, Box<str>>, tpl: Map<Id, Id>, /** el documento que lleva dentro cada `<iframe>` vacío */ guests: Map<Id, Id>, /** lo que es de cada documento que ha venido de la red a un marco */ pub sites: Map<Id, Site>, /** de qué documento son los nodos sueltos que no son del principal */ docs: Map<Id, Id>, /** la sombra de cada elemento que la tiene, y cómo se reparten sus hijos (se calcula al pedirlo) */ pub shadows: Map<Id, Id>, slots: RefCell<Map<Id, Slots>>, /** se ha cerrado alguno, y sus hojas de estilo ya no cuentan */ pub shut: bool, stale: Vec<Id>, free: Vec<Id>, free_a: Vec<u32>, /** números que han pasado de un nodo a otro desde la última vez que se calcularon los estilos */ pub reborn: Vec<Id>, /** los `<video>` y `<audio>` nuevos */ pub av: Vec<Id>,
    /// Los nombres raros y con qué se busca un atributo que lo lleve; los elementos, instrucciones, doctypes y atributos que tienen uno; de qué tipo es cada documento suelto; y los atributos que alguien ha pedido como nodo.
    odd: Vec<(Name, Atom)>, odds: HashMap<Name, u32>, spelt: Map<Id, u32>, pub mime: Map<Id, Box<str>>, tags: HashMap<(Id, Atom), Id>, /** hay nombres raros o documentos XML: los atributos se buscan con cuidado */ pub strict: bool,
    /// Los rangos y recorridos vivos.
    ranges: Vec<Weak<Ends>>, treks: Vec<Weak<Trek>>,
    /// Lo seleccionado en cada documento, en cuál se seleccionó lo último, y cuántas veces ha cambiado.
    picks: Map<Id, Pick>, pub pick_doc: Id, pub pick_ver: u32, /** hay más documentos que el de la página */ pub many: bool,
    /// Sube con cada cambio del árbol, y cuándo toca limpiar `extra`.
    pub ver: u32, limit: usize,
    /// Elementos propios que ya se sabe cómo son, el que nombra la dirección (`#…`), los controles mal rellenados y lo que está a pantalla completa.
    pub known: Map<Atom, ()>, pub goal: Atom, pub bad: Map<Id, ()>, /** los que ya ha usado la persona, o ha intentado enviar */ pub used: Map<Id, ()>, /** a pantalla completa */ pub full: Id, /** lo que va por encima de todo, de abajo arriba: 1 un diálogo, 2 un emergente, 4 lo que está a pantalla completa */ pub tops: Vec<(Id, u8)>,
    /// Dónde están el ratón, la pulsación y el foco.
    pub point: [Id; 3], /** se ha llegado con el teclado a lo que tiene el foco */ pub keyed: bool,
}
const EXTRA: u32 = 1 << 31;   // el trozo está en `extra` (entidades ya traducidas), no en el original
pub const DOC: Id = 0;

#[derive(Default)]
pub struct Sheet { /** el `<style>` o `<link>` del que sale */ pub node: Id, /** las sombras que la comparten, si la ha creado un script */ pub of: Vec<Id>, pub url: String, pub text: Vec<u8>, pub media: Vec<u8>, pub ready: bool, pub asked: bool, /** no se ha podido cargar */ pub bad: bool }

impl Dom {
    fn s(&self, p: Span) -> &[u8] { if p.o & EXTRA != 0 { Span { o: p.o & !EXTRA, l: p.l }.of(&self.extra) } else { p.of(&self.src) } }
    fn find_attr(&self, n: Id, name: Atom) -> Option<&Attr> { self.attrs_of(n).find(|x| x.name == name) }
    fn attrs_of(&self, n: Id) -> impl Iterator<Item = &Attr> { let mut i = self.n[n].attrs; std::iter::from_fn(move || { let x = self.attrs.get(i as usize)?; i = x.next; Some(x) }) }
    pub fn attr(&self, n: Id, name: Atom) -> &[u8] { self.find_attr(n, name).map_or(&[], |x| self.s(x.val)) }
    /// Todos los valores de atributos con ese nombre (hay como mucho uno por elemento).
    pub fn attr_opt(&self, n: Id, name: Atom) -> Option<&[u8]> { self.find_attr(n, name).map(|x| self.s(x.val)) }
    pub fn has(&self, n: Id, name: Atom) -> bool { self.find_attr(n, name).is_some() }
    pub fn no_attrs(&self, n: Id) -> bool { self.n[n].attrs == NONE }
    /// Valores de todos los atributos de la página.
    pub fn values(&self) -> impl Iterator<Item = &[u8]> { self.attrs.iter().map(|x| self.s(x.val)) }
    /// Texto visible de un nodo; el de los comentarios solo sale con `data`.
    pub fn text(&self, n: Id) -> &[u8] { if self.n[n].fl & COMMENT != 0 { &[] } else { self.data(n) } }
    pub fn data(&self, n: Id) -> &[u8] { self.s(self.n[n].text) }
    pub fn classes(&self, n: Id) -> &[Atom] { let c = self.n[n].cls; &self.cls[c.o as usize..(c.o + c.l) as usize] }
    pub fn kids(&self, n: Id) -> impl Iterator<Item = Id> + '_ { let mut c = self.n[n].first; std::iter::from_fn(move || { if c == NONE { return None; } let r = c; c = self.n[c].next; Some(r) }) }
    /// El nodo y sus antepasados.
    pub fn up(&self, n: Id) -> impl Iterator<Item = Id> + '_ { let mut c = n; std::iter::from_fn(move || { if c == NONE { return None; } let r = c; c = self.n[c].parent; Some(r) }) }
    /// ¿Tiene encima el ratón (`h`), se está pulsando (`a`), tiene el foco (`f`), lo tiene algo de dentro (`w`) o hay que señalarlo (`v`)?
    // límite: `v` solo en lo que se escribe; falta enseñar por dónde se va con el tabulador
    pub fn pointed(&self, n: Id, what: u8) -> bool { let under = |k: usize| self.point[k] != NONE && self.way(self.point[k]).any(|p| p == n); match what { b'h' => under(0), b'a' => under(1), b'w' => under(2), b'f' => self.point[2] == n, _ => self.point[2] == n && (self.keyed || self.is_text(n) || self.writing(n) == n) } }
    /// ¿Es un campo en el que se escribe?
    /// Un campo para elegir archivos.
    pub fn picks(&self, n: Id) -> bool { is!(self.n[n].tag, "input") && ieq(self.attr(n, a!("type")), b"file") }
    /// Una lista con las opciones a la vista, no un desplegable.
    pub fn listy(&self, n: Id) -> bool { is!(self.n[n].tag, "select") && (self.has(n, a!("multiple")) || self.attr(n, a!("size")).text().trim().parse::<u32>().is_ok_and(|k| k > 1)) }
    /// La lista de esa opción.
    pub fn list_of(&self, o: Id) -> Id { self.up(o).skip(1).take(2).find(|&p| is!(self.n[p].tag, "select")).unwrap_or(NONE) }
    /// ¿Está elegida esa opción? Cuando alguien ya ha elegido en su lista, cada una lleva su marca (`Page::choose`).
    pub fn ticked(&self, o: Id) -> bool {
        let s = self.list_of(o); if s != NONE && self.n[s].fl & ON != 0 { return self.n[o].fl & ON != 0; } if self.has(o, a!("selected")) { return true; }
        let mut p = self.n[o].prev; while p != NONE && (!is!(self.n[p].tag, "option" | "optgroup") || self.has(p, a!("disabled"))) { p = self.n[p].prev; } p == NONE && s != NONE && crate::page::chosen(self, None, s) == [o]
    }
    /// En qué elemento se está escribiendo, si este sitio es de uno en el que se escribe (`contenteditable`): el de más afuera.
    pub fn writing(&self, n: Id) -> Id { let mut h = NONE; for p in self.up(n) { match self.attr_opt(p, a!("contenteditable")) { Some(v) if ieq(v, b"false") => break, Some(_) => h = p, None => {} } } h }
    pub fn is_text(&self, n: Id) -> bool { is!(self.n[n].tag, "textarea") || (is!(self.n[n].tag, "input") && !is!(atom(self.attr(n, a!("type"))), "submit" | "checkbox" | "radio" | "button" | "reset" | "image" | "file" | "range" | "color" | "hidden")) }
    /// Descendientes elemento, en orden de documento.
    pub fn all(&self, root: Id) -> impl Iterator<Item = Id> + '_ {
        let mut c = root;
        std::iter::from_fn(move || loop {
            c = if self.n[c].first != NONE { self.n[c].first } else { loop { if c == root { return None; } if self.n[c].next != NONE { break self.n[c].next; } c = self.n[c].parent; } };
            if self.n[c].tag != 0 { return Some(c); }
        })
    }
    /// Todos los descendientes, también los de texto.
    pub fn every(&self, root: Id) -> impl Iterator<Item = Id> + '_ {
        let mut c = root;
        std::iter::from_fn(move || { c = if self.n[c].first != NONE { self.n[c].first } else { loop { if c == root { return None; } if self.n[c].next != NONE { break self.n[c].next; } c = self.n[c].parent; } }; Some(c) })
    }
    pub fn text_of(&self, n: Id) -> Vec<u8> { if self.n[n].tag == 0 { return self.text(n).to_vec(); } let mut r = vec![]; for c in self.every(n) { if self.n[c].tag == 0 { r.extend_from_slice(self.text(c)); } } r }
    /// Pone o quita un atributo sin valor (`open` de `<details>`).
    pub fn toggle(&mut self, n: Id, name: Atom) {
        if self.has(n, name) {
            let first = self.n[n].attrs as usize;
            if self.attrs[first].name == name { self.n[n].attrs = self.attrs[first].next; return; }
            let mut i = first; while self.attrs[self.attrs[i].next as usize].name != name { i = self.attrs[i].next as usize; }
            self.attrs[i].next = self.attrs[self.attrs[i].next as usize].next;
        } else { self.attrs.push(Attr { name, val: Span::default(), next: self.n[n].attrs, odd: 0 }); self.n[n].attrs = self.attrs.len() as u32 - 1; }
    }

    // ---------- cambios ----------
    /// Nombre de etiqueta o atributo, recordando cómo se escribe.
    pub fn name(&mut self, s: &[u8]) -> Atom { let a = atom(s); self.names.entry(a).or_insert_with(|| s.to_ascii_lowercase().text().into()); a }
    /// Cómo se escribe: los nombres se leen en minúsculas, menos unos cuantos de los dibujos, que llevan alguna mayúscula.
    pub fn spell(&self, a: Atom) -> &str { sw!(a; "viewbox" => "viewBox", "preserveaspectratio" => "preserveAspectRatio", "gradientunits" => "gradientUnits", "gradienttransform" => "gradientTransform", "spreadmethod" => "spreadMethod", "clippathunits" => "clipPathUnits", "patternunits" => "patternUnits", "patterncontentunits" => "patternContentUnits", "patterntransform" => "patternTransform", "maskunits" => "maskUnits", "maskcontentunits" => "maskContentUnits", "markerunits" => "markerUnits", "markerwidth" => "markerWidth", "markerheight" => "markerHeight", "refx" => "refX", "refy" => "refY", "pathlength" => "pathLength", "textlength" => "textLength", "lengthadjust" => "lengthAdjust", "startoffset" => "startOffset", "stddeviation" => "stdDeviation", "basefrequency" => "baseFrequency", "numoctaves" => "numOctaves", "stitchtiles" => "stitchTiles", "tablevalues" => "tableValues", "filterunits" => "filterUnits", "primitiveunits" => "primitiveUnits", "kernelmatrix" => "kernelMatrix", "edgemode" => "edgeMode", "xchannelselector" => "xChannelSelector", "ychannelselector" => "yChannelSelector", "surfacescale" => "surfaceScale", "specularexponent" => "specularExponent", "specularconstant" => "specularConstant", "diffuseconstant" => "diffuseConstant", "attributename" => "attributeName", "attributetype" => "attributeType", "repeatcount" => "repeatCount", "repeatdur" => "repeatDur", "calcmode" => "calcMode", "keytimes" => "keyTimes", "keysplines" => "keySplines", "keypoints" => "keyPoints", "lineargradient" => "linearGradient", "radialgradient" => "radialGradient", "clippath" => "clipPath", "foreignobject" => "foreignObject", "textpath" => "textPath", "animatetransform" => "animateTransform", "animatemotion" => "animateMotion", "feblend" => "feBlend", "fecolormatrix" => "feColorMatrix", "fecomponenttransfer" => "feComponentTransfer", "fecomposite" => "feComposite", "feconvolvematrix" => "feConvolveMatrix", "fediffuselighting" => "feDiffuseLighting", "fedisplacementmap" => "feDisplacementMap", "fedistantlight" => "feDistantLight", "fedropshadow" => "feDropShadow", "feflood" => "feFlood", "fefunca" => "feFuncA", "fefuncb" => "feFuncB", "fefuncg" => "feFuncG", "fefuncr" => "feFuncR", "fegaussianblur" => "feGaussianBlur", "feimage" => "feImage", "femerge" => "feMerge", "femergenode" => "feMergeNode", "femorphology" => "feMorphology", "feoffset" => "feOffset", "fepointlight" => "fePointLight", "fespecularlighting" => "feSpecularLighting", "fespotlight" => "feSpotLight", "fetile" => "feTile", "feturbulence" => "feTurbulence", _ => self.names.get(&a).map_or("", |s| s)) }
    pub fn knows(&self, a: Atom) -> bool { self.names.contains_key(&a) }
    /// ¿Tiene JavaScript, en scripts o en atributos `on...`?
    pub fn scripted(&self) -> bool { self.names.iter().any(|(&a, s)| is!(a, "script") || s.starts_with("on")) }
    /// Línea del original en la que empieza el código de un `<script>`.
    pub fn line(&self, n: Id) -> u32 { let k = self.n[n].first; if k == NONE || self.n[k].text.o & EXTRA != 0 { return 1; } self.src[..self.n[k].text.o as usize].iter().filter(|&&c| c == b'\n').count() as u32 + 1 }
    fn store(&mut self, v: &[u8]) -> Span { if v.is_empty() { return Span::default(); } let o = self.extra.len() as u32; self.extra.extend_from_slice(v); Span { o: o | EXTRA, l: v.len() as u32 } }
    fn new_node(&mut self, x: Node) -> Id { let av = is!(x.tag, "video" | "audio"); let n = self.put_node(x); if av { self.av.push(n); } n }
    fn put_node(&mut self, x: Node) -> Id { if let Some(i) = self.free.pop() { self.n[i] = x; if self.reborn.len() < 1 << 20 { self.reborn.push(i); } i } else { self.n.add(x) } }
    pub fn create(&mut self, tag: Atom, fl: u8) -> Id { self.many |= is!(tag, "#document"); self.new_node(Node { tag, fl, ..BLANK }) }
    pub fn create_text(&mut self, s: &[u8], fl: u8) -> Id { let text = self.store(s); self.new_node(Node { text, fl, ..BLANK }) }
    pub fn set_text(&mut self, n: Id, s: &[u8]) { self.n[n].text = self.store(s); if !self.ranges.is_empty() { self.slide(|(c, k)| (c, if c == n { 0 } else { k })); } }
    /// Cambia el texto de un nodo por `s`, que es el de antes con `many` letras a partir de la `at` cambiadas por otras `len`.
    pub fn splice(&mut self, n: Id, at: u32, many: u32, len: u32, s: &[u8]) { self.n[n].text = self.store(s); if !self.ranges.is_empty() { self.slide(|(c, k)| (c, if c != n || k <= at { k } else if k <= at + many { at } else { k + len - many })); } }

    // ---------- rangos ----------
    /// Un rango o un recorrido nuevo, que desde ahora sigue los cambios del árbol.
    pub fn range(&mut self, a: Spot, b: Spot) -> Arc<Ends> { if self.ranges.len() > 64 && self.ranges.len().is_power_of_two() { self.ranges.retain(|w| w.strong_count() > 0); } let e = Arc::new(Ends::new(a, b)); self.ranges.push(Arc::downgrade(&e)); e }
    pub fn trek(&mut self, root: Id) -> Arc<Trek> { self.treks.retain(|w| w.strong_count() > 0); let t = Arc::new(Trek { root, at: Ends::new((root, 1), (root, 1)) }); self.treks.push(Arc::downgrade(&t)); t }
    /// Los nodos que tienen cogidos los rangos y los recorridos vivos.
    pub fn held(&self) -> impl Iterator<Item = Id> { self.ranges.iter().filter_map(|w| w.upgrade()).flat_map(|e| [e.get(0).0, e.get(1).0]).chain(self.treks.iter().filter_map(|w| w.upgrade()).flat_map(|t| [t.root, t.at.get(0).0])).filter(|&n| n != NONE) }
    /// Mueve los extremos de todos los rangos vivos.
    pub fn slide(&mut self, f: impl Fn(Spot) -> Spot) { self.pick_ver += !self.picks.is_empty() as u32; self.ranges.retain(|w| match w.upgrade() { Some(e) => { e.shift(&f); true } None => false }); }
    /// Cuántos hermanos tiene delante.
    pub fn index(&self, n: Id) -> u32 { let (mut i, mut c) = (0, self.n[n].prev); while c != NONE { i += 1; c = self.n[c].prev; } i }
    /// Lo largo que es un nodo: sus letras o sus hijos.
    pub fn len(&self, n: Id) -> u32 { let x = &self.n[n]; if x.tag == 0 { if matches!(x.kind, DOCTYPE | ATTR) { 0 } else { units(self.data(n)) as u32 } } else { self.kids(n).count() as u32 } }
    /// Un nodo va a salir de `par`.
    fn leaving(&mut self, par: Id, n: Id) {
        let i = self.index(n); self.pick_ver += !self.picks.is_empty() as u32; let mut l = std::mem::take(&mut self.ranges); l.retain(|w| { let Some(e) = w.upgrade() else { return false }; e.shift(|(c, k)| if c == par { (c, k - (k > i) as u32) } else if c != NONE && self.contains(n, c) { (par, i) } else { (c, k) }); true }); self.ranges = l;
        for t in self.treks.iter().filter_map(|w| w.upgrade()) {
            let (at, before) = t.at.get(0); if n == t.root || !self.contains(n, at) { continue; } if before == 1 { let mut c = n; let next = loop { if c == t.root || c == NONE { break NONE; } if self.n[c].next != NONE { break self.n[c].next; } c = self.n[c].parent; }; if next != NONE { t.at.set(0, (next, 1)); continue; } }
            let mut c = self.n[n].prev; if c == NONE { c = par; } else { while self.n[c].last != NONE { c = self.n[c].last; } } t.at.set(0, (c, 0));
        }
    }
    /// Cuál de dos sitios del mismo árbol va antes: -1, 0 o 1. Nada, si no están en el mismo.
    pub fn order(&self, a: Spot, b: Spot) -> Option<i32> {
        if a.0 == b.0 { return Some((a.1 as i64 - b.1 as i64).signum() as i32); } let (x, y): (Vec<Id>, Vec<Id>) = (self.up(a.0).collect(), self.up(b.0).collect()); if x.last() != y.last() { return None; } let (mut i, mut j) = (x.len(), y.len()); while i > 0 && j > 0 && x[i - 1] == y[j - 1] { i -= 1; j -= 1; }
        if i == 0 { return Some(if a.1 <= self.index(y[j - 1]) { -1 } else { 1 }); } if j == 0 { return Some(if b.1 <= self.index(x[i - 1]) { 1 } else { -1 }); } let mut c = self.n[x[i - 1]].next; while c != NONE { if c == y[j - 1] { return Some(-1); } c = self.n[c].next; } Some(1)
    }

    /// Nadie sigue los cambios del árbol.
    pub fn calm(&self) -> bool { self.ranges.is_empty() && self.treks.is_empty() }

    // ---------- lo seleccionado ----------
    pub fn pick_of(&self, doc: Id) -> Option<&Pick> { let p = self.picks.get(&doc)?; let mut t = self.tree(p.ends.get(0).0); while let Some(h) = self.owner(t) { t = self.tree(h); } (t == doc).then_some(p) }
    pub fn is_pick(&self, e: &Arc<Ends>) -> bool { self.picks.values().any(|p| Arc::ptr_eq(&p.ends, e)) }
    pub fn pick(&mut self, doc: Id, e: Option<(Arc<Ends>, bool)>) { self.pick_ver += 1; match e { Some((ends, back)) => { self.picks.insert(doc, Pick { ends, back }); self.pick_doc = doc; } None => { self.picks.remove(&doc); } } }
    /// Dónde se empezó a seleccionar y hasta dónde se llegó, en el último documento en el que se hizo.
    pub fn picked(&self) -> Option<(Spot, Spot)> { let p = self.pick_of(self.pick_doc)?; let (a, b) = (p.ends.get(0), p.ends.get(1)); Some(if p.back { (b, a) } else { (a, b) }) }
    /// Selecciona de un sitio a otro. Si están en árboles distintos, para los guiones solo cuenta el primero.
    pub fn pick_at(&mut self, from: Spot, to: Spot) { if self.picked() == Some((from, to)) { return; } let (to, o) = match self.order(from, to) { Some(o) => (to, o), None => (from, 0) }; let e = if o > 0 { self.range(to, from) } else { self.range(from, to) }; let doc = self.doc_of(from.0); self.pick(doc, Some((e, o > 0))); }
    pub fn unpick(&mut self) { let doc = self.pick_doc; self.pick(doc, None); }

    // ---------- nombres ----------
    /// ¿Es de otro lenguaje que HTML?
    pub fn foreign(&self, n: Id) -> bool { let x = &self.n[n]; x.fl & SVG != 0 || x.kind != 0 }
    /// Su nombre raro, si lo tiene.
    pub fn odd_of(&self, n: Id) -> Option<&Name> { if self.spelt.is_empty() { None } else { self.spelt.get(&n).map(|&i| &self.odd[i as usize - 1].0) } }
    pub fn local_of(&self, n: Id) -> &str { if let Some(k) = self.odd_of(n) { return &k.local; } if self.foreign(n) { self.spell(self.n[n].tag) } else { self.low(self.n[n].tag) } }
    /// Con su prefijo.
    pub fn full_of(&self, n: Id) -> String { self.odd_of(n).map_or_else(|| self.local_of(n).to_string(), |k| k.full()) }
    pub fn ns_of(&self, n: Id) -> Option<&str> { if let Some(k) = self.odd_of(n) { return k.ns.as_deref(); } Some(if self.n[n].fl & SVG != 0 { SVG_NS } else if self.n[n].kind == MATH { MATH_NS } else { HTML_NS }) }
    /// Con qué nombre lo buscan los selectores de etiqueta.
    pub fn sort_of(&self, n: Id) -> Atom { self.odd_of(n).map_or(self.n[n].tag, |k| atom(k.local.as_bytes())) }
    /// Cómo se escribe en HTML, siempre en minúsculas.
    pub fn low(&self, a: Atom) -> &str { self.names.get(&a).map_or("", |s| s) }
    pub fn is_xml(&self, n: Id) -> bool { self.n[self.doc_of(n)].kind & XML != 0 }
    fn intern(&mut self, k: Name, key: Atom) -> u32 { self.strict = true; if let Some(&i) = self.odds.get(&k) { return i; } self.odd.push((k.clone(), key)); let i = self.odd.len() as u32; self.odds.insert(k, i); i }
    /// Le pone un nombre raro a un nodo.
    pub fn call(&mut self, n: Id, k: Name) { let i = self.intern(k, 0); self.spelt.insert(n, i); }
    /// Con qué se guarda y se busca un atributo según su nombre, y cuál es en `odd` si es raro. Los de siempre de los dibujos se buscan como si no tuvieran espacio de nombres.
    pub fn attr_key(&mut self, n: Id, k: &Name) -> (Atom, u32) {
        if k.ns.is_none() && k.prefix.is_none() { let a = self.name(k.local.as_bytes()); if (if self.foreign(n) { self.spell(a) } else { self.low(a) }) == &*k.local { return (a, 0); } }
        let a = match k.ns.as_deref() { Some(XLINK_NS) => self.name(format!("xlink:{}", k.local).as_bytes()), Some(XML_NS) => self.name(format!("xml:{}", k.local).as_bytes()), Some(XMLNS_NS) => { let s = if &*k.local == "xmlns" { "xmlns".into() } else { format!("xmlns:{}", k.local) }; self.name(s.as_bytes()) } ns => exact(format!("{}\0{}", ns.unwrap_or(""), k.local).as_bytes()) ^ 0x6E61_6D65 }; (a, self.intern(k.clone(), a))
    }
    fn name_of(&self, n: Id, x: &Attr) -> Cow<'_, Name> { if x.odd != 0 { Cow::Borrowed(&self.odd[x.odd as usize - 1].0) } else { Cow::Owned(Name::new(None, None, if self.foreign(n) { self.spell(x.name) } else { self.low(x.name) })) } }
    /// El atributo con ese nombre, prefijo incluido, tal cual está escrito.
    pub fn by_full(&self, n: Id, q: &str) -> Option<Atom> {
        let k = atom(q.as_bytes()); let (f, big) = (self.foreign(n), q.bytes().any(|c| c.is_ascii_uppercase())); if !f && !self.strict { return self.has(n, k).then_some(k); }
        self.attrs_of(n).filter(|x| if x.odd != 0 { self.odd[x.odd as usize - 1].0.full() == q } else { x.name == k && if f { self.spell(k) == q } else { !big } }).last().map(|x| x.name)
    }
    pub fn by_ns(&self, n: Id, ns: Option<&str>, local: &str) -> Option<Atom> { self.attrs_of(n).find(|x| { let k = self.name_of(n, x); k.ns.as_deref() == ns && &*k.local == local }).map(|x| x.name) }
    /// Nombre de un atributo que tiene.
    pub fn attr_name(&self, n: Id, k: Atom) -> Name { self.find_attr(n, k).map_or_else(Name::default, |x| self.name_of(n, x).into_owned()) }
    /// Sus atributos en orden: con qué se buscan y cómo se llaman.
    pub fn attr_names(&self, n: Id) -> Vec<(Atom, Name)> { let mut v: Vec<_> = self.attrs_of(n).map(|x| (x.name, self.name_of(n, x).into_owned())).collect(); v.reverse(); v }
    /// El nodo de un atributo: el mismo mientras alguien lo tenga cogido.
    pub fn attr_node(&mut self, n: Id, k: Atom) -> Id { if let Some(&a) = self.tags.get(&(n, k)) { return a; } let name = self.attr_name(n, k); let a = self.loose_attr(name); self.n[a].form = n; self.n[a].id = k; self.tags.insert((n, k), a); a }
    /// El nodo de un atributo deja de ser de su elemento, y se queda con lo que valía.
    pub fn drop_tag(&mut self, n: Id, k: Atom) { if let Some(a) = self.tags.remove(&(n, k)) { self.n[a].text = self.find_attr(n, k).map_or(Span::default(), |x| x.val); self.n[a].form = NONE; } }
    /// Cambia el nombre de un atributo sin moverlo de sitio.
    pub fn recall(&mut self, n: Id, k: Atom, to: Atom, odd: u32) { let mut i = self.n[n].attrs; while i != NONE { let x = &mut self.attrs[i as usize]; if x.name == k { (x.name, x.odd) = (to, odd); return; } i = x.next; } }
    /// Cómo se escribe un nombre que no se busca por él mismo.
    pub fn spell_as(&mut self, a: Atom, s: &str) { self.names.entry(a).or_insert_with(|| s.into()); }
    /// Un atributo suelto.
    pub fn loose_attr(&mut self, k: Name) -> Id { let a = self.create(0, COMMENT); self.n[a].kind = ATTR; self.call(a, k); a }
    /// Le da a un elemento un atributo suelto, con lo que vale.
    pub fn tie_attr(&mut self, n: Id, k: Atom, a: Id) { self.n[a].form = n; self.n[a].id = k; self.tags.insert((n, k), a); }
    /// Lo que vale un nodo que lleva texto, también un atributo puesto en un elemento.
    pub fn value(&self, n: Id) -> &[u8] { let x = &self.n[n]; if x.tag == 0 && x.kind == ATTR && x.form != NONE { self.attr(x.form, x.id) } else { self.data(n) } }
    /// Un doctype suelto.
    pub fn doctype(&mut self, name: &str, public: &str, system: &str) -> Id { let n = self.create(0, COMMENT); self.n[n].kind = DOCTYPE; self.call(n, Name::new(Some(system), Some(public), name)); n }
    /// ¿Son iguales, con todo lo que llevan dentro?
    pub fn same(&self, a: Id, b: Id) -> bool {
        let one = |a: Id, b: Id| { let (x, y) = (&self.n[a], &self.n[b]); if x.tag == 0 || y.tag == 0 { return x.tag == y.tag && x.kind == y.kind && (x.fl ^ y.fl) & COMMENT == 0 && self.odd_of(a) == self.odd_of(b) && self.value(a) == self.value(b); } let at = |n: Id| { let mut l: Vec<(Option<Box<str>>, Box<str>, &[u8])> = self.attrs_of(n).map(|x| { let k = self.name_of(n, x).into_owned(); (k.ns, k.local, self.s(x.val)) }).collect(); l.sort_unstable(); l }; x.tag == y.tag && (x.fl ^ y.fl) & (SVG | FRAG) == 0 && x.kind == y.kind && self.odd_of(a) == self.odd_of(b) && at(a) == at(b) };
        let mut l = vec![(a, b)]; while let Some((a, b)) = l.pop() { if !one(a, b) { return false; } let (x, y): (Vec<Id>, Vec<Id>) = (self.kids(a).collect(), self.kids(b).collect()); if x.len() != y.len() { return false; } l.extend(x.into_iter().zip(y)); } true
    }
    /// Atributos en el orden en que se pusieron.
    pub fn attr_list(&self, n: Id) -> Vec<(Atom, &[u8])> { let mut v: Vec<_> = self.attrs_of(n).map(|x| (x.name, self.s(x.val))).collect(); v.reverse(); v }
    pub fn set_attr(&mut self, n: Id, name: Atom, v: &[u8]) { self.set_odd(n, name, 0, v) }
    /// Lo mismo, con su nombre raro si lo tiene.
    pub fn set_odd(&mut self, n: Id, name: Atom, odd: u32, v: &[u8]) {
        let val = self.store(v); let mut i = self.n[n].attrs; while i != NONE && self.attrs[i as usize].name != name { i = self.attrs[i as usize].next; }
        if i != NONE { self.attrs[i as usize].val = val; } else { let x = Attr { name, val, next: self.n[n].attrs, odd }; self.n[n].attrs = if let Some(i) = self.free_a.pop() { self.attrs[i as usize] = x; i } else { self.attrs.push(x); self.attrs.len() as u32 - 1 }; } self.sync(n, name);
    }
    pub fn del_attr(&mut self, n: Id, name: Atom) { if self.has(n, name) { if !self.tags.is_empty() { self.drop_tag(n, name); } self.toggle(n, name); self.sync(n, name); } }
    /// Pone al día el identificador y las clases ya troceadas.
    fn sync(&mut self, n: Id, name: Atom) {
        if !self.shadows.is_empty() && is!(name, "slot" | "name") && self.n[n].parent != NONE { self.unslot(self.n[n].parent); }
        if is!(name, "id") { let v = self.attr(n, name); self.n[n].id = if v.is_empty() { 0 } else { exact(v) }; }
        if is!(name, "class") { let l: Vec<Atom> = self.attr(n, name).split(|&c| ws(c)).filter(|c| !c.is_empty()).map(exact).collect(); self.n[n].cls = Span { o: self.cls.len() as u32, l: l.len() as u32 }; self.cls.extend(l); }
    }
    /// Mete `n` en `par` delante de `at` (o al final). Quien llama garantiza que `par` no está dentro de `n`.
    pub fn insert(&mut self, par: Id, n: Id, at: Id) {
        if self.n[n].parent != NONE { self.remove(n); } self.ver += 1; self.unslot(par); if at != NONE && !self.ranges.is_empty() { let i = self.index(at); self.slide(|(c, k)| (c, k + (c == par && k > i) as u32)); } let prev = if at == NONE { self.n[par].last } else { self.n[at].prev }; let elem = self.n[n].tag != 0;
        if elem { self.n[par].nelem += 1; self.n[n].idx = self.n[par].nelem; if at != NONE { self.renumber(par); } }
        let x = &mut self.n[n]; x.parent = par; x.prev = prev; x.next = at; if prev != NONE { self.n[prev].next = n; } else { self.n[par].first = n; } if at != NONE { self.n[at].prev = n; } else { self.n[par].last = n; } if par == DOC || par == self.html { self.crown(); }
    }
    /// Hay webs que cambian el `html` o el `body` por otros: los buenos son los que están puestos.
    fn crown(&mut self) { let of = |d: &Dom, p: Id, t: Atom| d.kids(p).find(|&c| d.n[c].tag == t && d.n[c].fl & SVG == 0); if let Some(h) = of(self, DOC, a!("html")) { self.html = h; } if let Some(b) = of(self, self.html, a!("body")) { self.body = b; } if let Some(b) = of(self, self.html, a!("head")) { self.head = b; } }
    pub fn remove(&mut self, n: Id) {
        let Node { parent: par, prev, next, tag, .. } = self.n[n]; if par == NONE { return; } self.ver += 1; self.unslot(par); if !self.ranges.is_empty() || !self.treks.is_empty() { self.leaving(par, n); }
        // un marco que sale de la página pierde su documento; así, además, nunca puede acabar dentro de sí mismo
        if !self.guests.is_empty() { let l: Vec<Id> = self.guests.keys().copied().filter(|&h| self.up(h).any(|p| p == n)).collect(); for h in l { self.evict(h); } }
        if tag != 0 { self.n[par].nelem -= 1; if next != NONE { self.renumber(par); } }
        if prev != NONE { self.n[prev].next = next; } else { self.n[par].first = next; } if next != NONE { self.n[next].prev = prev; } else { self.n[par].last = prev; } let x = &mut self.n[n]; x.parent = NONE; x.prev = NONE; x.next = NONE; if par == DOC || par == self.html { self.crown(); }
    }
    /// Pasa todos los hijos de `from` a `to`, delante de `at`.
    pub fn move_kids(&mut self, from: Id, to: Id, at: Id) { while self.n[from].first != NONE { let c = self.n[from].first; self.insert(to, c, at); } }
    fn renumber(&mut self, par: Id) { if self.stale.last() != Some(&par) { self.stale.push(par); } }
    /// Recoloca los números de orden que se han quedado viejos. Hace falta antes de comparar selectores.
    pub fn fix(&mut self) { let mut l = std::mem::take(&mut self.stale); l.sort_unstable(); l.dedup(); for p in l { let (mut c, mut i) = (self.n[p].first, 0); while c != NONE { if self.n[c].tag != 0 { i += 1; self.n[c].idx = i; } c = self.n[c].next; } } }
    pub fn clone(&mut self, n: Id, deep: bool) -> Id {
        let copy = |d: &mut Dom, n: Id| { let x = d.n[n].clone(); let mut l = vec![]; let mut i = x.attrs; while i != NONE { let a = &d.attrs[i as usize]; l.push((a.name, a.val, a.odd)); i = a.next; } let r = d.new_node(Node { tag: x.tag, text: x.text, id: x.id, cls: x.cls, fl: x.fl, kind: x.kind, ..BLANK }); if x.kind != 0 || !d.spelt.is_empty() { if let Some(&k) = d.spelt.get(&n) { d.spelt.insert(r, k); } if let Some(m) = d.mime.get(&n).cloned() { d.mime.insert(r, m); } if x.tag == 0 && x.kind == ATTR { let v = d.value(n).to_vec(); d.n[r].text = d.store(&v); } } for (name, val, odd) in l.into_iter().rev() { d.attrs.push(Attr { name, val, next: d.n[r].attrs, odd }); d.n[r].attrs = d.attrs.len() as u32 - 1; } r };
        let r = copy(self, n); let mut todo = vec![(n, r)];
        while let Some((a, b)) = todo.pop() {
            if let Some(&t) = self.tpl.get(&a) { let c = self.content(b); if deep { todo.push((t, c)); } } if !deep { break; }
            let mut c = self.n[a].first; while c != NONE { let x = copy(self, c); self.insert(b, x, NONE); todo.push((c, x)); c = self.n[c].next; }
        }
        r
    }
    /// Contenido de un `<template>`: vive aparte, fuera del documento.
    pub fn content(&mut self, t: Id) -> Id { if let Some(&f) = self.tpl.get(&t) { return f; } let f = self.create(a!("#document-fragment"), FRAG); self.n[f].form = t; self.tpl.insert(t, f); f }
    /// El nodo más alto por encima de `n`, pasando del contenido de un template a su template.
    pub fn top(&self, n: Id) -> Id { let mut c = n; if self.n[n].kind == ATTR && self.n[n].tag == 0 && self.n[n].form != NONE { c = self.n[n].form; } loop { let x = &self.n[c]; c = if x.parent != NONE { x.parent } else if x.fl & FRAG != 0 && x.form != NONE { x.form } else { return c } } }
    /// El nodo más alto de su árbol, sin salir de la sombra en la que esté.
    pub fn tree(&self, n: Id) -> Id { self.up(n).last().unwrap_or(n) }
    /// Si `a` es `b` o está por encima, saliendo también de las sombras y las plantillas.
    pub fn within(&self, a: Id, b: Id) -> bool { let mut c = b; loop { if c == a { return true; } let x = &self.n[c]; c = if x.parent != NONE { x.parent } else if x.fl & FRAG != 0 && x.form != NONE { x.form } else { return false } } }

    // ---------- sombras ----------
    /// El árbol que se ve en lugar de los hijos de un elemento, y de qué elemento es una sombra.
    pub fn shadow(&self, n: Id) -> Option<Id> { if self.shadows.is_empty() { None } else { self.shadows.get(&n).copied() } }
    pub fn owner(&self, s: Id) -> Option<Id> { let x = &self.n[s]; (x.fl & FRAG != 0 && x.form != NONE && self.shadow(x.form) == Some(s)).then_some(x.form) }
    /// ¿Puede tenerla?
    pub fn shady(&self, n: Id) -> bool { let t = self.n[n].tag; self.n[n].fl & SVG == 0 && (self.spell(t).contains('-') || is!(t, "article" | "aside" | "blockquote" | "body" | "div" | "footer" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header" | "main" | "nav" | "p" | "section" | "span")) }
    pub fn shade(&mut self, n: Id) -> Id { let s = self.create(a!("#document-fragment"), FRAG); self.n[s].form = n; self.shadows.insert(n, s); s }
    /// Convierte en sombra cada `<template shadowrootmode>`. En ellas, `ON` es que está cerrada y `RAN` que venía escrita.
    pub fn veil(&mut self, root: Id) {
        let mut todo = vec![root]; while let Some(r) = todo.pop() {
            let l: Vec<Id> = self.all(r).filter(|&n| is!(self.n[n].tag, "template") && self.has(n, a!("shadowrootmode"))).collect();
            for t in l { let p = self.n[t].parent; if self.n[p].tag == 0 || !self.shady(p) || self.shadow(p).is_some() { continue; } let shut = ieq(self.attr(t, a!("shadowrootmode")), b"closed"); let f = self.content(t); let s = self.shade(p); self.n[s].fl |= RAN | if shut { ON } else { 0 }; self.move_kids(f, s, NONE); self.remove(t); todo.push(s); }
        }
    }
    /// Lo que hay en `par` ha cambiado: puede que sus hijos vayan a otro sitio.
    fn unslot(&mut self, par: Id) { if self.shadows.is_empty() { return; } let h = self.owner(self.tree(par)); let m = self.slots.get_mut(); m.remove(&par); if let Some(h) = h { m.remove(&h); } }
    /// Si al entrar o salir esos nodos en `par` puede cambiar lo que enseña algún `<slot>`, de quién es la sombra.
    pub fn slotting(&self, par: Id, l: &[Id]) -> Option<Id> { if self.shadow(par).is_some() { return Some(par); } if self.shadows.is_empty() { return None; } self.owner(self.tree(par)).filter(|_| l.iter().any(|&n| std::iter::once(n).chain(self.every(n)).any(|c| is!(self.n[c].tag, "slot")))) }
    fn dealt<T>(&self, host: Id, f: impl FnOnce(&Slots) -> T) -> T {
        let mut m = self.slots.borrow_mut(); f(m.entry(host).or_insert_with(|| {
            let (mut s, mut named) = (Slots::default(), Map::default()); let Some(r) = self.shadow(host) else { return s };
            for n in self.all(r).filter(|&n| is!(self.n[n].tag, "slot")) { named.entry(exact(self.attr(n, a!("name")))).or_insert(n); s.by.insert(n, vec![]); }
            if !named.is_empty() { for c in self.kids(host).filter(|&c| self.n[c].fl & COMMENT == 0) { if let Some(&t) = named.get(&exact(if self.n[c].tag == 0 { b"" } else { self.attr(c, a!("slot")) })) { s.of.insert(c, t); s.by.get_mut(&t).unwrap().push(c); } } } s
        }))
    }
    /// El `<slot>` que enseña un nodo, y los nodos que enseña un `<slot>`.
    pub fn slot_of(&self, n: Id) -> Option<Id> { let p = self.n[n].parent; if p == NONE || self.shadow(p).is_none() { return None; } self.dealt(p, |s| s.of.get(&n).copied()) }
    pub fn slotted(&self, n: Id) -> Vec<Id> { if self.shadows.is_empty() || !is!(self.n[n].tag, "slot") { return vec![]; } let Some(h) = self.owner(self.tree(n)) else { return vec![] }; self.dealt(h, |s| s.by.get(&n).cloned().unwrap_or_default()) }
    /// Los hijos tal como se ven: los de la sombra, o los que enseña un `<slot>`.
    pub fn flat(&self, n: Id) -> impl Iterator<Item = Id> + '_ {
        let (mut c, mut l) = (self.n[n].first, vec![]); if !self.shadows.is_empty() { if let Some(s) = self.shadow(n) { c = self.n[s].first; } else { l = self.slotted(n); if !l.is_empty() { c = NONE; } } } let mut l = l.into_iter();
        std::iter::from_fn(move || l.next().or_else(|| { if c == NONE { return None; } let r = c; c = self.n[c].next; Some(r) }))
    }
    /// En qué está metido un nodo tal como se ve; nada, si no se ve en ningún sitio.
    pub fn over(&self, n: Id) -> Id { let p = self.n[n].parent; if p == NONE || self.shadows.is_empty() { return p; } if self.shadow(p).is_some() { return self.slot_of(n).unwrap_or(NONE); } self.owner(p).unwrap_or(p) }
    /// Como `up`, por donde se ve.
    pub fn way(&self, n: Id) -> impl Iterator<Item = Id> + '_ { let mut c = n; std::iter::from_fn(move || { if c == NONE { return None; } let r = c; c = self.over(c); Some(r) }) }
    /// Qué ve de `n` quien está en `by`: a él mismo, o al dueño de la sombra en la que se esconde.
    pub fn aim(&self, mut n: Id, by: Id) -> Id { loop { let t = self.tree(n); let Some(h) = self.owner(t) else { return n }; if self.within(t, by) { return n; } n = h; } }
    /// El nodo y todo lo que cuelga de él, con sus sombras.
    pub fn deep(&self, n: Id) -> Vec<Id> { let mut l = vec![n]; if self.shadows.is_empty() { l.extend(self.every(n)); return l; } let (mut o, mut l) = (vec![], l); while let Some(c) = l.pop() { o.push(c); let at = l.len(); if let Some(s) = self.shadow(c) { l.extend(self.kids(s)); } l.extend(self.kids(c)); l[at..].reverse(); } o }

    /// ¿Se pinta por encima de todo? límite: en un documento dentro de otro, no: se queda en su sitio
    pub fn lifted(&self, n: Id) -> bool { self.tops.iter().any(|t| t.0 == n) && self.top(n) == DOC && self.attached(n) }
    pub fn attached(&self, n: Id) -> bool { let mut c = n; loop { let t = self.tree(c); if t == DOC { return true; } match self.host(t).or_else(|| self.owner(t)) { Some(h) => c = h, None => return false } } }
    /// ¿Es un marco sin dirección propia, de los que rellena la misma web desde un script?
    pub fn blank(&self, n: Id) -> bool { let s = self.attr(n, a!("src")).trim_ascii().to_ascii_lowercase(); is!(self.n[n].tag, "iframe") && (s.is_empty() || s.starts_with(b"about:blank") || s.starts_with(b"javascript:")) && !self.has(n, a!("srcdoc")) && self.attr_opt(n, a!("sandbox")).is_none_or(|s| s.to_ascii_lowercase().has(b"allow-same-origin")) }
    /// El documento que lleva dentro un marco, y el marco en el que está un documento.
    pub fn guest(&self, n: Id) -> Option<Id> { self.guests.get(&n).copied() }
    /// El documento de un nodo, aunque esté suelto.
    pub fn doc_of(&self, n: Id) -> Id { let t = self.top(n); if t == DOC || is!(self.n[t].tag, "#document") { t } else if self.docs.is_empty() { DOC } else { self.docs.get(&t).copied().filter(|&d| is!(self.n[d].tag, "#document")).unwrap_or(DOC) } }
    /// Apunta de qué documento es un nodo suelto.
    pub fn of_doc(&mut self, n: Id, doc: Id) { if doc != DOC { self.docs.insert(n, doc); } else if !self.docs.is_empty() { self.docs.remove(&n); } }
    /// Lo del documento `d`. Uno vacío, de los que llena la propia página, lo tiene del que lo contiene. Nada: es como la página.
    pub fn site(&self, mut d: Id) -> Option<&Site> { if self.sites.is_empty() { return None; } while d != NONE && d != DOC { if let Some(s) = self.sites.get(&d) { return Some(s); } d = self.doc_of(self.host(d)?); } None }
    pub fn site_of(&self, n: Id) -> Option<&Site> { if self.sites.is_empty() { None } else { self.site(self.doc_of(n)) } }
    /// El marco en el que está el documento de un nodo; ninguno, si es el de la página.
    pub fn frame_of(&self, n: Id) -> Option<Id> { if self.guests.is_empty() { None } else { self.host(self.doc_of(n)) } }
    pub fn host(&self, t: Id) -> Option<Id> { let h = self.n[t].form; (h != NONE && self.guest(h) == Some(t)).then_some(h) }
    /// ¿Está en un marco al que la web no deja ejecutar nada (`sandbox` sin `allow-scripts`)?
    pub fn mute(&self, n: Id) -> bool { let mut t = self.top(n); while let Some(h) = self.host(t) { if self.attr_opt(h, a!("sandbox")).is_some_and(|s| !s.to_ascii_lowercase().has(b"allow-scripts")) { return true; } t = self.top(h); } false }
    pub fn adopt(&mut self, n: Id, g: Id) { self.n[g].form = n; self.guests.insert(n, g); }
    pub fn evict(&mut self, n: Id) -> bool { let r = self.guests.remove(&n).is_some(); self.shut |= r; r }
    /// Como `top`, saliendo también de los marcos.
    pub fn root(&self, n: Id) -> Id { let mut t = self.top(n); while let Some(h) = self.host(t) { t = self.top(h); } t }
    /// Los elementos de la página, los de los documentos que llevan dentro sus marcos y los de las sombras.
    pub fn page(&self) -> impl Iterator<Item = Id> + '_ { let mut s: Vec<Id> = self.shadows.values().copied().filter(|&s| self.attached(s)).collect(); s.sort_unstable(); self.all(DOC).chain(self.guests.values().copied().filter(|&g| self.attached(g)).flat_map(|g| self.all(g))).chain(s.into_iter().flat_map(|s| self.all(s))) }
    pub fn contains(&self, a: Id, b: Id) -> bool { self.up(b).any(|x| x == a) }
    /// Suelta un nodo que ya nadie puede alcanzar.
    pub fn release(&mut self, n: Id) { let mut i = self.n[n].attrs; while i != NONE { self.free_a.push(i); i = self.attrs[i as usize].next; } self.tpl.remove(&n); self.guests.remove(&n); self.docs.remove(&n); self.sites.remove(&n); if !self.spelt.is_empty() { self.spelt.remove(&n); } if !self.mime.is_empty() { self.mime.remove(&n); } if !self.tags.is_empty() { if self.n[n].tag == 0 && self.n[n].kind == ATTR && self.n[n].form != NONE { let k = (self.n[n].form, self.n[n].id); self.tags.remove(&k); } else { let l: Vec<(Id, Atom)> = self.tags.keys().filter(|k| k.0 == n).copied().collect(); for k in l { if let Some(a) = self.tags.remove(&k) { self.n[a].form = NONE; } } } } if self.shadows.remove(&n).is_some() { self.slots.get_mut().remove(&n); } self.n[n] = Node { fl: FREE, ..BLANK }; self.free.push(n); }
    /// Rehace `extra` sin los textos que se han ido cambiando por otros.
    pub fn tidy(&mut self) {
        if self.extra.len() < self.limit.max(512 << 10) { return; } let old = std::mem::take(&mut self.extra); let (mut o, mut cls) = (Vec::with_capacity(old.len() / 2), Vec::with_capacity(self.cls.len() / 2));
        let mut seen: Map<Span, u32> = Map::default();   // las copias de un nodo comparten sus textos: siguen compartiéndolos
        let mut mv = |p: &mut Span| if p.o & EXTRA != 0 { let q = Span { o: p.o & !EXTRA, l: p.l }; p.o = *seen.entry(q).or_insert_with(|| { let at = o.len() as u32 | EXTRA; o.extend_from_slice(q.of(&old)); at }); }; let mut live = vec![false; self.attrs.len()];
        for n in &mut self.n.0 { if n.fl & FREE != 0 { continue; } mv(&mut n.text); let c = n.cls; n.cls.o = cls.len() as u32; cls.extend_from_slice(&self.cls[c.o as usize..(c.o + c.l) as usize]); let mut i = n.attrs; while i != NONE { live[i as usize] = true; mv(&mut self.attrs[i as usize].val); i = self.attrs[i as usize].next; } }
        for (a, l) in self.attrs.iter_mut().zip(live) { if !l { a.val = Span::default(); } }   // los quitados ya no son de nadie, pero `values` pasa por todos
        self.limit = o.len() * 2; self.extra = o; self.cls = cls;
    }
    /// Vuelve a escribir el HTML de un nodo o solo el de su interior.
    pub fn html_of(&self, root: Id, outer: bool) -> Vec<u8> {
        let (mut o, mut c, mut enter) = (vec![], root, true); let esc = |s: &[u8], q: bool, o: &mut Vec<u8>| for (i, &c) in s.iter().enumerate() { match c { 0xC2 if s.get(i + 1) == Some(&0xA0) => o.extend_from_slice(b"&nbsp;"), 0xA0 if i > 0 && s[i - 1] == 0xC2 => {} b'&' => o.extend_from_slice(b"&amp;"), b'"' if q => o.extend_from_slice(b"&quot;"), b'<' => o.extend_from_slice(b"&lt;"), b'>' => o.extend_from_slice(b"&gt;"), _ => o.push(c) } };
        let tag = |c: Id| match self.odd_of(c) { Some(k) if !matches!(k.ns.as_deref(), Some(HTML_NS | SVG_NS | MATH_NS)) => Cow::Owned(k.full()), _ => Cow::Borrowed(self.local_of(c)) };
        loop {
            let x = &self.n[c]; let show = (c != root || outer) && x.fl & FRAG == 0 && !is!(x.tag, "#document");
            if enter {
                if show { if x.tag == 0 && x.kind == PI { o.extend_from_slice(format!("<?{} ", self.full_of(c)).as_bytes()); o.extend_from_slice(self.data(c)); o.push(b'>'); } else if x.tag == 0 && x.kind == DOCTYPE { o.extend_from_slice(format!("<!DOCTYPE {}>", self.local_of(c)).as_bytes()); } else if x.fl & COMMENT != 0 { o.extend_from_slice(b"<!--"); o.extend_from_slice(self.data(c)); o.extend_from_slice(b"-->"); } else if x.tag == 0 { let p = x.parent; if p != NONE && !self.foreign(p) && raw_close(self.n[p].tag).is_some() && !is!(self.n[p].tag, "textarea" | "title") { o.extend_from_slice(self.data(c)); } else { esc(self.data(c), false, &mut o); } }
                    else { o.push(b'<'); o.extend_from_slice(tag(c).as_bytes()); for (k, n) in self.attr_names(c) { o.push(b' '); match n.ns.as_deref() { None => {} Some(XML_NS) => o.extend_from_slice(b"xml:"), Some(XLINK_NS) => o.extend_from_slice(b"xlink:"), Some(XMLNS_NS) => if &*n.local != "xmlns" { o.extend_from_slice(b"xmlns:") }, _ => if let Some(p) = &n.prefix { o.extend_from_slice(p.as_bytes()); o.push(b':'); } } o.extend_from_slice(n.local.as_bytes()); o.extend_from_slice(b"=\""); esc(self.attr(c, k), true, &mut o); o.push(b'"'); } o.push(b'>'); } }
                let k = self.tpl.get(&c).map_or(x.first, |&f| self.n[f].first); if k != NONE { c = k; continue; }
            }
            if show && x.tag != 0 && (self.foreign(c) || !(is_void(x.tag) || is!(x.tag, "basefont" | "bgsound" | "frame" | "keygen" | "param"))) { o.extend_from_slice(b"</"); o.extend_from_slice(tag(c).as_bytes()); o.push(b'>'); }
            if c == root { return o; } if x.next != NONE { c = x.next; enter = true; } else { c = x.parent; if self.n[c].fl & FRAG != 0 && c != root && self.n[c].form != NONE { c = self.n[c].form; } enter = false; }
        }
    }
    pub fn options(&self, select: Id) -> Vec<Id> { self.all(select).filter(|&c| is!(self.n[c].tag, "option")).collect() }
    pub fn bytes(&self) -> usize { self.n.0.capacity() * size_of::<Node>() + self.attrs.capacity() * size_of::<Attr>() + self.cls.capacity() * 8 + self.src.capacity() + self.extra.capacity() }
}

// ---------- entidades ----------
const ENT: &str = "quot 34 amp 38 lt 60 gt 62 apos 39 nbsp 160 iexcl 161 cent 162 pound 163 curren 164 yen 165 brvbar 166 sect 167 uml 168 copy 169 ordf 170 laquo 171 not 172 shy 173 reg 174 macr 175 deg 176 plusmn 177 sup2 178 sup3 179 acute 180 micro 181 para 182 middot 183 cedil 184 sup1 185 ordm 186 raquo 187 frac14 188 frac12 189 frac34 190 iquest 191 \
Agrave 192 Aacute 193 Acirc 194 Atilde 195 Auml 196 Aring 197 AElig 198 Ccedil 199 Egrave 200 Eacute 201 Ecirc 202 Euml 203 Igrave 204 Iacute 205 Icirc 206 Iuml 207 ETH 208 Ntilde 209 Ograve 210 Oacute 211 Ocirc 212 Otilde 213 Ouml 214 times 215 Oslash 216 Ugrave 217 Uacute 218 Ucirc 219 Uuml 220 Yacute 221 THORN 222 szlig 223 \
agrave 224 aacute 225 acirc 226 atilde 227 auml 228 aring 229 aelig 230 ccedil 231 egrave 232 eacute 233 ecirc 234 euml 235 igrave 236 iacute 237 icirc 238 iuml 239 eth 240 ntilde 241 ograve 242 oacute 243 ocirc 244 otilde 245 ouml 246 divide 247 oslash 248 ugrave 249 uacute 250 ucirc 251 uuml 252 yacute 253 thorn 254 yuml 255 \
OElig 338 oelig 339 Scaron 352 scaron 353 Yuml 376 fnof 402 circ 710 tilde 732 Alpha 913 Beta 914 Gamma 915 Delta 916 Epsilon 917 Zeta 918 Eta 919 Theta 920 Iota 921 Kappa 922 Lambda 923 Mu 924 Nu 925 Xi 926 Omicron 927 Pi 928 Rho 929 Sigma 931 Tau 932 Upsilon 933 Phi 934 Chi 935 Psi 936 Omega 937 \
alpha 945 beta 946 gamma 947 delta 948 epsilon 949 zeta 950 eta 951 theta 952 iota 953 kappa 954 lambda 955 mu 956 nu 957 xi 958 omicron 959 pi 960 rho 961 sigmaf 962 sigma 963 tau 964 upsilon 965 phi 966 chi 967 psi 968 omega 969 \
ensp 8194 emsp 8195 thinsp 8201 zwnj 8204 zwj 8205 lrm 8206 rlm 8207 ndash 8211 mdash 8212 lsquo 8216 rsquo 8217 sbquo 8218 ldquo 8220 rdquo 8221 bdquo 8222 dagger 8224 Dagger 8225 bull 8226 hellip 8230 permil 8240 prime 8242 Prime 8243 lsaquo 8249 rsaquo 8250 oline 8254 frasl 8260 euro 8364 image 8465 weierp 8472 real 8476 trade 8482 \
larr 8592 uarr 8593 rarr 8594 darr 8595 harr 8596 crarr 8629 lArr 8656 uArr 8657 rArr 8658 dArr 8659 hArr 8660 forall 8704 part 8706 exist 8707 empty 8709 nabla 8711 isin 8712 notin 8713 ni 8715 prod 8719 sum 8721 minus 8722 lowast 8727 radic 8730 prop 8733 infin 8734 ang 8736 and 8743 or 8744 cap 8745 cup 8746 int 8747 there4 8756 sim 8764 cong 8773 asymp 8776 ne 8800 equiv 8801 le 8804 ge 8805 \
sub 8834 sup 8835 nsub 8836 sube 8838 supe 8839 oplus 8853 otimes 8855 perp 8869 sdot 8901 lceil 8968 rceil 8969 lfloor 8970 rfloor 8971 lang 9001 rang 9002 loz 9674 spades 9824 clubs 9827 hearts 9829 diams 9830 check 10003 star 9734 starf 9733 colon 58 comma 44 period 46 lpar 40 rpar 41 lsqb 91 rsqb 93 lbrace 123 rbrace 125 sol 47 bsol 92 num 35 dollar 36 percnt 37 ast 42 plus 43 equals 61 quest 63 commat 64 lowbar 95 grave 96 vert 124 NewLine 10 Tab 9 excl 33 semi 59 nbhy 8209 hyphen 8208";
/// Rango 0x80-0x9F de windows-1252, que muchas páginas antiguas usan como si fuera Unicode.
pub const W1252: [u16; 32] = [0x20AC, 0x81, 0x201A, 0x192, 0x201E, 0x2026, 0x2020, 0x2021, 0x2C6, 0x2030, 0x160, 0x2039, 0x152, 0x8D, 0x17D, 0x8F, 0x90, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x2DC, 0x2122, 0x161, 0x203A, 0x153, 0x9D, 0x17E, 0x178];

fn entity(name: &[u8]) -> Option<u32> {
    static MAP: OnceLock<Map<u64, u32>> = OnceLock::new();
    let m = MAP.get_or_init(|| { let mut it = ENT.split(' '); let mut m = Map::default(); while let (Some(k), Some(v)) = (it.next(), it.next()) { m.insert(exact(k.as_bytes()), v.parse().unwrap()); } m });
    m.get(&exact(name)).copied()
}
/// Texto sin etiquetas y con sus signos puestos.
pub fn plain(s: &[u8]) -> String { let mut t = vec![]; let mut p = 0; while p < s.len() { if s[p] == b'<' { p = s.findc(b'>', p).map_or(s.len(), |e| e + 1); continue; } let e = s.findc(b'<', p).unwrap_or(s.len()); t.extend_from_slice(&s[p..e]); p = e; } let mut o = vec![]; decode(&t, &mut o); o.text() }
fn decode(s: &[u8], o: &mut Vec<u8>) {
    let mut i = 0;
    while i < s.len() {
        if s[i] != b'&' { let e = s.findc(b'&', i).unwrap_or(s.len()); o.extend_from_slice(&s[i..e]); i = e; continue; }
        let mut j = i + 1; let mut cp = 0u32;
        if s.at(j) == b'#' {
            j += 1; let hex = s.at(j) | 32 == b'x'; if hex { j += 1; }
            let st = j;
            while let Some(d) = (s.at(j) as char).to_digit(if hex { 16 } else { 10 }) { if cp < 0x200000 { cp = cp * if hex { 16 } else { 10 } + d; } j += 1; }
            if j == st { o.push(b'&'); i += 1; continue; }
            if (0x80..0xA0).contains(&cp) { cp = W1252[cp as usize - 0x80] as u32; }
        } else {
            while s.at(j).is_ascii_alphanumeric() && j - i < 12 { j += 1; }
            match entity(&s[i + 1..j]) { Some(c) if s.at(j) == b';' || c <= 255 => cp = c, _ => { o.push(b'&'); i += 1; continue; } }
        }
        if s.at(j) == b';' { j += 1; }
        put_utf8(o, cp); i = j;
    }
}

// ---------- árbol ----------
fn is_void(t: Atom) -> bool { is!(t, "area" | "base" | "br" | "col" | "embed" | "hr" | "img" | "input" | "link" | "meta" | "source" | "track" | "wbr") }
fn closes_p(t: Atom) -> bool { is!(t, "address" | "article" | "aside" | "blockquote" | "center" | "details" | "dialog" | "dir" | "div" | "dl" | "fieldset" | "figcaption" | "figure" | "footer" | "form" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6" | "header" | "hgroup" | "hr" | "main" | "menu" | "nav" | "ol" | "p" | "pre" | "section" | "summary" | "table" | "ul" | "li" | "dd" | "dt") }
fn is_heading(t: Atom) -> bool { is!(t, "h1" | "h2" | "h3" | "h4" | "h5" | "h6") }
fn raw_close(t: Atom) -> Option<&'static [u8]> {
    sw!(t; "script" => Some(b"</script"), "style" => Some(b"</style"), "textarea" => Some(b"</textarea"), "title" => Some(b"</title"), "xmp" => Some(b"</xmp"), "iframe" => Some(b"</iframe"), "noscript" => Some(b"</noscript"), "noembed" => Some(b"</noembed"), "noframes" => Some(b"</noframes"), _ => None)
}
fn cell_stop(t: Atom) -> bool { is!(t, "td" | "th" | "table" | "caption" | "template") }
fn table_stop(t: Atom) -> bool { is!(t, "table" | "template") }
fn tpl_stop(t: Atom) -> bool { is!(t, "template") }

/// `off`: dónde está `s` dentro de los textos del árbol; `root`: de ahí no se sale al cerrar etiquetas.
struct Parser<'a> { s: &'a [u8], off: u32, root: Id, p: usize, d: &'a mut Dom, url: &'a str, base: String, cur: Id, form: Id, depth: u32, svg: u32, in_head: bool }

impl Parser<'_> {
    fn tag(&self) -> Atom { self.d.n[self.cur].tag }
    /// Como `Dom::attr`, mientras el texto original aún no es del árbol.
    fn attr(&self, n: Id, name: Atom) -> &[u8] { self.d.find_attr(n, name).map_or(&[], |x| if x.val.o & EXTRA != 0 { self.d.s(x.val) } else { x.val.of(self.s) }) }
    fn append(&mut self, par: Id, tag: Atom) -> Id {
        let prev = self.d.n[par].last; let idx = if tag != 0 { self.d.n[par].nelem += 1; self.d.n[par].nelem } else { 0 };
        let n = self.d.new_node(Node { tag, parent: par, prev, idx, ..BLANK });
        if prev != NONE { self.d.n[prev].next = n; } else { self.d.n[par].first = n; }
        self.d.n[par].last = n; n
    }
    fn set_cur(&mut self, n: Id) { while self.cur != NONE && self.cur != n { if is!(self.tag(), "svg") { self.svg -= 1; } self.cur = self.d.n[self.cur].parent; self.depth -= 1; } }
    fn pop(&mut self) { if self.cur == self.root { return; } let p = self.d.n[self.cur].parent; self.set_cur(p); }
    /// Ancestro abierto con esa etiqueta, sin cruzar los límites dados.
    fn find(&self, t: Atom, stop: impl Fn(Atom) -> bool) -> Option<Id> {
        for n in self.d.up(self.cur) { if n == self.d.body || n == self.d.head { return None; } let g = self.d.n[n].tag; if n == self.root { return (g == t && is!(t, "table")).then_some(n); } if g == t { return Some(n); } if stop(g) { return None; } }
        None
    }
    fn close_to(&mut self, t: Atom, stop: impl Fn(Atom) -> bool) { if let Some(n) = self.find(t, stop) { let p = self.d.n[n].parent; self.set_cur(p); } }
    fn open_implied(&mut self, t: Atom) { self.cur = self.append(self.cur, t); self.depth += 1; }
    fn span(&mut self, s: usize, e: usize, dec: bool) -> Span {
        if !dec || self.s[s..e].findc(b'&', 0).is_none() { return Span { o: s as u32 + self.off, l: (e - s) as u32 }; }
        let o = self.d.extra.len(); decode(&self.s[s..e], &mut self.d.extra); Span { o: o as u32 | EXTRA, l: (self.d.extra.len() - o) as u32 }
    }
    fn apply_attrs(&mut self, n: Id, list: Vec<(Atom, Span)>) {
        for (name, val) in list { if !self.d.has(n, name) { let next = self.d.n[n].attrs; self.d.attrs.push(Attr { name, val, next, odd: 0 }); self.d.n[n].attrs = self.d.attrs.len() as u32 - 1; } }
        let id = self.attr(n, a!("id")); if !id.is_empty() { let h = exact(id); self.d.n[n].id = h; }
        let cl: Vec<Atom> = self.attr(n, a!("class")).split(|&c| ws(c)).filter(|c| !c.is_empty()).map(exact).collect();
        self.d.n[n].cls = Span { o: self.d.cls.len() as u32, l: cl.len() as u32 }; self.d.cls.extend(cl);
    }
    fn text(&mut self, s: usize, e: usize, dec: bool) {
        if s >= e { return; }
        let blank = self.s[s..e].iter().all(|&c| ws(c));
        if self.cur == self.d.html || (self.in_head && self.cur == self.d.head) { if blank { return; } self.enter_body(); }
        if blank && is!(self.tag(), "table" | "tbody" | "thead" | "tfoot" | "tr") { return; }
        let t = self.span(s, e, dec); let n = self.append(self.cur, 0); self.d.n[n].text = t;
    }
    fn enter_body(&mut self) { self.in_head = false; self.cur = self.d.body; self.depth = 2; }

    fn start(&mut self, mut t: Atom, mut attrs: Vec<(Atom, Span)>, self_close: bool) {
        if self.root != DOC && is!(t, "html" | "body") { return; } if is!(t, "html") { self.apply_attrs(self.d.html, attrs); return; }
        if is!(t, "head") && self.root == DOC && self.in_head && self.d.no_attrs(self.d.head) { self.apply_attrs(self.d.head, attrs); return; }   // la cabeza ya existe: solo se le ponen sus atributos
        if is!(t, "head" | "frameset" | "frame") { return; }
        if is!(t, "body") { if self.in_head { self.enter_body(); } self.apply_attrs(self.d.body, attrs); return; }
        if self.in_head && !is!(t, "title" | "meta" | "link" | "style" | "script" | "base" | "template" | "noscript") { self.enter_body(); }
        if is!(t, "image") { t = a!("img"); }
        // Un PDF puesto con <embed> u <object> es un marco como otro cualquiera. Lo que llevara dentro, por si no se podía enseñar, sobra.
        let mut shut = raw_close(t); if is!(t, "embed" | "object") {
            let src = if is!(t, "embed") { a!("src") } else { a!("data") }; let is = |k: Atom, f: fn(&[u8]) -> bool| attrs.iter().any(|x| x.0 == k && f(if x.1.o & EXTRA != 0 { self.d.s(x.1) } else { x.1.of(self.s) })); let page = |u: &[u8]| u.split(|c| matches!(c, b'?' | b'#')).next().is_some_and(|u| u.to_ascii_lowercase().ends_with(b".pdf"));
            if is(src, |u| !u.is_empty()) && (is(a!("type"), |v| crate::save::pdf(&v.to_ascii_lowercase().text())) || is(src, page)) { shut = if is!(t, "object") { Some(b"</object") } else { Some(b"") }; t = a!("iframe"); for x in &mut attrs { if x.0 == src { x.0 = a!("src"); } } }
        }
        if closes_p(t) { self.close_to(a!("p"), |x| cell_stop(x) || is!(x, "button")); }
        if is_heading(t) && is_heading(self.tag()) { self.pop(); }
        sw!(t;
            "li" => self.close_to(t, |x| cell_stop(x) || is!(x, "ul" | "ol" | "menu")),
            "dd" | "dt" => { let st = |x| cell_stop(x) || is!(x, "dl"); self.close_to(a!("dd"), st); self.close_to(a!("dt"), st); },
            "option" | "optgroup" => { if is!(self.tag(), "option") { self.pop(); } if is!(t, "optgroup") && self.tag() == t { self.pop(); } },
            "a" | "button" => self.close_to(t, cell_stop),
            "tbody" | "thead" | "tfoot" | "caption" | "colgroup" => if let Some(n) = self.find(a!("table"), tpl_stop) { self.set_cur(n); },
            "tr" => {
                self.close_to(a!("tr"), table_stop);
                while self.cur != self.d.body && !is!(self.tag(), "tbody" | "thead" | "tfoot" | "table") { if self.find(a!("table"), tpl_stop).is_none() { break; } self.pop(); }
                if is!(self.tag(), "table") { self.open_implied(a!("tbody")); }
            },
            "td" | "th" => {
                self.close_to(a!("td"), table_stop); self.close_to(a!("th"), table_stop);
                if is!(self.tag(), "table") { self.open_implied(a!("tbody")); }
                if is!(self.tag(), "tbody" | "thead" | "tfoot") { self.open_implied(a!("tr")); }
            },
            _ => {}
        );
        let n = self.append(self.cur, t); if self.svg > 0 || is!(t, "svg") { self.d.n[n].fl = SVG; } self.apply_attrs(n, attrs);
        if is!(t, "base") && self.d.has(n, a!("href")) { self.base = net::resolve(self.url, self.attr(n, a!("href"))); }
        if is!(t, "form") { self.form = n; if is!(self.tag(), "table" | "tbody" | "tr") { return; } }
        self.d.n[n].form = self.form;
        if shut == Some(b"") { return; }
        if let Some(close) = shut {
            let e = self.s.ifind(close, self.p).unwrap_or(self.s.len()); let mut b = self.p;
            if is!(t, "textarea") && b < e && self.s[b] == b'\n' { b += 1; }
            if b < e { let sp = self.span(b, e, is!(t, "textarea" | "title")); let c = self.append(n, 0); self.d.n[c].text = sp; }
            self.p = self.s.findc(b'>', e).map_or(self.s.len(), |g| g + 1);
            return;
        }
        if is_void(t) || (self_close && (self.svg > 0 || is!(t, "svg"))) { return; }
        if self.depth < 400 { self.cur = n; self.depth += 1; if is!(t, "svg") { self.svg += 1; } }   // tope de anidamiento: evita desbordar la pila con páginas hostiles
        if is!(t, "pre") && self.s.at(self.p) == b'\n' { self.p += 1; }
    }
    fn end(&mut self, t: Atom) {
        if is!(t, "head") { if self.in_head { self.enter_body(); } return; }
        if is!(t, "body" | "html") || self.in_head { return; }
        if is!(t, "form") { self.form = NONE; }
        if is!(t, "br") { self.append(self.cur, t); return; }
        // límite: sin "adoption agency": <b><i></b></i> cierra ambos en vez de reabrir <i>.
        let mut n = if is!(t, "table" | "tr" | "td" | "th" | "tbody" | "thead" | "tfoot" | "caption") { self.find(t, |x| !is!(t, "table") && is!(x, "table")) } else { self.find(t, cell_stop) };
        if n.is_none() && is_heading(t) { n = self.d.up(self.cur).take_while(|&c| c != self.d.body).find(|&c| is_heading(self.d.n[c].tag)); }
        if n == Some(self.root) { return; } if let Some(n) = n { let p = self.d.n[n].parent; self.set_cur(p); } else if is!(t, "p") { self.append(self.cur, t); }
    }
    /// Un comentario mal escrito: desde `from` hasta el primer `>`.
    fn note(&mut self, from: usize) { self.skip_to(b">", from); let e = if self.p > from && self.s[self.p - 1] == b'>' { self.p - 1 } else { self.p }; let c = self.append(self.cur, 0); self.d.n[c].fl = COMMENT; self.d.n[c].text = self.span(from.min(e), e, false); }
    fn skip_to(&mut self, end: &[u8], from: usize) { self.p = self.s.find(end, from).map_or(self.s.len(), |e| e + end.len()); }

    fn run(&mut self) {
        let (s, n) = (self.s, self.s.len());
        while self.p < n {
            let p = self.p;
            if s[p] != b'<' { let e = s.findc(b'<', p).unwrap_or(n); self.text(p, e, true); self.p = e; continue; }
            if p + 1 >= n { self.text(p, n, false); break; }
            match s[p + 1] {
                b'!' if s[p..].starts_with(b"<!--") => { self.skip_to(b"-->", if p + 4 < n { p + 2 } else { p }); let e = if self.p >= 3 && s[..self.p].ends_with(b"-->") { self.p - 3 } else { self.p }; let c = self.append(self.cur, 0); self.d.n[c].fl = COMMENT; self.d.n[c].text = self.span((p + 4).min(e), e, false); continue; }
                b'!' if self.svg > 0 && s[p..].starts_with(b"<![CDATA[") => { self.skip_to(b"]]>", p); continue; }
                b'!' if s[p + 2..n.min(p + 9)].eq_ignore_ascii_case(b"doctype") => { self.skip_to(b">", p); let doc = self.d.n[self.d.html].parent; if self.in_head && self.d.n[self.d.head].first == NONE && self.d.n[doc].first == self.d.html { let (name, a, b, bad) = doctype(&s[p + 9..self.p.max(p + 10) - 1]); self.d.n[doc].kind |= quirks(&name, a.as_deref(), b.as_deref(), bad); let n = self.d.doctype(&name, &a.unwrap_or_default(), &b.unwrap_or_default()); let h = self.d.html; self.d.insert(doc, n, h); } continue; }
                // `<?algo>` y `<!algo>` son comentarios; así marcan sus huecos muchas páginas
                b'!' | b'?' => { self.note(p + 1 + (s[p + 1] == b'!') as usize); continue; }
                _ => {}
            }
            let close = s[p + 1] == b'/'; let q = p + 1 + close as usize;
            if !s.at(q).is_ascii_alphabetic() { if close && s.at(q) == b'>' { self.p = q + 1; } else if close { self.note(q); } else { self.text(p, p + 1, false); self.p += 1; } continue; }
            let ne = (q..n).find(|&i| ws(s[i]) || s[i] == b'>' || s[i] == b'/').unwrap_or(n);
            let t = if close { atom(&s[q..ne]) } else { self.d.name(&s[q..ne]) }; let mut i = ne; let (mut attrs, mut selfc) = (vec![], false);
            loop {
                while i < n && (ws(s[i]) || s[i] == b'/') { selfc = s[i] == b'/'; i += 1; }
                if i >= n { break; }
                if s[i] == b'>' { i += 1; break; }
                selfc = false;
                let b = i; if s[i] == b'=' { i += 1; }
                while i < n && !ws(s[i]) && !matches!(s[i], b'=' | b'>' | b'/') { i += 1; }
                let name = if close { 0 } else { self.d.name(&s[b..i]) }; let (mut v0, mut v1) = (0, 0);
                let mut k = i; while k < n && ws(s[k]) { k += 1; }
                if s.at(k) == b'=' {
                    i = k + 1; while i < n && ws(s[i]) { i += 1; }
                    if matches!(s.at(i), b'"' | b'\'') { v0 = i + 1; v1 = s.findc(s[i], v0).unwrap_or(n); i = (v1 + 1).min(n); }
                    else { v0 = i; while i < n && !ws(s[i]) && s[i] != b'>' { i += 1; } v1 = i; }
                }
                if !close { let v = self.span(v0, v1, true); attrs.push((name, v)); }
            }
            self.p = i;
            if close { self.end(t); } else { self.start(t, attrs, selfc); }
        }
    }
}

/// Lo que dice un `<!DOCTYPE …>`: su nombre, sus identificadores (público y del sistema), y si está mal escrito.
fn doctype(s: &[u8]) -> (String, Option<String>, Option<String>, bool) {
    let skip = |i: &mut usize| while *i < s.len() && ws(s[*i]) { *i += 1; }; let mut i = 0; skip(&mut i); let a = i; while i < s.len() && !ws(s[i]) { i += 1; } let name = s[a..i].to_ascii_lowercase().text().replace('\0', "\u{FFFD}"); let mut bad = name.is_empty();
    let quoted = |i: &mut usize| -> Option<(String, bool)> { let q = s.at(*i); if !matches!(q, b'"' | b'\'') { return None; } let a = *i + 1; let e = s.findc(q, a); *i = e.map_or(s.len(), |e| e + 1); Some((s[a..e.unwrap_or(s.len())].text().replace('\0', "\u{FFFD}"), e.is_none())) };
    skip(&mut i); let rest = &s[i..]; let (mut p, mut y) = (None, None); if rest.is_empty() { return (name, p, y, bad); } let public = rest.len() > 5 && rest[..6].eq_ignore_ascii_case(b"public"); if !public && !(rest.len() > 5 && rest[..6].eq_ignore_ascii_case(b"system")) { return (name, p, y, true); } i += 6; skip(&mut i);
    if public { let Some((t, cut)) = quoted(&mut i) else { return (name, p, y, true) }; p = Some(t); if cut { return (name, p, y, true); } skip(&mut i); if i >= s.len() { return (name, p, y, bad); } } let Some((t, cut)) = quoted(&mut i) else { return (name, p, y, true) }; y = Some(t); bad |= cut; (name, p, y, bad)
}
/// Cuánto se parece una página a las de antes del estándar, según su doctype: nada, `HALF` o `QUIRKS`.
fn quirks(name: &str, public: Option<&str>, system: Option<&str>, bad: bool) -> u8 {
    const OLD: &[&str] = &["+//silmaril//dtd html pro v0r11 19970101//", "-//as//dtd html 3.0 aswedit + extensions//", "-//advasoft ltd//dtd html 3.0 aswedit + extensions//", "-//ietf//dtd html 2.0 level 1//", "-//ietf//dtd html 2.0 level 2//", "-//ietf//dtd html 2.0 strict level 1//", "-//ietf//dtd html 2.0 strict level 2//", "-//ietf//dtd html 2.0 strict//", "-//ietf//dtd html 2.0//", "-//ietf//dtd html 2.1e//", "-//ietf//dtd html 3.0//", "-//ietf//dtd html 3.2 final//", "-//ietf//dtd html 3.2//", "-//ietf//dtd html 3//", "-//ietf//dtd html level 0//", "-//ietf//dtd html level 1//", "-//ietf//dtd html level 2//", "-//ietf//dtd html level 3//", "-//ietf//dtd html strict level 0//", "-//ietf//dtd html strict level 1//", "-//ietf//dtd html strict level 2//", "-//ietf//dtd html strict level 3//", "-//ietf//dtd html strict//", "-//ietf//dtd html//", "-//metrius//dtd metrius presentational//", "-//microsoft//dtd internet explorer 2.0 html strict//", "-//microsoft//dtd internet explorer 2.0 html//", "-//microsoft//dtd internet explorer 2.0 tables//", "-//microsoft//dtd internet explorer 3.0 html strict//", "-//microsoft//dtd internet explorer 3.0 html//", "-//microsoft//dtd internet explorer 3.0 tables//", "-//netscape comm. corp.//dtd html//", "-//netscape comm. corp.//dtd strict html//", "-//o'reilly and associates//dtd html 2.0//", "-//o'reilly and associates//dtd html extended 1.0//", "-//o'reilly and associates//dtd html extended relaxed 1.0//", "-//sq//dtd html 2.0 hotmetal + extensions//", "-//softquad software//dtd hotmetal pro 6.0::19990601::extensions to html 4.0//", "-//softquad//dtd hotmetal pro 4.0::19971010::extensions to html 4.0//", "-//spyglass//dtd html 2.0 extended//", "-//sun microsystems corp.//dtd hotjava html//", "-//sun microsystems corp.//dtd hotjava strict html//", "-//w3c//dtd html 3 1995-03-24//", "-//w3c//dtd html 3.2 draft//", "-//w3c//dtd html 3.2 final//", "-//w3c//dtd html 3.2//", "-//w3c//dtd html 3.2s draft//", "-//w3c//dtd html 4.0 frameset//", "-//w3c//dtd html 4.0 transitional//", "-//w3c//dtd html experimental 19960712//", "-//w3c//dtd html experimental 970421//", "-//w3c//dtd w3 html//", "-//w3o//dtd w3 html 3.0//", "-//webtechs//dtd mozilla html 2.0//", "-//webtechs//dtd mozilla html//"];
    let p = public.unwrap_or("").to_ascii_lowercase(); let half = p.starts_with("-//w3c//dtd html 4.01 frameset//") || p.starts_with("-//w3c//dtd html 4.01 transitional//");
    if bad || name != "html" || matches!(&*p, "-//w3o//dtd w3 html strict 3.0//en//" | "-/w3c/dtd html 4.0 transitional/en" | "html") || system.is_some_and(|s| s.eq_ignore_ascii_case("http://www.ibm.com/data/dtd/v11/ibmxhtml1-transitional.dtd")) || OLD.iter().any(|o| p.starts_with(o)) || (half && system.is_none()) { QUIRKS } else if half || p.starts_with("-//w3c//dtd xhtml 1.0 frameset//") || p.starts_with("-//w3c//dtd xhtml 1.0 transitional//") { HALF } else { 0 }
}

pub struct Parsed { pub dom: Dom, pub base: String, pub title: String, pub sheets: Vec<Sheet> }

pub fn parse(src: Vec<u8>, url: &str) -> Parsed {
    let mut dom = Dom::default(); for t in ["html", "head", "body", "tbody", "tr", "p", "br", "img"] { dom.name(t.as_bytes()); }
    let mut ps = Parser { s: &src, off: 0, root: DOC, p: if src.starts_with(b"\xEF\xBB\xBF") { 3 } else { 0 }, d: &mut dom, url, base: url.into(), cur: 0, form: NONE, depth: 0, svg: 0, in_head: true };
    ps.d.n.add(Node { tag: a!("#document"), ..BLANK });
    ps.d.html = ps.append(DOC, a!("html")); ps.d.head = ps.append(ps.d.html, a!("head")); ps.d.body = ps.append(ps.d.html, a!("body"));
    ps.cur = ps.d.head; ps.run();
    let base = ps.base;
    dom.src = src; split_templates(&mut dom, 0); dom.veil(DOC); dom.n.0.shrink_to_fit(); dom.attrs.shrink_to_fit(); dom.cls.shrink_to_fit(); dom.extra.shrink_to_fit();

    let (mut title, mut sheets) = (String::new(), vec![]);
    for n in dom.page() {
        let t = dom.n[n].tag;
        if is!(t, "title") && title.is_empty() && !is!(dom.n[dom.n[n].parent].tag, "svg") { title = dom.text_of(n).text().split_whitespace().collect::<Vec<_>>().join(" "); }
        else if is!(t, "style") { sheets.push(Sheet { node: n, text: dom.text_of(n), media: dom.attr(n, a!("media")).to_vec(), ready: true, ..Default::default() }); }
        else if is_sheet(&dom, n) { sheets.push(Sheet { node: n, url: net::resolve(&base, dom.attr(n, a!("href"))), media: dom.attr(n, a!("media")).to_vec(), ..Default::default() }); }
    }
    Parsed { dom, base, title, sheets }
}


/// ¿Es un `<link>` que trae una hoja de estilo?
pub fn is_sheet(d: &Dom, n: Id) -> bool { let rel = d.attr(n, a!("rel")).to_ascii_lowercase(); is!(d.n[n].tag, "link") && d.has(n, a!("href")) && rel.has(b"stylesheet") && !rel.has(b"alternate") }
fn split_templates(d: &mut Dom, root: Id) { let l: Vec<Id> = d.all(root).filter(|&n| is!(d.n[n].tag, "template")).collect(); for t in l { let f = d.content(t); d.move_kids(t, f, NONE); } }
/// Analiza un trozo de HTML como si estuviera dentro de una etiqueta `ctx`. Devuelve un nodo suelto que lo contiene.
pub fn fragment(d: &mut Dom, ctx: Atom, html: &[u8]) -> Id {
    let root = d.create(ctx, 0); let text = d.store(html);
    if raw_close(ctx).is_some() { let mut t = vec![]; if is!(ctx, "textarea" | "title") { decode(html, &mut t); } else { t = html.to_vec(); } if !t.is_empty() { let c = d.create_text(&t, 0); d.insert(root, c, NONE); } }
    else if !html.is_empty() { Parser { s: html, off: text.o, root, p: 0, d, url: "", base: String::new(), cur: root, form: NONE, depth: 0, svg: is!(ctx, "svg") as u32, in_head: false }.run(); }
    let l: Vec<Id> = d.all(root).filter(|&n| is!(d.n[n].tag, "script")).collect(); for n in l { d.n[n].fl |= RAN; } split_templates(d, root); d.ver += 1; root
}
/// Documento suelto, como los de `DOMParser`: vive en el mismo árbol, sin estar unido a nada.
pub fn document(d: &mut Dom, html: &[u8]) -> Id {
    let root = d.create(a!("#document"), 0); let text = d.store(html); let old = (d.html, d.head, d.body); let mut mk = |p: Id, t: &[u8]| { let t = d.name(t); let n = d.create(t, 0); d.insert(p, n, NONE); n }; let h = mk(root, b"html"); let (head, body) = (mk(h, b"head"), mk(h, b"body")); (d.html, d.head, d.body) = (h, head, body);
    Parser { s: html, off: text.o, root, p: 0, d, url: "", base: String::new(), cur: head, form: NONE, depth: 0, svg: 0, in_head: true }.run(); (d.html, d.head, d.body) = old; let l: Vec<Id> = d.all(root).filter(|&n| is!(d.n[n].tag, "script")).collect(); for n in l { d.n[n].fl |= RAN; } split_templates(d, root); d.ver += 1; root
}

#[cfg(test)]
pub fn by_id(d: &Dom, id: &str) -> Id { let h = exact(id.as_bytes()); d.all(DOC).find(|&n| d.n[n].id == h).unwrap_or(NONE) }
